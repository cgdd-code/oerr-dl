//! Schont die Sender: merkt sich Antworten eine Zeit lang und wartet, wenn ein Sender mit
//! HTTP 429 weitere Anfragen ablehnt, statt den Vorgang abzubrechen.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use oerr_core::Provider;
use serde::Serialize;
use tokio::sync::watch;
use tokio::time::Instant;

use crate::http::{HttpClient, HttpError};

/// So lange gilt eine gemerkte Antwort.
const MAX_AGE: Duration = Duration::from_secs(60 * 60);
/// Obergrenze aller gemerkten Antworten; die ältesten weichen zuerst.
const MAX_BYTES: usize = 100 * 1024 * 1024;

const FIRST_WAIT: Duration = Duration::from_secs(5);
const MAX_WAIT: Duration = Duration::from_secs(60);
/// So lange ohne eine einzige Antwort, dann gilt der Vorgang als gescheitert.
const PATIENCE: Duration = Duration::from_secs(6 * 60);
/// Abstand der Anfragen, nachdem ein Sender abgelehnt hat, und wie lange er gilt.
const SLOW_PACE: Duration = Duration::from_millis(200);
const SLOW_FOR: Duration = Duration::from_secs(5 * 60);

/// Das ZDF sperrt nach gut 300 Anfragen in 10 s für etwa 4 Minuten, 5 je Sekunde duldet es
/// dauerhaft (gemessen am 29.12.2026). So viele sind sofort frei, danach gilt das Tempo.
const PACED_HOST: &str = "api.zdf.de";
const BURST: f64 = 100.0;
const PER_SECOND: f64 = 5.0;
/// Ab hier gilt der Vorrat als verbraucht; mit Abstand zu 0, damit der Hinweis nicht flackert.
const NEARLY_USED: f64 = 10.0;

/// Eine Suche fragt mehrere Sender und soll nicht auf einen einzelnen warten.
const SHORT_PATIENCE: Duration = Duration::from_secs(12);

tokio::task_local! {
    static FRESH: ();
    static IMPATIENT: ();
    static FIRST_AGE: OnceLock<Option<Duration>>;
}

/// Führt `work` aus, ohne gemerkte Antworten zu benutzen.
pub async fn fresh<T>(work: impl Future<Output = T>) -> T {
    FRESH.scope((), work).await
}

/// Führt `work` aus und gibt früh auf, wenn der Sender Anfragen ablehnt.
pub async fn impatient<T>(work: impl Future<Output = T>) -> T {
    IMPATIENT.scope((), work).await
}

/// Liefert dazu das Alter der ersten Antwort (Trefferliste, Staffelliste), falls sie gemerkt war.
pub async fn with_age<T>(work: impl Future<Output = T>) -> (T, Option<Duration>) {
    FIRST_AGE
        .scope(OnceLock::new(), async {
            let out = work.await;
            let age = FIRST_AGE.with(|a| a.get().copied().flatten());
            (out, age)
        })
        .await
}

/// Ein Sender, der gerade Anfragen ablehnt oder kürzlich abgelehnt hat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Slowdown {
    pub provider: Provider,
    /// Pause bis zum nächsten Versuch; `None`, wenn es langsamer weitergeht.
    pub wait_secs: Option<u64>,
}

#[derive(Default)]
struct Cache {
    answers: HashMap<String, (SystemTime, Arc<str>)>,
    /// Reihenfolge des Eintreffens.
    order: VecDeque<(SystemTime, String)>,
    bytes: usize,
}

impl Cache {
    fn get(&self, url: &str) -> Option<(Duration, Arc<str>)> {
        let (at, body) = self.answers.get(url)?;
        let age = at.elapsed().ok().filter(|age| *age < MAX_AGE)?;
        Some((age, body.clone()))
    }

    fn put(&mut self, url: &str, body: &str) {
        let now = SystemTime::now();
        self.bytes += body.len();
        if let Some((_, old)) = self.answers.insert(url.into(), (now, body.into())) {
            self.bytes -= old.len();
        }
        self.order.push_back((now, url.into()));
        while let Some((at, url)) = self.order.front() {
            let expired = at.elapsed().is_ok_and(|age| age >= MAX_AGE);
            if !expired && self.bytes <= MAX_BYTES {
                break;
            }
            // Inzwischen erneuerte Antworten stehen weiter hinten noch einmal.
            if self
                .answers
                .get(url)
                .is_some_and(|(newest, _)| newest == at)
                && let Some((_, old)) = self.answers.remove(url)
            {
                self.bytes -= old.len();
            }
            self.order.pop_front();
        }
    }
}

/// Freie Anfragen eines Servers mit bekannter Grenze; negativ, wenn schon welche anstehen.
struct Budget {
    free: f64,
    at: Instant,
}

impl Budget {
    fn turn(&mut self) -> Instant {
        let now = Instant::now();
        let gained = (now - self.at).as_secs_f64() * PER_SECOND;
        self.at = now;
        self.free = (self.free + gained).min(BURST) - 1.0;
        now + Duration::from_secs_f64((-self.free).max(0.0) / PER_SECOND)
    }
}

/// Stand eines Servers.
#[derive(Default)]
struct Host {
    budget: Option<Budget>,
    /// Frühester Zeitpunkt der nächsten Anfrage.
    next: Option<Instant>,
    /// Letzte Ablehnung.
    refused: Option<Instant>,
    /// Erste Ablehnung, seit der keine Antwort mehr kam.
    silent_since: Option<Instant>,
    wait: Duration,
}

impl Host {
    fn new(name: &str) -> Self {
        let budget = (name == PACED_HOST).then(|| Budget {
            free: BURST,
            at: Instant::now(),
        });
        Host {
            budget,
            ..Default::default()
        }
    }

    /// Reserviert den nächsten Platz.
    fn turn(&mut self) -> Instant {
        let now = self.budget.as_mut().map_or_else(Instant::now, Budget::turn);
        let slow = self.refused.is_some_and(|t| now < t + SLOW_FOR);
        if !slow {
            *self = Host {
                budget: self.budget.take(),
                ..Default::default()
            };
            return now;
        }
        let start = self.next.map_or(now, |t| t.max(now));
        self.next = Some(start + SLOW_PACE);
        start
    }

    /// Es geht langsamer, als es ohne Rücksicht auf den Sender ginge.
    fn slowed(&self) -> bool {
        self.refused.is_some() || self.budget.as_ref().is_some_and(|b| b.free < NEARLY_USED)
    }

    /// Verarbeitet eine Ablehnung der um `sent` gestellten Anfrage. `false`: nicht weiter warten.
    fn refuse(&mut self, sent: Instant, retry_after: Option<Duration>) -> bool {
        // Gleichzeitig Abgeschicktes zählt als eine Ablehnung.
        if self.refused.is_some_and(|t| sent < t) {
            return true;
        }
        let now = Instant::now();
        // Nach längerer Ruhe beginnt die Zählung neu.
        if self.refused.is_some_and(|t| now > t + MAX_WAIT * 2) {
            self.silent_since = None;
        }
        let since = *self.silent_since.get_or_insert_with(|| {
            self.wait = Duration::ZERO;
            now
        });
        self.wait = retry_after
            .unwrap_or((self.wait * 2).max(FIRST_WAIT))
            .clamp(Duration::from_secs(1), MAX_WAIT);
        self.refused = Some(now);
        self.next = Some(now + self.wait);
        now - since < PATIENCE
    }
}

/// [`HttpClient`] mit Gedächtnis und Geduld, gemeinsam für alle Sender.
pub struct Polite<C> {
    inner: C,
    cache: Mutex<Cache>,
    hosts: Mutex<HashMap<String, Host>>,
    status: watch::Sender<Vec<Slowdown>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn provider_of(host: &str) -> Option<Provider> {
    [
        ("zdf.de", Provider::Zdf),
        ("ardmediathek.de", Provider::Ard),
        ("arte.tv", Provider::Arte),
        ("3sat.de", Provider::Dreisat),
        ("dw.com", Provider::Dw),
        ("srgssr.ch", Provider::Srf),
    ]
    .into_iter()
    .find(|(domain, _)| host.ends_with(domain))
    .map(|(_, p)| p)
}

impl<C: HttpClient> Polite<C> {
    pub fn new(inner: C) -> Self {
        Polite {
            inner,
            cache: Mutex::default(),
            hosts: Mutex::default(),
            status: watch::Sender::default(),
        }
    }

    /// Meldet Änderungen, damit die Oberfläche Wartezeiten erklären kann.
    pub fn status(&self) -> watch::Receiver<Vec<Slowdown>> {
        self.status.subscribe()
    }

    fn report(&self, host: &str, slowed: bool, wait: Option<Duration>) {
        let Some(provider) = provider_of(host) else {
            return;
        };
        self.status.send_if_modified(|list| {
            let before = list.clone();
            list.retain(|s| s.provider != provider);
            if slowed {
                list.push(Slowdown {
                    provider,
                    wait_secs: wait.map(|w| w.as_secs()),
                });
            }
            *list != before
        });
    }

    async fn ask(&self, url: &str, headers: &[(&str, &str)]) -> Result<String, HttpError> {
        let host = url::Url::parse(url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_default();
        let patience = if IMPATIENT.try_with(|_| ()).is_ok() {
            SHORT_PATIENCE
        } else {
            PATIENCE
        };
        let give_up = Instant::now() + patience;
        loop {
            // Während des Wartens kann eine andere Anfrage erneut abgelehnt worden sein.
            loop {
                let (start, refused) = {
                    let mut hosts = lock(&self.hosts);
                    let h = hosts
                        .entry(host.clone())
                        .or_insert_with(|| Host::new(&host));
                    (h.turn(), h.refused)
                };
                if start > give_up {
                    return Err(HttpError::Status {
                        status: 429,
                        url: url.to_string(),
                        retry_after: None,
                    });
                }
                tokio::time::sleep_until(start).await;
                let same = lock(&self.hosts).get(&host).map(|h| h.refused) == Some(refused);
                if same {
                    break;
                }
            }
            let sent = Instant::now();
            let answer = self.inner.get(url, headers).await;
            let mut hosts = lock(&self.hosts);
            let h = hosts
                .entry(host.clone())
                .or_insert_with(|| Host::new(&host));
            match &answer {
                Err(e) if e.is_rate_limit() => {
                    let patient = h.refuse(sent, e.retry_after());
                    let wait = h.wait;
                    drop(hosts);
                    tracing::info!("{host} lehnt ab, Pause {wait:?}");
                    if !patient {
                        self.report(&host, true, None);
                        return answer;
                    }
                    self.report(&host, true, Some(wait));
                }
                _ => {
                    // Nachzügler von vor der Ablehnung sagen nichts über den jetzigen Stand.
                    let current = h.refused.is_none_or(|t| sent >= t);
                    if current {
                        h.silent_since = None;
                    }
                    let slowed = h.slowed();
                    drop(hosts);
                    if current {
                        self.report(&host, slowed, None);
                    }
                    return answer;
                }
            }
        }
    }
}

/// Nur Daten werden gemerkt, keine Webseiten: Aus ihnen stammen kurzlebige Zugangstoken.
fn worth_keeping(body: &str) -> bool {
    body.trim_start().starts_with(['{', '[']) && !body.contains("\"errors\":[{")
}

#[async_trait]
impl<C: HttpClient> HttpClient for Polite<C> {
    async fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<String, HttpError> {
        let note = |age| {
            let _ = FIRST_AGE.try_with(|a| a.set(age));
        };
        if FRESH.try_with(|_| ()).is_err() {
            let known = lock(&self.cache).get(url);
            if let Some((age, body)) = known {
                note(Some(age));
                return Ok(body.to_string());
            }
        }
        let body = self.ask(url, headers).await?;
        if worth_keeping(&body) {
            note(None);
            lock(&self.cache).put(url, &body);
        }
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://api.zdf.de/x";

    /// Lehnt jede Anfrage vor `open` ab.
    struct Server {
        open: Instant,
        calls: Mutex<Vec<Instant>>,
    }

    #[async_trait]
    impl HttpClient for Server {
        async fn get(&self, url: &str, _: &[(&str, &str)]) -> Result<String, HttpError> {
            lock(&self.calls).push(Instant::now());
            tokio::time::sleep(Duration::from_millis(20)).await;
            if Instant::now() < self.open {
                return Err(HttpError::Status {
                    status: 429,
                    url: url.into(),
                    retry_after: None,
                });
            }
            Ok(if url.ends_with("html") {
                "<html>"
            } else {
                "{}"
            }
            .into())
        }
    }

    fn polite(closed_secs: u64) -> Polite<Server> {
        Polite::new(Server {
            open: Instant::now() + Duration::from_secs(closed_secs),
            calls: Mutex::default(),
        })
    }

    fn calls(p: &Polite<Server>) -> usize {
        lock(&p.inner.calls).len()
    }

    #[tokio::test(start_paused = true)]
    async fn remembers_data_but_not_pages() {
        let p = polite(0);
        for _ in 0..3 {
            p.get(URL, &[]).await.unwrap();
        }
        assert_eq!(calls(&p), 1);
        let (_, age) = with_age(p.get(URL, &[])).await;
        assert!(age.is_some());
        let (_, age) = with_age(fresh(p.get(URL, &[]))).await;
        assert!(age.is_none());
        assert_eq!(calls(&p), 2, "ausdrücklich neu gefragt");
        for _ in 0..2 {
            p.get("https://www.zdf.de/a.html", &[]).await.unwrap();
        }
        assert_eq!(calls(&p), 4);
    }

    #[tokio::test(start_paused = true)]
    async fn waits_and_loses_nothing() {
        let p = polite(12);
        let mut status = p.status();
        let urls: Vec<String> = (0..40).map(|n| format!("{URL}/{n}")).collect();
        let start = Instant::now();
        let work = crate::util::map_concurrent(urls, |u| {
            let p = &p;
            async move { p.get(&u, &[]).await }
        });
        let seen = async {
            status.changed().await.unwrap();
            status.borrow_and_update().clone()
        };
        let (answers, seen) = tokio::join!(work, seen);
        assert!(answers.iter().all(Result::is_ok));
        assert_eq!(
            seen,
            [Slowdown {
                provider: Provider::Zdf,
                wait_secs: Some(5)
            }]
        );
        assert_eq!(p.status().borrow()[0].wait_secs, None, "nur noch langsamer");
        // 6 gleichzeitige Ablehnungen, eine Probe nach 5 s (samt Nachzüglern), dann alle.
        assert!(calls(&p) <= 40 + 6 + 6, "{} Anfragen", calls(&p));
        assert!(
            start.elapsed() < Duration::from_secs(40),
            "{:?}",
            start.elapsed()
        );
        // Nach einer Weile ist der Hinweis wieder weg.
        tokio::time::sleep(SLOW_FOR).await;
        p.get(&format!("{URL}/neu"), &[]).await.unwrap();
        assert!(p.status().borrow().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn keeps_the_known_limit() {
        let p = polite(0);
        let start = Instant::now();
        let urls: Vec<String> = (0..400).map(|n| format!("{URL}/{n}")).collect();
        crate::util::map_concurrent(urls, |u| {
            let p = &p;
            async move { p.get(&u, &[]).await.unwrap() }
        })
        .await;
        let took = start.elapsed().as_secs();
        assert!((58..=62).contains(&took), "{took} s");
        assert_eq!(p.status().borrow().len(), 1, "wird erklärt");
        tokio::time::sleep(Duration::from_secs(30)).await;
        p.get(URL, &[]).await.unwrap();
        assert!(p.status().borrow().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn gives_up_eventually() {
        let p = polite(100_000);
        let start = Instant::now();
        assert!(p.get(URL, &[]).await.unwrap_err().is_rate_limit());
        let took = start.elapsed();
        assert!(
            took >= PATIENCE - MAX_WAIT && took < PATIENCE + MAX_WAIT * 2,
            "{took:?}"
        );
        // Die Suche hält sich nicht auf, solange die Pause länger dauert.
        let start = Instant::now();
        assert!(impatient(p.get(URL, &[])).await.is_err());
        assert!(start.elapsed() < SHORT_PATIENCE);
        // Ein späterer Versuch wartet wieder.
        tokio::time::sleep(MAX_WAIT * 3).await;
        let start = Instant::now();
        assert!(p.get(URL, &[]).await.is_err());
        assert!(start.elapsed() >= PATIENCE - MAX_WAIT);
    }

    #[test]
    fn cache_stays_small() {
        let mut c = Cache::default();
        let body = "x".repeat(MAX_BYTES / 4);
        for n in 0..9 {
            c.put(&n.to_string(), &body);
            c.put("immer", &body);
        }
        assert!(c.bytes <= MAX_BYTES);
        assert!(c.get("immer").is_some() && c.get("0").is_none());
        let sum: usize = c.answers.values().map(|(_, b)| b.len()).sum();
        assert_eq!(sum, c.bytes);
    }
}

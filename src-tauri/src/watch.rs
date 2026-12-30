//! Abonnierte Suchen: in Abständen neu abfragen und neue Folgen melden oder gleich einreihen.
//!
//! Die erste Abfrage merkt sich nur, was es schon gibt. Neu ist danach, was noch nie dabei war.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::time::Duration;

use chrono::NaiveDate;
use oerr_core::{HlsMode, MediaItem, Provider, dedupe};
use oerr_downloader::JobState;
use oerr_providers::{Registry, polite};
use oerr_store::Store;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::enqueue::enqueue_new;
use crate::commands::search::{SavedSearch, load_saved};
use crate::notify;
use crate::state::{AppState, Visible, remember_running};

/// Was mit neuen Folgen einer gemerkten Suche geschieht.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Watch {
    #[default]
    Off,
    Notify,
    Enqueue,
}

const STATE_KEY: &str = "watchState";
const EVERY: u64 = 6 * 60 * 60 * 1000;
const AFTER_ERROR: u64 = 30 * 60 * 1000;
const LOOK: Duration = Duration::from_secs(30);
/// Suchtreffer mit älterem Sendedatum sind nicht neu, sondern nur anders sortiert.
const GRACE_DAYS: i64 = 7;
/// Von so vielen Serien einer Suche wird zusätzlich die jüngste Staffel vollständig abgefragt.
const MAX_SERIES: usize = 3;
const MAX_NEWS: usize = 50;

/// Gedächtnis eines Abos.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WatchState {
    since: Option<NaiveDate>,
    known: BTreeSet<String>,
    /// Sender, die schon einmal geantwortet haben. Vom ersten Mal ist nichts neu.
    providers: Vec<Provider>,
    checked_at: u64,
    error: Option<String>,
    /// Titel der neuen Folgen, die noch niemand angesehen hat.
    news: Vec<String>,
}

pub type WatchStates = HashMap<String, WatchState>;

/// Stand eines Abos für die Oberfläche.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchStatus {
    pub id: String,
    /// Unixzeit in ms; 0 = noch nie.
    pub checked_at: u64,
    pub error: Option<String>,
    pub news: Vec<String>,
}

/// Ereignis `watch`: neuer Stand, ggf. mit einer Meldung.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchEvent {
    pub status: Vec<WatchStatus>,
    pub message: Option<String>,
}

fn now_ms() -> u64 {
    std::time::UNIX_EPOCH
        .elapsed()
        .map_or(0, |d| d.as_millis() as u64)
}

pub fn load_states(store: &Store) -> WatchStates {
    store.setting(STATE_KEY).ok().flatten().unwrap_or_default()
}

/// Ändert das Gedächtnis und speichert es.
fn update(state: &AppState, change: impl FnOnce(&mut WatchStates)) {
    let mut states = state.watch.lock().unwrap_or_else(|p| p.into_inner());
    change(&mut states);
    if let Err(e) = state.store.set_setting(STATE_KEY, &*states) {
        tracing::error!("Stand der Abos nicht gespeichert: {e}");
    }
}

pub fn status(state: &AppState) -> Vec<WatchStatus> {
    let states = state.watch.lock().unwrap_or_else(|p| p.into_inner());
    let list = states.iter().map(|(id, s)| WatchStatus {
        id: id.clone(),
        checked_at: s.checked_at,
        error: s.error.clone(),
        news: s.news.clone(),
    });
    list.collect()
}

/// Vergisst beendete Abos; wieder eingeschaltet beginnen sie von vorn.
pub fn forget_ended(state: &AppState, searches: &[SavedSearch]) {
    let active = |id: &str| searches.iter().any(|s| s.id == id && s.watch != Watch::Off);
    update(state, |states| states.retain(|id, _| active(id)));
}

pub fn mark_read(state: &AppState, id: &str) {
    update(state, |states| {
        if let Some(s) = states.get_mut(id) {
            s.news.clear();
        }
    });
}

/// Antworten der Sender auf eine gemerkte Suche.
#[derive(Default)]
struct Found {
    items: Vec<MediaItem>,
    providers: Vec<Provider>,
    errors: Vec<String>,
}

async fn fetch(registry: &Registry, search: &SavedSearch) -> Found {
    let mut found = Found::default();
    if is_url(&search.query) {
        match (registry.for_url(&search.query), &search.query) {
            (Some(p), url) => match p.resolve_url(url).await {
                Ok(r) => {
                    found.items = r.items;
                    found.providers.push(p.provider());
                }
                Err(e) => found.errors.push(e.to_string()),
            },
            _ => found
                .errors
                .push("Diese Adresse lässt sich nicht abonnieren.".into()),
        }
        return found;
    }
    let mut series = Vec::new();
    for answer in registry
        .search(&search.query, &search.providers, |_| {})
        .await
    {
        match answer.result {
            Ok(page) => {
                found.providers.push(answer.provider);
                found.items.extend(page.items);
                series.extend(page.series);
            }
            Err(e) => {
                let name = answer.provider.display_name();
                found.errors.push(format!("{name}: {e}"));
            }
        }
    }
    // Die Suche ordnet nicht nach Datum; die jüngste Staffel der Serie ist verlässlicher.
    let query = search.query.trim().to_lowercase();
    let wanted = |title: &str| {
        title.to_lowercase() == query || search.filter.series.iter().any(|s| s == title)
    };
    let links = series.iter().filter(|l| wanted(&l.title)).take(MAX_SERIES);
    for (link, season) in links.filter_map(|l| Some((l, *l.seasons.iter().max()?))) {
        match registry.resolve_url(&link.season_url(season)).await {
            // Genauere Folgennummern als in den Suchtreffern: ersetzt diese.
            Ok(r) => {
                let ids: BTreeSet<_> = r.items.iter().map(|i| i.id.clone()).collect();
                found.items.retain(|i| !ids.contains(&i.id));
                found.items.extend(r.items);
            }
            Err(e) => found.errors.push(format!("{}: {e}", link.title)),
        }
    }
    found
}

fn is_url(query: &str) -> bool {
    let q = query.trim().to_lowercase();
    q.starts_with("https://") || q.starts_with("http://")
}

/// Sucht die neuen Folgen heraus und merkt sich alles Gefundene.
fn find_new(
    state: &mut WatchState,
    found: &Found,
    search: &SavedSearch,
    hls: HlsMode,
    downloaded: &HashMap<String, PathBuf>,
    today: NaiveDate,
) -> Vec<MediaItem> {
    let since = *state.since.get_or_insert(today) - chrono::Duration::days(GRACE_DAYS);
    // Manche Sender kündigen Folgen an, die es noch nicht gibt; die sind später neu.
    let usable = |i: &MediaItem| !i.variants.is_empty() || i.blocked_age().is_some();
    let visible = Visible::new(&found.items, hls).items;
    let old = |i: &MediaItem| {
        state.known.contains(&i.id)
            || downloaded.contains_key(&i.id)
            || !state.providers.contains(&i.provider)
            || (!is_url(&search.query) && i.broadcast.is_some_and(|b| b.date() < since))
    };
    let new: Vec<MediaItem> = dedupe::merge(search.filter.apply(&visible))
        .iter()
        .filter(|m| usable(m.item) && !m.all().any(old))
        .map(|m| m.item.clone())
        .collect();
    // Auch wegen der HLS-Einstellung Ausgeblendetes: Wird sie geändert, ist es nicht neu.
    let seen = search.filter.apply(&found.items).into_iter();
    let ids = seen.filter(|i| usable(i)).map(|i| i.id.clone());
    state.known.extend(ids);
    for p in &found.providers {
        if !state.providers.contains(p) {
            state.providers.push(*p);
        }
    }
    new
}

/// Prüft ein Abo; liefert den Meldungstext, wenn es etwas Neues gibt.
async fn check_one(state: &AppState, search: &SavedSearch) -> Option<String> {
    let found = polite::fresh(fetch(&state.registry, search)).await;
    take_in(state, search, &found)
}

fn take_in(state: &AppState, search: &SavedSearch, found: &Found) -> Option<String> {
    let before = {
        let states = state.watch.lock().unwrap_or_else(|p| p.into_inner());
        states.get(&search.id).cloned().unwrap_or_default()
    };
    let mut after = before.clone();
    let today = chrono::Local::now().date_naive();
    let downloaded = state.downloaded().clone();
    let hls = state.settings().hls;
    let new = find_new(&mut after, found, search, hls, &downloaded, today);
    let mut error = (!found.errors.is_empty()).then(|| found.errors.join("; "));
    let mut message = None;
    if !new.is_empty() {
        let n = match new.len() {
            1 => "1 neue Folge".to_string(),
            n => format!("{n} neue Folgen"),
        };
        match search.watch {
            Watch::Enqueue => match enqueue_and_start(state, &new, search) {
                Ok(()) => message = Some(format!("{}: {n} in der Downloadliste", search.name)),
                Err(e) => {
                    // Beim nächsten Mal noch einmal versuchen.
                    after = before;
                    error = Some(e);
                }
            },
            _ => message = Some(format!("{}: {n}", search.name)),
        }
    }
    if message.is_some() {
        let titles = new.iter().map(|i| i.title.clone());
        after.news = titles
            .chain(std::mem::take(&mut after.news))
            .take(MAX_NEWS)
            .collect();
    }
    if let Some(e) = &error {
        tracing::warn!("Abo „{}“: {e}", search.name);
    }
    tracing::info!("Abo „{}“ geprüft, neu: {}", search.name, new.len());
    after.checked_at = now_ms();
    after.error = error;
    // Inzwischen kann das Abo beendet worden sein.
    let active = load_saved(&state.store)
        .iter()
        .any(|s| s.id == search.id && s.watch != Watch::Off);
    if active {
        update(state, |states| {
            states.insert(search.id.clone(), after);
        });
    }
    message
}

/// Reiht neue Folgen ein. Steht sonst nichts an, beginnt auch das Laden; eine pausierte Liste mit
/// anderen Einträgen bleibt dagegen pausiert.
fn enqueue_and_start(
    state: &AppState,
    new: &[MediaItem],
    search: &SavedSearch,
) -> Result<(), String> {
    let waiting = |s: &JobState| matches!(s, JobState::Queued | JobState::WaitingConvert);
    let idle = !state.manager.snapshot().iter().any(|j| waiting(&j.state));
    let out = enqueue_new(state, new, &search.filter)?;
    if idle && !out.ids.is_empty() && !state.manager.is_running() {
        state.manager.start();
        remember_running(&state.store, true);
    }
    Ok(())
}

/// Prüft alle fälligen Abos, mit `force` alle.
pub async fn check(app: &AppHandle, force: bool) {
    let state = app.state::<AppState>();
    let _one_at_a_time = state.watching.lock().await;
    for search in load_saved(&state.store) {
        let last = {
            let states = state.watch.lock().unwrap_or_else(|p| p.into_inner());
            states.get(&search.id).cloned().unwrap_or_default()
        };
        let pause = if last.error.is_some() {
            AFTER_ERROR
        } else {
            EVERY
        };
        // Steht die Uhr vor der letzten Prüfung, wurde sie umgestellt.
        let now = now_ms();
        let due = now < last.checked_at || now - last.checked_at >= pause;
        if search.watch == Watch::Off || !(due || force) {
            continue;
        }
        let message = check_one(&state, &search).await;
        if let Some(text) = &message
            && (search.watch == Watch::Notify || state.settings().notify)
        {
            notify::show(app, "Neue Folgen", text);
        }
        let status = status(&state);
        let _ = app.emit("watch", WatchEvent { status, message });
    }
}

/// Prüft im Hintergrund, solange das Programm läuft.
pub fn keep_checking(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            check(&app, false).await;
            tokio::time::sleep(LOOK).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::{app_state, item};
    use oerr_core::{Quality, StreamFormat};
    use oerr_downloader::DownloadManager;

    fn episode(id: &str, date: &str) -> MediaItem {
        let mut it = item(&[(StreamFormat::Mp4, Quality::Hd)]);
        it.id = id.into();
        it.title = format!("Folge {id}");
        it.broadcast = Some(format!("{date}T20:15:00").parse().unwrap());
        it
    }

    fn found(items: &[MediaItem]) -> Found {
        Found {
            items: items.to_vec(),
            providers: vec![Provider::Arte],
            errors: vec![],
        }
    }

    fn search(query: &str, watch: Watch) -> SavedSearch {
        SavedSearch {
            id: "abo".into(),
            name: "Serie".into(),
            query: query.into(),
            providers: vec![Provider::Arte],
            filter: Default::default(),
            watch,
        }
    }

    /// IDs der neuen Folgen.
    fn new(state: &mut WatchState, f: &Found, s: &SavedSearch) -> Vec<String> {
        let today = "2026-12-29".parse().unwrap();
        let new = find_new(state, f, s, HlsMode::Fallback, &HashMap::new(), today);
        new.into_iter().map(|i| i.id).collect()
    }

    #[test]
    fn only_later_additions_are_new() {
        let s = search("Serie", Watch::Notify);
        let mut state = WatchState::default();
        let (a, b, c) = (
            episode("a", "2026-12-20"),
            episode("b", "2026-12-30"),
            episode("c", "2019-01-01"),
        );
        assert!(
            new(&mut state, &found(std::slice::from_ref(&a)), &s).is_empty(),
            "Bestand"
        );
        assert_eq!(new(&mut state, &found(&[a.clone(), b.clone()]), &s), ["b"]);
        assert!(new(&mut state, &found(&[b]), &s).is_empty(), "nur einmal");
        assert!(new(&mut state, &found(&[a]), &s).is_empty(), "wieder da");
        // Alte Folgen tauchen in Suchergebnissen zufällig auf, auf einer Serienseite nicht.
        assert!(new(&mut state.clone(), &found(std::slice::from_ref(&c)), &s).is_empty());
        let page = search("https://www.arte.tv/x", Watch::Notify);
        assert_eq!(new(&mut state, &found(&[c]), &page), ["c"]);
    }

    #[test]
    fn first_answer_of_a_sender_is_not_new() {
        let s = search("Serie", Watch::Notify);
        let mut state = WatchState::default();
        let failed = Found::default();
        assert!(new(&mut state, &failed, &s).is_empty());
        let later = found(&[episode("a", "2026-12-29")]);
        assert!(new(&mut state, &later, &s).is_empty(), "Sender war gestört");
        let next = found(&[episode("b", "2026-12-29")]);
        assert_eq!(new(&mut state, &next, &s), ["b"]);
    }

    #[test]
    fn announced_episodes_become_new_when_available() {
        let s = search("Serie", Watch::Notify);
        let mut state = WatchState::default();
        new(&mut state, &found(&[]), &s);
        let ready = episode("a", "2026-12-30");
        let mut announced = ready.clone();
        announced.variants.clear();
        assert!(new(&mut state, &found(&[announced]), &s).is_empty());
        assert_eq!(new(&mut state, &found(&[ready]), &s), ["a"]);
    }

    #[test]
    fn new_episodes_are_queued_and_started_only_if_idle() {
        for busy in [false, true] {
            let manager = DownloadManager::new(Default::default(), Default::default(), None);
            let state = app_state(&manager);
            let s = search("Serie", Watch::Enqueue);
            state.store.set_setting("savedSearches", &[&s]).unwrap();
            let today = chrono::Local::now().date_naive().to_string();
            if busy {
                enqueue_new(&state, &[episode("z", &today)], &s.filter).unwrap();
            }
            let before = manager.snapshot().len();
            assert_eq!(take_in(&state, &s, &found(&[episode("a", &today)])), None);
            assert_eq!(manager.snapshot().len(), before);
            let both = [episode("a", &today), episode("b", &today)];
            assert!(
                take_in(&state, &s, &found(&both))
                    .unwrap()
                    .contains("1 neue")
            );
            assert_eq!(manager.snapshot().len(), before + 1);
            assert_eq!(manager.is_running(), !busy);
            assert_eq!(load_states(&state.store)["abo"].news, ["Folge b"]);
            mark_read(&state, "abo");
            assert!(status(&state)[0].news.is_empty());
            forget_ended(&state, &[]);
            assert!(load_states(&state.store).is_empty());
        }
    }

    /// Lässt sich nicht einreihen, gilt die Folge beim nächsten Mal wieder als neu.
    #[test]
    fn failed_enqueue_is_repeated() {
        let manager = DownloadManager::new(Default::default(), Default::default(), None);
        let state = app_state(&manager);
        let s = search("Serie", Watch::Enqueue);
        state.store.set_setting("savedSearches", &[&s]).unwrap();
        take_in(&state, &s, &found(&[]));
        let dir = std::mem::take(&mut state.settings.lock().unwrap().download_dir);
        let today = chrono::Local::now().date_naive().to_string();
        let new = found(&[episode("a", &today)]);
        assert_eq!(take_in(&state, &s, &new), None);
        assert!(status(&state)[0].error.is_some());
        state.settings.lock().unwrap().download_dir = dir;
        assert!(take_in(&state, &s, &new).is_some());
        assert_eq!(manager.snapshot().len(), 1);
    }

    /// Live: Suche und Serienadresse; beim zweiten Mal darf nichts neu sein.
    #[tokio::test]
    #[ignore = "Netzwerk"]
    async fn live_watch() {
        let registry = Registry::with_default_client();
        for query in [
            "Karambolage",
            "https://www.zdf.de/serien/das-traumschiff-104",
        ] {
            let mut s = search(query, Watch::Notify);
            s.providers = vec![Provider::Arte, Provider::Zdf];
            let mut state = WatchState::default();
            for round in 1..=2 {
                let f = polite::fresh(fetch(&registry, &s)).await;
                let n = new(&mut state, &f, &s).len();
                eprintln!(
                    "{query} {round}: {} Treffer, {n} neu, {:?}",
                    f.items.len(),
                    f.errors
                );
                assert!(!f.items.is_empty() && n == 0);
            }
        }
    }
}

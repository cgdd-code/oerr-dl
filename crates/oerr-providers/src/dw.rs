//! DW-Provider (Deutsche Welle): Die Schnittstelle bietet keine Suche. Deshalb wird die Liste aller
//! Videos des letzten Jahres geladen, einige Stunden behalten und lokal durchsucht.
//!
//! Adapted from MediathekView MServer (GPL-3.0):
//! `src/main/java/de/mediathekview/mserver/crawler/dw/` (Listen- und Detailadressen, Bedeutung der
//! Felder). Neu geschrieben für Rust; Details: `docs/providers.md`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use oerr_core::episode::{self, EpisodeHints};
use oerr_core::{ItemMeta, MediaItem, Provider, Quality, StreamFormat, Variant, VariantKind};
use regex::Regex;
use serde_json::Value;
use tokio::sync::{Mutex, Semaphore};

use crate::http::HttpClient;
use crate::util::{JsonExt, berlin_time, looks_like_trailer, map_concurrent, search_terms};
use crate::{CollectionLink, MediaProvider, ProviderError, Resolved, Result, SearchPage};

const API: &str = "https://api.dw.com/api";
const PAGE_SIZE: usize = 20;
/// Mehr würde wegen der Drosselung zu lange dauern.
const MAX_EPISODES: usize = 50;
/// So lange gilt die geladene Liste.
const MAX_AGE: Duration = Duration::from_secs(3 * 3600);

static URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^https?://(?:www\.|m\.)?dw\.com/[^?#]*?\b(video|program)-(\d+)/?(?:[?#].*)?$")
        .unwrap()
});

/// Abstand zwischen zwei Abrufen. Zu viele in kurzer Zeit beantwortet DW minutenlang mit 403.
const PACE: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 120 });
/// Vielleicht nur ein kurzer Aussetzer.
const RETRY_WAIT: Duration = Duration::from_secs(2);
/// So lange fragt die App nach einer Sperre nicht mehr an; jeder Versuch würde sie verlängern.
const QUIET: Duration = Duration::from_secs(5 * 60);

/// Ein Eintrag der Liste.
#[derive(Debug, Clone)]
struct Entry {
    id: u64,
    program: Option<u64>,
    /// Durchsuchbarer Text, vorbereitet wie [`search_terms`].
    text: String,
}

#[derive(Debug, Default)]
struct Index {
    /// Neueste zuerst.
    entries: Vec<Entry>,
    /// Wegen einer Sperre fehlen Teile der Liste.
    partial: bool,
}

pub struct Dw {
    http: Arc<dyn HttpClient>,
    index: Mutex<Option<(Instant, Arc<Index>)>>,
    /// Schon geladene Einzelheiten; jeder gesparte Abruf hilft gegen die Drosselung.
    details: std::sync::Mutex<HashMap<u64, (Instant, Arc<Value>)>>,
    /// Namen der Sendereihen, soweit bekannt; die Liste nennt nur ihre Nummern.
    programs: std::sync::Mutex<BTreeMap<u64, String>>,
    /// Begrenzt gleichzeitige Abrufe.
    turns: Semaphore,
    /// Frühester Zeitpunkt des nächsten Abrufs.
    next: Mutex<Instant>,
    quiet_until: std::sync::Mutex<Option<Instant>>,
}

impl Dw {
    pub fn new(http: Arc<dyn HttpClient>) -> Self {
        Dw {
            http,
            index: Mutex::default(),
            details: Default::default(),
            programs: Default::default(),
            turns: Semaphore::new(3),
            next: Mutex::new(Instant::now()),
            quiet_until: Default::default(),
        }
    }

    async fn json(&self, url: &str) -> Result<Value> {
        let _turn = self.turns.acquire().await.expect("nie geschlossen");
        let mut again = true;
        loop {
            let start = {
                let mut next = self.next.lock().await;
                let start = (*next).max(Instant::now());
                *next = start + PACE;
                start
            };
            tokio::time::sleep_until(start.into()).await;
            if lock(&self.quiet_until).is_some_and(|t| Instant::now() < t) {
                return Err(ProviderError::Busy);
            }
            match self.http.get(url, &[]).await {
                Err(e) if e.is_rate_limit() || e.is_authorization_failure() => {
                    if !again {
                        *lock(&self.quiet_until) = Some(Instant::now() + QUIET);
                        return Err(ProviderError::Busy);
                    }
                    again = false;
                    tokio::time::sleep(RETRY_WAIT).await;
                }
                body => return Ok(serde_json::from_str(&body?)?),
            }
        }
    }

    /// Fragt DW, auch wenn die Einzelheiten schon bekannt sind.
    async fn fresh_detail(&self, id: u64) -> Result<Arc<Value>> {
        let detail = match self.json(&format!("{API}/detail/video/{id}")).await {
            Err(ProviderError::Http(e)) if e.is_unavailable() => Err(ProviderError::NotFound),
            r => r.map(Arc::new),
        }?;
        let mut known = lock(&self.details);
        known.retain(|_, (at, _)| at.elapsed() < MAX_AGE);
        known.insert(id, (Instant::now(), detail.clone()));
        Ok(detail)
    }

    async fn detail(&self, id: u64) -> Result<Arc<Value>> {
        let known = {
            let known = lock(&self.details);
            known.get(&id).cloned()
        };
        match known {
            Some((at, detail)) if at.elapsed() < MAX_AGE => Ok(detail),
            _ => self.fresh_detail(id).await,
        }
    }

    async fn index(&self) -> Result<Arc<Index>> {
        // Die Sperre bleibt während des Ladens bestehen, damit nicht zweimal geladen wird.
        let mut cached = self.index.lock().await;
        if let Some((at, index)) = cached.as_ref()
            && at.elapsed() < if index.partial { QUIET } else { MAX_AGE }
        {
            return Ok(index.clone());
        }
        let index = Arc::new(self.load_index().await?);
        *cached = Some((Instant::now(), index.clone()));
        Ok(index)
    }

    async fn load_index(&self) -> Result<Index> {
        let page = |n: u64| format!("{API}/list/mediacenter/1?pageIndex={n}");
        let first = self.json(&page(1)).await?;
        let pages = first
            .get("paginationInfo")
            .and_then(|p| p.u64_at("availablePages"))
            .unwrap_or(1);
        let rest = map_concurrent((2..=pages).collect(), |n| {
            let url = page(n);
            async move { self.json(&url).await }
        })
        .await;
        let (mut videos, mut partial) = (Vec::new(), false);
        for root in std::iter::once(Ok(first)).chain(rest) {
            // Lieber die neuesten Videos durchsuchen als gar keine.
            let Ok(root) = root else {
                partial = true;
                continue;
            };
            let items = root.arr_at("items").iter();
            videos.extend(
                items
                    .filter(|i| i.str_at("type") == Some("VideoTeaser"))
                    .cloned(),
            );
        }
        let mut seen = BTreeSet::new();
        let entries = videos
            .iter()
            .filter_map(|v| {
                let id = video_id(v).filter(|id| seen.insert(*id))?;
                let program = v.u64_at("programId");
                let text = [
                    v.str_at("name"),
                    v.str_at("teaserText"),
                    v.get("image").and_then(|i| i.str_at("name")),
                ];
                let text: Vec<&str> = text.into_iter().flatten().collect();
                Some(Entry {
                    id,
                    program,
                    text: search_terms(&text.join(" ")),
                })
            })
            .collect();
        Ok(Index { entries, partial })
    }

    async fn items(&self, entries: &[&Entry]) -> Result<Vec<MediaItem>> {
        let ids = entries.iter().map(|e| e.id).collect();
        let loaded = map_concurrent(ids, |id| async move { self.detail(id).await }).await;
        for (entry, detail) in entries.iter().zip(&loaded) {
            if let (Some(program), Ok(detail)) = (entry.program, detail)
                && let Some(name) = category(detail)
            {
                lock(&self.programs).insert(program, name.to_string());
            }
        }
        if !loaded.is_empty() && loaded.iter().all(Result::is_err) {
            return Err(loaded.into_iter().find_map(Result::err).expect("Fehler"));
        }
        Ok(loaded
            .iter()
            .flatten()
            .filter_map(|d| build_item(d))
            .collect())
    }
}

fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn video_id(teaser: &Value) -> Option<u64> {
    teaser.get("reference")?.u64_at("id")
}

/// Name der Sendereihe; „THEMEN“ ist nur ein Sammelbecken.
fn category(detail: &Value) -> Option<&str> {
    detail.str_at("categoryName").filter(|c| *c != "THEMEN")
}

fn program_url(id: u64) -> String {
    format!("https://www.dw.com/de/program-{id}")
}

#[async_trait]
impl MediaProvider for Dw {
    fn provider(&self) -> Provider {
        Provider::Dw
    }

    fn handles_url(&self, url: &str) -> bool {
        URL.is_match(url.trim())
    }

    async fn search(&self, query: &str, page: Option<&str>) -> Result<SearchPage> {
        let start: usize = page.and_then(|p| p.parse().ok()).unwrap_or(0);
        let index = self.index().await?;
        let query = search_terms(query);
        let terms: Vec<&str> = query.split_whitespace().collect();
        let matches = |text: &str| !terms.is_empty() && terms.iter().all(|t| text.contains(t));
        let known = lock(&self.programs).clone();
        let in_program = |e: &Entry| {
            let name = e.program.and_then(|p| known.get(&p));
            name.is_some_and(|n| matches(&search_terms(n)))
        };
        let found: Vec<&Entry> = index
            .entries
            .iter()
            .filter(|e| matches(&e.text) || in_program(e))
            .collect();
        let end = (start + PAGE_SIZE).min(found.len());
        let items = self
            .items(found.get(start..end).unwrap_or_default())
            .await?;
        let programs = lock(&self.programs).clone();
        let collections = programs
            .iter()
            .filter(|(_, title)| matches(&search_terms(title)))
            .map(|(id, title)| CollectionLink {
                provider: Provider::Dw,
                title: title.clone(),
                url: program_url(*id),
                rank: 0,
            })
            .collect();
        Ok(SearchPage {
            items,
            next_page: (end < found.len()).then(|| end.to_string()),
            total: Some(found.len() as u64),
            collections,
            series: vec![],
        })
    }

    async fn refresh(&self, item: &MediaItem) -> Result<MediaItem> {
        let id = item.id.strip_prefix("dw:").and_then(|id| id.parse().ok());
        let detail = self
            .fresh_detail(id.ok_or(ProviderError::NotFound)?)
            .await?;
        build_item(&detail).ok_or(ProviderError::NotFound)
    }

    async fn resolve_url(&self, url: &str) -> Result<Resolved> {
        let unsupported = || ProviderError::UnsupportedUrl(url.into());
        let c = URL.captures(url.trim()).ok_or_else(unsupported)?;
        let id: u64 = c[2].parse().map_err(|_| unsupported())?;
        if &c[1] == "video" {
            let detail = self.detail(id).await?;
            let item = build_item(&detail).ok_or(ProviderError::NotFound)?;
            return Ok(Resolved {
                title: item.title.clone(),
                items: vec![item],
                seasons: vec![],
            });
        }
        let index = self.index().await?;
        let entries = index.entries.iter().filter(|e| e.program == Some(id));
        let entries: Vec<&Entry> = entries.take(MAX_EPISODES).collect();
        let items = self.items(&entries).await?;
        if items.is_empty() {
            return Err(ProviderError::NotFound);
        }
        let title = lock(&self.programs).get(&id).cloned();
        Ok(Resolved {
            title: title.unwrap_or_else(|| items[0].topic.clone()),
            items,
            seasons: vec![],
        })
    }
}

fn build_item(detail: &Value) -> Option<MediaItem> {
    let main = detail.get("mainContent")?;
    let id = main.u64_at("id")?;
    let language = match detail.u64_at("languageId") {
        Some(1) | None => "deu",
        Some(2) => "eng",
        _ => "und",
    };
    let mut variants: Vec<Variant> = main
        .arr_at("sources")
        .iter()
        .filter_map(|s| {
            let format = match s.str_at("format")? {
                "mp4" => StreamFormat::Mp4,
                "HLS" => StreamFormat::Hls,
                _ => return None,
            };
            // z. B. „avc_1280x720“
            let height = s
                .str_at("quality")
                .and_then(|q| q.rsplit_once('x')?.1.parse::<u32>().ok());
            Some(Variant {
                language: language.into(),
                kind: VariantKind::Normal,
                quality: height.map_or(Quality::Fhd, Quality::from_height),
                height,
                url: s.str_at("url")?.to_string(),
                format,
            })
        })
        .collect();
    variants.sort_by_key(|v| (v.format, std::cmp::Reverse(v.height)));
    if variants.is_empty() {
        return None;
    }
    let title = detail.str_at("name").or(main.str_at("name"))?.trim();
    let topic = category(detail).unwrap_or("DW");
    let info = episode::resolve(EpisodeHints::default(), &episode::parse(title));
    Some(MediaItem {
        id: format!("dw:{id}"),
        provider: Provider::Dw,
        sender: "DW".into(),
        topic: topic.to_string(),
        title: title.to_string(),
        episode_title: None,
        is_series: !info.is_empty(),
        episode: info,
        description: detail.str_at("teaser").unwrap_or_default().to_string(),
        page_url: format!("https://www.dw.com/de/video-{id}"),
        broadcast: berlin_time(detail.str_at("displayDate")),
        duration_secs: main.u64_at("duration"),
        available_until: None,
        variants,
        subtitles: vec![],
        is_trailer: looks_like_trailer(title),
        meta: ItemMeta {
            image_url: main
                .get("previewImage")
                .and_then(|i| i.arr_at("sizes").last()?.str_at("url"))
                .map(str::to_string),
            ..Default::default()
        },
        restriction: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{FixtureClient, HttpError};

    fn dw() -> Dw {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/dw");
        Dw::new(Arc::new(FixtureClient::open(dir)))
    }

    #[test]
    fn urls() {
        let d = dw();
        assert!(d.handles_url("https://www.dw.com/de/ein-titel/video-80269062"));
        assert!(d.handles_url("https://www.dw.com/de/global-us/program-2767888"));
        assert!(!d.handles_url("https://www.dw.com/de/ein-artikel/a-80269062"));
        assert!(!d.handles_url("https://example.org/?u=https://www.dw.com/de/video-1"));
    }

    #[tokio::test]
    async fn search_from_fixtures() {
        let d = dw();
        let page = d
            .search("gletscherexpedition PAKISTANERINNEN", None)
            .await
            .unwrap();
        assert_eq!(page.items.len(), 1);
        let it = &page.items[0];
        assert_eq!(
            (it.id.as_str(), it.topic.as_str()),
            ("dw:80269062", "Global Us")
        );
        assert_eq!(it.duration_secs, Some(1564));
        assert_eq!(it.broadcast.unwrap().to_string(), "2026-12-21 21:37:12.436");
        assert_eq!(
            (it.variants[0].height, it.variants[0].format),
            (Some(1080), StreamFormat::Mp4)
        );
        assert!(it.variants.iter().any(|v| v.format == StreamFormat::Hls));
        assert!(it.meta.image_url.is_some());

        // Der Name der Sendereihe steht nicht in der Liste und ist trotzdem auffindbar.
        let page = d.search("global us", None).await.unwrap();
        assert_eq!(
            page.collections[0].url,
            "https://www.dw.com/de/program-2767888"
        );
        assert!(
            d.search("gibtesnicht", None)
                .await
                .unwrap()
                .items
                .is_empty()
        );
        assert_eq!(d.refresh(it).await.unwrap(), *it);
        assert!(d.details.lock().unwrap().contains_key(&80269062));
        let gone = d.resolve_url("https://www.dw.com/de/video-1").await;
        assert!(matches!(gone, Err(ProviderError::NotFound)));
    }

    /// Nach einer Sperre fragt die App eine Weile gar nicht mehr an.
    #[tokio::test(start_paused = true)]
    async fn stays_quiet_when_blocked() {
        struct Blocked(std::sync::atomic::AtomicUsize);
        #[async_trait]
        impl HttpClient for Blocked {
            async fn get(
                &self,
                url: &str,
                _: &[(&str, &str)],
            ) -> std::result::Result<String, HttpError> {
                self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Err(HttpError::Status {
                    status: 403,
                    url: url.into(),
                    retry_after: None,
                })
            }
        }
        let http = Arc::new(Blocked(Default::default()));
        let d = Dw::new(http.clone());
        for _ in 0..5 {
            assert!(matches!(
                d.search("x", None).await,
                Err(ProviderError::Busy)
            ));
        }
        assert_eq!(http.0.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    #[tokio::test]
    #[ignore = "Netzwerk"]
    async fn live_search() {
        let d = Dw::new(Arc::new(crate::ReqwestClient::new()));
        let t = Instant::now();
        let page = d.search("Deutschland", None).await.unwrap();
        eprintln!(
            "{:?}: {} von {:?}, {:?}",
            t.elapsed(),
            page.items.len(),
            page.total,
            lock(&d.programs)
        );
        assert_eq!(page.items.len(), PAGE_SIZE);
        assert!(!page.items.is_empty());
        let program = *lock(&d.programs).keys().next().unwrap();
        let url = program_url(program);
        assert!(!d.resolve_url(&url).await.unwrap().items.is_empty());
    }
}

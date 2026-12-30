//! ARTE-Provider: EMAC-Suche, Player-Config (HLS), Collections/Serien mit Sub-Collections.
//!
//! Adapted from MediathekView 15.0.0 (GPL-3.0):
//! `src/main/kotlin/mediathek/gui/tabs/tab_online_search/ArteOnlineSearchService.kt`
//! (Endpunkte, Zone-IDs, Collection-Expansion, Rate-Limit-Backoff). Der dortige MP4-Weg über OPA v3
//! liefert inzwischen 404 und entfällt. Details: `docs/providers.md`.

use std::sync::{Arc, LazyLock};

use async_trait::async_trait;
use oerr_core::episode::{self, EpisodeHints};
use oerr_core::{
    ItemMeta, MediaItem, Provider, Quality, Restriction, StreamFormat, Variant, VariantKind,
};
use regex::Regex;
use serde_json::Value;
use tokio::sync::Mutex;
use url::Url;

use crate::http::HttpClient;
use crate::util::{
    JsonExt, berlin_time, looks_like_trailer, map_concurrent, reject_busy, youth_restriction,
};
use crate::{
    CollectionLink, MediaProvider, ProviderError, Resolved, Result, SearchPage, SeasonInfo,
};

const SEARCH_URL: &str =
    "https://api.arte.tv/api/emac/v4/de/web/zones/f75e7b54-a37b-4f8f-b01b-dbefa877c041/content";
const CONFIG_URL: &str = "https://api.arte.tv/api/player/v2/config/de";
const SUBCOLLECTION_URL: &str =
    "https://api-cdn.arte.tv/api/emac/v4/de/web/zones/8fbf35e4-324d-4d3e-a194-28f7d288789b/content";

static PROGRAM_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:\d{6}-\d{3}-[A-Z]|RC-\d{6})$").unwrap());
static SUBCOLLECTION_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"subCollectionId(?:=|\\u003d)(RC-\d{6})").unwrap());

/// ARTE (deutschsprachiges Angebot).
pub struct Arte {
    http: Arc<dyn HttpClient>,
    turn: Mutex<()>,
}

impl Arte {
    pub fn new(http: Arc<dyn HttpClient>) -> Self {
        Arte {
            http,
            turn: Mutex::default(),
        }
    }

    /// Eine Anfrage nach der anderen; auf Ablehnungen (429) wartet [`crate::polite`].
    async fn get(&self, url: &str) -> Result<String> {
        let _turn = self.turn.lock().await;
        Ok(self.http.get(url, &[]).await?)
    }

    async fn json(&self, url: &str) -> Result<Value> {
        Ok(serde_json::from_str(&self.get(url).await?)?)
    }

    /// Baut einen Treffer aus EMAC-Eintrag (optional) und Player-Config.
    async fn load(
        &self,
        program_id: &str,
        emac: Option<&Value>,
        collection_title: Option<&str>,
    ) -> Result<Option<MediaItem>> {
        let config = match self.json(&format!("{CONFIG_URL}/{program_id}")).await {
            Ok(c) => c,
            Err(ProviderError::Http(e)) if e.is_unavailable() => return Ok(None),
            Err(e) => return Err(e),
        };
        Ok(build_item(program_id, &config, emac, collection_title))
    }

    async fn collection(&self, id: &str, url: &str) -> Result<Resolved> {
        let html = self.get(url).await?;
        let html_title = html_title(&html);
        let mut subs: Vec<String> = SUBCOLLECTION_ID
            .captures_iter(&html)
            .map(|c| c[1].to_string())
            .filter(|s| s != id)
            .collect();
        subs.dedup();
        if subs.is_empty() {
            subs.push(id.to_string());
        }
        let mut entries: Vec<Value> = Vec::new();
        for sub in &subs {
            let mut page = 1u64;
            loop {
                let mut u = Url::parse(SUBCOLLECTION_URL).expect("URL");
                u.query_pairs_mut()
                    .append_pair("collectionId", id)
                    .append_pair("page", &page.to_string())
                    .append_pair("pageId", "collection")
                    .append_pair("subCollectionId", sub)
                    .append_pair("type", "collection");
                let root = self.json(u.as_str()).await?;
                for e in root.arr_at("data") {
                    let pid = e.str_at("programId").unwrap_or_default();
                    if has_video(e) && !entries.iter().any(|x| x.str_at("programId") == Some(pid)) {
                        entries.push(e.clone());
                    }
                }
                let pag = root.get("pagination");
                let current = pag.and_then(|p| p.u64_at("page")).unwrap_or(page);
                let pages = pag.and_then(|p| p.u64_at("pages")).unwrap_or(current);
                if current >= pages {
                    break;
                }
                page = current + 1;
            }
        }
        // Serientitel bevorzugt aus den Folgentiteln („Serie (1/6)“), sonst aus dem HTML.
        let title = entries
            .first()
            .and_then(|e| e.str_at("title"))
            .map(|t| episode::parse(t).cleaned)
            .filter(|t| !t.is_empty())
            .or(html_title)
            .unwrap_or_else(|| id.to_string());
        let loaded = map_concurrent(entries, |e| {
            let title = title.clone();
            async move {
                let pid = e.str_at("programId").unwrap_or_default().to_string();
                self.load(&pid, Some(&e), Some(&title)).await
            }
        })
        .await;
        reject_busy(&loaded)?;
        let mut items: Vec<MediaItem> = loaded
            .into_iter()
            .filter_map(|r| r.ok().flatten())
            .collect();
        if items.is_empty() {
            return Err(ProviderError::NotFound);
        }
        items.sort_by_key(|i| (i.episode.season, i.episode.episode, i.broadcast));
        episode::fill_ordinals(&mut items);
        let mut seasons = std::collections::BTreeMap::<u32, u32>::new();
        for it in &items {
            if let Some(s) = it.episode.season {
                *seasons.entry(s).or_default() += 1;
            }
        }
        Ok(Resolved {
            title,
            items,
            seasons: seasons
                .into_iter()
                .rev()
                .map(|(number, n)| SeasonInfo {
                    number,
                    title: format!("Staffel {number}"),
                    episode_count: n,
                })
                .collect(),
        })
    }
}

#[async_trait]
impl MediaProvider for Arte {
    fn provider(&self) -> Provider {
        Provider::Arte
    }

    fn handles_url(&self, url: &str) -> bool {
        Url::parse(url)
            .ok()
            .and_then(|u| {
                u.host_str()
                    .map(|h| h == "arte.tv" || h.ends_with(".arte.tv"))
            })
            .unwrap_or(false)
    }

    async fn search(&self, query: &str, page: Option<&str>) -> Result<SearchPage> {
        let page_number: u64 = page.and_then(|p| p.parse().ok()).unwrap_or(1);
        let mut u = Url::parse(SEARCH_URL).expect("URL");
        u.query_pairs_mut()
            .append_pair("page", &page_number.to_string())
            .append_pair("query", query);
        let root = self.json(u.as_str()).await?;
        let mut collections = Vec::new();
        let mut videos = Vec::new();
        for e in root.arr_at("data") {
            if is_collection(e) {
                if let (Some(title), Some(url)) = (e.str_at("title"), e.str_at("url")) {
                    collections.push(CollectionLink {
                        provider: Provider::Arte,
                        title: title.to_string(),
                        url: url.to_string(),
                        rank: 0,
                    });
                }
            } else if has_video(e) && e.str_at("programId").is_some() {
                videos.push(e.clone());
            }
        }
        let loaded = map_concurrent(videos, |e| async move {
            let pid = e.str_at("programId").unwrap_or_default().to_string();
            self.load(&pid, Some(&e), None).await
        })
        .await;
        reject_busy(&loaded)?;
        let items = loaded
            .into_iter()
            .filter_map(|r| r.ok().flatten())
            .collect();
        let pag = root.get("pagination");
        let current = pag.and_then(|p| p.u64_at("page")).unwrap_or(page_number);
        let pages = pag.and_then(|p| p.u64_at("pages"));
        Ok(SearchPage {
            items,
            next_page: pages
                .filter(|p| current < *p)
                .map(|_| (current + 1).to_string()),
            total: pag.and_then(|p| p.u64_at("totalCount")),
            collections,
            series: vec![],
        })
    }

    async fn resolve_url(&self, url: &str) -> Result<Resolved> {
        let id =
            program_id_from_url(url).ok_or_else(|| ProviderError::UnsupportedUrl(url.into()))?;
        if id.starts_with("RC-") {
            return self.collection(&id, url).await;
        }
        let item = self
            .load(&id, None, None)
            .await?
            .ok_or(ProviderError::NotFound)?;
        Ok(Resolved {
            title: item.title.clone(),
            items: vec![item],
            seasons: vec![],
        })
    }

    async fn refresh(&self, item: &MediaItem) -> Result<MediaItem> {
        let id = item.id.trim_start_matches("arte:");
        let fresh = self.load(id, None, None).await?;
        fresh.ok_or(ProviderError::NotFound)
    }
}

/// Programm- oder Collection-ID aus einer ARTE-URL.
pub fn program_id_from_url(url: &str) -> Option<String> {
    let u = Url::parse(url.trim()).ok()?;
    u.path_segments()?
        .find(|s| PROGRAM_ID.is_match(s))
        .map(str::to_string)
}

fn is_collection(e: &Value) -> bool {
    e.get("kind").and_then(|k| k.bool_at("isCollection")) == Some(true)
        || e.str_at("deeplink")
            .is_some_and(|d| d.starts_with("arte://collection/"))
}

fn has_video(e: &Value) -> bool {
    e.get("availability")
        .and_then(|a| a.bool_at("hasVideoStreams"))
        != Some(false)
}

fn html_title(html: &str) -> Option<String> {
    let start = html.find("<title>")? + 7;
    let end = start + html[start..].find("</title>")?;
    let t = html[start..end].split(" | ARTE").next()?.trim();
    // „Serie - Kategorie“ → „Serie“
    let t = t.rsplit_once(" - ").map_or(t, |(a, _)| a).trim();
    (!t.is_empty()).then(|| t.replace("&amp;", "&").replace("&#x27;", "'"))
}

/// Ordnet einen ARTE-Versionscode (eStat ml5, z. B. `VA-STA`, `VOA`, `VAAUD`) ein.
fn version_kind(code: &str) -> (VariantKind, &'static str) {
    let c = code.to_ascii_uppercase();
    if c.contains("AUD") {
        (VariantKind::AudioDescription, "deu")
    } else if c.starts_with("VO") {
        let lang = if c.starts_with("VOF") { "fra" } else { "orig" };
        (VariantKind::OriginalVersion, lang)
    } else {
        (VariantKind::Normal, "deu")
    }
}

fn build_item(
    program_id: &str,
    config: &Value,
    emac: Option<&Value>,
    collection_title: Option<&str>,
) -> Option<MediaItem> {
    let attrs = config.get("data")?.get("attributes")?;
    let meta = attrs.get("metadata")?;
    let variants: Vec<Variant> = attrs
        .arr_at("streams")
        .iter()
        .filter_map(|s| {
            let url = s.str_at("url")?;
            let version = s.arr_at("versions").first();
            let code = version
                .and_then(|v| v.get("eStat"))
                .and_then(|e| e.str_at("ml5"))
                .unwrap_or("VA");
            let (kind, language) = version_kind(code);
            let height = s
                .get("mainQuality")
                .and_then(|q| q.str_at("label"))
                .and_then(|l| l.trim_end_matches('p').parse::<u32>().ok());
            Some(Variant {
                language: language.to_string(),
                kind,
                quality: height.map(Quality::from_height).unwrap_or(Quality::Hd),
                height,
                url: url.to_string(),
                format: StreamFormat::Hls,
            })
        })
        .collect();
    let geo = attrs.get("restriction").and_then(|r| r.get("geoblocking"));
    let restriction = if geo.and_then(|g| g.bool_at("restrictedArea")) == Some(true) {
        Some(Restriction::Region)
    } else {
        let age = emac.and_then(|e| e.u64_at("ageRating"));
        youth_restriction(None, age.and_then(|a| u32::try_from(a).ok()))
    };
    if variants.is_empty() && restriction.is_none() {
        return None;
    }
    let main_title = meta
        .str_at("title")
        .or(emac.and_then(|e| e.str_at("title")))?;
    let subtitle = meta
        .str_at("subtitle")
        .or(emac.and_then(|e| e.str_at("subtitle")));
    let title = match subtitle {
        Some(sub) => format!("{main_title} - {sub}"),
        None => main_title.to_string(),
    };
    // Thema: Collection > Sendereihe (Titel mit Untertitel) > Genre > „ARTE“.
    let topic = collection_title
        .map(str::to_string)
        .or_else(|| subtitle.map(|_| episode::parse(main_title).cleaned))
        .or_else(|| {
            emac.and_then(|e| e.get("genre"))
                .and_then(|g| g.str_at("label"))
                .map(str::to_string)
        })
        .unwrap_or_else(|| "ARTE".to_string());
    let info = emac.and_then(|e| e.get("episodeInfo"));
    let num = |k: &str| {
        info.and_then(|i| i.u64_at(k))
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0)
    };
    let ep = episode::resolve(
        EpisodeHints {
            api_season: num("season"),
            api_episode: num("episode"),
            context_season: None,
        },
        &episode::parse(&title),
    );
    let kind_code = emac
        .and_then(|e| e.get("kind"))
        .and_then(|k| k.str_at("code"))
        .unwrap_or_default();
    let rights = attrs.get("rights");
    let page_url = emac
        .and_then(|e| e.str_at("url"))
        .or_else(|| meta.get("link").and_then(|l| l.str_at("url")))
        .map(str::to_string)
        .unwrap_or_else(|| format!("https://www.arte.tv/de/videos/{program_id}/"));
    Some(MediaItem {
        id: format!("arte:{program_id}"),
        provider: Provider::Arte,
        sender: "ARTE".into(),
        is_series: !ep.is_empty() || collection_title.is_some(),
        is_trailer: kind_code == "TRAILER" || looks_like_trailer(&title),
        topic,
        title,
        episode_title: subtitle.map(str::to_string),
        episode: ep,
        description: meta.str_at("description").unwrap_or_default().to_string(),
        page_url,
        broadcast: berlin_time(rights.and_then(|r| r.str_at("begin"))),
        duration_secs: meta.get("duration").and_then(|d| d.u64_at("seconds")),
        available_until: berlin_time(rights.and_then(|r| r.str_at("end"))),
        variants,
        subtitles: vec![],
        meta: ItemMeta {
            image_url: meta
                .arr_at("images")
                .first()
                .and_then(|i| i.str_at("url"))
                .map(str::to_string),
            genre: emac
                .and_then(|e| e.get("genre")?.str_at("label"))
                .map(str::to_string),
            ..Default::default()
        },
        restriction,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::FixtureClient;

    fn fixtures() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/arte")
    }

    fn arte() -> Arte {
        Arte::new(Arc::new(FixtureClient::open(fixtures())))
    }

    const SERIES: &str = "https://www.arte.tv/de/videos/RC-022917/die-welt-von-morgen/";

    #[test]
    fn ids_and_versions() {
        assert_eq!(
            program_id_from_url(
                "https://www.arte.tv/de/videos/130389-000-A/ukraine-tschernobyl-im-krieg/"
            ),
            Some("130389-000-A".into())
        );
        assert_eq!(program_id_from_url(SERIES), Some("RC-022917".into()));
        assert_eq!(program_id_from_url("https://www.arte.tv/de/"), None);
        assert_eq!(version_kind("VA-STA").0, VariantKind::Normal);
        assert_eq!(version_kind("VOF-STF").0, VariantKind::OriginalVersion);
        assert_eq!(version_kind("VAAUD").0, VariantKind::AudioDescription);
    }

    #[test]
    fn title_from_html() {
        let html = "<title>Die Welt von morgen - Fernsehfilme und Serien | ARTE</title>";
        assert_eq!(html_title(html).as_deref(), Some("Die Welt von morgen"));
    }

    #[tokio::test]
    async fn search_from_fixtures() {
        let page = arte().search("Tschernobyl", None).await.unwrap();
        assert!(!page.items.is_empty());
        let k = page
            .items
            .iter()
            .find(|i| i.topic == "Karambolage")
            .expect("Karambolage");
        assert_eq!(k.title, "Karambolage - Der Reaktorunfall von Tschernobyl");
        assert!(k.variants.iter().all(|v| v.format == StreamFormat::Hls));
        assert!(k.meta.genre.is_some() && k.meta.image_url.is_some());
    }

    #[tokio::test]
    async fn resolve_collection_from_fixtures() {
        let r = arte().resolve_url(SERIES).await.unwrap();
        assert_eq!(r.items.len(), 6);
        assert_eq!(r.title, "Die Welt von morgen");
        let name = oerr_core::filename::file_name(&r.items[0], &Default::default(), "mp4");
        assert_eq!(
            name,
            "S01E01 - Die Welt von morgen - Die Geschichte von NTM und DJ Dee Nasty.mp4"
        );
    }

    #[tokio::test]
    #[ignore = "Netzwerk"]
    async fn live_record() {
        use crate::http::{RecordingClient, ReqwestClient};
        let http: Arc<dyn HttpClient> = if std::env::var("OERR_RECORD").is_ok() {
            Arc::new(RecordingClient::new(ReqwestClient::new(), fixtures(), "arte").unwrap())
        } else {
            Arc::new(ReqwestClient::new())
        };
        let arte = Arte::new(http);
        let page = arte.search("Tschernobyl", None).await.unwrap();
        eprintln!(
            "{} Treffer, {} Sammlungen",
            page.items.len(),
            page.collections.len()
        );
        let r = arte.resolve_url(SERIES).await.unwrap();
        for it in &r.items {
            eprintln!(
                "{}",
                oerr_core::filename::file_name(it, &Default::default(), "mp4")
            );
        }
        assert!(!r.items.is_empty());
    }
}

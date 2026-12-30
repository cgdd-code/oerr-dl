//! ARD-Provider: Suche, Einzel-Item und Serien-/Staffel-Auflösung über die ARD-Mediathek-API.
//!
//! Adapted from MediathekView 15.0.0 (GPL-3.0):
//! `src/main/kotlin/mediathek/gui/tabs/tab_online_search/ArdOnlineSearchService.kt`
//! (Such-URL, Paginierung, Item-Abruf, Fehlerbehandlung). Erweitert: alle MP4-Qualitäten und
//! Tonfassungen statt nur der ersten URL, Untertitel, Staffel-Widgets. Details: `docs/providers.md`.

use std::sync::{Arc, LazyLock};

use async_trait::async_trait;
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use oerr_core::episode::{self, EpisodeHints};
use oerr_core::{
    ItemMeta, MediaItem, Provider, Quality, Restriction, StreamFormat, Subtitle, Variant,
    VariantKind,
};
use regex::Regex;
use serde_json::Value;
use url::Url;

use crate::http::HttpClient;
use crate::util::{
    JsonExt, UNRELATED, age_rating, berlin_time, looks_like_trailer, map_concurrent, reject_busy,
    title_rank, youth_restriction,
};
use crate::{
    CollectionLink, MediaProvider, ProviderError, Resolved, Result, SearchPage, SeasonInfo,
    SeriesLink,
};

const API: &str = "https://api.ardmediathek.de";
const SEARCH_PAGE_SIZE: u64 = 20;
const WIDGET_PAGE_SIZE: u64 = 48;

/// Titelzusätze von Duplikaten in Sendungslisten (die Fassungen stecken bereits im Haupt-Item).
static VARIANT_DUPLICATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\((?:Audiodeskription|mit Gebärdensprache|Gebärdensprache|Hörfassung|Klare Sprache)\)")
        .unwrap()
});

/// ARD-Mediathek.
pub struct Ard {
    http: Arc<dyn HttpClient>,
}

impl Ard {
    pub fn new(http: Arc<dyn HttpClient>) -> Self {
        Ard { http }
    }

    async fn json(&self, url: &str) -> Result<Value> {
        let body = self.http.get(url, &[]).await?;
        Ok(serde_json::from_str(&body)?)
    }

    /// Lädt ein Item; `Ok(None)` bei nicht (mehr) verfügbaren Inhalten.
    async fn item(&self, id: &str, context_season: Option<u32>) -> Result<Option<MediaItem>> {
        match self
            .json(&format!("{API}/page-gateway/pages/ard/item/{id}"))
            .await
        {
            Ok(root) => Ok(root
                .arr_at("widgets")
                .first()
                .and_then(|w| build_item(id, w, context_season))),
            Err(ProviderError::Http(e)) if e.is_unavailable() => Ok(None),
            Err(e) => Err(e),
        }
    }

    async fn items(&self, ids: Vec<String>, context_season: Option<u32>) -> Result<Vec<MediaItem>> {
        let loaded = map_concurrent(
            ids,
            |id| async move { self.item(&id, context_season).await },
        )
        .await;
        reject_busy(&loaded)?;
        if !loaded.is_empty() && loaded.iter().all(Result::is_err) {
            return Err(loaded
                .into_iter()
                .find_map(Result::err)
                .expect("mind. ein Fehler"));
        }
        Ok(loaded
            .into_iter()
            .filter_map(|r| r.ok().flatten())
            .collect())
    }

    /// Alle Teaser-IDs eines Sendungs-/Staffel-Widgets (paginiert).
    async fn widget_ids(
        &self,
        show_id: &str,
        season: Option<u32>,
    ) -> Result<(String, Vec<String>)> {
        let mut ids = Vec::new();
        let mut title = String::new();
        let mut page = 0u64;
        loop {
            let url = widget_url(show_id, season, page);
            let root = self.json(&url).await?;
            if title.is_empty() {
                title = root.str_at("title").unwrap_or_default().to_string();
            }
            for t in root.arr_at("teasers") {
                let teaser_title = t
                    .str_at("longTitle")
                    .or(t.str_at("mediumTitle"))
                    .unwrap_or_default();
                if VARIANT_DUPLICATE.is_match(teaser_title) {
                    continue;
                }
                if let Some(id) = t.str_at("id")
                    && !ids.iter().any(|x| x == id)
                {
                    ids.push(id.to_string());
                }
            }
            let total = root
                .get("pagination")
                .and_then(|p| p.u64_at("totalElements"))
                .unwrap_or(0);
            page += 1;
            if page * WIDGET_PAGE_SIZE >= total || root.arr_at("teasers").is_empty() {
                break;
            }
        }
        Ok((title, ids))
    }
}

#[async_trait]
impl MediaProvider for Ard {
    fn provider(&self) -> Provider {
        Provider::Ard
    }

    fn handles_url(&self, url: &str) -> bool {
        Url::parse(url)
            .ok()
            .and_then(|u| u.host_str().map(|h| h.ends_with("ardmediathek.de")))
            .unwrap_or(false)
    }

    async fn search(&self, query: &str, page: Option<&str>) -> Result<SearchPage> {
        let page_number: u64 = page.and_then(|p| p.parse().ok()).unwrap_or(0);
        let mut u = Url::parse(&format!("{API}/search-system/search/vods/ard")).expect("feste URL");
        u.query_pairs_mut()
            .append_pair("query", query)
            .append_pair("pageNumber", &page_number.to_string())
            .append_pair("pageSize", &SEARCH_PAGE_SIZE.to_string())
            .append_pair("audioDes", "false")
            .append_pair("signLang", "false")
            .append_pair("subtitle", "false")
            .append_pair("childCont", "false")
            .append_pair("sortingCriteria", "SCORE_DESC")
            .append_pair("platform", "MEDIA_THEK");
        let root = self.json(u.as_str()).await?;
        let total = root
            .get("pagination")
            .and_then(|p| p.u64_at("totalElements"));
        let ids: Vec<String> = root
            .arr_at("teasers")
            .iter()
            .filter_map(|t| t.str_at("id").map(str::to_string))
            .collect();
        let items = self.items(ids, None).await?;
        let next_page = total
            .filter(|t| (page_number + 1) * SEARCH_PAGE_SIZE < *t)
            .map(|_| (page_number + 1).to_string());
        Ok(SearchPage {
            items,
            next_page,
            total,
            collections: shows_of(root.arr_at("teasers"))
                .into_iter()
                // Die Suche findet auch Beschreibungstexte; deren Sendungen wären nur Beifang.
                .filter(|(show, _)| title_rank(query, &show.title) < UNRELATED)
                .map(|(show, _)| show)
                .collect(),
            series: series_of(root.arr_at("teasers")),
        })
    }

    async fn resolve_url(&self, url: &str) -> Result<Resolved> {
        match classify_url(url).ok_or_else(|| ProviderError::UnsupportedUrl(url.into()))? {
            ArdUrl::Item { id } => {
                let item = self.item(&id, None).await?.ok_or(ProviderError::NotFound)?;
                Ok(Resolved {
                    title: item.title.clone(),
                    items: vec![item],
                    seasons: vec![],
                })
            }
            ArdUrl::Show { show_id, season } => {
                let (title, ids) = self.widget_ids(&show_id, season).await?;
                let mut items = self.items(ids, season).await?;
                if items.is_empty() {
                    return Err(ProviderError::NotFound);
                }
                items.sort_by_key(|i| (i.episode.season, i.episode.episode, i.broadcast));
                episode::fill_ordinals(&mut items);
                let seasons = seasons_of(&items);
                let title = if title.is_empty() {
                    items[0].topic.clone()
                } else {
                    title
                };
                Ok(Resolved {
                    title,
                    items,
                    seasons,
                })
            }
        }
    }
}

/// Art einer ARD-URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArdUrl {
    /// `/video/<sendung>/<titel>/<kanal>/<id>`
    Item { id: String },
    /// `/serie/<slug>/staffel-<N>/<showId>/<N>` oder `/sendung/<slug>/<showId>`
    Show {
        show_id: String,
        season: Option<u32>,
    },
}

/// Ordnet eine ARD-Mediathek-URL ein.
pub fn classify_url(url: &str) -> Option<ArdUrl> {
    let u = Url::parse(url.trim()).ok()?;
    let segments: Vec<&str> = u.path_segments()?.filter(|s| !s.is_empty()).collect();
    match *segments.first()? {
        "video" | "player" => Some(ArdUrl::Item {
            id: segments.last()?.to_string(),
        }),
        "serie" | "sendung" => {
            let show_id = segments.iter().find(|s| is_show_id(s))?.to_string();
            let season = segments
                .iter()
                .find_map(|s| s.strip_prefix("staffel-"))
                .and_then(|n| n.parse().ok());
            Some(ArdUrl::Show { show_id, season })
        }
        _ => None,
    }
}

/// Serien mit Staffeln aus den Such-Teasern (ohne Zusatzanfrage).
fn series_of(teasers: &[Value]) -> Vec<SeriesLink> {
    shows_of(teasers)
        .into_iter()
        .filter(|(_, seasons)| !seasons.is_empty())
        .map(|(show, seasons)| SeriesLink {
            provider: show.provider,
            title: show.title,
            url: show.url,
            seasons,
        })
        .collect()
}

/// Alle Sendungen der Such-Teaser, je einmal, mit ihren Staffeln (leer, wenn es keine gibt).
fn shows_of(teasers: &[Value]) -> Vec<(CollectionLink, Vec<u32>)> {
    let mut out: Vec<(CollectionLink, Vec<u32>)> = Vec::new();
    for show in teasers.iter().filter_map(|t| t.get("show")) {
        let (Some(id), Some(title)) = (show.str_at("id"), show.str_at("title")) else {
            continue;
        };
        // Die Suche nennt die ID im Klartext (`crid://…`), Seiten-URLs enthalten sie kodiert.
        let id = if id.contains(':') {
            BASE64_URL_SAFE_NO_PAD.encode(id)
        } else {
            id.to_string()
        };
        let seasons: Vec<u32> = show
            .arr_at("availableSeasons")
            .iter()
            .filter_map(|s| s.as_str()?.parse().ok())
            .collect();
        let url = format!("https://www.ardmediathek.de/serie/-/{id}");
        if !is_show_id(&id) {
            continue;
        }
        match out.iter_mut().find(|(s, _)| s.url == url) {
            Some((_, known)) if known.is_empty() => *known = seasons,
            Some(_) => {}
            None => out.push((
                CollectionLink {
                    provider: Provider::Ard,
                    title: title.to_string(),
                    url,
                    rank: 0,
                },
                seasons,
            )),
        }
    }
    out
}

/// Base64url-kodierte `crid://…`- bzw. `urn:…`-ID.
fn is_show_id(s: &str) -> bool {
    (s.starts_with("Y3JpZDovL") || s.starts_with("dXJu"))
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn widget_url(show_id: &str, season: Option<u32>, page: u64) -> String {
    let mut u =
        Url::parse(&format!("{API}/page-gateway/widgets/ard/asset/{show_id}")).expect("URL");
    u.query_pairs_mut()
        .append_pair("pageNumber", &page.to_string())
        .append_pair("pageSize", &WIDGET_PAGE_SIZE.to_string())
        .append_pair("embedded", "true")
        .append_pair("seasoned", if season.is_some() { "true" } else { "false" })
        .append_pair(
            "seasonNumber",
            &season.map(|s| s.to_string()).unwrap_or_default(),
        )
        .append_pair("withAudiodescription", "false");
    u.into()
}

fn seasons_of(items: &[MediaItem]) -> Vec<SeasonInfo> {
    let mut map = std::collections::BTreeMap::<u32, u32>::new();
    for it in items {
        if let Some(s) = it.episode.season {
            *map.entry(s).or_default() += 1;
        }
    }
    map.into_iter()
        .rev()
        .map(|(number, count)| SeasonInfo {
            number,
            title: format!("Staffel {number}"),
            episode_count: count,
        })
        .collect()
}

/// Wertet `mediaCollection.embedded` aus.
pub fn parse_media(embedded: &Value) -> (Vec<Variant>, Vec<Subtitle>) {
    let mut variants: Vec<Variant> = Vec::new();
    for stream in embedded.arr_at("streams") {
        let stream_kind = stream.str_at("kind").unwrap_or("main").to_ascii_lowercase();
        for m in stream.arr_at("media") {
            let Some(url) = m.str_at("url") else { continue };
            if variants.iter().any(|v| v.url == url) {
                continue;
            }
            let mime = m
                .str_at("mimeType")
                .unwrap_or_default()
                .to_ascii_lowercase();
            let format = if mime.contains("mpegurl") {
                StreamFormat::Hls
            } else if mime.contains("mp4") {
                StreamFormat::Mp4
            } else {
                StreamFormat::from_url(url)
            };
            let audio = m.arr_at("audios").first();
            let audio_kind = audio.and_then(|a| a.str_at("kind")).unwrap_or("standard");
            let kind = if stream_kind.contains("sign") || stream_kind.contains("dgs") {
                VariantKind::SignLanguage
            } else {
                match audio_kind {
                    "audio-description" => VariantKind::AudioDescription,
                    "speech-optimized" => VariantKind::ClearSpeech,
                    "original" | "ov" => VariantKind::OriginalVersion,
                    _ => VariantKind::Normal,
                }
            };
            let language = audio
                .and_then(|a| a.str_at("languageCode"))
                .unwrap_or("deu")
                .to_string();
            let height = m
                .u64_at("maxVResolutionPx")
                .map(|h| h as u32)
                .filter(|h| *h > 0);
            variants.push(Variant {
                language,
                kind,
                quality: height.map(Quality::from_height).unwrap_or(Quality::Normal),
                height,
                url: url.to_string(),
                format,
            });
        }
    }
    let mut subtitles: Vec<Subtitle> = Vec::new();
    for sub in embedded.arr_at("subtitles") {
        for src in sub.arr_at("sources") {
            if let Some(url) = src.str_at("url") {
                subtitles.push(Subtitle {
                    language: sub.str_at("languageCode").unwrap_or("deu").to_string(),
                    url: url.to_string(),
                });
            }
        }
    }
    (variants, subtitles)
}

fn build_item(id: &str, w: &Value, context_season: Option<u32>) -> Option<MediaItem> {
    let rating = w.str_at("maturityContentRating").and_then(age_rating);
    let restriction = if w.bool_at("geoblocked") == Some(true) {
        Some(Restriction::Region)
    } else {
        youth_restriction(w.bool_at("blockedByFsk"), rating)
    };
    // Bei gesperrten Sendungen fehlt der ganze Abschnitt.
    let embedded = w
        .get("mediaCollection")
        .and_then(|m| m.get("embedded"))
        .unwrap_or(&Value::Null);
    let (variants, subtitles) = parse_media(embedded);
    if variants.is_empty() && restriction.is_none() {
        return None;
    }
    let title = w.str_at("title")?.replace("Hörfassung", "Audiodeskription");
    let meta = embedded.get("meta");
    let topic = w
        .get("show")
        .and_then(|s| s.str_at("title"))
        .or_else(|| meta.and_then(|m| m.str_at("seriesTitle")))
        .unwrap_or(&title)
        .to_string();
    let parsed = episode::parse(&title);
    let ep = episode::resolve(
        EpisodeHints {
            context_season,
            ..Default::default()
        },
        &parsed,
    );
    let has_seasons = w
        .get("show")
        .and_then(|s| s.bool_at("hasSeasons"))
        .unwrap_or(false);
    let service = w
        .get("publicationService")
        .and_then(|p| p.str_at("name"))
        .unwrap_or("ARD");
    let sender = if service.eq_ignore_ascii_case("ARD") {
        "ARD".to_string()
    } else {
        format!("ARD – {service}")
    };
    let duration = meta
        .and_then(|m| m.u64_at("durationSeconds"))
        .or_else(|| embedded.u64_at("_duration"));
    let available_until = berlin_time(
        w.str_at("availableTo")
            .or_else(|| meta.and_then(|m| m.str_at("availableToDateTime"))),
    );
    Some(MediaItem {
        id: format!("ard:{id}"),
        provider: Provider::Ard,
        sender,
        topic,
        is_trailer: looks_like_trailer(&title),
        title,
        episode_title: None,
        is_series: !ep.is_empty() || has_seasons,
        episode: ep,
        description: w.str_at("synopsis").unwrap_or_default().to_string(),
        page_url: format!("https://www.ardmediathek.de/video/{id}"),
        broadcast: berlin_time(w.str_at("broadcastedOn")),
        duration_secs: duration,
        available_until,
        variants,
        subtitles,
        meta: ItemMeta {
            // Die Bildadresse enthält einen Platzhalter für die Breite.
            image_url: w
                .get("image")
                .and_then(|i| i.str_at("src"))
                .map(|u| u.replace("{width}", "1280")),
            genre: None,
            age_rating: rating,
            series_description: w
                .get("show")
                .and_then(|s| s.str_at("longSynopsis"))
                .map(str::to_string),
        },
        restriction,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::FixtureClient;
    use oerr_core::VariantPreferences;

    fn fixtures() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/ard")
    }

    fn ard() -> Ard {
        Ard::new(Arc::new(FixtureClient::open(fixtures())))
    }

    const BABYLON_S5: &str = "https://www.ardmediathek.de/serie/babylon-berlin/staffel-5/Y3JpZDovL2Rhc2Vyc3RlLmRlL2JhYnlsb24tYmVybGlu/5";

    #[test]
    fn url_classification() {
        assert_eq!(
            classify_url(BABYLON_S5),
            Some(ArdUrl::Show {
                show_id: "Y3JpZDovL2Rhc2Vyc3RlLmRlL2JhYnlsb24tYmVybGlu".into(),
                season: Some(5)
            })
        );
        assert_eq!(
            classify_url(
                "https://www.ardmediathek.de/sendung/tatort/Y3JpZDovL2Rhc2Vyc3RlLmRlL3RhdG9ydA"
            ),
            Some(ArdUrl::Show {
                show_id: "Y3JpZDovL2Rhc2Vyc3RlLmRlL3RhdG9ydA".into(),
                season: None
            })
        );
        assert_eq!(
            classify_url(
                "https://www.ardmediathek.de/video/tatort/baum-faellt/das-erste/Y3JpZDovL2FyZC5kZS9w"
            ),
            Some(ArdUrl::Item {
                id: "Y3JpZDovL2FyZC5kZS9w".into()
            })
        );
        assert_eq!(classify_url("https://www.ardmediathek.de/"), None);
    }

    #[test]
    fn media_prefers_standard_mp4() {
        let embedded = serde_json::json!({
            "streams": [{"kind": "main", "media": [
                {"mimeType": "application/vnd.apple.mpegurl", "maxVResolutionPx": 1080, "url": "https://x/ad.m3u8",
                 "audios": [{"kind": "audio-description", "languageCode": "deu"}]},
                {"mimeType": "video/mp4", "maxVResolutionPx": 1080, "url": "https://x/ad-1080.mp4",
                 "audios": [{"kind": "audio-description", "languageCode": "deu"}]},
                {"mimeType": "video/mp4", "maxVResolutionPx": 1080, "url": "https://x/std-1080.mp4",
                 "audios": [{"kind": "standard", "languageCode": "deu"}]},
                {"mimeType": "video/mp4", "maxVResolutionPx": 540, "url": "https://x/std-540.mp4",
                 "audios": [{"kind": "standard", "languageCode": "deu"}]},
                {"mimeType": "video/mp4", "maxVResolutionPx": 1080, "url": "https://x/ks-1080.mp4",
                 "audios": [{"kind": "speech-optimized", "languageCode": "deu"}]}
            ]}],
            "subtitles": [{"sources": [{"kind": "webvtt", "url": "https://x/sub.vtt"}]}]
        });
        let (v, s) = parse_media(&embedded);
        assert_eq!(v.len(), 5);
        assert_eq!(v[4].kind, VariantKind::ClearSpeech);
        assert_eq!(s.len(), 1);
        let mut it = crate::tests_support::empty_item();
        it.variants = v;
        let best = it
            .preferred_variant(&VariantPreferences::default())
            .unwrap();
        assert_eq!(best.url, "https://x/std-1080.mp4");
    }

    #[tokio::test]
    async fn search_from_fixtures() {
        let page = ard().search("babylon berlin", None).await.unwrap();
        assert!(!page.items.is_empty());
        assert!(page.total.unwrap_or(0) > 0);
        let it = page
            .items
            .iter()
            .find(|i| i.episode.season == Some(5))
            .expect("Staffel-5-Folge");
        assert_eq!(it.topic, "Babylon Berlin");
        assert!(it.is_series);
        assert!(
            it.variants
                .iter()
                .any(|v| v.kind == VariantKind::Normal && v.format == StreamFormat::Mp4)
        );
        let series = page
            .series
            .iter()
            .find(|s| s.title == it.topic)
            .expect("Serie der Folge");
        assert_eq!(series.seasons, [1, 2, 3, 4, 5]);
        assert_eq!(page.collections[0].url, series.url);
        let show = |url: &str| match classify_url(url) {
            Some(ArdUrl::Show { show_id, season }) => (show_id, season),
            other => panic!("{other:?}"),
        };
        assert_eq!(show(&series.season_url(5)), show(BABYLON_S5));
    }

    #[tokio::test]
    async fn metadata_from_fixtures() {
        let r = ard().resolve_url(BABYLON_S5).await.unwrap();
        let meta = &r.items[0].meta;
        assert_eq!(meta.age_rating, Some(12));
        let image = meta.image_url.as_deref().unwrap();
        assert!(image.contains("w=1280") && !image.contains('{'), "{image}");
    }

    #[tokio::test]
    async fn resolve_season_from_fixtures() {
        let r = ard().resolve_url(BABYLON_S5).await.unwrap();
        assert_eq!(
            r.items.len(),
            9,
            "8 Folgen + Doku (E09), ohne AD-/DGS-Duplikate"
        );
        assert!(r.items.iter().all(|i| i.episode.season == Some(5)));
        let first = oerr_core::filename::file_name(&r.items[0], &Default::default(), "mp4");
        assert_eq!(first, "S05E01 - Babylon Berlin.mp4");
    }

    const FSK16: &str = "https://www.ardmediathek.de/video/Y3JpZDovL3pkZi5kZS9QUk9EMS9TQ01TX2NlMzYwNDBjLWRiMzAtNGU0YS04MTQxLTNjOTMzZTM2ZTVkOA";

    /// Nur tagsüber sinnvoll (nachts ist nichts gesperrt).
    #[tokio::test]
    #[ignore = "Netzwerk"]
    async fn live_record_blocked() {
        use crate::http::{RecordingClient, ReqwestClient};
        let http: Arc<dyn HttpClient> = if std::env::var("OERR_RECORD").is_ok() {
            Arc::new(RecordingClient::new(ReqwestClient::new(), fixtures(), "ard").unwrap())
        } else {
            Arc::new(ReqwestClient::new())
        };
        let r = Ard::new(http).resolve_url(FSK16).await.unwrap();
        eprintln!("{:#?}", r.items);
    }

    #[tokio::test]
    async fn blocked_item_stays_visible() {
        let r = ard().resolve_url(FSK16).await.unwrap();
        let it = &r.items[0];
        let blocked = Restriction::Age {
            age: 16,
            blocked: true,
        };
        assert_eq!(it.restriction, Some(blocked));
        assert!(it.variants.is_empty());
        assert_eq!(it.topic, "Oxen");
        assert_eq!((it.episode.season, it.episode.episode), (Some(2), Some(4)));
        assert_eq!(ard().refresh(it).await.unwrap(), *it);
    }

    /// Live; zeichnet mit `OERR_RECORD=1` Fixtures auf.
    #[tokio::test]
    #[ignore = "Netzwerk"]
    async fn live_record() {
        use crate::http::{RecordingClient, ReqwestClient};
        let http: Arc<dyn HttpClient> = if std::env::var("OERR_RECORD").is_ok() {
            Arc::new(RecordingClient::new(ReqwestClient::new(), fixtures(), "ard").unwrap())
        } else {
            Arc::new(ReqwestClient::new())
        };
        let ard = Ard::new(http);
        let page = ard.search("babylon berlin", None).await.unwrap();
        assert!(!page.items.is_empty());
        let r = ard.resolve_url(BABYLON_S5).await.unwrap();
        for it in &r.items {
            eprintln!(
                "{}",
                oerr_core::filename::file_name(it, &Default::default(), "mp4")
            );
        }
        assert!(!r.items.is_empty());
    }
}

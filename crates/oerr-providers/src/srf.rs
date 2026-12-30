//! SRF-Provider (Schweizer Radio und Fernsehen): Suche, Einzelvideos und Sendungsseiten über den
//! „Integration Layer“ der SRG.
//!
//! Adapted from MediathekView MServer (GPL-3.0):
//! `src/main/java/de/mediathekview/mserver/crawler/srf/` (Detail- und Sendungsadressen, Bedeutung
//! der Felder). Neu geschrieben für Rust, mit Suche und Sperren; Details: `docs/providers.md`.

use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock};

use async_trait::async_trait;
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
    JsonExt, berlin_time, looks_like_trailer, map_concurrent, reject_busy, search_terms,
};
use crate::{
    CollectionLink, MediaProvider, ProviderError, Resolved, Result, SearchPage, SeasonInfo,
    SeriesLink,
};

const API: &str = "https://il.srgssr.ch/integrationlayer/2.0";
const PAGE_SIZE: &str = "20";
/// Nachrichtensendungen haben Tausende Folgen.
const MAX_EPISODES: usize = 200;

static UUID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$").unwrap()
});
static QUALITY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[_,]q(\d0)\b").unwrap());

#[derive(Debug, PartialEq, Eq)]
enum Target {
    Video(String),
    Show { id: String, season: Option<u32> },
}

fn classify_url(url: &str) -> Option<Target> {
    let u = Url::parse(url.trim()).ok()?;
    let host = u.host_str()?;
    if host != "srf.ch" && !host.ends_with(".srf.ch") || !u.path().starts_with("/play/") {
        return None;
    }
    let param = |name: &str| {
        let mut pairs = u.query_pairs();
        pairs.find(|(k, _)| k == name).map(|(_, v)| v.to_string())
    };
    let uuid = |s: String| Some(s).filter(|s| UUID.is_match(s));
    if let Some(id) = param("urn").and_then(|u| u.strip_prefix("urn:srf:video:").map(String::from))
    {
        return uuid(id).map(Target::Video);
    }
    let last = u.path_segments()?.rfind(|s| !s.is_empty())?.to_string();
    let id = uuid(param("id").unwrap_or(last))?;
    let segments: Vec<&str> = u.path_segments()?.collect();
    if segments.contains(&"sendung") || segments.contains(&"show") {
        let season = param("staffel").and_then(|s| s.parse().ok());
        Some(Target::Show { id, season })
    } else {
        Some(Target::Video(id))
    }
}

fn show_url(id: &str) -> String {
    format!("https://www.srf.ch/play/tv/sendung/-?id={id}")
}

/// Mediathek des SRF.
pub struct Srf {
    http: Arc<dyn HttpClient>,
}

impl Srf {
    pub fn new(http: Arc<dyn HttpClient>) -> Self {
        Srf { http }
    }

    async fn json(&self, url: &str) -> Result<Value> {
        Ok(serde_json::from_str(&self.http.get(url, &[]).await?)?)
    }

    /// Einzelvideo; [`ProviderError::NotFound`], wenn es nicht (mehr) existiert.
    async fn video(&self, id: &str) -> Result<MediaItem> {
        let urn = format!("urn:srf:video:{id}");
        let url = format!("{API}/mediaComposition/byUrn/{urn}.json");
        let root = match self.json(&url).await {
            Err(ProviderError::Http(e)) if e.is_unavailable() => {
                return Err(ProviderError::NotFound);
            }
            r => r?,
        };
        let chapters = root.arr_at("chapterList");
        chapters
            .iter()
            .find(|c| c.str_at("urn") == Some(&urn))
            .and_then(|c| build_item(c, root.get("show"), root.get("episode")))
            .ok_or(ProviderError::NotFound)
    }

    /// Lädt die Einzelheiten zu Listeneinträgen; gesperrte haben ohnehin keine.
    async fn items(&self, list: Vec<Value>) -> Result<Vec<MediaItem>> {
        let loaded = map_concurrent(list, |m| async move {
            if m.str_at("blockReason").is_some() {
                return build_item(&m, m.get("show"), m.get("episode"))
                    .ok_or(ProviderError::NotFound);
            }
            self.video(m.str_at("id").unwrap_or_default()).await
        })
        .await;
        reject_busy(&loaded)?;
        let failed = |r: &Result<MediaItem>| matches!(r, Err(ProviderError::Http(_)));
        if !loaded.is_empty() && loaded.iter().all(failed) {
            return Err(loaded.into_iter().find_map(Result::err).expect("Fehler"));
        }
        Ok(loaded.into_iter().flatten().collect())
    }
}

#[async_trait]
impl MediaProvider for Srf {
    fn provider(&self) -> Provider {
        Provider::Srf
    }

    fn handles_url(&self, url: &str) -> bool {
        classify_url(url).is_some()
    }

    async fn search(&self, query: &str, page: Option<&str>) -> Result<SearchPage> {
        let mut u = Url::parse(&format!("{API}/srf/searchResultMediaList")).expect("feste URL");
        u.query_pairs_mut()
            .append_pair("q", query)
            .append_pair("pageSize", PAGE_SIZE)
            .append_pair("mediaType", "video");
        if let Some(next) = page {
            u.query_pairs_mut().append_pair("next", next);
        }
        let root = self.json(u.as_str()).await?;
        let list = root.arr_at("searchResultMediaList");
        let words = search_terms(query);
        let mut collections: Vec<CollectionLink> = Vec::new();
        let mut series: Vec<SeriesLink> = Vec::new();
        for m in list {
            let Some((id, title)) = m
                .get("show")
                .and_then(|s| Some((s.str_at("id")?, s.str_at("title")?)))
            else {
                continue;
            };
            let url = show_url(id);
            if search_terms(title).contains(&words) && !collections.iter().any(|c| c.url == url) {
                collections.push(CollectionLink {
                    provider: Provider::Srf,
                    title: title.to_string(),
                    url: url.clone(),
                    rank: 0,
                });
            }
            if let Some(season) = season_of(m) {
                match series.iter_mut().find(|s| s.url == url) {
                    Some(s) if !s.seasons.contains(&season) => s.seasons.push(season),
                    Some(_) => {}
                    None => series.push(SeriesLink {
                        provider: Provider::Srf,
                        title: title.to_string(),
                        url,
                        seasons: vec![season],
                    }),
                }
            }
        }
        for s in &mut series {
            s.seasons.sort_unstable();
        }
        Ok(SearchPage {
            next_page: next_token(&root),
            total: root.u64_at("total"),
            items: self.items(list.to_vec()).await?,
            collections,
            series,
        })
    }

    async fn resolve_url(&self, url: &str) -> Result<Resolved> {
        match classify_url(url).ok_or_else(|| ProviderError::UnsupportedUrl(url.into()))? {
            Target::Video(id) => {
                let item = self.video(&id).await?;
                Ok(Resolved {
                    title: item.title.clone(),
                    items: vec![item],
                    seasons: vec![],
                })
            }
            Target::Show { id, season } => {
                let base = format!("{API}/srf/mediaList/video/latest/byShow/{id}?pageSize=50");
                let mut list: Vec<Value> = Vec::new();
                let mut title = None;
                let mut next = None::<String>;
                loop {
                    let url = next.map_or(base.clone(), |n| format!("{base}&next={n}"));
                    let root = self.json(&url).await?;
                    let page = root.arr_at("mediaList");
                    let show = root
                        .get("show")
                        .or(page.first().and_then(|m| m.get("show")));
                    title = title.or(show.and_then(|s| s.str_at("title")).map(str::to_string));
                    let episodes = page.iter().filter(|m| m.str_at("type") != Some("CLIP"));
                    list.extend(episodes.cloned());
                    next = next_token(&root);
                    if next.is_none() || page.is_empty() || list.len() >= MAX_EPISODES {
                        break;
                    }
                }
                let known: BTreeSet<u32> = list.iter().filter_map(season_of).collect();
                let seasons = known.iter().rev().map(|n| SeasonInfo {
                    number: *n,
                    title: format!("Staffel {n}"),
                    episode_count: list.iter().filter(|m| season_of(m) == Some(*n)).count() as u32,
                });
                let seasons: Vec<SeasonInfo> = seasons.collect();
                list.retain(|m| season.is_none() || season_of(m) == season);
                let mut items = self.items(list).await?;
                if items.is_empty() {
                    return Err(ProviderError::NotFound);
                }
                items.sort_by_key(|i| (i.episode.season, i.episode.episode, i.broadcast));
                Ok(Resolved {
                    title: title.unwrap_or_else(|| items[0].topic.clone()),
                    items,
                    seasons,
                })
            }
        }
    }

    async fn refresh(&self, item: &MediaItem) -> Result<MediaItem> {
        self.video(item.id.trim_start_matches("srf:")).await
    }
}

/// Die Antwort nennt die ganze Folgeadresse; gebraucht wird nur ihr Zähler.
fn next_token(root: &Value) -> Option<String> {
    let url = Url::parse(root.str_at("next")?).ok()?;
    let mut pairs = url.query_pairs();
    pairs.find(|(k, _)| k == "next").map(|(_, v)| v.to_string())
}

fn season_of(media: &Value) -> Option<u32> {
    let n = media.get("episode")?.u64_at("seasonNumber")?;
    u32::try_from(n).ok().filter(|n| *n > 0)
}

/// Höhe aus der Kennung im Dateinamen (`…_q50.mp4`, `…_,q40,q10,…`).
fn height(url: &str) -> Option<u32> {
    let all = QUALITY.captures_iter(url).filter_map(|c| match &c[1] {
        "10" => Some(180),
        "20" => Some(270),
        "30" => Some(360),
        "40" => Some(540),
        "50" => Some(720),
        "60" => Some(1080),
        _ => None,
    });
    all.max()
}

fn build_item(media: &Value, show: Option<&Value>, episode: Option<&Value>) -> Option<MediaItem> {
    let id = media.str_at("id")?;
    let raw_title = media.str_at("title")?;
    let topic = show.and_then(|s| s.str_at("title")).unwrap_or("SRF");
    // Eigene Einträge je Fassung, z. B. „Tatort mit Audiodeskription“.
    let marked = |what: &str| topic.contains(what) || raw_title.contains(what);
    let kind = if marked("Audiodeskription") {
        VariantKind::AudioDescription
    } else if marked("Gebärdensprache") {
        VariantKind::SignLanguage
    } else {
        VariantKind::Normal
    };
    let mut variants: Vec<Variant> = Vec::new();
    for r in media.arr_at("resourceList") {
        let format = match r.str_at("streaming") {
            Some("PROGRESSIVE") => StreamFormat::Mp4,
            Some("HLS") => StreamFormat::Hls,
            _ => continue,
        };
        let protected = !r.arr_at("drmList").is_empty()
            || r.str_at("tokenType").is_some_and(|t| t != "NONE")
            || r.bool_at("live") == Some(true);
        let Some(url) = r.str_at("url").filter(|_| !protected) else {
            continue;
        };
        // HLS steht als HD und SD mit derselben Adresse in der Liste.
        if variants.iter().any(|v| v.url == url) {
            continue;
        }
        let height = height(url);
        let fallback = match r.str_at("quality") {
            Some("HD") => Quality::Hd,
            _ => Quality::Normal,
        };
        variants.push(Variant {
            language: "deu".into(),
            kind,
            quality: height.map_or(fallback, Quality::from_height),
            height,
            url: url.to_string(),
            format,
        });
    }
    variants.sort_by_key(|v| (v.format, std::cmp::Reverse(v.quality)));
    let red = media.str_at("youthProtectionColor") == Some("RED");
    let restriction = match media.str_at("blockReason") {
        Some("GEOBLOCK") => Some(Restriction::Region),
        Some("AGERATING12") => Some(Restriction::Age {
            age: 12,
            blocked: true,
        }),
        Some("AGERATING18") => Some(Restriction::Age {
            age: 18,
            blocked: true,
        }),
        _ if red => Some(Restriction::Age {
            age: 18,
            blocked: false,
        }),
        _ => None,
    };
    let blocked = matches!(
        restriction,
        Some(Restriction::Region | Restriction::Age { blocked: true, .. })
    );
    if variants.is_empty() && !blocked {
        return None;
    }
    let parsed = episode::parse(raw_title);
    let number = |key: &str| {
        let n = episode?.u64_at(key)?;
        u32::try_from(n).ok().filter(|n| *n > 0)
    };
    // Ohne Staffel zählt „number“ oft alle Ausgaben seit Sendebeginn.
    let api_season = number("seasonNumber");
    let info = episode::resolve(
        EpisodeHints {
            api_season,
            api_episode: api_season.and_then(|_| number("number")),
            context_season: None,
        },
        &parsed,
    );
    let clean = |s: &str| {
        s.replace(" mit Audiodeskription", "")
            .replace(" in Gebärdensprache", "")
    };
    let subtitles = media.arr_at("subtitleList").iter().filter_map(|s| {
        Some(Subtitle {
            language: "deu".into(),
            url: s.str_at("url")?.to_string(),
        })
    });
    let mut subtitles: Vec<Subtitle> = subtitles.collect();
    subtitles.sort_by_key(|s| !s.url.ends_with(".vtt"));
    Some(MediaItem {
        id: format!("srf:{id}"),
        provider: Provider::Srf,
        sender: "SRF".into(),
        topic: clean(topic),
        title: clean(raw_title),
        episode_title: (!info.is_empty() && !parsed.cleaned.is_empty())
            .then(|| clean(&parsed.cleaned)),
        is_series: !info.is_empty(),
        episode: info,
        description: media
            .str_at("lead")
            .or(media.str_at("description"))
            .unwrap_or_default()
            .to_string(),
        page_url: format!("https://www.srf.ch/play/tv/-/video/-?urn=urn:srf:video:{id}"),
        broadcast: berlin_time(media.str_at("date")),
        duration_secs: media.u64_at("duration").map(|ms| ms / 1000),
        available_until: berlin_time(media.str_at("validTo")),
        variants,
        subtitles,
        is_trailer: looks_like_trailer(raw_title),
        meta: ItemMeta {
            image_url: media.str_at("imageUrl").map(str::to_string),
            age_rating: red.then_some(18),
            series_description: show.and_then(|s| s.str_at("lead")).map(str::to_string),
            ..Default::default()
        },
        restriction,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{FixtureClient, RecordingClient, ReqwestClient};

    const VIDEO: &str = "https://www.srf.ch/play/tv/der-bestatter/video/x?urn=urn:srf:video:d1a9d809-115b-45e3-be85-e13b2ffa4343";
    const SHOW: &str =
        "https://www.srf.ch/play/tv/sendung/der-bestatter?id=c5868792-f180-0001-7d9a-53801d5e10b8";

    fn fixtures() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/srf")
    }

    #[test]
    fn urls() {
        let video = Target::Video("d1a9d809-115b-45e3-be85-e13b2ffa4343".into());
        assert_eq!(classify_url(VIDEO), Some(video));
        let show = |season| Target::Show {
            id: "c5868792-f180-0001-7d9a-53801d5e10b8".into(),
            season,
        };
        assert_eq!(classify_url(SHOW), Some(show(None)));
        assert_eq!(
            classify_url(&format!("{SHOW}&staffel=7")),
            Some(show(Some(7)))
        );
        assert_eq!(classify_url("https://www.srf.ch/news/schweiz"), None);
        assert_eq!(
            classify_url("https://notsrf.ch/play/tv/x?urn=urn:srf:video:1"),
            None
        );
    }

    #[test]
    fn blocked_and_protected() {
        let media = |extra: Value| {
            let mut m = serde_json::json!({"id": "x", "title": "Titel mit Audiodeskription"});
            m.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            build_item(&m, None, None)
        };
        let it = media(serde_json::json!({"blockReason": "GEOBLOCK"})).unwrap();
        assert_eq!(
            (it.restriction, it.title.as_str()),
            (Some(Restriction::Region), "Titel")
        );
        let it = media(serde_json::json!({"blockReason": "AGERATING18"})).unwrap();
        assert_eq!(it.blocked_age(), Some(18));
        assert!(media(serde_json::json!({"blockReason": "ENDDATE"})).is_none());
        let url = "https://x/a_q50.mp4";
        let res = |extra: &str| {
            serde_json::json!({"resourceList": [
                {"streaming": "PROGRESSIVE", "quality": "HD", "url": url, "tokenType": extra}
            ]})
        };
        assert!(media(res("AKAMAI")).is_none());
        let v = media(res("NONE")).unwrap().variants.remove(0);
        assert_eq!(
            (v.kind, v.height),
            (VariantKind::AudioDescription, Some(720))
        );
    }

    #[tokio::test]
    async fn from_fixtures() {
        let srf = Srf::new(Arc::new(FixtureClient::open(fixtures())));
        let page = srf.search("der bestatter", None).await.unwrap();
        assert!(page.items.len() >= 15, "{}", page.items.len());
        assert_eq!(page.next_page.as_deref(), Some("20"));
        assert_eq!(page.collections[0].title, "Der Bestatter");
        assert!(
            page.series
                .iter()
                .any(|s| s.title == "Der Bestatter" && s.seasons.contains(&7))
        );

        let one = srf.resolve_url(VIDEO).await.unwrap().items.remove(0);
        assert_eq!(one.topic, "Der Bestatter");
        assert_eq!(
            (one.episode.season, one.episode.episode),
            (Some(7), Some(6))
        );
        assert_eq!(one.episode_title.as_deref(), Some("Phönix aus der Asche"));
        assert_eq!(one.duration_secs, Some(3608));
        assert!(one.subtitles[0].url.ends_with(".vtt"));
        let formats: Vec<_> = one.variants.iter().map(|v| (v.format, v.height)).collect();
        assert_eq!(
            formats,
            [
                (StreamFormat::Mp4, Some(720)),
                (StreamFormat::Hls, Some(720))
            ]
        );
        assert_eq!(srf.refresh(&one).await.unwrap(), one);

        let season = srf.resolve_url(&format!("{SHOW}&staffel=7")).await.unwrap();
        assert_eq!(
            (season.title.as_str(), season.items.len()),
            ("Der Bestatter", 6)
        );
        assert_eq!(season.items[0].episode.episode, Some(1));
        assert_eq!(season.seasons.len(), 7);
        let gone = srf.video("00000000-0000-0000-0000-000000000000").await;
        assert!(matches!(gone, Err(ProviderError::NotFound)));
    }

    #[tokio::test]
    #[ignore = "Netzwerk"]
    async fn live_record() {
        let http: Arc<dyn HttpClient> = if std::env::var("OERR_RECORD").is_ok() {
            Arc::new(RecordingClient::new(ReqwestClient::new(), fixtures(), "srf").unwrap())
        } else {
            Arc::new(ReqwestClient::new())
        };
        let srf = Srf::new(http);
        let page = srf.search("der bestatter", None).await.unwrap();
        assert!(!page.items.is_empty());
        assert_eq!(srf.resolve_url(VIDEO).await.unwrap().items.len(), 1);
        let season = srf.resolve_url(&format!("{SHOW}&staffel=7")).await.unwrap();
        for it in &season.items {
            let name = oerr_core::filename::file_name(it, &Default::default(), "mp4");
            eprintln!("{name} | {:?} | {}", it.restriction, it.variants.len());
        }
        assert!(
            srf.video("00000000-0000-0000-0000-000000000000")
                .await
                .is_err()
        );
    }
}

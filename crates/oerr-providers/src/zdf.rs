//! ZDF-Provider: Suche über GraphQL, Staffel-/Folgen-Auflösung von Serienseiten, Streams über PTMD.
//!
//! Adapted from MediathekView 15.0.0 (GPL-3.0):
//! `src/main/kotlin/mediathek/gui/tabs/tab_online_search/ZdfOnlineSearchService.kt` und
//! `ZdfTokenExtractor.kt` (Token-Extraktion, Header, PTMD-Auswertung, Relevanzfilter).
//! Erweitert: Suche liefert Video-Metadaten direkt (kein Document-Abruf), Serien-/Staffel-Auflösung
//! über `smartCollectionByCanonical`. Details: `docs/providers.md`.

use std::sync::{Arc, LazyLock};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use oerr_core::episode::{self, EpisodeHints};
use oerr_core::{
    ItemMeta, MediaItem, Provider, Quality, StreamFormat, Subtitle, Variant, VariantKind,
};
use regex::Regex;
use serde_json::{Value, json};
use tokio::sync::Mutex;
use url::Url;

use crate::http::HttpClient;
use crate::util::{
    JsonExt, age_rating, berlin_time, filter_relevant, height_from_url, looks_like_trailer,
    map_concurrent, reject_busy, youth_restriction,
};
use crate::{
    CollectionLink, MediaProvider, ProviderError, Resolved, Result, SearchPage, SeasonInfo,
    SeriesLink,
};

const API: &str = "https://api.zdf.de";
const TOKEN_PAGE: &str = "https://www.zdf.de/suche";
const APP_ID: &str = "ffw-mt-web-036df51e";
const PLAYER_ID: &str = "android_native_5";
const PAGE_SIZE: u32 = 24;
const EPISODE_PAGE_SIZE: u32 = 50;
/// Für so viele Serien fragt die Suche die Staffelliste ab (je eine Zusatzanfrage).
const MAX_SERIES_LOOKUPS: usize = 3;

/// Gemeinsame Felder eines `Video`-Knotens (Suche und Staffeln).
const VIDEO_FIELDS: &str = "canonical title sharingUrl editorialDate \
    episodeInfo{seasonNumber episodeNumber} \
    availability{fskBlocked vod{visibleTo fsk}} \
    streamingOptions{ad dgs ut ov} teaser{description image{list}} \
    smartCollection{canonical title collectionType} \
    currentMedia{nodes{ptmdTemplate ...on VodMedia{duration geoLocation vodMediaType}}}";

static SEARCH_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "query search($query:String!$first:Int$after:Cursor){{\
         searchDocuments(query:$query mode:ALL_RESULTS_EXCLUDING_TOP_RESULTS first:$first after:$after){{\
         pageInfo{{hasNextPage endCursor}} results{{item{{__typename ...on Video{{{VIDEO_FIELDS}}} \
         ...on ISmartCollection{{canonical title collectionType}}}}}}}}}}"
    )
});

const SEASONS_QUERY: &str = "query seriesSeasons($canonical:String!){\
    smartCollectionByCanonical(canonical:$canonical){title collectionType \
    ...on ISeriesSmartCollection{seasons(first:100){nodes{number title countEpisodes}}}}}";

static EPISODES_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "query seasonEpisodes($canonical:String!$seasonIndex:Int!$first:Int$after:Cursor){{\
         smartCollectionByCanonical(canonical:$canonical){{title ...on ISeriesSmartCollection{{\
         seasons(first:1 offset:$seasonIndex){{nodes{{number episodes(first:$first after:$after){{\
         nodes{{{VIDEO_FIELDS}}} pageInfo{{hasNextPage endCursor}}}}}}}}}}}}}}"
    )
});

static VIDEO_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "query video($canonical:String!){{videoByCanonical(canonical:$canonical){{{VIDEO_FIELDS}}}}}"
    )
});

static TOKEN_ESCAPED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?s)\\"appToken\\"\s*:\s*\{.*?\\"apiToken\\"\s*:\s*\\"([^\\"]+)\\"(?:.*?\\"expiresAt\\"\s*:\s*\\"([^\\"]+)\\")?"#,
    )
    .unwrap()
});
static TOKEN_PLAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?s)"appToken"\s*:\s*\{.*?"apiToken"\s*:\s*"([^"]+)"(?:.*?"expiresAt"\s*:\s*"([^"]+)")?"#,
    )
    .unwrap()
});

static FILM_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "query film($canonical:String!){{smartCollectionByCanonical(canonical:$canonical){{\
         ...on MovieSmartCollection{{video{{{VIDEO_FIELDS}}}}}}}}}"
    )
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZdfToken {
    pub value: String,
    pub expires_at: Option<DateTime<Utc>>,
}

/// Extrahiert das API-Token aus dem HTML der ZDF-Website.
pub fn extract_token(html: &str) -> Option<ZdfToken> {
    let c = TOKEN_ESCAPED
        .captures(html)
        .or_else(|| TOKEN_PLAIN.captures(html))?;
    let expires_at = c
        .get(2)
        .and_then(|m| DateTime::parse_from_rfc3339(m.as_str()).ok())
        .map(|d| d.with_timezone(&Utc));
    Some(ZdfToken {
        value: c[1].to_string(),
        expires_at,
    })
}

/// Mediathek auf Basis der ZDF-Technik (ZDF, 3sat).
pub(crate) struct Site {
    pub provider: Provider,
    pub api: &'static str,
    pub token_page: &'static str,
    pub extract_token: fn(&str) -> Option<ZdfToken>,
    /// Zusätzliche Header jeder API-Anfrage.
    pub headers: &'static [(&'static str, &'static str)],
}

static ZDF: Site = Site {
    provider: Provider::Zdf,
    api: API,
    token_page: TOKEN_PAGE,
    extract_token,
    headers: &[
        ("zdf-app-id", APP_ID),
        ("Referer", "https://www.zdf.de/"),
        ("Origin", "https://www.zdf.de"),
        ("content-type", "application/json"),
    ],
};

/// Zugriff auf Token, API und Streams einer [`Site`].
pub(crate) struct Api {
    http: Arc<dyn HttpClient>,
    token: Mutex<Option<ZdfToken>>,
    site: &'static Site,
}

impl Api {
    pub fn new(http: Arc<dyn HttpClient>, site: &'static Site) -> Self {
        Api {
            http,
            token: Mutex::new(None),
            site,
        }
    }

    async fn bearer(&self, force_refresh: bool) -> Result<String> {
        let mut guard = self.token.lock().await;
        let usable = |t: &ZdfToken| {
            t.expires_at
                .is_none_or(|exp| exp > Utc::now() + chrono::Duration::minutes(1))
        };
        if !force_refresh && let Some(t) = guard.as_ref().filter(|t| usable(t)) {
            return Ok(t.value.clone());
        }
        let html = self.http.get(self.site.token_page, &[]).await?;
        let token = (self.site.extract_token)(&html).ok_or(ProviderError::TokenNotFound)?;
        let value = token.value.clone();
        *guard = Some(token);
        Ok(value)
    }

    /// API-GET mit Token; bei 401/403 einmal mit frischem Token wiederholen.
    pub async fn get(&self, url: &str) -> Result<Value> {
        let mut bearer = self.bearer(false).await?;
        for attempt in 0..2 {
            let auth = format!("Bearer {bearer}");
            let mut headers = vec![("api-auth", auth.as_str())];
            headers.extend(self.site.headers);
            match self.http.get(url, &headers).await {
                Ok(body) => return Ok(serde_json::from_str(&body)?),
                Err(e) if attempt == 0 && e.is_authorization_failure() => {
                    bearer = self.bearer(true).await?;
                }
                Err(e) => return Err(e.into()),
            }
        }
        unreachable!("Schleife endet mit return")
    }

    /// Lädt PTMD-Streams für einen Video-Knoten; dazu der letzte Fehler, falls einer auftrat.
    async fn streams(&self, video: &Value) -> (Vec<Variant>, Vec<Subtitle>, Option<ProviderError>) {
        let mut error = None;
        let mut variants = Vec::new();
        let mut subtitles: Vec<Subtitle> = Vec::new();
        let media = video
            .get("currentMedia")
            .map(|m| m.arr_at("nodes"))
            .unwrap_or(&[]);
        for node in media {
            let Some(template) = node.str_at("ptmdTemplate") else {
                continue;
            };
            let media_type = node.str_at("vodMediaType").unwrap_or("DEFAULT");
            let url = format!(
                "{}{}",
                self.site.api,
                template.replace("{playerId}", PLAYER_ID)
            );
            match self.get(&url).await {
                Ok(ptmd) => {
                    let (v, s) = parse_ptmd(&ptmd, media_type);
                    variants.extend(v);
                    for sub in s {
                        if !subtitles.iter().any(|x| x.url == sub.url) {
                            subtitles.push(sub);
                        }
                    }
                }
                Err(ProviderError::Http(e)) if e.is_unavailable() => {}
                Err(e) => {
                    tracing::warn!("PTMD {url}: {e}");
                    error = Some(e);
                }
            }
        }
        (variants, subtitles, error)
    }

    /// Wie [`Api::video_to_item`], meldet aber Fehler, statt die Sendung wegzulassen.
    pub async fn refresh_item(&self, video: &Value) -> Result<MediaItem> {
        let (variants, subtitles, error) = self.streams(video).await;
        if variants.is_empty()
            && let Some(e) = error
        {
            return Err(e);
        }
        build_item(self.site.provider, video, variants, subtitles, None)
            .ok_or(ProviderError::NotFound)
    }

    pub async fn video_to_item(
        &self,
        video: Value,
        context_season: Option<u32>,
    ) -> Result<Option<MediaItem>> {
        let (variants, subtitles, error) = self.streams(&video).await;
        if matches!(error, Some(ProviderError::Busy)) {
            return Err(ProviderError::Busy);
        }
        Ok(build_item(
            self.site.provider,
            &video,
            variants,
            subtitles,
            context_season,
        ))
    }

    /// Lädt die Streams aller Videos; nicht Abrufbares fehlt.
    pub async fn items(
        &self,
        videos: Vec<Value>,
        context_season: Option<u32>,
    ) -> Result<Vec<MediaItem>> {
        let load = |v| self.video_to_item(v, context_season);
        let loaded = map_concurrent(videos, load).await;
        reject_busy(&loaded)?;
        Ok(loaded.into_iter().flatten().flatten().collect())
    }
}

/// ZDF-Mediathek.
pub struct Zdf {
    api: Api,
}

impl Zdf {
    pub fn new(http: Arc<dyn HttpClient>) -> Self {
        Zdf {
            api: Api::new(http, &ZDF),
        }
    }

    async fn graphql(&self, name: &str, query: &str, variables: Value) -> Result<Value> {
        let url = graphql_url(name, query, &variables);
        let root = self.api.get(&url).await?;
        if let Some(err) = root.arr_at("errors").first() {
            let msg = err.str_at("message").unwrap_or("GraphQL-Fehler");
            return Err(ProviderError::Parse(format!("ZDF GraphQL: {msg}")));
        }
        Ok(root.get("data").cloned().unwrap_or(Value::Null))
    }

    async fn seasons(&self, canonical: &str) -> Result<(String, Vec<SeasonInfo>)> {
        let data = self
            .graphql(
                "seriesSeasons",
                SEASONS_QUERY,
                json!({ "canonical": canonical }),
            )
            .await?;
        let coll = data
            .get("smartCollectionByCanonical")
            .filter(|v| !v.is_null())
            .ok_or(ProviderError::NotFound)?;
        let title = coll.str_at("title").unwrap_or(canonical).to_string();
        let seasons = coll
            .get("seasons")
            .map(|s| s.arr_at("nodes"))
            .unwrap_or(&[])
            .iter()
            .filter_map(|n| {
                Some(SeasonInfo {
                    number: u32::try_from(n.u64_at("number")?).ok()?,
                    title: n.str_at("title").unwrap_or_default().to_string(),
                    episode_count: n.u64_at("countEpisodes").unwrap_or(0) as u32,
                })
            })
            .collect();
        Ok((title, seasons))
    }

    /// Serie mit Staffelliste; `None`, wenn sie keine hat oder der Abruf scheitert.
    async fn series_link(&self, canonical: String) -> Option<SeriesLink> {
        let (title, seasons) = self.seasons(&canonical).await.ok()?;
        (!seasons.is_empty()).then(|| SeriesLink {
            provider: Provider::Zdf,
            title,
            url: format!("https://www.zdf.de/serien/{canonical}"),
            seasons: seasons.iter().map(|s| s.number).collect(),
        })
    }

    async fn season_videos(&self, canonical: &str, index: usize) -> Result<Vec<Value>> {
        let mut out = Vec::new();
        let mut after: Option<String> = None;
        loop {
            let data = self
                .graphql(
                    "seasonEpisodes",
                    &EPISODES_QUERY,
                    json!({
                        "canonical": canonical,
                        "seasonIndex": index,
                        "first": EPISODE_PAGE_SIZE,
                        "after": after,
                    }),
                )
                .await?;
            let episodes = data
                .pointer("/smartCollectionByCanonical/seasons/nodes/0/episodes")
                .cloned()
                .unwrap_or(Value::Null);
            out.extend(episodes.arr_at("nodes").iter().cloned());
            let info = episodes.get("pageInfo");
            let has_next = info.and_then(|p| p.bool_at("hasNextPage")).unwrap_or(false);
            after = info.and_then(|p| p.str_at("endCursor")).map(str::to_string);
            if !has_next || after.is_none() {
                break;
            }
        }
        Ok(out)
    }

    /// Video einer Filmseite; sie ist eine Sammlung ohne Staffeln.
    async fn film(&self, canonical: &str, url: &str) -> Result<MediaItem> {
        let data = self
            .graphql("film", &FILM_QUERY, json!({ "canonical": canonical }))
            .await?;
        let video = data
            .pointer("/smartCollectionByCanonical/video")
            .filter(|v| !v.is_null())
            .ok_or_else(|| ProviderError::UnsupportedUrl(url.into()))?;
        self.api
            .video_to_item(video.clone(), None)
            .await?
            .ok_or(ProviderError::NotFound)
    }

    /// Einzelvideo über das Content-Document (Fallback für Video-URLs).
    async fn document_item(&self, canonical: &str) -> Result<MediaItem> {
        let doc = self
            .api
            .get(&format!("{API}/content/documents/{canonical}.json"))
            .await?;
        let video = document_to_video(&doc, canonical).ok_or(ProviderError::NotFound)?;
        self.api
            .video_to_item(video, None)
            .await?
            .ok_or(ProviderError::NotFound)
    }
}

#[async_trait]
impl MediaProvider for Zdf {
    fn provider(&self) -> Provider {
        Provider::Zdf
    }

    fn handles_url(&self, url: &str) -> bool {
        Url::parse(url)
            .ok()
            .and_then(|u| {
                u.host_str()
                    .map(|h| h == "zdf.de" || h.ends_with(".zdf.de"))
            })
            .unwrap_or(false)
    }

    async fn search(&self, query: &str, page: Option<&str>) -> Result<SearchPage> {
        let data = self
            .graphql(
                "search",
                &SEARCH_QUERY,
                json!({ "query": query, "first": PAGE_SIZE, "after": page }),
            )
            .await?;
        let docs = data.get("searchDocuments").cloned().unwrap_or(Value::Null);
        let collections = docs
            .arr_at("results")
            .iter()
            .filter_map(|r| r.get("item"))
            .filter(|i| i.str_at("__typename") != Some("Video"))
            .filter_map(|i| {
                Some(CollectionLink {
                    provider: Provider::Zdf,
                    title: i.str_at("title")?.to_string(),
                    url: format!("https://www.zdf.de/serien/{}", i.str_at("canonical")?),
                    rank: 0,
                })
            })
            .collect();
        let videos: Vec<Value> = docs
            .arr_at("results")
            .iter()
            .filter_map(|r| r.get("item"))
            .filter(|i| i.str_at("__typename") == Some("Video"))
            .cloned()
            .collect();
        // Die Staffeln der häufigsten Serien genügt es mit der ersten Seite zu laden.
        let wanted = if page.is_none() {
            frequent_series(&videos)
        } else {
            vec![]
        };
        let (series, loaded) = futures::join!(
            map_concurrent(wanted, |canonical| self.series_link(canonical)),
            self.api.items(videos, None),
        );
        let items = filter_relevant(loaded?, query, |it| {
            format!(
                "{} {} {} {}",
                it.topic, it.title, it.description, it.page_url
            )
        });
        let info = docs.get("pageInfo");
        let next_page = info
            .filter(|p| p.bool_at("hasNextPage") == Some(true))
            .and_then(|p| p.str_at("endCursor"))
            .map(str::to_string);
        Ok(SearchPage {
            items,
            next_page,
            total: None,
            collections,
            series: series.into_iter().flatten().collect(),
        })
    }

    async fn resolve_url(&self, url: &str) -> Result<Resolved> {
        let target = classify_url(url).ok_or_else(|| ProviderError::UnsupportedUrl(url.into()))?;
        match target {
            ZdfUrl::Video { canonical } => {
                let item = self.document_item(&canonical).await?;
                Ok(Resolved {
                    title: item.title.clone(),
                    items: vec![item],
                    seasons: vec![],
                })
            }
            ZdfUrl::Collection { canonical, season } => {
                let (title, seasons) = match self.seasons(&canonical).await {
                    Ok(s) => s,
                    // Keine Sammlung → vielleicht doch ein Video mit kurzer URL.
                    Err(ProviderError::NotFound) => {
                        let item = self.document_item(&canonical).await?;
                        return Ok(Resolved {
                            title: item.title.clone(),
                            items: vec![item],
                            seasons: vec![],
                        });
                    }
                    Err(e) => return Err(e),
                };
                if seasons.is_empty() {
                    let item = self.film(&canonical, url).await?;
                    return Ok(Resolved {
                        title,
                        items: vec![item],
                        seasons,
                    });
                }
                // Staffelnummer → Index (API sortiert absteigend, Nummern können Lücken haben).
                let selected: Vec<(usize, u32)> = seasons
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| season.is_none_or(|n| n == s.number))
                    .map(|(i, s)| (i, s.number))
                    .collect();
                if selected.is_empty() {
                    return Err(ProviderError::NotFound);
                }
                let mut items = Vec::new();
                // Älteste Staffel zuerst.
                for (index, number) in selected.into_iter().rev() {
                    let videos = self.season_videos(&canonical, index).await?;
                    items.extend(self.api.items(videos, Some(number)).await?);
                }
                episode::fill_ordinals(&mut items);
                Ok(Resolved {
                    title,
                    items,
                    seasons,
                })
            }
        }
    }

    async fn refresh(&self, item: &MediaItem) -> Result<MediaItem> {
        let canonical = item
            .id
            .strip_prefix("zdf:")
            .ok_or_else(|| ProviderError::UnsupportedUrl(item.page_url.clone()))?;
        let data = self
            .graphql("video", &VIDEO_QUERY, json!({ "canonical": canonical }))
            .await?;
        let video = data
            .get("videoByCanonical")
            .filter(|v| !v.is_null())
            .ok_or(ProviderError::NotFound)?;
        self.api.refresh_item(video).await
    }
}

/// Serien der Suchtreffer (Canonical), häufigste zuerst.
fn frequent_series(videos: &[Value]) -> Vec<String> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for coll in videos.iter().filter_map(|v| v.get("smartCollection")) {
        let is_series = coll
            .str_at("collectionType")
            .is_some_and(|t| t.contains("SERIES"));
        let Some(canonical) = coll.str_at("canonical").filter(|_| is_series) else {
            continue;
        };
        match counts.iter_mut().find(|(c, _)| c == canonical) {
            Some((_, n)) => *n += 1,
            None => counts.push((canonical.to_string(), 1)),
        }
    }
    counts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    counts.truncate(MAX_SERIES_LOOKUPS);
    counts.into_iter().map(|(c, _)| c).collect()
}

/// Art einer ZDF-URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZdfUrl {
    /// `/video/<rubrik>/<serie>/<folge>` oder alte `…/<folge>.html`.
    Video { canonical: String },
    /// Serien-/Sammlungsseite, optional mit `?staffel=N`.
    Collection {
        canonical: String,
        season: Option<u32>,
    },
}

/// Ordnet eine ZDF-URL ein.
pub fn classify_url(url: &str) -> Option<ZdfUrl> {
    let u = Url::parse(url.trim()).ok()?;
    let segments: Vec<&str> = u.path_segments()?.filter(|s| !s.is_empty()).collect();
    let last = segments.last()?;
    let canonical = last.trim_end_matches(".html").to_string();
    if segments.first() == Some(&"video") || last.ends_with(".html") {
        return Some(ZdfUrl::Video { canonical });
    }
    let season = u
        .query_pairs()
        .find(|(k, _)| k == "staffel")
        .and_then(|(_, v)| v.parse().ok());
    Some(ZdfUrl::Collection { canonical, season })
}

fn graphql_url(name: &str, query: &str, variables: &Value) -> String {
    let mut u = Url::parse(&format!("{API}/graphql")).expect("feste URL");
    u.query_pairs_mut()
        .append_pair("operationName", name)
        .append_pair("variables", &variables.to_string())
        .append_pair("query", query);
    u.into()
}

fn zdf_quality(label: Option<&str>, height: Option<u32>) -> Quality {
    if let Some(height) = height {
        return Quality::from_height(height);
    }
    match label {
        Some("uhd") => Quality::Uhd,
        Some("fhd") => Quality::Fhd,
        Some("hd") => Quality::Hd,
        Some("low" | "med" | "medium" | "high") => Quality::Low,
        // Auch ohne brauchbare Angabe die Mitte, wie bei der ARD.
        _ => Quality::Normal,
    }
}

/// Wertet eine PTMD-Antwort aus (MP4 bevorzugt, HLS als Ausweichformat; WebM wird ignoriert).
pub fn parse_ptmd(ptmd: &Value, media_type: &str) -> (Vec<Variant>, Vec<Subtitle>) {
    let base_kind = if media_type.contains("DGS") {
        VariantKind::SignLanguage
    } else if media_type.contains("AD") || media_type.contains("AUDIO_DESC") {
        VariantKind::AudioDescription
    } else {
        VariantKind::Normal
    };
    let mut variants: Vec<Variant> = Vec::new();
    for prio in ptmd.arr_at("priorityList") {
        for form in prio.arr_at("formitaeten") {
            let mime = form
                .str_at("mimeType")
                .unwrap_or_default()
                .to_ascii_lowercase();
            let format = match mime.as_str() {
                "video/mp4" => StreamFormat::Mp4,
                "application/x-mpegurl" | "application/vnd.apple.mpegurl" => StreamFormat::Hls,
                _ => continue,
            };
            for q in form.arr_at("qualities") {
                let height = q.u64_at("highestVerticalResolution").unwrap_or(0) as u32;
                let tracks = q.get("audio").map(|a| a.arr_at("tracks")).unwrap_or(&[]);
                for t in tracks {
                    let Some(uri) = t.str_at("uri") else { continue };
                    if variants.iter().any(|v| v.url == uri) {
                        continue;
                    }
                    let class = t.str_at("class").unwrap_or("main").to_ascii_lowercase();
                    let kind = match class.as_str() {
                        "ad" => VariantKind::AudioDescription,
                        "ot" | "ov" => VariantKind::OriginalVersion,
                        _ => base_kind,
                    };
                    let height = (height > 0)
                        .then_some(height)
                        .or_else(|| height_from_url(uri));
                    variants.push(Variant {
                        language: t.str_at("language").unwrap_or("deu").to_string(),
                        kind,
                        quality: zdf_quality(q.str_at("quality"), height),
                        height,
                        url: uri.to_string(),
                        format,
                    });
                }
            }
        }
    }
    let subtitles = ptmd
        .arr_at("captions")
        .iter()
        .filter_map(|c| {
            Some(Subtitle {
                language: c.str_at("language").unwrap_or("deu").to_string(),
                url: c.str_at("uri")?.to_string(),
            })
        })
        .collect();
    (variants, subtitles)
}

/// Baut aus einem GraphQL-`Video`-Knoten und seinen Streams einen Treffer.
fn build_item(
    provider: Provider,
    video: &Value,
    variants: Vec<Variant>,
    subtitles: Vec<Subtitle>,
    context_season: Option<u32>,
) -> Option<MediaItem> {
    let availability = video.get("availability");
    let rating = availability
        .and_then(|a| a.get("vod")?.str_at("fsk"))
        .and_then(age_rating);
    let restriction = youth_restriction(availability.and_then(|a| a.bool_at("fskBlocked")), rating);
    if variants.is_empty() && restriction.is_none() {
        return None;
    }
    let canonical = video.str_at("canonical")?.to_string();
    // Übernahmen kennzeichnen wie die ARD mit „ARD – ZDF“; `dedupe` zeigt dann das Original.
    let sender = if canonical.contains("page-video-ard") {
        format!("{} – ARD", provider.display_name())
    } else {
        provider.display_name().to_string()
    };
    let title = video.str_at("title")?.to_string();
    let coll = video.get("smartCollection");
    let topic = coll
        .and_then(|c| c.str_at("title"))
        .unwrap_or(provider.display_name())
        .to_string();
    let collection_type = coll
        .and_then(|c| c.str_at("collectionType"))
        .unwrap_or_default();
    let info = video.get("episodeInfo");
    let num = |k| {
        info.and_then(|i| i.u64_at(k))
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0)
    };
    let hints = EpisodeHints {
        api_season: num("seasonNumber"),
        api_episode: num("episodeNumber"),
        context_season,
    };
    let parsed = episode::parse(&title);
    let ep = episode::resolve(hints, &parsed);
    let is_trailer = looks_like_trailer(&title);
    let is_series = !ep.is_empty() || collection_type.contains("SERIES");
    let duration = video
        .get("currentMedia")
        .and_then(|m| m.arr_at("nodes").iter().find_map(|n| n.u64_at("duration")));
    let available_until = berlin_time(
        video
            .get("availability")
            .and_then(|a| a.get("vod"))
            .and_then(|v| v.str_at("visibleTo")),
    );
    Some(MediaItem {
        id: format!("{}:{canonical}", provider.display_name().to_lowercase()),
        provider,
        sender,
        topic,
        title,
        episode_title: None,
        is_series,
        episode: ep,
        description: video
            .get("teaser")
            .and_then(|t| t.str_at("description"))
            .unwrap_or_default()
            .to_string(),
        page_url: video.str_at("sharingUrl").unwrap_or_default().to_string(),
        broadcast: berlin_time(video.str_at("editorialDate")),
        duration_secs: duration,
        available_until,
        variants,
        subtitles,
        is_trailer,
        meta: ItemMeta {
            image_url: video
                .get("teaser")
                .and_then(|t| t.get("image")?.get("list"))
                .and_then(|l| l.str_at("dim1280x720").or_else(|| l.str_at("dim768x432")))
                .map(str::to_string),
            genre: video.str_at("genre").map(str::to_string),
            age_rating: rating,
            series_description: None,
        },
        restriction,
    })
}

/// Formt ein Content-Document (oder dessen Kurzform aus der 3sat-Suche) in einen `Video`-Knoten um (gleiche Felder wie GraphQL).
pub(crate) fn document_to_video(doc: &Value, canonical: &str) -> Option<Value> {
    let main = doc.get("mainVideoContent")?;
    let target = main.get("http://zdf.de/rels/target").unwrap_or(main);
    let mut nodes = Vec::new();
    if let Some(t) = target.str_at("http://zdf.de/rels/streams/ptmd-template") {
        nodes.push(json!({ "ptmdTemplate": t, "duration": target.u64_at("duration"), "vodMediaType": "DEFAULT" }));
    }
    if let Some(streams) = target.get("streams").and_then(Value::as_object) {
        for (kind, s) in streams {
            if let Some(t) = s.str_at("http://zdf.de/rels/streams/ptmd-template")
                && !nodes.iter().any(|n| n["ptmdTemplate"] == t)
            {
                nodes.push(json!({ "ptmdTemplate": t, "vodMediaType": kind.to_uppercase() }));
            }
        }
    }
    let programme = doc
        .arr_at("programmeItem")
        .first()
        .and_then(|p| p.get("http://zdf.de/rels/target"));
    let season = programme
        .and_then(|p| p.get("http://zdf.de/rels/cmdm/season"))
        .and_then(|s| s.u64_at("seasonNumber"));
    let episode = programme.and_then(|p| p.u64_at("episodeNumber"));
    let brand = doc
        .get("http://zdf.de/rels/brand")
        .and_then(|b| b.str_at("title"));
    let title = [
        doc.str_at("title").or(doc.str_at("teaserHeadline")),
        doc.str_at("subtitle"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" - ");
    let image = doc
        .get("teaserImageRef")
        .and_then(|i| i.get("layouts")?.str_at("1280x720"));
    Some(json!({
        "canonical": canonical,
        "title": title,
        "sharingUrl": doc.str_at("http://zdf.de/rels/sharing-url"),
        "editorialDate": doc.str_at("editorialDate"),
        "episodeInfo": { "seasonNumber": season, "episodeNumber": episode },
        "availability": { "vod": { "visibleTo": target.str_at("visibleTo"), "fsk": programme.and_then(|p| p.str_at("fsk")).or(target.str_at("fsk")) } },
        "genre": programme.and_then(|p| p.str_at("genre")),
        "teaser": {
            "description": doc.str_at("leadParagraph").or(doc.str_at("teasertext")),
            "image": { "list": { "dim1280x720": image } },
        },
        "smartCollection": { "title": brand, "collectionType": if episode.is_some() { "SERIES" } else { "" } },
        "currentMedia": { "nodes": nodes },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::FixtureClient;
    use oerr_core::Restriction;

    fn fixtures() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/zdf")
    }

    #[test]
    fn token_extraction() {
        let escaped = r#"<script>self.__next_f.push([1,"{\"appToken\":{\"apiToken\":\"abc123\",\"expiresAt\":\"2026-12-28T12:00:00.000Z\"}}"])</script>"#;
        let t = extract_token(escaped).unwrap();
        assert_eq!(t.value, "abc123");
        assert!(t.expires_at.is_some());
        let plain = r#"{"appToken": {"apiToken": "xyz"}}"#;
        assert_eq!(extract_token(plain).unwrap().value, "xyz");
        assert!(extract_token("<html></html>").is_none());
    }

    #[test]
    fn url_classification() {
        assert_eq!(
            classify_url("https://www.zdf.de/serien/das-traumschiff-104?staffel=1"),
            Some(ZdfUrl::Collection {
                canonical: "das-traumschiff-104".into(),
                season: Some(1)
            })
        );
        assert_eq!(
            classify_url("https://www.zdf.de/serien/das-traumschiff-104"),
            Some(ZdfUrl::Collection {
                canonical: "das-traumschiff-104".into(),
                season: None
            })
        );
        assert_eq!(
            classify_url("https://www.zdf.de/video/serien/das-traumschiff-104/bangkok-112"),
            Some(ZdfUrl::Video {
                canonical: "bangkok-112".into()
            })
        );
        assert_eq!(
            classify_url("https://www.zdf.de/filme/das-traumschiff/bangkok-trailer-100.html"),
            Some(ZdfUrl::Video {
                canonical: "bangkok-trailer-100".into()
            })
        );
    }

    #[test]
    fn ptmd_variants() {
        let ptmd = json!({
            "priorityList": [{"formitaeten": [
                {"mimeType": "video/webm", "qualities": [{"quality": "hd", "highestVerticalResolution": 720,
                    "audio": {"tracks": [{"language": "deu", "class": "main", "uri": "https://x/a.webm"}]}}]},
                {"mimeType": "video/mp4", "qualities": [
                    {"quality": "hd", "highestVerticalResolution": 720,
                     "audio": {"tracks": [{"language": "deu", "class": "main", "uri": "https://x/hd.mp4"},
                                          {"language": "deu", "class": "ad", "uri": "https://x/hd-ad.mp4"}]}},
                    {"quality": "veryhigh", "highestVerticalResolution": 540,
                     "audio": {"tracks": [{"language": "deu", "class": "main", "uri": "https://x/sd.mp4"}]}}]},
                {"mimeType": "application/x-mpegURL", "qualities": [{"quality": "auto", "highestVerticalResolution": 1080,
                    "audio": {"tracks": [{"language": "deu", "class": "main", "uri": "https://x/master.m3u8"}]}}]}
            ]}],
            "captions": [{"language": "deu", "uri": "https://x/sub.xml"}]
        });
        let (v, s) = parse_ptmd(&ptmd, "DEFAULT");
        assert_eq!(v.len(), 4, "WebM ignoriert");
        assert_eq!(v[0].quality, Quality::Hd);
        assert_eq!(v[1].kind, VariantKind::AudioDescription);
        assert_eq!(v[2].quality, Quality::Normal);
        assert_eq!(v[3].format, StreamFormat::Hls);
        assert_eq!(s.len(), 1);
        let (v, _) = parse_ptmd(&ptmd, "DGS");
        assert_eq!(v[0].kind, VariantKind::SignLanguage);
    }

    fn zdf() -> (Zdf, Arc<FixtureClient>) {
        let http = Arc::new(FixtureClient::open(fixtures()));
        (Zdf::new(http.clone()), http)
    }

    #[tokio::test]
    async fn search_from_fixtures() {
        let (zdf, _) = zdf();
        let page = zdf.search("traumschiff", None).await.unwrap();
        assert!(page.items.len() >= 10, "{} Treffer", page.items.len());
        assert!(page.next_page.is_some());
        let series = &page.series[0];
        assert_eq!(series.title, "Das Traumschiff");
        assert!(series.seasons.contains(&39) && series.seasons.len() > 30);
        assert_eq!(
            series.season_url(39),
            "https://www.zdf.de/serien/das-traumschiff-104?staffel=39"
        );
        let bangkok = page
            .items
            .iter()
            .find(|i| i.title == "Bangkok")
            .expect("Bangkok gefunden");
        assert_eq!(bangkok.topic, "Das Traumschiff");
        assert_eq!(bangkok.episode.season, Some(39));
        assert_eq!(bangkok.episode.episode, Some(1));
        assert!(bangkok.is_series);
        assert!(
            bangkok
                .variants
                .iter()
                .any(|v| v.format == StreamFormat::Mp4)
        );
        let name = oerr_core::filename::file_name(bangkok, &Default::default(), "mp4");
        assert_eq!(name, "S39E01 - Das Traumschiff - Bangkok.mp4");
    }

    #[tokio::test]
    async fn resolve_series_season_from_fixtures() {
        let (zdf, _) = zdf();
        let r = zdf
            .resolve_url("https://www.zdf.de/serien/das-traumschiff-104?staffel=39")
            .await
            .unwrap();
        assert_eq!(r.title, "Das Traumschiff");
        assert!(r.seasons.len() > 30);
        assert_eq!(r.items.len(), 3);
        let names: Vec<String> = r
            .items
            .iter()
            .map(|i| oerr_core::filename::file_name(i, &Default::default(), "mp4"))
            .collect();
        assert_eq!(names[0], "S39E01 - Das Traumschiff - Bangkok.mp4");
        assert!(names.iter().all(|n| n.starts_with("S39E0")));
    }

    #[tokio::test]
    async fn resolve_single_video_from_fixtures() {
        let (zdf, _) = zdf();
        let r = zdf
            .resolve_url("https://www.zdf.de/video/serien/das-traumschiff-104/bangkok-112")
            .await
            .unwrap();
        assert_eq!(r.items.len(), 1);
        let it = &r.items[0];
        assert_eq!(it.topic, "Das Traumschiff");
        assert_eq!((it.episode.season, it.episode.episode), (Some(39), Some(1)));
        assert!(it.has_subtitles());
        assert_eq!(it.meta.age_rating, Some(6));
        assert_eq!(it.meta.genre.as_deref(), Some("Liebesfilm"));
        assert!(it.meta.image_url.is_some());
    }

    fn known(id: &str) -> MediaItem {
        MediaItem {
            id: format!("zdf:{id}"),
            provider: Provider::Zdf,
            ..crate::tests_support::empty_item()
        }
    }

    const FSK18: &str = "das-grosse-grauen---deutsche-serienmoerder-100";

    /// Nur tagsüber sinnvoll (nachts ist nichts gesperrt).
    #[tokio::test]
    #[ignore = "Netzwerk"]
    async fn live_record_refresh() {
        use crate::http::{RecordingClient, ReqwestClient};
        let http: Arc<dyn HttpClient> = if std::env::var("OERR_RECORD").is_ok() {
            Arc::new(RecordingClient::new(ReqwestClient::new(), fixtures(), "zdf").unwrap())
        } else {
            Arc::new(ReqwestClient::new())
        };
        let zdf = Zdf::new(http);
        let it = zdf.refresh(&known(FSK18)).await.unwrap();
        eprintln!("{:?}, {} Versionen", it.restriction, it.variants.len());
        let gone = zdf.refresh(&known("gibt-es-nicht-100")).await;
        assert!(matches!(gone, Err(ProviderError::NotFound)), "{gone:?}");
        assert!(
            !zdf.refresh(&known("bangkok-112"))
                .await
                .unwrap()
                .variants
                .is_empty()
        );
    }

    #[tokio::test]
    async fn refresh_from_fixtures() {
        let (zdf, _) = zdf();
        let it = zdf.refresh(&known(FSK18)).await.unwrap();
        let blocked = Restriction::Age {
            age: 18,
            blocked: true,
        };
        assert_eq!(it.restriction, Some(blocked));
        let gone = zdf.refresh(&known("gibt-es-nicht-100")).await;
        assert!(matches!(gone, Err(ProviderError::NotFound)));
        let bangkok = zdf.refresh(&known("bangkok-112")).await.unwrap();
        assert_eq!(
            (bangkok.id.as_str(), bangkok.restriction),
            ("zdf:bangkok-112", None)
        );
        assert!(
            bangkok
                .variants
                .iter()
                .any(|v| v.format == StreamFormat::Mp4)
        );
    }

    /// Live gegen die ZDF-API; zeichnet Fixtures auf, wenn `OERR_RECORD=1` gesetzt ist.
    #[tokio::test]
    #[ignore = "Netzwerk"]
    async fn live_record() {
        use crate::http::{RecordingClient, ReqwestClient};
        let http: Arc<dyn HttpClient> = if std::env::var("OERR_RECORD").is_ok() {
            Arc::new(RecordingClient::new(ReqwestClient::new(), fixtures(), "zdf").unwrap())
        } else {
            Arc::new(ReqwestClient::new())
        };
        let zdf = Zdf::new(http);
        let page = zdf.search("traumschiff", None).await.unwrap();
        assert!(!page.items.is_empty());
        let r = zdf
            .resolve_url("https://www.zdf.de/serien/das-traumschiff-104?staffel=39")
            .await
            .unwrap();
        assert!(!r.items.is_empty());
        let r = zdf
            .resolve_url("https://www.zdf.de/video/serien/das-traumschiff-104/bangkok-112")
            .await
            .unwrap();
        assert_eq!(r.items.len(), 1);
        let r = zdf
            .resolve_url("https://www.zdf.de/serien/das-traumschiff-104?staffel=1")
            .await
            .unwrap();
        for it in &r.items {
            eprintln!(
                "{}",
                oerr_core::filename::file_name(it, &Default::default(), "mp4")
            );
        }
        assert!(!r.items.is_empty());
    }

    #[tokio::test]
    async fn resolve_user_example_season_1() {
        let (zdf, _) = zdf();
        let r = zdf
            .resolve_url("https://www.zdf.de/serien/das-traumschiff-104?staffel=1")
            .await
            .unwrap();
        assert!(!r.items.is_empty());
        assert!(r.items.iter().all(|i| i.episode.season == Some(1)));
        assert!(r.items.iter().all(|i| i.meta.image_url.is_some()));
        for it in &r.items {
            let name = oerr_core::filename::file_name(it, &Default::default(), "mp4");
            assert!(name.starts_with("S01E"), "{name}");
        }
    }
}

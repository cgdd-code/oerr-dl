//! 3sat-Provider: Suche, Einzelvideos und Reihen über die ältere Document-API des ZDF.
//! Token, Streams (PTMD) und Aufbau der Treffer teilt er sich mit `zdf.rs`. Details: `docs/providers.md`.

use std::sync::{Arc, LazyLock};

use async_trait::async_trait;
use oerr_core::{MediaItem, Provider};
use regex::Regex;
use serde_json::Value;
use url::Url;

use crate::http::HttpClient;
use crate::util::{JsonExt, filter_relevant};
use crate::zdf::{Api, Site, ZdfToken, document_to_video};
use crate::{CollectionLink, MediaProvider, ProviderError, Resolved, Result, SearchPage};

const API: &str = "https://api.3sat.de";
const PAGE_SIZE: usize = 24;
/// So viele der neuesten Folgen einer Reihe werden geladen; „Kulturzeit“ hat über 1500, und jede
/// braucht eine eigene Anfrage nach den Streams.
const MAX_EPISODES: usize = 96;
const TARGET: &str = "http://zdf.de/rels/target";

static SITE: Site = Site {
    provider: Provider::Dreisat,
    api: API,
    token_page: "https://www.3sat.de/suche",
    extract_token,
    headers: &[("Accept", "application/vnd.de.zdf.v1.0+json")],
};

static TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"apiToken["']?\s*:\s*["'](\w+)["']"#).unwrap());

fn extract_token(html: &str) -> Option<ZdfToken> {
    Some(ZdfToken {
        value: TOKEN.captures(html)?[1].to_string(),
        expires_at: None,
    })
}

/// Art einer 3sat-URL.
#[derive(Debug, PartialEq, Eq)]
enum Target {
    /// `…/<reihe>/<sendung>.html`
    Video(String),
    /// `/<rubrik>/<reihe>` als Pfad der Inhaltsstruktur.
    Series(String),
}

fn classify_url(url: &str) -> Option<Target> {
    let u = Url::parse(url.trim()).ok()?;
    let segments: Vec<&str> = u.path_segments()?.filter(|s| !s.is_empty()).collect();
    if let Some(id) = segments.last()?.strip_suffix(".html") {
        return Some(Target::Video(id.to_string()));
    }
    Some(Target::Series(format!("/zdf/{}", segments.join("/"))))
}

/// 3sat-Mediathek.
pub struct Dreisat {
    api: Api,
}

impl Dreisat {
    pub fn new(http: Arc<dyn HttpClient>) -> Self {
        Dreisat {
            api: Api::new(http, &SITE),
        }
    }

    /// Eine Seite der Suche: Dokumente, Gesamtzahl und ob weitere folgen.
    async fn documents(
        &self,
        params: &[(&str, &str)],
        page: u32,
    ) -> Result<(Vec<Value>, u64, bool)> {
        let mut url = Url::parse(&format!("{API}/search/documents")).expect("feste URL");
        url.query_pairs_mut()
            .extend_pairs(params)
            .append_pair("hasVideo", "true")
            .append_pair("limit", &PAGE_SIZE.to_string())
            .append_pair("page", &page.to_string());
        let root = self.api.get(url.as_str()).await?;
        let docs = root
            .arr_at("http://zdf.de/rels/search/results")
            .iter()
            .filter_map(|r| r.get(TARGET).cloned())
            .collect();
        let total = root.u64_at("totalResultsCount").unwrap_or(0);
        Ok((docs, total, root.str_at("next").is_some()))
    }

    async fn items(&self, docs: Vec<Value>) -> Result<Vec<MediaItem>> {
        let videos: Vec<Value> = docs
            .iter()
            .filter_map(|d| document_to_video(d, d.str_at("id")?))
            .collect();
        self.api.items(videos, None).await
    }
}

/// Titel der Reihe, zu der ein Dokument gehört.
fn brand(doc: &Value) -> Option<&str> {
    doc.get("http://zdf.de/rels/brand")?.str_at("title")
}

#[async_trait]
impl MediaProvider for Dreisat {
    fn provider(&self) -> Provider {
        Provider::Dreisat
    }

    fn handles_url(&self, url: &str) -> bool {
        Url::parse(url).is_ok_and(|u| {
            u.host_str()
                .is_some_and(|h| h == "3sat.de" || h.ends_with(".3sat.de"))
        })
    }

    async fn search(&self, query: &str, page: Option<&str>) -> Result<SearchPage> {
        let page: u32 = page.and_then(|p| p.parse().ok()).unwrap_or(1);
        let (docs, total, more) = self.documents(&[("q", query)], page).await?;
        let collections = docs
            .iter()
            .filter(|d| d.str_at("contentType") == Some("brand"))
            .filter_map(|d| {
                Some(CollectionLink {
                    provider: Provider::Dreisat,
                    title: brand(d).or(d.str_at("teaserHeadline"))?.to_string(),
                    url: d.str_at("http://zdf.de/rels/sharing-url")?.to_string(),
                    rank: 0,
                })
            })
            .collect();
        let items = filter_relevant(self.items(docs).await?, query, |it| {
            format!(
                "{} {} {} {}",
                it.topic, it.title, it.description, it.page_url
            )
        });
        Ok(SearchPage {
            items,
            next_page: more.then(|| (page + 1).to_string()),
            total: Some(total),
            collections,
            series: vec![],
        })
    }

    async fn refresh(&self, item: &MediaItem) -> Result<MediaItem> {
        let id = item.id.trim_start_matches("3sat:");
        let url = format!("{API}/content/documents/{id}.json");
        let doc = match self.api.get(&url).await {
            Err(ProviderError::Http(e)) if e.is_unavailable() => {
                return Err(ProviderError::NotFound);
            }
            doc => doc?,
        };
        let video = document_to_video(&doc, id).ok_or(ProviderError::NotFound)?;
        self.api.refresh_item(&video).await
    }

    async fn resolve_url(&self, url: &str) -> Result<Resolved> {
        match classify_url(url).ok_or_else(|| ProviderError::UnsupportedUrl(url.into()))? {
            Target::Video(id) => {
                let doc = self
                    .api
                    .get(&format!("{API}/content/documents/{id}.json"))
                    .await?;
                let video = document_to_video(&doc, &id).ok_or(ProviderError::NotFound)?;
                let item = self.api.video_to_item(video, None).await?;
                let item = item.ok_or(ProviderError::NotFound)?;
                Ok(Resolved {
                    title: item.title.clone(),
                    items: vec![item],
                    seasons: vec![],
                })
            }
            Target::Series(path) => {
                let params = [
                    ("q", "*"),
                    ("paths", path.as_str()),
                    ("contentTypes", "episode"),
                    ("sortBy", "date"),
                    ("sortOrder", "desc"),
                ];
                let mut docs = Vec::new();
                for page in 1.. {
                    let (found, _, more) = self.documents(&params, page).await?;
                    let empty = found.is_empty();
                    docs.extend(found);
                    if empty || !more || docs.len() >= MAX_EPISODES {
                        break;
                    }
                }
                let title = docs.first().and_then(brand).unwrap_or("3sat").to_string();
                let items = self.items(docs).await?;
                if items.is_empty() {
                    return Err(ProviderError::NotFound);
                }
                Ok(Resolved {
                    title,
                    items,
                    seasons: vec![],
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::FixtureClient;
    use oerr_core::{Quality, StreamFormat};

    const SERIES: &str = "https://www.3sat.de/gesellschaft/streets-of-berlin";
    const VIDEO: &str = "https://www.3sat.de/gesellschaft/streets-of-berlin/streets-of-berlin-chausseestrasse-100.html";

    fn fixtures() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/dreisat")
    }

    fn dreisat() -> Dreisat {
        Dreisat::new(Arc::new(FixtureClient::open(fixtures())))
    }

    #[test]
    fn token_and_urls() {
        assert_eq!(extract_token("x apiToken: 'ab12',").unwrap().value, "ab12");
        assert!(extract_token("<html>").is_none());
        assert_eq!(
            classify_url(VIDEO),
            Some(Target::Video(
                "streets-of-berlin-chausseestrasse-100".into()
            ))
        );
        assert_eq!(
            classify_url(SERIES),
            Some(Target::Series("/zdf/gesellschaft/streets-of-berlin".into()))
        );
        assert_eq!(classify_url("https://www.3sat.de/"), None);
    }

    #[tokio::test]
    async fn search_from_fixtures() {
        let page = dreisat().search("streets of berlin", None).await.unwrap();
        assert!(page.items.len() >= 4, "{} Treffer", page.items.len());
        assert_eq!(page.collections[0].url, SERIES);
        let it = page
            .items
            .iter()
            .find(|i| i.title.contains("Chausseestraße"))
            .unwrap();
        assert_eq!(
            (it.sender.as_str(), it.provider),
            ("3sat", Provider::Dreisat)
        );
        assert_eq!(it.topic, "Streets of Berlin");
        assert_eq!(it.id, "3sat:streets-of-berlin-chausseestrasse-100");
        assert_eq!(it.page_url, VIDEO);
        assert!(it.duration_secs.is_some() && it.meta.image_url.is_some());
        assert!(it.available_until.is_some() && it.broadcast.is_some());
        assert!(!it.description.is_empty());
        let mp4 = |q| {
            let mut all = it.variants.iter();
            all.any(|v| v.format == StreamFormat::Mp4 && v.quality == q && v.height.is_some())
        };
        assert!(mp4(Quality::Fhd) && mp4(Quality::Hd) && mp4(Quality::Normal));
    }

    #[tokio::test]
    async fn urls_from_fixtures() {
        let one = dreisat().resolve_url(VIDEO).await.unwrap();
        assert_eq!(one.items.len(), 1);
        assert_eq!(one.items[0].topic, "Streets of Berlin");
        assert_eq!(
            dreisat().refresh(&one.items[0]).await.unwrap(),
            one.items[0]
        );
        let all = dreisat().resolve_url(SERIES).await.unwrap();
        assert_eq!(all.title, "Streets of Berlin");
        assert_eq!(all.items.len(), 4);
    }

    /// Live gegen die 3sat-API; zeichnet Fixtures auf, wenn `OERR_RECORD=1` gesetzt ist.
    #[tokio::test]
    #[ignore = "Netzwerk"]
    async fn live_record() {
        use crate::http::{RecordingClient, ReqwestClient};
        let http: Arc<dyn HttpClient> = if std::env::var("OERR_RECORD").is_ok() {
            Arc::new(RecordingClient::new(ReqwestClient::new(), fixtures(), "dreisat").unwrap())
        } else {
            Arc::new(ReqwestClient::new())
        };
        let d = Dreisat::new(http);
        let page = d.search("streets of berlin", None).await.unwrap();
        for it in &page.items {
            let name = oerr_core::filename::file_name(it, &Default::default(), "mp4");
            eprintln!("{name} | {:?}", it.broadcast);
        }
        assert!(!page.items.is_empty());
        assert_eq!(d.resolve_url(VIDEO).await.unwrap().items.len(), 1);
        assert!(!d.resolve_url(SERIES).await.unwrap().items.is_empty());
    }

    /// Verschiedene Suchen samt zweiter Seite und großer Reihe.
    #[tokio::test]
    #[ignore = "Netzwerk"]
    async fn live_search_variety() {
        let d = Dreisat::new(Arc::new(crate::ReqwestClient::new()));
        for q in [
            "James Bond",
            "nano",
            "Universum",
            "Goldfinger",
            "Marisol",
            "Von Asturien nach Zamora",
        ] {
            let p = d.search(q, None).await.unwrap();
            eprintln!(
                "== {q}: {} von {:?}, weiter {:?}",
                p.items.len(),
                p.total,
                p.next_page
            );
            for it in p.items.iter().take(4) {
                let name = oerr_core::filename::file_name(it, &Default::default(), "mp4");
                let kinds: std::collections::BTreeSet<_> = it
                    .variants
                    .iter()
                    .map(|v| format!("{:?}", v.kind))
                    .collect();
                eprintln!(
                    "  {name} | {kinds:?} | {:?}",
                    it.variants.iter().filter_map(|v| v.height).max()
                );
            }
        }
        let second = d.search("nano", Some("2")).await.unwrap();
        assert!(!second.items.is_empty());
        let start = std::time::Instant::now();
        let big = d
            .resolve_url("https://www.3sat.de/kultur/kulturzeit")
            .await
            .unwrap();
        eprintln!(
            "Kulturzeit: {} Folgen in {:?}",
            big.items.len(),
            start.elapsed()
        );
        assert!(big.items.len() > 50);
    }
}

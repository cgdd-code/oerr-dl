//! oerr-providers: Sender-Provider (Suche, URL-Resolver) für ARD, ZDF, ARTE u. a.
//!
//! Architektur adaptiert aus MediathekView 15.0.0
//! `src/main/kotlin/mediathek/gui/tabs/tab_online_search/OnlineSearchModels.kt` (GPL-3.0):
//! ein Provider je Sender mit paginierter Suche und URL-Auflösung – erweitert um Serien-/Staffel-
//! Expansion und strukturierte Folgeninformationen.

pub mod ard;
pub mod arte;
pub mod dreisat;
pub mod dw;
pub mod http;
pub mod polite;
pub mod registry;
pub mod srf;
mod util;
pub mod zdf;

use async_trait::async_trait;
use oerr_core::{MediaItem, Provider};
use serde::{Deserialize, Serialize};

pub use http::{FixtureClient, HttpClient, HttpError, RecordingClient, ReqwestClient};
pub use registry::Registry;

/// Eine Seite Suchergebnisse.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub items: Vec<MediaItem>,
    /// Token für die nächste Seite (`None` = letzte Seite).
    pub next_page: Option<String>,
    pub total: Option<u64>,
    /// Gefundene Serien/Sammlungen, die per [`MediaProvider::resolve_url`] geöffnet werden können.
    #[serde(default)]
    pub collections: Vec<CollectionLink>,
    /// Serien der Treffer, deren Staffeln sich gezielt vollständig laden lassen.
    #[serde(default)]
    pub series: Vec<SeriesLink>,
}

/// Serie mit bekannten Staffeln; `title` entspricht [`MediaItem::topic`] ihrer Folgen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesLink {
    pub provider: Provider,
    pub title: String,
    pub url: String,
    pub seasons: Vec<u32>,
}

impl SeriesLink {
    /// Seiten-URL einer Staffel für [`MediaProvider::resolve_url`].
    pub fn season_url(&self, season: u32) -> String {
        match self.provider {
            Provider::Ard => format!("{}/staffel-{season}", self.url),
            Provider::Srf => format!("{}&staffel={season}", self.url),
            _ => format!("{}?staffel={season}", self.url),
        }
    }
}

/// Verweis auf eine Serie/Sammlung in Suchergebnissen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionLink {
    pub provider: Provider,
    pub title: String,
    pub url: String,
    /// Wie gut der Titel zum Suchbegriff passt (0 = am besten), gesetzt von [`Registry::search`].
    pub rank: u8,
}

/// Eine Staffel, die zu einer aufgelösten Serien-URL gehört.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonInfo {
    pub number: u32,
    pub title: String,
    pub episode_count: u32,
}

/// Ergebnis einer URL-Auflösung.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolved {
    /// Titel der Seite (Serie, Sammlung oder Sendung).
    pub title: String,
    pub items: Vec<MediaItem>,
    /// Alle Staffeln der Serie (auch nicht geladene), leer bei Einzelvideos.
    pub seasons: Vec<SeasonInfo>,
}

/// Fehler eines Providers.
#[derive(Debug, Clone, thiserror::Error)]
pub enum ProviderError {
    #[error(transparent)]
    Http(HttpError),
    #[error("Antwort nicht lesbar: {0}")]
    Parse(String),
    #[error("API-Token nicht gefunden")]
    TokenNotFound,
    #[error("URL wird nicht unterstützt: {0}")]
    UnsupportedUrl(String),
    #[error("kein Video gefunden")]
    NotFound,
    /// Der Sender lässt vorübergehend keine Anfragen zu.
    #[error("nimmt gerade keine Anfragen an, bitte in einigen Minuten erneut versuchen")]
    Busy,
}

impl From<HttpError> for ProviderError {
    fn from(e: HttpError) -> Self {
        if e.is_rate_limit() {
            ProviderError::Busy
        } else {
            ProviderError::Http(e)
        }
    }
}

impl From<serde_json::Error> for ProviderError {
    fn from(e: serde_json::Error) -> Self {
        ProviderError::Parse(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, ProviderError>;

/// Gemeinsames Interface aller Sender.
#[async_trait]
pub trait MediaProvider: Send + Sync {
    fn provider(&self) -> Provider;

    /// `true`, wenn der Provider diese Seiten-URL auflösen kann.
    fn handles_url(&self, url: &str) -> bool;

    /// Volltextsuche; `page` ist das `next_page`-Token der vorherigen Seite.
    async fn search(&self, query: &str, page: Option<&str>) -> Result<SearchPage>;

    /// Löst eine Mediathek-Seiten-URL in einzelne Sendungen/Folgen auf.
    async fn resolve_url(&self, url: &str) -> Result<Resolved>;

    /// Holt eine schon bekannte Sendung neu: aktuelle Stream-Adressen und Sperren. Netzfehler
    /// müssen erkennbar bleiben, [`ProviderError::NotFound`] heißt „gibt es nicht mehr“.
    async fn refresh(&self, item: &MediaItem) -> Result<MediaItem> {
        let found = self.resolve_url(&item.page_url).await?;
        found
            .items
            .into_iter()
            .find(|i| i.id == item.id)
            .ok_or(ProviderError::NotFound)
    }
}

#[cfg(test)]
pub(crate) mod tests_support {
    use oerr_core::{EpisodeInfo, MediaItem, Provider};

    pub fn empty_item() -> MediaItem {
        MediaItem {
            id: "x".into(),
            provider: Provider::Ard,
            sender: "ARD".into(),
            topic: String::new(),
            title: "x".into(),
            episode_title: None,
            is_series: false,
            episode: EpisodeInfo::default(),
            description: String::new(),
            page_url: String::new(),
            broadcast: None,
            duration_secs: None,
            available_until: None,
            variants: vec![],
            subtitles: vec![],
            is_trailer: false,
            meta: Default::default(),
            restriction: None,
        }
    }
}

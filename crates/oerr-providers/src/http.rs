//! HTTP-Abstraktion für Provider: echter Client (reqwest), Fixture-Wiedergabe für Tests und
//! Aufzeichnung neuer Fixtures.
//!
//! Fehlerklassen adaptiert aus MediathekView 15.0.0:
//! `src/main/kotlin/mediathek/gui/tabs/tab_online_search/OnlineSearchHttpClient.kt` (GPL-3.0).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;

/// User-Agent aller Anfragen (bewusst identifizierbar, kein Browser-Fake).
pub const USER_AGENT: &str = concat!(
    "Mozilla/5.0 (compatible; oerr-dl/",
    env!("CARGO_PKG_VERSION"),
    "; +https://github.com/cgdd-code/oerr-dl)"
);

/// Fehler einer HTTP-Anfrage.
#[derive(Debug, Clone, thiserror::Error)]
pub enum HttpError {
    #[error("HTTP {status} für {url}")]
    Status {
        status: u16,
        url: String,
        retry_after: Option<Duration>,
    },
    #[error("Netzwerkfehler für {url}: {message}")]
    Network { url: String, message: String },
    #[error("keine Fixture für {0}")]
    MissingFixture(String),
}

impl HttpError {
    pub fn status(&self) -> Option<u16> {
        match self {
            HttpError::Status { status, .. } => Some(*status),
            _ => None,
        }
    }
    /// 401/403 – Token abgelaufen oder ungültig.
    pub fn is_authorization_failure(&self) -> bool {
        matches!(self.status(), Some(401 | 403))
    }
    /// 429 – zu viele Anfragen.
    pub fn is_rate_limit(&self) -> bool {
        self.status() == Some(429)
    }
    /// 404/410 – Inhalt nicht (mehr) verfügbar.
    pub fn is_unavailable(&self) -> bool {
        matches!(self.status(), Some(404 | 410))
    }
    pub fn retry_after(&self) -> Option<Duration> {
        match self {
            HttpError::Status { retry_after, .. } => *retry_after,
            _ => None,
        }
    }
}

/// Minimales GET-Interface, damit Provider gegen Fixtures testbar sind.
#[async_trait]
pub trait HttpClient: Send + Sync {
    async fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<String, HttpError>;
}

/// Produktiver Client auf Basis von reqwest (rustls, gzip/brotli).
#[derive(Clone)]
pub struct ReqwestClient {
    inner: reqwest::Client,
}

impl ReqwestClient {
    pub fn new() -> Self {
        let inner = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(60))
            .build()
            .expect("HTTP-Client konfigurierbar");
        ReqwestClient { inner }
    }

    pub fn inner(&self) -> &reqwest::Client {
        &self.inner
    }
}

impl Default for ReqwestClient {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl HttpClient for ReqwestClient {
    async fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<String, HttpError> {
        let mut req = self.inner.get(url);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let network = |e: reqwest::Error| HttpError::Network {
            url: url.to_string(),
            message: e.to_string(),
        };
        let resp = req.send().await.map_err(network)?;
        let status = resp.status();
        if !status.is_success() {
            let retry_after = resp
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<u64>().ok())
                .map(Duration::from_secs);
            return Err(HttpError::Status {
                status: status.as_u16(),
                url: url.to_string(),
                retry_after,
            });
        }
        resp.text().await.map_err(network)
    }
}

/// Inhalt einer Fixture-Datei `index.json`: URL → Dateiname oder HTTP-Status.
type FixtureIndex = BTreeMap<String, FixtureEntry>;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
enum FixtureEntry {
    File(String),
    Status { status: u16 },
}

/// Spielt aufgezeichnete Antworten aus einem Fixture-Verzeichnis ab (kein Netzwerk).
pub struct FixtureClient {
    dir: PathBuf,
    index: FixtureIndex,
    calls: Mutex<Vec<String>>,
}

impl FixtureClient {
    pub fn open(dir: impl AsRef<Path>) -> Self {
        let dir = dir.as_ref().to_path_buf();
        let index = std::fs::read_to_string(dir.join("index.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        FixtureClient {
            dir,
            index,
            calls: Mutex::new(Vec::new()),
        }
    }

    /// Bisher abgefragte URLs (für Assertions in Tests).
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl HttpClient for FixtureClient {
    async fn get(&self, url: &str, _headers: &[(&str, &str)]) -> Result<String, HttpError> {
        self.calls.lock().unwrap().push(url.to_string());
        match self.index.get(url) {
            Some(FixtureEntry::File(name)) => std::fs::read_to_string(self.dir.join(name))
                .map_err(|_| HttpError::MissingFixture(url.to_string())),
            Some(FixtureEntry::Status { status }) => Err(HttpError::Status {
                status: *status,
                url: url.to_string(),
                retry_after: None,
            }),
            None => Err(HttpError::MissingFixture(url.to_string())),
        }
    }
}

/// Leitet an einen echten Client weiter und speichert jede Antwort als Fixture
/// (idempotent: vorhandene Einträge werden überschrieben, `index.json` wird fortgeschrieben).
pub struct RecordingClient<C> {
    inner: C,
    dir: PathBuf,
    prefix: String,
    index: Mutex<FixtureIndex>,
}

impl<C: HttpClient> RecordingClient<C> {
    pub fn new(inner: C, dir: impl AsRef<Path>, prefix: &str) -> std::io::Result<Self> {
        let dir = dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&dir)?;
        let index = std::fs::read_to_string(dir.join("index.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Ok(RecordingClient {
            inner,
            dir,
            prefix: prefix.to_string(),
            index: Mutex::new(index),
        })
    }

    fn save(&self, url: &str, entry: FixtureEntry, body: Option<&str>) {
        let mut index = self.index.lock().unwrap();
        let entry = match (entry, body) {
            (FixtureEntry::File(_), Some(body)) => {
                let name = match index.get(url) {
                    Some(FixtureEntry::File(existing)) => existing.clone(),
                    _ => {
                        let ext = if body.trim_start().starts_with(['{', '[']) {
                            "json"
                        } else {
                            "html"
                        };
                        (index.len() + 1..)
                            .map(|n| format!("{}-{n:03}.{ext}", self.prefix))
                            .find(|name| !self.dir.join(name).exists())
                            .expect("freier Name")
                    }
                };
                let _ = std::fs::write(self.dir.join(&name), body);
                FixtureEntry::File(name)
            }
            (e, _) => e,
        };
        index.insert(url.to_string(), entry);
        if let Ok(json) = serde_json::to_string_pretty(&*index) {
            let _ = std::fs::write(self.dir.join("index.json"), json + "\n");
        }
    }
}

#[async_trait]
impl<C: HttpClient> HttpClient for RecordingClient<C> {
    async fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<String, HttpError> {
        match self.inner.get(url, headers).await {
            Ok(body) => {
                self.save(url, FixtureEntry::File(String::new()), Some(&body));
                Ok(body)
            }
            Err(e) => {
                if let Some(status) = e.status() {
                    self.save(url, FixtureEntry::Status { status }, None);
                }
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_classes() {
        let e = |status| HttpError::Status {
            status,
            url: "u".into(),
            retry_after: None,
        };
        assert!(e(401).is_authorization_failure());
        assert!(e(403).is_authorization_failure());
        assert!(e(429).is_rate_limit());
        assert!(e(404).is_unavailable());
        assert!(e(410).is_unavailable());
        assert!(!e(500).is_unavailable());
    }

    #[tokio::test]
    async fn fixture_client_replays_and_records_calls() {
        let dir = std::env::temp_dir().join(format!("oerr-fixture-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.json"), "{\"ok\":true}").unwrap();
        std::fs::write(
            dir.join("index.json"),
            r#"{"https://x/a":"a.json","https://x/gone":{"status":404}}"#,
        )
        .unwrap();
        let c = FixtureClient::open(&dir);
        assert_eq!(c.get("https://x/a", &[]).await.unwrap(), "{\"ok\":true}");
        assert!(
            c.get("https://x/gone", &[])
                .await
                .unwrap_err()
                .is_unavailable()
        );
        assert!(matches!(
            c.get("https://x/none", &[]).await,
            Err(HttpError::MissingFixture(_))
        ));
        assert_eq!(c.calls().len(), 3);
        let _ = std::fs::remove_dir_all(dir);
    }
}

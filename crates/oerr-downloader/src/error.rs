//! Fehler beim Herunterladen.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail", rename_all = "camelCase")]
pub enum DownloadError {
    #[error("Server antwortet mit HTTP {0}")]
    Http(u16),
    #[error("Netzwerkfehler: {0}")]
    Network(String),
    #[error("Dateifehler: {0}")]
    Io(String),
    #[error("abgebrochen")]
    Cancelled,
    #[error("ffmpeg nicht gefunden – für HLS-Streams (z. B. ARTE) erforderlich")]
    FfmpegMissing,
    #[error("ffmpeg-Fehler: {0}")]
    Ffmpeg(String),
    #[error("Umcodieren fehlgeschlagen: {0}")]
    Convert(String),
    #[error("Playlist ungültig: {0}")]
    Playlist(String),
    /// Antwort ist kein (vollständiges) Video, z. B. eine Webseite oder ein HLS-Stream mit Lücken.
    #[error("Unbrauchbare Antwort: {0}")]
    Content(String),
    #[error("zu wenig Speicherplatz")]
    Space { needed: u64, free: u64 },
    #[error("yt-dlp ist nicht eingerichtet")]
    YtdlpMissing,
    #[error("nicht mehr in der Mediathek")]
    Gone,
    #[error("am Standort nicht abrufbar")]
    Region,
    /// Jugendschutz; nächster Versuch zur Unixzeit `until` in ms. Kein Fehler im eigentlichen Sinn.
    #[error("gesperrt (FSK {age})")]
    Blocked { age: u32, until: u64 },
}

/// Umgang mit einem Fehler ohne Zutun des Nutzers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retry {
    /// Nur der Nutzer kann helfen.
    Never,
    /// Liegt vermutlich an diesem Eintrag: wenige Versuche mit großem Abstand.
    Few,
    /// Liegt an der Umgebung (Netz, Server, Datenträger): weiter versuchen, bis es klappt.
    Always,
}

impl DownloadError {
    pub fn retry(&self) -> Retry {
        match self {
            DownloadError::FfmpegMissing
            | DownloadError::YtdlpMissing
            | DownloadError::Cancelled => Retry::Never,
            DownloadError::Network(_)
            | DownloadError::Io(_)
            | DownloadError::Space { .. }
            | DownloadError::Blocked { .. } => Retry::Always,
            DownloadError::Http(s) if *s == 408 || *s == 429 || *s >= 500 => Retry::Always,
            _ => Retry::Few,
        }
    }

    /// Inhalt nicht (mehr) verfügbar oder gesperrt → Stream-URL neu holen (`Refresher`).
    pub fn is_gone(&self) -> bool {
        matches!(self, DownloadError::Http(403 | 404 | 410))
    }
}

impl From<std::io::Error> for DownloadError {
    fn from(e: std::io::Error) -> Self {
        DownloadError::Io(e.to_string())
    }
}

impl From<reqwest::Error> for DownloadError {
    fn from(e: reqwest::Error) -> Self {
        match e.status() {
            Some(s) => DownloadError::Http(s.as_u16()),
            None => DownloadError::Network(e.to_string()),
        }
    }
}

pub type Result<T> = std::result::Result<T, DownloadError>;

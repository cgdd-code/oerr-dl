//! oerr-downloader: Download-Warteschlange, HTTP-Download mit Resume, HLS + ffmpeg-Remux.

pub mod convert;
pub mod error;
pub mod ffmpeg;
pub mod hls;
pub mod http;
pub mod limit;
pub mod place;
pub mod probe;
pub mod progress;
pub mod queue;
#[cfg(test)]
mod robustness;
pub mod schedule;
mod segments;
pub mod subtitles;
pub mod ytdlp;

pub use error::{DownloadError, Result};
pub use progress::Progress;
pub use queue::{
    DownloadManager, Job, JobId, JobSpec, JobState, JobStore, QueueConfig, QueueEvent, Refresher,
};

/// HTTP-Client für Downloads (kein Gesamt-Timeout, da Videos lange laden).
pub fn default_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!(
            "Mozilla/5.0 (compatible; oerr-dl/",
            env!("CARGO_PKG_VERSION"),
            ")"
        ))
        .connect_timeout(std::time::Duration::from_secs(20))
        .read_timeout(std::time::Duration::from_secs(60))
        .build()
        .expect("HTTP-Client konfigurierbar")
}

//! Protokolldateien, damit sich nach einer Nacht nachvollziehen lässt, was geschah.

use std::path::Path;
use std::sync::Mutex;

use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::prelude::*;
use tracing_subscriber::{EnvFilter, fmt};

/// Eine Datei je Tag, die älteste wird gelöscht.
const KEEP_DAYS: usize = 7;

/// Schreibt Meldungen auf die Konsole und, wenn der Ordner beschreibbar ist, in Dateien.
pub fn init(dir: Option<&Path>) {
    let file = dir.and_then(|dir| {
        RollingFileAppender::builder()
            .rotation(Rotation::DAILY)
            .filename_prefix("oerr-dl")
            .filename_suffix("log")
            .max_log_files(KEEP_DAYS)
            .build(dir)
            .ok()
    });
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,oerr=debug"));
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer())
        .with(file.map(|f| fmt::layer().with_ansi(false).with_writer(Mutex::new(f))))
        .try_init();
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("Absturz: {info}");
        default(info);
    }));
}

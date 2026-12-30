//! Tauri-Commands (Aufrufe aus der UI). Fehler werden als lesbarer Text zurückgegeben.

#[cfg(test)]
mod contract;
pub mod enqueue;
pub mod history;
pub mod queue;
pub mod results;
pub mod search;
pub mod settings;
#[cfg(test)]
pub(crate) mod tests;

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};

use oerr_core::availability::{self, CheckedVariant, Choice, Overview, VariantStatus};
use oerr_core::dedupe::{self, Merged};
use oerr_core::filename::{self, FolderChoice, NamingOptions};
use oerr_core::filter::{self, Facets, Filter, SeriesGroup};
use oerr_core::sort::{self, Sort};
use oerr_core::{HlsMode, MediaItem, Provider, Quality, StreamFormat, Variant, VariantKind, youth};
use oerr_downloader::convert::{self, ConvertSpec, Method, MethodInfo};
use oerr_downloader::place::path_key;
use oerr_downloader::queue::version_key;
use oerr_downloader::{Job, JobId, JobSpec, QueueConfig, probe, subtitles};
use oerr_providers::polite::{self, Slowdown};
use oerr_providers::registry::ProviderSearch;
use oerr_providers::{CollectionLink, ProviderError, SeasonInfo};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, State};

use crate::state::{
    AppSettings, AppState, MAX_SERIES_AT_ONCE, SETTINGS_KEY, SeasonStatus, remember_running,
};

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Serialize)]
pub struct License {
    title: &'static str,
    text: String,
}

/// Lizenztexte der App und aller mitgelieferten Bestandteile.
#[tauri::command]
pub fn licenses(app: tauri::AppHandle) -> Vec<License> {
    use tauri::Manager;
    let fixed = [
        ("oerr-dl (GPL 3.0)", include_str!("../../../LICENSE")),
        ("Hinweise", include_str!("../../../NOTICE")),
        (
            "Bibliotheken",
            include_str!("../../../THIRD-PARTY-LICENSES"),
        ),
    ];
    let mut list: Vec<License> = fixed
        .map(|(title, text)| License {
            title,
            text: text.to_string(),
        })
        .into();
    // Liegt nur in den fertigen Paketen bei, zusammen mit ffmpeg.
    let dir = app.path().resource_dir().ok();
    if let Some(text) = dir.and_then(|d| std::fs::read_to_string(d.join("ffmpeg-LICENSE.txt")).ok())
    {
        list.push(License {
            title: "ffmpeg",
            text,
        });
    }
    list
}

#[tauri::command]
pub fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Meldungen vom Programmstart, z. B. über wiederhergestellte Daten.
#[tauri::command]
pub fn start_notices(state: State<'_, AppState>) -> Vec<String> {
    state.notices.clone()
}

/// Öffnet den Ordner mit den Protokolldateien.
#[tauri::command]
pub fn show_logs(app: tauri::AppHandle) -> CmdResult<()> {
    use tauri::Manager;
    use tauri_plugin_opener::OpenerExt;
    let dir = app.path().app_log_dir().map_err(err)?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(err)
}

/// Zeigt eine Datei im Finder/Explorer (bzw. öffnet den Ordner).
#[tauri::command]
pub fn reveal(app: tauri::AppHandle, path: String) -> CmdResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let p = Path::new(&path);
    if p.exists() {
        app.opener().reveal_item_in_dir(p).map_err(err)
    } else {
        let dir = p
            .parent()
            .filter(|d| d.exists())
            .ok_or("Datei nicht gefunden")?;
        app.opener()
            .open_path(dir.to_string_lossy(), None::<&str>)
            .map_err(err)
    }
}

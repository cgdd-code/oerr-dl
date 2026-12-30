//! Einstellungen und yt-dlp.

use super::*;
use tauri_plugin_autostart::ManagerExt;

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.settings()
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: AppSettings) -> CmdResult<AppSettings> {
    let mut settings = settings;
    settings.queue = QueueConfig {
        max_parallel: settings
            .queue
            .max_parallel
            .clamp(1, oerr_downloader::queue::MAX_PARALLEL_LIMIT),
        ..settings.queue
    };
    state.manager.set_config(settings.queue.clone());
    state
        .store
        .set_setting(SETTINGS_KEY, &settings)
        .map_err(err)?;
    *state.settings.lock().map_err(err)? = settings.clone();
    Ok(settings)
}

/// Startet das Programm nach dem Anmelden von selbst? Maßgeblich ist der Eintrag im System.
#[tauri::command(async)]
pub fn autostart(app: tauri::AppHandle) -> CmdResult<bool> {
    app.autolaunch().is_enabled().map_err(err)
}

#[tauri::command(async)]
pub fn set_autostart(app: tauri::AppHandle, on: bool) -> CmdResult<()> {
    let auto = app.autolaunch();
    if !on {
        return auto.disable().map_err(err);
    }
    let exe = std::env::current_exe().map_err(err)?;
    if is_temporary(&exe) {
        return Err(
            "Autostart geht erst, wenn das Programm im Ordner „Programme“ liegt und von dort \
             gestartet wurde."
                .into(),
        );
    }
    auto.enable().map_err(err)
}

/// Von einem Datenträger (DMG) gestartet oder von macOS wegen der Herkunft an einen Zufallsort
/// gelegt; diesen Pfad gibt es nach dem nächsten Anmelden nicht mehr.
pub fn is_temporary(exe: &Path) -> bool {
    let exe = exe.to_string_lossy();
    cfg!(target_os = "macos")
        && (exe.starts_with("/Volumes/") || exe.contains("/AppTranslocation/"))
}

/// Freier Platz im Download-Ordner in Bytes.
#[tauri::command(async)]
pub fn free_space(state: State<'_, AppState>) -> Option<u64> {
    oerr_downloader::limit::free_space(&state.settings().download_dir)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YtdlpStatus {
    pub installed: Option<String>,
    /// Neuere veröffentlichte Version.
    pub update: Option<String>,
}

/// Eingerichtetes yt-dlp; mit `check` wird nach einer neueren Version gesehen. Ohne Netz gilt die
/// vorhandene weiter.
#[tauri::command]
pub async fn ytdlp_status(state: State<'_, AppState>, check: bool) -> CmdResult<YtdlpStatus> {
    let update = match check {
        true => state.ytdlp.update().await.map_err(err)?,
        false => None,
    };
    Ok(YtdlpStatus {
        installed: state.ytdlp.installed(),
        update,
    })
}

/// Richtet yt-dlp ein oder aktualisiert es.
#[tauri::command]
pub async fn ytdlp_install(state: State<'_, AppState>) -> CmdResult<String> {
    state.ytdlp.install().await.map_err(err)
}

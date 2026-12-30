//! Ansicht und Steuerung der Downloadliste.

use super::*;

/// Umcodier-Verfahren dieses Systems, jeweils mit einem Testbild ausprobiert.
#[tauri::command]
pub async fn encoders(state: State<'_, AppState>, refresh: bool) -> CmdResult<Vec<MethodInfo>> {
    let configured = state.manager.config().ffmpeg;
    let ffmpeg = oerr_downloader::ffmpeg::locate(configured.as_deref());
    let mut cache = state.encoders.lock().await;
    if let Some((path, list)) = cache.as_ref()
        && !refresh
        && *path == ffmpeg
    {
        return Ok(list.clone());
    }
    let list = convert::check_methods(ffmpeg.as_deref()).await;
    *cache = Some((ffmpeg, list.clone()));
    Ok(list)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueView {
    pub jobs: Vec<Job>,
    pub running: bool,
    pub max_parallel: usize,
    pub ffmpeg_found: bool,
    /// Außerhalb des Zeitfensters: dessen nächster Beginn (Unixzeit in ms).
    pub closed_until: Option<u64>,
}

#[tauri::command(async)]
pub fn queue_view(state: State<'_, AppState>) -> QueueView {
    let config = state.manager.config();
    QueueView {
        jobs: state.manager.snapshot(),
        running: state.manager.is_running(),
        max_parallel: config.max_parallel,
        ffmpeg_found: oerr_downloader::ffmpeg::locate(config.ffmpeg.as_deref()).is_some(),
        closed_until: state.manager.closed_until(),
    }
}

/// „Jetzt laden“ trotz Zeitfenster.
#[tauri::command]
pub fn queue_ignore_schedule(state: State<'_, AppState>) {
    state.manager.ignore_schedule();
}

#[tauri::command]
pub fn queue_start(state: State<'_, AppState>) {
    state.manager.start();
    remember_running(&state.store, true);
}

#[tauri::command]
pub fn queue_pause(state: State<'_, AppState>) {
    state.manager.pause_all();
    remember_running(&state.store, false);
}

#[tauri::command]
pub fn set_parallel(state: State<'_, AppState>, max: usize) -> CmdResult<()> {
    state.manager.set_max_parallel(max);
    let mut s = state.settings.lock().map_err(err)?;
    s.queue.max_parallel = state.manager.config().max_parallel;
    state.store.set_setting(SETTINGS_KEY, &*s).map_err(err)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JobAction {
    Pause,
    Resume,
    Cancel,
    Remove,
}

#[tauri::command]
pub fn job_action(state: State<'_, AppState>, ids: Vec<JobId>, action: JobAction) {
    match action {
        JobAction::Pause => state.manager.pause(&ids),
        JobAction::Resume => state.manager.resume(&ids),
        JobAction::Cancel => state.manager.cancel(&ids),
        JobAction::Remove => state.manager.remove(&ids),
    };
}

#[tauri::command]
pub fn job_move(state: State<'_, AppState>, id: JobId, to: usize) -> bool {
    state.manager.move_job(id, to)
}

#[tauri::command]
pub fn queue_clear_finished(state: State<'_, AppState>) -> Vec<JobId> {
    state.manager.clear_finished()
}

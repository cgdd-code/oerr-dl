//! oerr-dl: Tauri-App (Commands, Events, Settings).

mod awake;
mod commands;
mod logging;
mod notify;
mod quit;
mod refresh;
mod state;
mod watch;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use oerr_downloader::ytdlp::Ytdlp;
use oerr_downloader::{DownloadManager, Job, JobId, JobState, Progress, QueueEvent};
use oerr_providers::Registry;
use oerr_store::{Opened, Store};
use tauri::{Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

use refresh::ProviderRefresher;
use state::{AppSettings, AppState, SETTINGS_KEY, continue_queue, remember_running};

/// Merkt einen fertig geladenen Eintrag im Verlauf (schon vor dem Umcodieren; danach ändert sich
/// ggf. der Pfad).
fn record_finished(app: &tauri::AppHandle, store: &Store, job: &Job) {
    if !matches!(job.state, JobState::WaitingConvert | JobState::Completed) {
        return;
    }
    let state = app.try_state::<AppState>();
    let (item, target) = (&job.spec.item, &job.spec.target);
    if state
        .as_ref()
        .is_some_and(|s| s.downloaded().get(&item.id) == Some(target))
    {
        return;
    }
    if let Err(e) = store.record_download(item, &target.to_string_lossy()) {
        tracing::error!("Verlauf nicht gespeichert: {e}");
    }
    if let Some(state) = state {
        state.downloaded().insert(item.id.clone(), target.clone());
    }
}

/// So oft bekommt die Oberfläche Fortschritt gemeldet, für alle Einträge zusammen.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);

/// Gesammelter Fortschritt mehrerer Einträge.
#[derive(serde::Serialize, Clone)]
struct ProgressOf {
    id: JobId,
    progress: Progress,
}

/// Leitet Ereignisse der Warteschlange an die UI weiter und führt den Verlauf.
fn forward_queue_events(app: tauri::AppHandle, manager: &DownloadManager, store: Arc<Store>) {
    let mut rx = manager.subscribe();
    let manager = manager.clone();
    tauri::async_runtime::spawn(async move {
        let mut summary = notify::Summary::default();
        // Nur der jüngste Stand je Eintrag zählt.
        let mut progress: HashMap<JobId, Progress> = HashMap::new();
        let mut tick = tokio::time::interval(PROGRESS_EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let event = tokio::select! {
                event = rx.recv() => event,
                _ = tick.tick(), if !progress.is_empty() => {
                    let list: Vec<ProgressOf> = progress
                        .drain()
                        .map(|(id, progress)| ProgressOf { id, progress })
                        .collect();
                    let _ = app.emit("progress", list);
                    continue;
                }
            };
            match event {
                Ok(QueueEvent::Progress { id, progress: p }) => {
                    progress.insert(id, p);
                }
                Ok(event) => {
                    // Diese Meldungen enthalten neuere Stände als der gesammelte Fortschritt.
                    match &event {
                        QueueEvent::Changed { job } => drop(progress.remove(&job.id)),
                        QueueEvent::Removed { ids } => ids.iter().for_each(|id| {
                            progress.remove(id);
                        }),
                        QueueEvent::Reload => progress.clear(),
                        _ => {}
                    }
                    if let QueueEvent::Changed { job } = &event {
                        record_finished(&app, &store, job);
                        summary.note(job);
                    }
                    let _ = app.emit("queue", &event);
                    summary.tell_if_done(&app);
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    // Verpasste Ereignisse nachholen, statt Einträge zu verlieren.
                    tracing::warn!(
                        "{n} Ereignisse der Warteschlange verpasst, Liste wird neu geladen"
                    );
                    for job in manager.snapshot() {
                        record_finished(&app, &store, &job);
                    }
                    let _ = app.emit("queue", &QueueEvent::Reload);
                }
                Err(_) => break,
            }
        }
    });
}

/// Meldung für eine Datenbank, die beim Start ersetzt werden musste.
fn recovery_notice(opened: &Opened) -> Option<String> {
    let Opened::Recovered { damaged, restored } = opened else {
        return None;
    };
    let file = damaged.display();
    Some(if *restored {
        format!(
            "Die gespeicherten Daten waren beschädigt. Downloadliste, Verlauf und Einstellungen stammen jetzt aus der \
             letzten Sicherung; bitte vor dem Starten prüfen. Die beschädigte Datei liegt unter {file}."
        )
    } else {
        format!(
            "Die gespeicherten Daten waren beschädigt, und es gab keine Sicherung. Downloadliste, Verlauf und \
             Einstellungen sind leer. Die beschädigte Datei liegt unter {file}."
        )
    })
}

/// Ohne Daten kann das Programm nicht arbeiten; statt sich wortlos zu beenden, sagt es warum.
fn show_start_error(app: &tauri::App, error: &str) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("main") {
        window.hide()?;
    }
    let handle = app.handle().clone();
    let data = app.path().app_data_dir().unwrap_or_default();
    app.dialog()
        .message(format!("{error}\n\nDatenordner: {}", data.display()))
        .title("oerr-dl kann nicht starten")
        .kind(MessageDialogKind::Error)
        .show(move |_| handle.exit(1));
    Ok(())
}

fn start(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    logging::init(app.path().app_log_dir().ok().as_deref());
    tracing::info!("oerr-dl {} gestartet", env!("CARGO_PKG_VERSION"));
    #[cfg(target_os = "macos")]
    quit::install_menu(app.handle())?;
    if let Some(window) = app.get_webview_window("main") {
        window.set_title(concat!("oerr-dl ", env!("CARGO_PKG_VERSION")))?;
    }
    let data_dir = app.path().app_data_dir()?;
    let db = data_dir.join("oerr-dl.db");
    let (store, opened) = oerr_store::open_or_recover(&db)?;
    let store = Arc::new(store);
    let mut notices: Vec<String> = recovery_notice(&opened).into_iter().collect();
    if opened == Opened::Intact {
        if let Err(e) = oerr_store::back_up(&store, &db) {
            tracing::error!("Keine Sicherung der Datenbank: {e}");
        }
    } else {
        // Der Stand der Sicherung kann veraltet sein: nicht ungefragt loslegen.
        remember_running(&store, false);
    }

    let (settings, lost) = store.setting_lenient::<AppSettings>(SETTINGS_KEY)?;
    let mut settings = settings.unwrap_or_default();
    if !lost.is_empty() {
        notices.push(format!(
            "Einige Einstellungen waren nicht lesbar und stehen wieder auf dem Standard ({}).",
            lost.join(", ")
        ));
    }
    if settings.download_dir.as_os_str().is_empty() {
        let base = app
            .path()
            .video_dir()
            .or_else(|_| app.path().download_dir())
            .unwrap_or_else(|_| data_dir.clone());
        settings.download_dir = base.join("oerr-dl");
    }

    let manager = DownloadManager::new(
        settings.queue.clone(),
        oerr_downloader::default_client(),
        Some(store.clone() as Arc<dyn oerr_downloader::JobStore>),
    );
    let registry = Arc::new(Registry::with_default_client());
    manager.set_refresher(Arc::new(ProviderRefresher(registry.clone())));
    let ytdlp = Arc::new(Ytdlp::new(
        data_dir.join("yt-dlp"),
        oerr_downloader::default_client(),
    ));
    manager.set_ytdlp(ytdlp.clone());
    let (jobs, unreadable) = store.load_jobs()?;
    if unreadable > 0 {
        notices.push(format!(
                    "{unreadable} Einträge der Downloadliste waren nicht lesbar und fehlen. Sie bleiben gespeichert."
                ));
    }
    manager.restore(jobs);
    continue_queue(&manager, &store);
    tauri::async_runtime::spawn(manager.clone().run());
    awake::while_busy(manager.clone());
    forward_queue_events(app.handle().clone(), &manager, store.clone());

    let mut slowdowns = registry.slowdowns();
    let handle = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        while slowdowns.changed().await.is_ok() {
            let now = slowdowns.borrow_and_update().clone();
            let _ = handle.emit("slowdowns", now);
        }
    });

    let downloaded = store.downloaded_files().unwrap_or_default();
    let watch = watch::load_states(&store);
    app.manage(AppState {
        registry,
        manager,
        store,
        settings: Mutex::new(settings),
        results: Mutex::new(Vec::new()),
        series: Mutex::default(),
        downloaded: Mutex::new(downloaded),
        missing: Default::default(),
        enqueueing: Default::default(),
        client: oerr_downloader::default_client(),
        checks: Mutex::default(),
        ytdlp,
        encoders: Default::default(),
        cancel: Default::default(),
        generation: Default::default(),
        notices,
        watch: Mutex::new(watch),
        watching: Default::default(),
    });
    watch::keep_checking(app.handle().clone());
    after_login(app);
    Ok(())
}

/// Mit diesem Zusatz startet das System das Programm nach dem Anmelden.
const AUTOSTART: &str = "--autostart";

/// Nach dem Anmelden bleibt das Fenster im Hintergrund. Wurde das Programm verschoben, bekommt der
/// Autostart den neuen Ort.
fn after_login(app: &tauri::App) {
    let auto = app.autolaunch();
    let lasting = std::env::current_exe().is_ok_and(|exe| !commands::settings::is_temporary(&exe));
    if !cfg!(debug_assertions)
        && lasting
        && auto.is_enabled().unwrap_or(false)
        && let Err(e) = auto.enable()
    {
        tracing::warn!("Autostart nicht aufgefrischt: {e}");
    }
    let window = app.get_webview_window("main");
    if std::env::args().any(|a| a == AUTOSTART)
        && let Some(window) = window
        && let Err(e) = window.minimize()
    {
        tracing::warn!("Fenster nicht verkleinert: {e}");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Muss zuerst kommen: Ein zweites Programm würde dieselbe Liste noch einmal laden.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg(AUTOSTART)
                .build(),
        )
        .on_window_event(quit::on_window_event)
        .setup(|app| {
            if let Err(e) = start(app) {
                tracing::error!("Start gescheitert: {e}");
                show_start_error(app, &e.to_string())?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_version,
            commands::start_notices,
            commands::show_logs,
            commands::licenses,
            commands::search::search,
            commands::search::search_more,
            commands::search::resolve_url,
            commands::search::cancel_loading,
            commands::search::slowdowns,
            commands::search::load_seasons,
            commands::search::clear_results,
            commands::search::recent,
            commands::search::saved_searches,
            commands::search::save_searches,
            commands::search::watch_status,
            commands::search::watch_check,
            commands::search::watch_read,
            commands::history::history,
            commands::settings::autostart,
            commands::settings::set_autostart,
            commands::settings::free_space,
            commands::results::query_results,
            commands::results::check_files,
            commands::results::preview_file_name,
            commands::enqueue::check_variants,
            commands::enqueue::enqueue,
            commands::enqueue::enqueue_variants,
            commands::enqueue::preview_target,
            commands::queue::encoders,
            commands::queue::queue_view,
            commands::queue::queue_start,
            commands::queue::queue_pause,
            commands::queue::queue_ignore_schedule,
            commands::queue::set_parallel,
            commands::queue::job_action,
            commands::queue::job_move,
            commands::queue::queue_clear_finished,
            commands::settings::get_settings,
            commands::settings::save_settings,
            commands::settings::ytdlp_status,
            commands::settings::ytdlp_install,
            commands::reveal,
            commands::results::forget_download,
        ])
        .run(tauri::generate_context!())
        .expect("Fehler beim Starten von oerr-dl");
}

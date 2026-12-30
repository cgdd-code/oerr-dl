//! Rückfrage, bevor das Programm mitten in der Arbeit beendet wird.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Manager, Runtime, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::state::AppState;

static ASKING: AtomicBool = AtomicBool::new(false);

/// Beendet das Programm; laden oder warten noch Einträge, erst nach Rückfrage.
fn quit<R: Runtime>(app: &AppHandle<R>) {
    if !busy(app) {
        app.exit(0);
        return;
    }
    if ASKING.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    let mut question = app
        .dialog()
        .message(
            "Es laufen noch Downloads oder Umcodierungen, oder welche warten auf ihren Start.\n\n\
             Nach dem nächsten Start geht es weiter. Angefangene Umcodierungen beginnen dann von vorn.",
        )
        .title("oerr-dl beenden?")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Weiterlaufen lassen".into(),
            "Beenden".into(),
        ));
    if let Some(window) = app.get_webview_window("main") {
        question = question.parent(&window);
    }
    question.show(move |stay| {
        ASKING.store(false, Ordering::SeqCst);
        if !stay {
            tracing::info!("Beendet, obwohl noch Einträge offen sind");
            handle.exit(0);
        }
    });
}

fn busy<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.try_state::<AppState>()
        .is_some_and(|s| s.manager.is_busy())
}

/// Fenster schließen beendet das Programm, also auch dort nachfragen.
pub fn on_window_event<R: Runtime>(window: &tauri::Window<R>, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event
        && busy(window.app_handle())
    {
        api.prevent_close();
        quit(window.app_handle());
    }
}

/// Das übliche Menü, nur mit eigenem „Beenden“: Das des Systems (⌘Q) lässt keine Rückfrage zu.
#[cfg(target_os = "macos")]
pub fn install_menu(app: &AppHandle) -> tauri::Result<()> {
    use tauri::Emitter;
    use tauri::menu::{HELP_SUBMENU_ID, Menu, MenuItem};
    const HELP: &str = "anleitung";
    const QUIT: &str = "beenden";
    let menu = Menu::default(app)?;
    if let Some(first) = menu.items()?.first().and_then(|i| i.as_submenu()) {
        if let Some(last) = first.items()?.len().checked_sub(1) {
            first.remove_at(last)?;
        }
        let item = MenuItem::with_id(app, QUIT, "oerr-dl beenden", true, Some("Cmd+Q"))?;
        first.append(&item)?;
    }
    if let Some(help) = menu.get(HELP_SUBMENU_ID) {
        let help = help.as_submenu_unchecked();
        help.set_text("Hilfe")?;
        help.append(&MenuItem::with_id(
            app,
            HELP,
            "Anleitung",
            true,
            None::<&str>,
        )?)?;
    }
    app.set_menu(menu)?;
    app.on_menu_event(|app, event| {
        if event.id() == QUIT {
            quit(app);
        } else if event.id() == HELP {
            // Die Oberfläche öffnet daraufhin die Anleitung.
            let _ = app.emit("help", ());
        }
    });
    Ok(())
}

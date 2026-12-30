//! Systemmitteilung, wenn die Downloadliste abgearbeitet ist.

use std::collections::HashMap;

use oerr_downloader::{Job, JobId, JobState};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::state::AppState;

/// Was seit der letzten Mitteilung fertig wurde (`true`) oder endgültig scheiterte.
#[derive(Default)]
pub struct Summary(HashMap<JobId, bool>);

impl Summary {
    pub fn note(&mut self, job: &Job) {
        match job.state {
            JobState::Completed => self.0.insert(job.id, true),
            JobState::Failed { .. } => self.0.insert(job.id, false),
            // Wird noch einmal versucht.
            _ => self.0.remove(&job.id),
        };
    }

    /// Text der Mitteilung; danach beginnt die Zählung von vorn.
    fn take(&mut self) -> Option<String> {
        let all = std::mem::take(&mut self.0);
        let done = all.values().filter(|ok| **ok).count();
        match (done, all.len() - done) {
            (0, 0) => None,
            (n, 0) => Some(format!("{n} fertig")),
            (n, 1) => Some(format!("{n} fertig, 1 Fehler")),
            (n, m) => Some(format!("{n} fertig, {m} Fehler")),
        }
    }

    /// Meldet sich, sobald nichts mehr läuft oder wartet. Wer gerade ins Fenster sieht oder selbst
    /// pausiert hat, braucht keine Mitteilung.
    pub fn tell_if_done(&mut self, app: &AppHandle) {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        if self.0.is_empty() || state.manager.is_busy() || !state.manager.is_running() {
            return;
        }
        let Some(text) = self.take() else { return };
        tracing::info!("Downloadliste abgearbeitet: {text}");
        if state.settings().notify {
            show(app, "Downloadliste abgearbeitet", &text);
        }
    }
}

/// Zeigt eine Mitteilung des Systems, außer der Nutzer sieht gerade ins Fenster.
pub fn show(app: &AppHandle, title: &str, text: &str) {
    let focused = app
        .get_webview_window("main")
        .is_some_and(|w| w.is_focused().unwrap_or(false));
    if focused {
        return;
    }
    let message = app.notification().builder().title(title).body(text);
    if let Err(e) = message.show() {
        tracing::warn!("Mitteilung nicht angezeigt: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_each_job_once() {
        let mut s = Summary::default();
        assert_eq!(s.take(), None);
        s.0.extend([(1, true), (2, false), (3, true)]);
        // Eintrag 2 klappte im zweiten Anlauf.
        s.0.insert(2, true);
        s.0.insert(4, false);
        assert_eq!(s.take().as_deref(), Some("3 fertig, 1 Fehler"));
        assert_eq!(s.take(), None);
    }
}

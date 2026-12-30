//! Verlauf der fertigen Downloads.

use oerr_store::HistoryEntry;

use super::*;

/// Mehr Einträge zeigt das Fenster nicht auf einmal; weiter kommt man mit der Suche.
const MAX_SHOWN: usize = 500;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRow {
    #[serde(flatten)]
    pub entry: HistoryEntry,
    /// Die Datei liegt nicht mehr am Speicherort.
    pub missing: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryView {
    pub rows: Vec<HistoryRow>,
    /// Alle passenden Einträge, auch nicht gezeigte.
    pub total: usize,
}

/// Verlauf, neueste zuerst. Alle Wörter von `text` müssen in Titel, Sendung, Sender oder Dateiname
/// vorkommen.
#[tauri::command(async)]
pub fn history(state: State<'_, AppState>, text: String) -> CmdResult<HistoryView> {
    find(&state, &text)
}

pub(super) fn find(state: &AppState, text: &str) -> CmdResult<HistoryView> {
    let text = text.to_lowercase();
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut entries = state.store.history().map_err(err)?;
    entries.retain(|e| {
        let name = Path::new(&e.file).file_name().unwrap_or_default();
        let all = format!("{} {} {} {}", e.title, e.topic, e.sender, name.display());
        let all = all.to_lowercase();
        words.iter().all(|w| all.contains(w))
    });
    let total = entries.len();
    entries.truncate(MAX_SHOWN);
    let rows = entries
        .into_iter()
        .map(|entry| HistoryRow {
            missing: !Path::new(&entry.file).exists(),
            entry,
        })
        .collect();
    Ok(HistoryView { rows, total })
}

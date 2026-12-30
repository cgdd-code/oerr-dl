//! Trefferansicht: Filter, Facetten, Gruppen.

use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemView {
    #[serde(flatten)]
    pub item: MediaItem,
    pub file_name: String,
    pub best_quality: Option<Quality>,
    pub downloaded: bool,
    /// Heruntergeladen, aber nicht mehr am Speicherort (verschoben, umbenannt, gelöscht).
    pub file_missing: bool,
    /// Weitere Sender mit derselben Folge (zusammengefasste Doppelte).
    pub also_from: Vec<String>,
    /// Wegen Jugendschutz gesperrt bis (Unixzeit in ms).
    pub blocked_until: Option<u64>,
}

/// Ende der Sperre, falls die Sendung jetzt noch gesperrt ist.
pub(super) fn blocked_until(item: &MediaItem) -> Option<u64> {
    let now = std::time::UNIX_EPOCH.elapsed().ok()?.as_millis() as u64;
    Some(youth::release_ms(item.blocked_age()?, now)).filter(|t| *t > now)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultsView {
    pub items: Vec<ItemView>,
    pub total: usize,
    pub facets: Facets,
    pub groups: Vec<SeriesGroup>,
    /// Zahl der zusammengefassten Doppelten.
    pub merged: usize,
    pub hls_hidden: bool,
    /// Ausgeblendete Sendungen, die es nur als HLS gibt.
    pub hls_only: usize,
    pub seasons: SeasonStatus,
    /// Der Suchtext im Filter ist ein fehlerhafter regulärer Ausdruck.
    pub invalid_text: bool,
}

pub(super) fn item_view(
    m: &Merged,
    naming: &NamingOptions,
    downloaded: &Downloaded,
    missing: &HashSet<PathBuf>,
) -> ItemView {
    let files: Vec<&PathBuf> = m.all().filter_map(|i| downloaded.get(&i.id)).collect();
    ItemView {
        file_name: filename::file_name(m.item, naming, "mp4"),
        best_quality: m.item.best_quality(),
        downloaded: !files.is_empty(),
        file_missing: !files.is_empty() && files.iter().all(|f| missing.contains(*f)),
        also_from: m.duplicates.iter().map(|d| d.sender.clone()).collect(),
        blocked_until: blocked_until(m.item),
        item: m.item.clone(),
    }
}

pub(super) type Downloaded = HashMap<String, PathBuf>;

/// Filtert zuerst und fasst danach zusammen, damit ein Senderfilter auch Doppelte zeigt.
pub(super) fn filtered<'a>(
    items: &'a [MediaItem],
    filter: &Filter,
    hidden: Option<&Downloaded>,
) -> Vec<Merged<'a>> {
    let matched = filter.apply(items);
    let mut merged = if filter.show_duplicates {
        matched.into_iter().map(Merged::single).collect()
    } else {
        dedupe::merge(matched)
    };
    if let Some(downloaded) = hidden {
        merged.retain(|m| !m.all().any(|i| downloaded.contains_key(&i.id)));
    }
    merged
}

/// Wendet den Filter auf die Trefferliste an und liefert Ansicht, Facetten und Baumgruppen.
#[tauri::command(async)]
pub fn query_results(
    state: State<'_, AppState>,
    filter: Filter,
    hide_downloaded: bool,
    sort: Option<Sort>,
) -> ResultsView {
    view(&state, filter, hide_downloaded, sort)
}

/// Sieht nach, ob die geladenen Dateien zu den Treffern noch da sind. `true`, wenn sich etwas
/// geändert hat. Getrennt von der Ansicht, weil ein schlafendes Netzlaufwerk lange braucht.
#[tauri::command(async)]
pub fn check_files(state: State<'_, AppState>) -> bool {
    look_for_files(&state)
}

pub(super) fn look_for_files(state: &AppState) -> bool {
    let files: Vec<PathBuf> = {
        let ids: Vec<String> = state.results().iter().map(|i| i.id.clone()).collect();
        let downloaded = state.downloaded();
        ids.iter()
            .filter_map(|id| downloaded.get(id).cloned())
            .collect()
    };
    let missing: HashSet<PathBuf> = files.into_iter().filter(|f| !f.exists()).collect();
    let mut known = state.missing.lock().unwrap_or_else(|p| p.into_inner());
    std::mem::replace(&mut *known, missing.clone()) != missing
}

pub(super) fn view(
    state: &AppState,
    filter: Filter,
    hide_downloaded: bool,
    sort: Option<Sort>,
) -> ResultsView {
    let settings = state.settings();
    let downloaded = state.downloaded().clone();
    let visible = state.visible();
    let missing = state
        .missing
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    let mut shown = filtered(
        &visible.items,
        &filter,
        hide_downloaded.then_some(&downloaded),
    );
    // Facetten über die Treffer ohne Sender/Serie/Staffel-Einschränkung,
    // damit die Auswahl in der Seitenleiste erhalten bleibt.
    let mut facet_filter = Filter {
        senders: Default::default(),
        series: Default::default(),
        seasons: Default::default(),
        ..filter.clone()
    };
    if hide_downloaded {
        facet_filter.exclude_ids.extend(downloaded.keys().cloned());
    }
    let total = state.results().len();
    let groups = filter::group_by_series(shown.iter().map(|m| m.item));
    if let Some(sort) = sort {
        sort::sort_by_item(&mut shown, sort, |m| m.item);
    }
    ResultsView {
        items: shown
            .iter()
            .map(|m| item_view(m, &settings.naming, &downloaded, &missing))
            .collect(),
        total,
        facets: filter::facets(facet_filter.apply(&visible.items)),
        groups,
        merged: shown.iter().map(|m| m.duplicates.len()).sum(),
        hls_hidden: visible.hls_hidden,
        hls_only: visible.hls_only,
        seasons: state.series().status(&filter, &visible.items),
        invalid_text: filter.invalid_text(),
    }
}

/// Vorschau eines Dateinamens mit beliebigen Namensregeln (für die Einstellungen).
#[tauri::command]
pub fn preview_file_name(
    state: State<'_, AppState>,
    item_id: String,
    naming: NamingOptions,
) -> Option<String> {
    let results = state.results();
    let it = results.iter().find(|i| i.id == item_id)?;
    Some(filename::file_name(it, &naming, "mp4"))
}

/// Bereits heruntergeladene Sendung wieder freigeben (erneut ladbar).
#[tauri::command]
pub fn forget_download(state: State<'_, AppState>, item_id: String) -> CmdResult<()> {
    state.store.forget_download(&item_id).map_err(err)?;
    state.downloaded().remove(&item_id);
    Ok(())
}

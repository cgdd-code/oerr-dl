//! Suchen, Adressen öffnen, Merkliste.

use super::*;
use crate::watch::{self, Watch, WatchStatus};

/// Diese Meldung kennt auch die Oberfläche; sie gilt dort nicht als Fehler.
const CANCELLED: &str = "Laden abgebrochen";

/// Führt eine Abfrage aus, bis sie fertig ist oder [`cancel_loading`] sie abbricht.
async fn cancellable<T>(state: &AppState, work: impl Future<Output = T>) -> CmdResult<T> {
    tokio::select! {
        out = work => Ok(out),
        () = state.cancel.notified() => Err(CANCELLED.into()),
    }
}

/// `fresh` fragt die Sender, auch wenn die Antwort noch im Zwischenspeicher liegt.
async fn maybe_fresh<T>(fresh: bool, work: impl Future<Output = T>) -> T {
    if fresh {
        polite::fresh(work).await
    } else {
        work.await
    }
}

fn provider_err(provider: Provider, e: ProviderError) -> String {
    match e {
        ProviderError::Busy => format!(
            "{} {e}. Was schon geladen ist, bleibt gemerkt.",
            provider.display_name()
        ),
        e => e.to_string(),
    }
}

/// Bricht laufende Suchen und Abfragen ab (nicht die Downloads).
#[tauri::command]
pub fn cancel_loading(state: State<'_, AppState>) {
    state.cancel.notify_waiters();
}

/// Sender, die gerade bremsen; Änderungen kommen als Ereignis `slowdowns`.
#[tauri::command]
pub fn slowdowns(state: State<'_, AppState>) -> Vec<Slowdown> {
    state.registry.slowdowns().borrow().clone()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderOutcome {
    pub provider: Provider,
    pub count: usize,
    pub total: Option<u64>,
    pub next_page: Option<String>,
    pub collections: Vec<CollectionLink>,
    /// Alter der Trefferliste, falls sie aus dem Zwischenspeicher kam.
    pub age_secs: Option<u64>,
    pub error: Option<String>,
}

/// Zwischenstand einer Suche: Ein Sender hat geantwortet, seine Treffer sind schon abrufbar.
#[derive(Clone, Serialize)]
pub(super) struct SearchProgress<'a> {
    pub(super) request: u32,
    pub(super) outcome: &'a ProviderOutcome,
}

/// Übersicht einer Senderantwort, ohne die Treffer selbst.
fn outcome_of(o: &ProviderSearch) -> ProviderOutcome {
    let page = o.result.as_ref().ok();
    ProviderOutcome {
        provider: o.provider,
        count: page.map_or(0, |p| p.items.len()),
        total: page.and_then(|p| p.total),
        next_page: page.and_then(|p| p.next_page.clone()),
        collections: page.map(|p| p.collections.clone()).unwrap_or_default(),
        age_secs: page.and(o.age).map(|a| a.as_secs()),
        error: o.result.as_ref().err().map(ToString::to_string),
    }
}

/// Sucht bei den gewählten Sendern; Treffer landen in der Trefferliste, sobald ein Sender
/// antwortet. Das meldet jeweils das Ereignis `search` mit der übergebenen `request`-Nummer.
#[tauri::command]
pub async fn search(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    query: String,
    providers: Vec<Provider>,
    request: u32,
    fresh: bool,
) -> CmdResult<Vec<ProviderOutcome>> {
    let query = query.trim().to_string();
    if query.is_empty() {
        return Ok(vec![]);
    }
    let _ = state.store.remember("query", &query, 30);
    let generation = state.begin();
    let mut first = true;
    let work = state.registry.search(&query, &providers, |found| {
        let (items, series) = match &found.result {
            Ok(page) => (page.items.clone(), page.series.clone()),
            Err(_) => Default::default(),
        };
        // Die Treffer der vorigen Suche bleiben stehen, bis es neue gibt.
        if state.set_results(generation, items, !std::mem::take(&mut first)) {
            state.series().add(series);
            let outcome = &outcome_of(found);
            let _ = app.emit("search", SearchProgress { request, outcome });
        }
    });
    let outcomes = cancellable(&state, maybe_fresh(fresh, work)).await?;
    Ok(outcomes.iter().map(outcome_of).collect())
}

/// Lädt die nächste Ergebnisseite eines Senders und ergänzt die Trefferliste.
#[tauri::command]
pub async fn search_more(
    state: State<'_, AppState>,
    provider: Provider,
    query: String,
    page: String,
) -> CmdResult<ProviderOutcome> {
    let p = state.registry.get(provider).ok_or("Sender unbekannt")?;
    let generation = state.generation();
    let work = polite::impatient(p.search(&query, Some(&page)));
    let result = cancellable(&state, work).await?.map_err(err)?;
    let out = ProviderOutcome {
        provider,
        count: result.items.len(),
        total: result.total,
        next_page: result.next_page,
        collections: result.collections,
        age_secs: None,
        error: None,
    };
    if !state.set_results(generation, result.items, true) {
        return Err(CANCELLED.into());
    }
    state.series().add(result.series);
    Ok(out)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveOutcome {
    pub provider: Provider,
    pub title: String,
    pub count: usize,
    /// Wie [`ProviderOutcome::age_secs`].
    pub age_secs: Option<u64>,
    pub seasons: Vec<SeasonInfo>,
}

/// Löst eine Mediathek-URL auf (z. B. ZDF-Staffel) und ersetzt/ergänzt die Trefferliste.
#[tauri::command]
pub async fn resolve_url(
    state: State<'_, AppState>,
    url: String,
    fresh: bool,
) -> CmdResult<ResolveOutcome> {
    let url = url.trim().to_string();
    let generation = state.begin();
    let Some(provider) = state.registry.for_url(&url) else {
        if !state.settings().ytdlp {
            return Err(
                "Diese Adresse wird nicht unterstützt (ZDF, ARD, ARTE, 3sat, DW, SRF). \
                        Für andere Seiten in den Einstellungen yt-dlp einschalten."
                    .into(),
            );
        }
        let (title, items) = cancellable(&state, state.ytdlp.resolve(&url))
            .await?
            .map_err(err)?;
        let _ = state.store.remember("url", &url, 30);
        let out = ResolveOutcome {
            provider: Provider::Ytdlp,
            title,
            count: items.len(),
            age_secs: None,
            seasons: vec![],
        };
        if !state.set_results(generation, items, false) {
            return Err(CANCELLED.into());
        }
        return Ok(out);
    };
    let work = polite::with_age(maybe_fresh(fresh, provider.resolve_url(&url)));
    let (resolved, age) = cancellable(&state, work).await?;
    let resolved = resolved.map_err(|e| provider_err(provider.provider(), e))?;
    let _ = state.store.remember("url", &url, 30);
    let out = ResolveOutcome {
        provider: provider.provider(),
        title: resolved.title,
        count: resolved.items.len(),
        age_secs: age.map(|a| a.as_secs()),
        seasons: resolved.seasons,
    };
    if !state.set_results(generation, resolved.items, false) {
        return Err(CANCELLED.into());
    }
    Ok(out)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonsOutcome {
    pub loaded: usize,
    pub errors: Vec<String>,
}

/// Lädt die im Filter gewählten Staffeln der gefundenen Serien vollständig nach.
#[tauri::command]
pub async fn load_seasons(state: State<'_, AppState>, filter: Filter) -> CmdResult<SeasonsOutcome> {
    let pending = state.series().pending(&filter);
    let titles: HashSet<String> = pending
        .iter()
        .map(|(l, _)| l.title.to_lowercase())
        .collect();
    if titles.len() > MAX_SERIES_AT_ONCE {
        return Err("Bitte zuerst links eine Serie auswählen.".into());
    }
    let state = &*state;
    let work = futures::future::join_all(pending.into_iter().map(|(link, season)| async move {
        match state.registry.resolve_url(&link.season_url(season)).await {
            Ok(resolved) => {
                let count = resolved.items.len();
                state.complete_season(&link, season, resolved.items);
                Ok(count)
            }
            Err(e) => Err(format!(
                "{} · {} Staffel {season}: {e}",
                link.provider.display_name(),
                link.title
            )),
        }
    }));
    let results = cancellable(state, work).await?;
    let mut out = SeasonsOutcome {
        loaded: 0,
        errors: vec![],
    };
    for r in results {
        match r {
            Ok(n) => out.loaded += n,
            Err(e) => out.errors.push(e),
        }
    }
    Ok(out)
}

#[tauri::command]
pub fn clear_results(state: State<'_, AppState>) {
    state.results().clear();
}

#[tauri::command]
pub fn recent(state: State<'_, AppState>, kind: String) -> CmdResult<Vec<String>> {
    state.store.recent(&kind).map_err(err)
}

/// Gemerkte Suche mit Sendern und Filtern.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSearch {
    /// Verbindet ein Abo mit seinem Gedächtnis; bei Einträgen ohne Abo evtl. leer.
    #[serde(default)]
    pub id: String,
    pub name: String,
    /// Suchbegriff oder Adresse.
    pub query: String,
    pub providers: Vec<Provider>,
    pub filter: Filter,
    #[serde(default)]
    pub watch: Watch,
}

const SAVED_KEY: &str = "savedSearches";

pub fn load_saved(store: &oerr_store::Store) -> Vec<SavedSearch> {
    store.setting(SAVED_KEY).ok().flatten().unwrap_or_default()
}

#[tauri::command]
pub fn saved_searches(state: State<'_, AppState>) -> Vec<SavedSearch> {
    load_saved(&state.store)
}

/// Ersetzt die ganze Merkliste.
#[tauri::command]
pub fn save_searches(state: State<'_, AppState>, searches: Vec<SavedSearch>) -> CmdResult<()> {
    state.store.set_setting(SAVED_KEY, &searches).map_err(err)?;
    watch::forget_ended(&state, &searches);
    Ok(())
}

/// Stand der Abos; Änderungen kommen als Ereignis `watch`.
#[tauri::command]
pub fn watch_status(state: State<'_, AppState>) -> Vec<WatchStatus> {
    watch::status(&state)
}

/// Prüft alle Abos sofort.
#[tauri::command]
pub async fn watch_check(app: tauri::AppHandle) {
    watch::check(&app, true).await;
}

/// Die neuen Folgen eines Abos wurden angesehen.
#[tauri::command]
pub fn watch_read(state: State<'_, AppState>, id: String) {
    watch::mark_read(&state, &id);
}

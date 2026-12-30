//! Versionen prüfen und Treffer in die Downloadliste übernehmen.

use super::results::blocked_until;
use super::*;
use crate::state::Visible;

/// Zielpfad für einen Treffer (Unterordner, Dateiname, Kollisions- und Pfadlängenschutz).
pub(super) fn target_for(
    item: &MediaItem,
    settings: &AppSettings,
    folders: FolderChoice,
    reserved: &HashSet<String>,
) -> PathBuf {
    let parts = if folders.subfolders {
        filename::auto_folders(item, &settings.naming)
    } else {
        vec![]
    };
    let per_file = folders.subfolders && folders.per_file;
    let mut dir = settings.download_dir.clone();
    dir.extend(parts);
    let stem = filename::file_stem(item, &settings.naming);
    let stem = if cfg!(windows) {
        let dir = dir.to_string_lossy();
        // Mit eigenem Ordner steht der Name zweimal im Pfad.
        let used = dir.chars().count() + 10;
        let max = if per_file {
            used + 234usize.saturating_sub(used) / 2
        } else {
            240
        };
        filename::fit_to_path(&dir, &stem, "mp4", max)
    } else {
        stem
    };
    let path = |name: &str| match name.strip_suffix(".mp4") {
        Some(own) if per_file => dir.join(own).join(name),
        _ => dir.join(name),
    };
    let exists = |name: &str| {
        // Umcodierte Dateien heißen gleich, enden aber evtl. auf `.mkv`.
        let mp4 = path(name);
        reserved.contains(&path_key(&mp4)) || mp4.with_extension("mkv").exists() || mp4.exists()
    };
    path(&filename::unique_name(&stem, "mp4", exists))
}

/// Unterordner von `root` auf dem Weg zu `target`, die es noch nicht gibt, die tiefsten zuerst.
fn missing_dirs(root: &Path, target: &Path) -> Vec<PathBuf> {
    let parents = target.ancestors().skip(1);
    parents
        .take_while(|d| d.starts_with(root) && *d != root)
        .filter(|d| !d.exists())
        .map(Path::to_path_buf)
        .collect()
}

/// Beispiel für das Fenster „Zur Downloadliste“: Pfad unterhalb des Download-Ordners.
#[tauri::command(async)]
pub fn preview_target(
    state: State<'_, AppState>,
    item_id: String,
    folders: FolderChoice,
) -> Option<String> {
    let settings = AppSettings {
        download_dir: PathBuf::new(),
        ..state.settings()
    };
    let results = state.results();
    let it = results.iter().find(|i| i.id == item_id)?;
    let target = target_for(it, &settings, folders, &HashSet::new());
    Some(target.to_string_lossy().into_owned())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueOutcome {
    pub ids: Vec<JobId>,
    /// Titel der Sendungen ohne passende Version.
    pub skipped: Vec<String>,
    /// Titel der Sendungen, die schon in der Downloadliste warten oder laufen.
    pub already: Vec<String>,
    /// Gerade gesperrte Sendungen, zu denen der Nutzer noch gefragt werden muss.
    pub blocked: Vec<Blocked>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Blocked {
    pub item_id: String,
    pub title: String,
    pub age: u32,
    pub until: u64,
}

/// Gewählte Version samt Obergrenze für HLS-Streams.
pub(super) type Pick = (Variant, Option<u32>);

/// Reiht Treffer ein, ohne `folders` nach der Ordnerwahl der Einstellungen; `pick` bestimmt je Sendung die Version (`None` = überspringen).
pub(super) fn enqueue_with(
    state: &AppState,
    item_ids: &[String],
    convert: Option<ConvertSpec>,
    folders: Option<FolderChoice>,
    wait: bool,
    pick: impl Fn(&MediaItem, &AppSettings) -> Option<Pick>,
) -> CmdResult<EnqueueOutcome> {
    let results = state.visible().items;
    let find = |id: &String| results.iter().find(|i| &i.id == id);
    let items = item_ids.iter().filter_map(find);
    enqueue_items(state, items, convert, folders, wait, pick)
}

/// Reiht neue Folgen eines Abos ein. Es ist niemand da, der gefragt werden könnte: Gesperrtes wartet
/// auf die Freigabezeit.
pub fn enqueue_new(
    state: &AppState,
    items: &[MediaItem],
    filter: &Filter,
) -> CmdResult<EnqueueOutcome> {
    let hls = state.settings().hls;
    let items = Visible::new(items, hls).items;
    enqueue_items(state, items.iter(), None, None, true, |item, settings| {
        pick_directly(item, filter, settings)
    })
}

fn enqueue_items<'a>(
    state: &AppState,
    items: impl Iterator<Item = &'a MediaItem>,
    convert: Option<ConvertSpec>,
    folders: Option<FolderChoice>,
    wait: bool,
    pick: impl Fn(&MediaItem, &AppSettings) -> Option<Pick>,
) -> CmdResult<EnqueueOutcome> {
    let _one_at_a_time = state.enqueueing.lock().unwrap_or_else(|p| p.into_inner());
    let settings = state.settings();
    if settings.download_dir.as_os_str().is_empty() {
        return Err("Bitte zuerst einen Download-Ordner in den Einstellungen wählen.".into());
    }
    let folders = folders.unwrap_or(settings.folders);
    let mut reserved = state.manager.reserved_targets();
    let mut specs = Vec::new();
    let mut skipped = Vec::new();
    let mut already = Vec::new();
    let mut blocked = Vec::new();
    let mut pending = state.manager.pending_versions();
    for item in items {
        let Some((variant, max_height)) = pick(item, &settings) else {
            skipped.push(item.title.clone());
            continue;
        };
        let key = version_key(item, &variant);
        if pending.contains(&key) {
            already.push(item.title.clone());
            continue;
        }
        if let (Some(until), Some(age)) = (blocked_until(item), item.blocked_age())
            && !wait
            && !settings.wait_for_release
        {
            blocked.push(Blocked {
                item_id: item.id.clone(),
                title: item.title.clone(),
                age,
                until,
            });
            continue;
        }
        pending.insert(key);
        let target = target_for(item, &settings, folders, &reserved);
        let new_dirs = missing_dirs(&settings.download_dir, &target);
        reserved.insert(path_key(&target));
        let subtitle = settings
            .download_subtitles
            .then(|| subtitles::best_source(&item.subtitles).cloned())
            .flatten();
        specs.push(JobSpec {
            item: item.clone(),
            variant,
            target,
            subtitle,
            max_height,
            convert,
            want_subtitle: settings.download_subtitles,
            new_dirs,
        });
    }
    if specs.is_empty() && already.is_empty() && blocked.is_empty() && !skipped.is_empty() {
        return Err(format!(
            "Keine passende Fassung für: {}",
            skipped.join(", ")
        ));
    }
    Ok(EnqueueOutcome {
        ids: state.manager.add(specs),
        skipped,
        already,
        blocked,
    })
}

/// Wünsche für eine Sendung, deren Versionen der Sender erst zur Freigabezeit nennt (ARD):
/// ohne Adresse, beste Qualität zuerst. Die Adresse holt die Warteschlange kurz vor dem Laden.
fn wishes(item: &MediaItem, filter: &Filter, kind: VariantKind) -> Vec<Variant> {
    if !item.variants.is_empty() || item.blocked_age().is_none() {
        return vec![];
    }
    let kind = match filter.variant_kinds.first() {
        Some(first) if !filter.accepts_kind(kind) => *first,
        _ => kind,
    };
    [Quality::Fhd, Quality::Hd, Quality::Normal]
        .map(|quality| Variant {
            language: "deu".into(),
            kind,
            quality,
            height: None,
            url: String::new(),
            format: StreamFormat::Mp4,
        })
        .into_iter()
        .filter(|v| filter.accepts_variant(v))
        .collect()
}

/// Beste Version ohne Verfügbarkeitsprüfung: erst Filter, dann Einstellungen.
pub(super) fn pick_directly(
    item: &MediaItem,
    filter: &Filter,
    settings: &AppSettings,
) -> Option<Pick> {
    let prefs = &settings.variant;
    let wishes = wishes(item, filter, prefs.kind);
    let within = |v: &&Variant| prefs.max_quality.is_none_or(|max| v.quality <= max);
    if let Some(wish) = wishes.iter().find(within).or(wishes.last()) {
        return Some((wish.clone(), None));
    }
    let exact = item.variants.iter().filter(|v| filter.accepts_variant(v));
    let possible = item
        .variants
        .iter()
        .filter(|v| filter.may_accept_variant(v));
    // HLS-Streams mit unbekanntem Inhalt nur, wenn sonst nichts zum Filter passt.
    let variant = prefs
        .best(exact, |v| v)
        .or_else(|| prefs.best(possible, |v| v))?;
    let limit = [filter.max_quality, prefs.max_quality]
        .into_iter()
        .flatten()
        .min()
        .and_then(Quality::max_height)
        .filter(|_| variant.format == StreamFormat::Hls);
    Some((variant.clone(), limit))
}

/// Übernimmt Treffer direkt in die Downloadliste.
#[tauri::command(async)]
pub fn enqueue(
    state: State<'_, AppState>,
    item_ids: Vec<String>,
    filter: Filter,
    wait: bool,
) -> CmdResult<EnqueueOutcome> {
    enqueue_with(&state, &item_ids, None, None, wait, |item, settings| {
        pick_directly(item, &filter, settings)
    })
}

#[derive(Clone, Serialize)]
pub(super) struct ProbeProgress {
    pub(super) request: u32,
    pub(super) done: usize,
    pub(super) total: usize,
}

/// Prüft, welche Versionen der Treffer abrufbar sind (nur solche, die der Filter zulässt).
/// Fortschritt kommt als Event `probe` mit der übergebenen `request`-Nummer.
#[tauri::command]
pub async fn check_variants(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    item_ids: Vec<String>,
    filter: Filter,
    request: u32,
) -> CmdResult<Overview> {
    // Die gemeldete HLS-Qualität ist unzuverlässig, daher zählt hier nur die Fassung.
    let wanted = |v: &Variant| {
        filter.accepts_variant(v) || (v.format == StreamFormat::Hls && filter.accepts_kind(v.kind))
    };
    let prefs = state.settings().variant;
    let items: Vec<(String, Vec<Variant>, Vec<Variant>)> = {
        let results = state.visible().items;
        item_ids
            .iter()
            .filter_map(|id| results.iter().find(|i| &i.id == id))
            .map(|i| {
                let variants = i.variants.iter().filter(|v| wanted(v)).cloned().collect();
                let wishes = wishes(i, &filter, prefs.kind);
                (i.id.clone(), variants, wishes)
            })
            .collect()
    };
    let mut checked = state.checks().by_url.clone();
    let mut seen = HashSet::new();
    let pending: Vec<Variant> = items
        .iter()
        .flat_map(|(_, vs, _)| vs)
        .filter(|v| !checked.contains_key(&v.url) && seen.insert(v.url.clone()))
        .cloned()
        .collect();
    let total = pending.len();
    let fresh = probe::probe_all(&state.client, pending, |done| {
        let _ = app.emit(
            "probe",
            ProbeProgress {
                request,
                done,
                total,
            },
        );
    })
    .await;
    checked.extend(fresh.clone());

    // Manche MP4-Datei nennt der Sender, gibt sie aber nicht heraus (SRF). Dann hilft HLS, das sonst
    // ausgeblendet ist, solange es ein MP4 gibt.
    let usable = |v: &Variant| {
        let found = checked.get(&v.url).into_iter().flatten();
        found
            .into_iter()
            .any(|c| c.status != VariantStatus::Unavailable)
    };
    let mut instead: HashMap<String, Vec<Variant>> = HashMap::new();
    if state.settings().hls == HlsMode::Fallback {
        let results = state.results();
        for (id, variants, _) in &items {
            if !variants.is_empty()
                && !variants.iter().any(usable)
                && let Some(item) = results.iter().find(|i| &i.id == id)
            {
                let hls = item
                    .variants
                    .iter()
                    .filter(|v| v.format == StreamFormat::Hls);
                instead.insert(id.clone(), hls.filter(|v| wanted(v)).cloned().collect());
            }
        }
    }
    let pending = instead.values().flatten().cloned().collect();
    let more = probe::probe_all(&state.client, pending, |_| {}).await;
    checked.extend(more);

    let offered: Vec<(String, Vec<CheckedVariant>)> = items
        .into_iter()
        .map(|(id, variants, wishes)| {
            let unchecked = wishes.into_iter().map(|variant| CheckedVariant {
                variant,
                status: VariantStatus::Unknown,
                size: None,
            });
            let found = variants
                .iter()
                .chain(instead.get(&id).into_iter().flatten())
                .filter_map(|v| checked.get(&v.url))
                .flatten()
                .filter(|c| filter.accepts_variant(&c.variant))
                .cloned()
                .chain(unchecked)
                .collect();
            (id, availability::selectable(found))
        })
        .collect();
    let overview = availability::overview(&offered, &prefs);

    let mut checks = state.checks();
    checks.by_url.extend(
        fresh
            .into_iter()
            .filter(|(_, c)| c.iter().all(|c| c.status != VariantStatus::Unknown)),
    );
    checks.offered = offered.into_iter().collect();
    Ok(overview)
}

/// Übernimmt je Sendung die im Auswahlfenster gewählte Version.
#[tauri::command(async)]
pub fn enqueue_variants(
    state: State<'_, AppState>,
    choices: Vec<Choice>,
    convert: Option<Method>,
    folders: FolderChoice,
    wait: bool,
) -> CmdResult<EnqueueOutcome> {
    let convert = convert.map(|method| ConvertSpec {
        method,
        container: state.settings().convert.container,
    });
    let ids: Vec<String> = choices.iter().map(|c| c.item_id.clone()).collect();
    let offered = state.checks().offered.clone();
    enqueue_with(&state, &ids, convert, Some(folders), wait, |item, _| {
        let choice = choices.iter().find(|c| c.item_id == item.id)?;
        let c = offered
            .get(&item.id)?
            .iter()
            .find(|c| c.id() == choice.variant_id)?;
        // Nur ausgelesene Playlists nennen die Auflösung verlässlich.
        let limit = (c.variant.format == StreamFormat::Hls && c.status == VariantStatus::Available)
            .then_some(c.variant.height)
            .flatten();
        Some((c.variant.clone(), limit))
    })
}

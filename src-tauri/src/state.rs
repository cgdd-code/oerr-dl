//! App-Zustand: Provider, Warteschlange, Datenbank, Einstellungen und aktuelle Trefferliste.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use oerr_core::availability::CheckedVariant;
use oerr_core::filename::{FolderChoice, NamingOptions};
use oerr_core::filter::Filter;
use oerr_core::{HlsMode, MediaItem, VariantPreferences, dedupe};
use oerr_downloader::convert::{ConvertDefaults, MethodInfo};
use oerr_downloader::ytdlp::Ytdlp;
use oerr_downloader::{DownloadManager, JobState, QueueConfig};
use oerr_providers::{Registry, SeriesLink};
use oerr_store::Store;
use serde::{Deserialize, Serialize};

use crate::watch::WatchStates;

/// Vom Nutzer änderbare Einstellungen (in der Datenbank unter `app` gespeichert).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub download_dir: PathBuf,
    pub naming: NamingOptions,
    pub queue: QueueConfig,
    pub variant: VariantPreferences,
    pub download_subtitles: bool,
    pub hls: HlsMode,
    /// Vorgabe fürs Umcodieren; ob umcodiert wird, entscheidet das Fenster „Zur Downloadliste“.
    pub convert: ConvertDefaults,
    /// Wegen Jugendschutz gesperrte Sendungen ohne Nachfrage zur Freigabezeit laden.
    pub wait_for_release: bool,
    /// Unbekannte Adressen mit yt-dlp öffnen.
    pub ytdlp: bool,
    /// Unterordner für neue Downloads; im Fenster „Zur Downloadliste“ je Auftrag änderbar.
    pub folders: FolderChoice,
    /// Mitteilung des Systems, wenn die Downloadliste abgearbeitet ist.
    pub notify: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            download_dir: PathBuf::new(),
            naming: NamingOptions::default(),
            queue: QueueConfig::default(),
            variant: VariantPreferences::default(),
            download_subtitles: false,
            hls: HlsMode::default(),
            convert: ConvertDefaults::default(),
            wait_for_release: false,
            ytdlp: false,
            folders: FolderChoice {
                subfolders: true,
                per_file: false,
            },
            notify: true,
        }
    }
}

pub const SETTINGS_KEY: &str = "app";
const RUNNING_KEY: &str = "queueRunning";

/// Merkt sich über das Programmende hinaus, ob die Warteschlange gestartet ist.
pub fn remember_running(store: &Store, running: bool) {
    if let Err(e) = store.set_setting(RUNNING_KEY, &running) {
        tracing::warn!("Stand der Warteschlange nicht gespeichert: {e}");
    }
}

/// Lädt nach einem Neustart weiter, wenn die Warteschlange zuletzt lief und noch etwas ansteht.
pub fn continue_queue(manager: &DownloadManager, store: &Store) {
    let was_running = store.setting(RUNNING_KEY).ok().flatten().unwrap_or(false);
    let waiting = manager
        .snapshot()
        .iter()
        .any(|j| matches!(j.state, JobState::Queued | JobState::WaitingConvert));
    if was_running && waiting {
        manager.start();
    } else if was_running {
        // Sonst würde später Eingereihtes beim übernächsten Start ungefragt geladen.
        remember_running(store, false);
    }
}

pub struct AppState {
    pub registry: Arc<Registry>,
    pub manager: DownloadManager,
    pub store: Arc<Store>,
    pub settings: Mutex<AppSettings>,
    /// Aktuelle Treffer (Suche/URL), auf die Filter und „Zur Downloadliste“ wirken.
    /// Enthält alle Versionen; für Anzeige und Auswahl gilt [`AppState::visible`].
    pub results: Mutex<Vec<MediaItem>>,
    /// Serien der aktuellen Suche, deren Staffeln sich vollständig laden lassen.
    pub series: Mutex<SeriesIndex>,
    /// Bereits heruntergeladene Sendungen: ID → Speicherort (Cache des Verlaufs).
    pub downloaded: Mutex<HashMap<String, PathBuf>>,
    /// Davon beim letzten Nachsehen nicht mehr am Speicherort.
    pub missing: Mutex<HashSet<PathBuf>>,
    /// Einreihen läuft neben dem Hauptthread; nacheinander, damit nichts doppelt hineinkommt.
    pub enqueueing: Mutex<()>,
    /// HTTP-Client für die Verfügbarkeitsprüfung.
    pub client: reqwest::Client,
    pub checks: Mutex<Checks>,
    pub ytdlp: Arc<Ytdlp>,
    /// Geprüfte Encoder und das dafür verwendete ffmpeg.
    pub encoders: tokio::sync::Mutex<Option<(Option<PathBuf>, Vec<MethodInfo>)>>,
    /// Bricht laufende Abfragen ab.
    pub cancel: tokio::sync::Notify,
    /// Zählt Suchen und geöffnete Adressen; nur die jüngste darf Treffer ablegen.
    pub generation: AtomicU64,
    /// Was beim Start auffiel (beschädigte Daten); die Oberfläche zeigt es einmal.
    pub notices: Vec<String>,
    /// Gedächtnis der Abos.
    pub watch: Mutex<WatchStates>,
    /// Abos werden nacheinander geprüft.
    pub watching: tokio::sync::Mutex<()>,
}

/// Treffer nach Anwendung der HLS-Einstellung.
pub struct Visible {
    pub items: Vec<MediaItem>,
    /// Es wurden HLS-Versionen ausgeblendet.
    pub hls_hidden: bool,
    /// So viele Sendungen gibt es nur als HLS; sie fehlen in `items`.
    pub hls_only: usize,
}

impl Visible {
    pub fn new(results: &[MediaItem], mode: HlsMode) -> Self {
        let mut out = Visible {
            items: Vec::with_capacity(results.len()),
            hls_hidden: false,
            hls_only: 0,
        };
        for it in results {
            let mut it = it.clone();
            let removed = it.apply_hls_mode(mode);
            out.hls_hidden |= removed;
            if removed && it.variants.is_empty() {
                out.hls_only += 1;
            } else {
                out.items.push(it);
            }
        }
        out
    }
}

/// Serien aus den Suchergebnissen und bereits vollständig geladene Staffeln.
#[derive(Default)]
pub struct SeriesIndex {
    pub links: Vec<SeriesLink>,
    /// (Serien-URL, Staffel)
    pub loaded: HashSet<(String, u32)>,
}

/// Mehr Serien werden nicht auf einmal vervollständigt.
pub const MAX_SERIES_AT_ONCE: usize = 5;

/// Stand der im Filter gewählten Staffeln.
#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonStatus {
    /// Bekannte Staffeln, auch ohne bisherige Treffer.
    pub known: BTreeSet<u32>,
    /// Gewählt, aber noch nicht vollständig geladen.
    pub missing: Vec<u32>,
    /// Vollständig geladen: Staffel und Zahl ihrer Folgen.
    pub complete: Vec<(u32, usize)>,
    /// Die Auswahl betrifft zu viele Serien; erst eine Serie wählen.
    pub too_many: bool,
}

impl SeriesIndex {
    pub fn add(&mut self, links: Vec<SeriesLink>) {
        for l in links {
            if !self.links.iter().any(|x| x.url == l.url) {
                self.links.push(l);
            }
        }
    }

    /// Serien, auf die Sender- und Serienfilter zutreffen.
    fn relevant(&self, filter: &Filter) -> impl Iterator<Item = &SeriesLink> {
        let titles: HashSet<String> = filter.series.iter().map(|s| s.to_lowercase()).collect();
        self.links.iter().filter(move |l| {
            // Sendernamen beginnen mit dem Namen der Mediathek („ARD – NDR“).
            let sender = l.provider.display_name();
            (titles.is_empty() || titles.contains(&l.title.to_lowercase()))
                && (filter.senders.is_empty()
                    || filter.senders.iter().any(|s| s.starts_with(sender)))
        })
    }

    /// Noch zu ladende Staffeln der gewählten Serien.
    pub fn pending(&self, filter: &Filter) -> Vec<(SeriesLink, u32)> {
        self.relevant(filter)
            .flat_map(|l| l.seasons.iter().map(move |s| (l, *s)))
            .filter(|(l, s)| {
                filter.seasons.contains(s) && !self.loaded.contains(&(l.url.clone(), *s))
            })
            .map(|(l, s)| (l.clone(), s))
            .collect()
    }

    pub fn status(&self, filter: &Filter, items: &[MediaItem]) -> SeasonStatus {
        let known: BTreeSet<u32> = self
            .relevant(filter)
            .flat_map(|l| l.seasons.iter().copied())
            .collect();
        let pending = self.pending(filter);
        let titles: HashSet<String> = pending
            .iter()
            .map(|(l, _)| l.title.to_lowercase())
            .collect();
        let (missing, done): (Vec<u32>, Vec<u32>) = filter
            .seasons
            .iter()
            .filter(|s| known.contains(s))
            .partition(|s| pending.iter().any(|(_, p)| p == *s));
        let complete = done
            .into_iter()
            .map(|season| {
                let all = Filter {
                    seasons: [season].into(),
                    senders: filter.senders.clone(),
                    series: self
                        .relevant(filter)
                        .filter(|l| l.seasons.contains(&season))
                        .map(|l| l.title.clone())
                        .collect(),
                    ..Default::default()
                };
                (season, dedupe::merge(all.apply(items)).len())
            })
            .collect();
        SeasonStatus {
            known,
            missing,
            complete,
            too_many: titles.len() > MAX_SERIES_AT_ONCE,
        }
    }
}

/// Ergebnisse der Verfügbarkeitsprüfung zur aktuellen Trefferliste.
#[derive(Default)]
pub struct Checks {
    /// Zwischenspeicher je Stream-URL (nur eindeutige Ergebnisse).
    pub by_url: HashMap<String, Vec<CheckedVariant>>,
    /// Zuletzt zur Auswahl angebotene Versionen je Sendungs-ID.
    pub offered: HashMap<String, Vec<CheckedVariant>>,
}

impl AppState {
    pub fn settings(&self) -> AppSettings {
        self.settings
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    pub fn results(&self) -> std::sync::MutexGuard<'_, Vec<MediaItem>> {
        self.results.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn series(&self) -> std::sync::MutexGuard<'_, SeriesIndex> {
        self.series.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Treffer, wie sie Anzeige, Prüfung und Downloadliste verwenden.
    pub fn visible(&self) -> Visible {
        let mode = self.settings().hls;
        Visible::new(&self.results(), mode)
    }

    pub fn downloaded(&self) -> std::sync::MutexGuard<'_, HashMap<String, PathBuf>> {
        self.downloaded.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn checks(&self) -> std::sync::MutexGuard<'_, Checks> {
        self.checks.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Beginnt eine neue Suche und bricht alle laufenden Abfragen ab.
    pub fn begin(&self) -> u64 {
        // Unter der Sperre der Treffer, damit keine überholte Abfrage dazwischen noch etwas ablegt.
        let _results = self.results();
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.cancel.notify_waiters();
        generation
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// Ersetzt oder ergänzt die Trefferliste (ohne Duplikate, Reihenfolge bleibt). Ergebnisse einer
    /// überholten Abfrage (`generation`) werden verworfen; dann `false`.
    pub fn set_results(&self, generation: u64, items: Vec<MediaItem>, append: bool) -> bool {
        let mut results = self.results();
        if generation != self.generation() {
            return false;
        }
        if !append {
            results.clear();
            *self.checks() = Checks::default();
            *self.series() = SeriesIndex::default();
        }
        let mut known: HashSet<String> = results.iter().map(|r| r.id.clone()).collect();
        for it in items {
            if known.insert(it.id.clone()) {
                results.push(it);
            }
        }
        true
    }

    /// Übernimmt eine vollständig geladene Staffel. Vorhandene Treffer werden ersetzt, weil die
    /// Staffelansicht genauere Folgennummern liefert. Nach einer neuen Suche wirkungslos.
    pub fn complete_season(&self, link: &SeriesLink, season: u32, items: Vec<MediaItem>) {
        let mut results = self.results();
        let mut series = self.series();
        if !series.links.contains(link) {
            return;
        }
        series.loaded.insert((link.url.clone(), season));
        for it in items {
            match results.iter_mut().find(|r| r.id == it.id) {
                Some(old) => *old = it,
                None => results.push(it),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oerr_core::Provider;

    fn link(provider: Provider, title: &str, seasons: &[u32]) -> SeriesLink {
        SeriesLink {
            provider,
            title: title.into(),
            url: format!("{provider:?}/{title}"),
            seasons: seasons.to_vec(),
        }
    }

    fn seasons(list: &[u32]) -> Filter {
        Filter {
            seasons: list.iter().copied().collect(),
            ..Default::default()
        }
    }

    #[test]
    fn season_status_follows_loading_and_filter() {
        let mut index = SeriesIndex::default();
        index.add(vec![
            link(Provider::Zdf, "Das Traumschiff", &[1, 2]),
            link(Provider::Ard, "Das Traumschiff", &[1]),
        ]);
        let status = index.status(&seasons(&[1, 2, 9]), &[]);
        assert_eq!(status.missing, [1, 2], "Staffel 9 gibt es nicht");
        assert!(status.known.contains(&2) && !status.too_many);

        index.loaded.insert(("Zdf/Das Traumschiff".into(), 1));
        assert_eq!(index.status(&seasons(&[1]), &[]).missing, [1], "ARD fehlt");
        let zdf = Filter {
            senders: ["ZDF".to_string()].into(),
            ..seasons(&[1])
        };
        assert_eq!(index.status(&zdf, &[]).complete, [(1, 0)]);
    }

    #[test]
    fn too_many_series_need_a_choice() {
        let mut index = SeriesIndex::default();
        for n in 0..6 {
            index.add(vec![link(Provider::Ard, &format!("Serie {n}"), &[1])]);
        }
        assert!(index.status(&seasons(&[1]), &[]).too_many);
        let one = Filter {
            series: ["Serie 3".to_string()].into(),
            ..seasons(&[1])
        };
        assert!(!index.status(&one, &[]).too_many);
        assert_eq!(index.pending(&one).len(), 1);
    }

    #[test]
    fn queue_continues_only_if_it_was_running() {
        let job = |state: &str| -> oerr_downloader::Job {
            serde_json::from_value(serde_json::json!({
                "id": 1, "state": state, "attempts": 0,
                "progress": oerr_downloader::Progress::default(),
                "spec": {
                    "item": {
                        "id": "x", "provider": "zdf", "sender": "ZDF", "topic": "", "title": "x",
                        "isSeries": false, "episode": {}, "description": "", "pageUrl": "",
                        "subtitles": [], "isTrailer": false, "variants": [],
                    },
                    "variant": {
                        "language": "deu", "kind": "normal", "quality": "hd", "height": null,
                        "url": "http://127.0.0.1:9/", "format": "mp4",
                    },
                    "target": "/nirgends/x.mp4", "subtitle": null,
                },
            }))
            .unwrap()
        };
        let store = Store::in_memory().unwrap();
        let restart = |state: &str| {
            let m = DownloadManager::new(Default::default(), Default::default(), None);
            m.restore(vec![job(state)]);
            continue_queue(&m, &store);
            m.is_running()
        };
        assert!(!restart("queued"), "nie gestartet");
        remember_running(&store, true);
        assert!(restart("running"), "mitten im Download beendet");
        assert!(restart("waitingConvert"), "bleibt über mehrere Neustarts");
        assert!(!restart("completed"), "nichts zu tun");
        assert!(!restart("queued"), "danach nicht ungefragt loslegen");
        remember_running(&store, true);
        remember_running(&store, false);
        assert!(!restart("queued"), "vom Nutzer pausiert");
    }

    #[test]
    fn old_settings_keep_their_values() {
        let old = serde_json::json!({ "downloadDir": "/tmp/x", "downloadSubtitles": true });
        let s: AppSettings = serde_json::from_value(old).unwrap();
        assert!(s.download_subtitles);
        assert_eq!(s.hls, HlsMode::Fallback);
        assert_eq!(s.convert, ConvertDefaults::default());
        assert!(s.folders.subfolders && !s.folders.per_file && s.notify);
    }
}

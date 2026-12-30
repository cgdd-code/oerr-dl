//! Download-Warteschlange mit konfigurierbarer Parallelität.
//!
//! - globaler Start/Pause (`start`, `pause_all`): Pause unterbricht laufende Downloads, die beim
//!   nächsten Start an der Teildatei fortgesetzt werden
//! - je Eintrag: `pause`, `resume`, `cancel`, `remove`, `retry`, Reihenfolge (`move_job`)
//! - Parallelität zur Laufzeit änderbar (`set_max_parallel`)
//! - Fehler: Der Eintrag gibt seinen Platz frei und wird später erneut versucht, hartnäckige Fälle
//!   erst nach allen anderen. Netz- und Serverfehler enden nie endgültig (siehe [`Retry`])
//! - Ereignisse für die UI (`subscribe`), Persistenz über [`JobStore`]

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures::future::BoxFuture;
use oerr_core::{
    MediaItem, Restriction, StreamFormat, Subtitle, Variant, VariantKind, find_again, youth,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{Notify, broadcast};
use tokio_util::sync::CancellationToken;

use crate::convert::{self, ConvertSpec, Encoder, Profile};
use crate::error::{DownloadError, Result, Retry};
use crate::limit::{self, Budget, Limiter, SpaceFn};
use crate::place::{TakenFn, free_target, path_key, place};
use crate::progress::{Progress, ProgressFn};
use crate::schedule::Schedule;
use crate::ytdlp::{self, Ytdlp};
use crate::{ffmpeg, hls, http, subtitles};

pub type JobId = u64;

/// Zeiteinheit aller Wartezeiten (Tests laufen im Zeitraffer).
const RETRY_UNIT: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 1000 });
/// Wartezeiten nach Fehlern der Umgebung ([`Retry::Always`]); die letzte gilt für alle weiteren.
const ENVIRONMENT_WAITS: [u32; 6] = [2, 10, 30, 60, 120, 300];
/// Wartezeiten nach Fehlern, die vermutlich am Eintrag liegen ([`Retry::Few`]).
const JOB_WAITS: [u32; 3] = [60, 300, 900];
/// Sperrt der Sender trotz Freigabezeit noch, wird so oft nachgefragt.
const BLOCKED_WAIT: u32 = 900;
/// Länger dauert keine Sperre; größere Werte bedeuten, dass die Uhr verstellt wurde.
const MAX_BLOCKED_MS: u64 = 24 * 3600 * 1000;
/// So viele Dateien einer Sendung werden je Versuch höchstens probiert.
const MAX_TRIED: usize = 4;
const SUBTITLE_WAITS: [u32; 3] = [2, 10, 0];
/// Ab diesem Versuch kommen erst alle anderen Einträge an die Reihe.
const PATIENCE: u32 = 3;
/// So viele neue Bytes gelten als Fortschritt.
const MIN_ADVANCE: u64 = 64 * 1024;
/// Spätestens dann sieht die Warteschlange auf die Uhr (nach dem Ruhezustand stimmt die Dauer
/// eines langen Schlafs nicht mehr).
const MAX_NAP: Duration = Duration::from_secs(20);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Was heruntergeladen werden soll.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobSpec {
    pub item: MediaItem,
    pub variant: Variant,
    /// Vollständiger Zielpfad inkl. Dateiname.
    pub target: PathBuf,
    /// Optional mitzuladender Untertitel (neben dem Video als `.de.srt`).
    pub subtitle: Option<Subtitle>,
    /// Höchste Auflösung, die aus einem HLS-Stream geladen werden soll. Getrennt von
    /// `variant.height`, weil Sender dort teils zu kleine Werte melden (ARTE).
    #[serde(default)]
    pub max_height: Option<u32>,
    /// Nach dem Laden umcodieren.
    #[serde(default)]
    pub convert: Option<ConvertSpec>,
    /// Untertitel mitladen, auch wenn sie erst mit der Freigabe bekannt werden.
    #[serde(default)]
    pub want_subtitle: bool,
    /// Unterordner, die es beim Einreihen noch nicht gab, die tiefsten zuerst. Bleiben sie nach
    /// einem Abbruch leer, werden sie wieder gelöscht.
    #[serde(default)]
    pub new_dirs: Vec<PathBuf>,
}

/// Sendungs-ID, Fassung und Sprache; die Qualität zählt nicht.
pub type VersionKey = (String, VariantKind, String);

pub fn version_key(item: &MediaItem, variant: &Variant) -> VersionKey {
    (item.id.clone(), variant.kind, variant.language.clone())
}

/// Zustand eines Eintrags.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum JobState {
    Queued,
    Running,
    /// Geladen, wartet aufs Umcodieren.
    WaitingConvert,
    Converting,
    Paused,
    Completed,
    Failed {
        error: DownloadError,
    },
    Cancelled,
}

impl JobState {
    pub fn is_finished(&self) -> bool {
        matches!(self, JobState::Completed | JobState::Cancelled)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: JobId,
    pub spec: JobSpec,
    #[serde(flatten)]
    pub state: JobState,
    pub progress: Progress,
    /// Bisherige Wiederholungsversuche.
    pub attempts: u32,
    /// Dateigröße vor dem Umcodieren.
    #[serde(default)]
    pub original_size: Option<u64>,
    /// Nächster Versuch nach einem Fehler (Unixzeit in ms).
    #[serde(default)]
    pub retry_at: Option<u64>,
    /// Grund, aus dem ein wartender Eintrag erneut versucht wird.
    #[serde(default)]
    pub last_error: Option<DownloadError>,
    /// Fehler, die vermutlich am Eintrag selbst liegen; nur sie sind begrenzt.
    #[serde(default)]
    pub faults: u32,
    /// Freigabezeit einer gesperrten Sendung (Unixzeit in ms). Anders als `retry_at` heben
    /// „Starten“ und „Fortsetzen“ sie nicht auf.
    #[serde(default)]
    pub not_before: Option<u64>,
    /// Es wurde schon geladen: Teildatei oder Datei am Ziel stammen von diesem Eintrag.
    #[serde(default)]
    pub started: bool,
}

impl Job {
    pub fn new(id: JobId, spec: JobSpec) -> Self {
        Job {
            id,
            spec,
            state: JobState::Queued,
            progress: Progress::default(),
            attempts: 0,
            original_size: None,
            retry_at: None,
            last_error: None,
            faults: 0,
            not_before: None,
            started: false,
        }
    }

    fn clear_errors(&mut self) {
        self.attempts = 0;
        self.faults = 0;
        self.retry_at = None;
        self.last_error = None;
    }

    /// Plant den nächsten Versuch (Zustand `waiting`) oder gibt den Eintrag auf.
    fn fail(&mut self, error: &DownloadError, waiting: JobState, max_retries: u32) {
        let pick = |waits: &[u32], n: u32| waits[(n as usize).min(waits.len()) - 1];
        self.attempts += 1;
        let wait = match error.retry() {
            Retry::Always => Some(pick(&ENVIRONMENT_WAITS, self.attempts)),
            Retry::Few => {
                self.faults += 1;
                (self.faults <= max_retries).then(|| pick(&JOB_WAITS, self.faults))
            }
            Retry::Never => None,
        };
        match wait {
            Some(wait) => {
                let wait = RETRY_UNIT * wait;
                tracing::warn!("Eintrag {}: {error} – neuer Versuch in {wait:?}", self.id);
                self.state = waiting;
                self.retry_at = Some(now_ms() + wait.as_millis() as u64);
                self.last_error = Some(error.clone());
            }
            None => {
                tracing::error!("Eintrag {}: {error} – aufgegeben", self.id);
                self.state = JobState::Failed {
                    error: error.clone(),
                };
                self.retry_at = None;
                self.last_error = None;
            }
        }
    }

    /// Hartnäckig gestört: andere Einträge haben Vorrang.
    fn deferred(&self) -> bool {
        self.faults > 0 || self.attempts >= PATIENCE
    }

    /// Verbleibende Wartezeit bis zum nächsten Versuch in ms (0 = sofort).
    fn wait_ms(&self, now: u64) -> u64 {
        let wait = self.retry_at.map_or(0, |t| t.saturating_sub(now));
        // Größer als jede Wartezeit: Die Uhr wurde zurückgestellt.
        let longest = RETRY_UNIT.as_millis() as u64 * u64::from(JOB_WAITS[2]);
        let retry = if wait > longest { 0 } else { wait };
        let blocked = self.not_before.map_or(0, |t| t.saturating_sub(now));
        retry.max(if blocked > MAX_BLOCKED_MS { 0 } else { blocked })
    }
}

/// Ereignisse für die Oberfläche.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum QueueEvent {
    Changed {
        job: Box<Job>,
    },
    Removed {
        ids: Vec<JobId>,
    },
    /// Viele Einträge auf einmal geändert: Die Oberfläche lädt die Liste neu. Einzelne Ereignisse
    /// würden bei langen Listen den Kanal überlaufen lassen.
    Reload,
    Progress {
        id: JobId,
        progress: Progress,
    },
    Running {
        running: bool,
    },
    Parallelism {
        max: usize,
    },
    /// Das Zeitfenster hat begonnen oder geendet (siehe [`DownloadManager::closed_until`]).
    Window {
        #[serde(rename = "closedUntil")]
        closed_until: Option<u64>,
    },
}

/// Persistenz der Warteschlange (z. B. SQLite in `oerr-store`).
pub trait JobStore: Send + Sync {
    /// Ersetzt die gespeicherte Warteschlange.
    fn save(&self, jobs: &[Job]);
    /// Aktualisiert einen bereits gespeicherten Eintrag.
    fn update(&self, job: &Job);
}

/// Holt eine Sendung frisch vom Sender: neue Stream-Adressen und ob sie gerade gesperrt ist.
/// So kennt der Downloader die Provider nicht.
pub trait Refresher: Send + Sync {
    /// [`DownloadError::Gone`], wenn es die Sendung nicht mehr gibt.
    fn refresh<'a>(&'a self, item: &'a MediaItem) -> BoxFuture<'a, Result<MediaItem>>;
}

/// Einstellungen der Warteschlange.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct QueueConfig {
    pub max_parallel: usize,
    pub max_retries: u32,
    /// Expliziter ffmpeg-Pfad (sonst automatische Suche).
    pub ffmpeg: Option<PathBuf>,
    /// Maximale Auflösung für HLS.
    pub max_height: Option<u64>,
    /// Untertitel nach SRT umwandeln (sonst Originalformat).
    pub convert_subtitles: bool,
    /// Mehrere Dateien gleichzeitig umcodieren, wo das schneller ist (siehe [`ConvertSlots`]).
    pub parallel_convert: bool,
    /// Obergrenze für alle Downloads zusammen in Bytes/s.
    pub max_rate: Option<u64>,
    /// Nur zu bestimmten Zeiten laden (oder sonst langsamer).
    pub schedule: Option<Schedule>,
}

impl Default for QueueConfig {
    fn default() -> Self {
        QueueConfig {
            max_parallel: 3,
            max_retries: 3,
            ffmpeg: None,
            max_height: None,
            convert_subtitles: true,
            parallel_convert: true,
            max_rate: None,
            schedule: None,
        }
    }
}

pub const MAX_PARALLEL_LIMIT: usize = 10;

/// Bis zu dieser Bildhöhe laufen zwei Umcodierungen auf der CPU zusammen schneller als nacheinander
/// (Messung in `docs/leistung.md`).
const LIGHT_HEIGHT: u64 = 576;
/// Mit weniger Kernen lastet schon eine Umcodierung den Rechner aus.
const CORES_FOR_TWO: usize = 6;

/// Was eine Umcodierung belegt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConvertLoad {
    Gpu,
    /// CPU, kleines Bild: darf zu zweit laufen.
    Light,
    /// CPU, großes oder unbekanntes Bild: braucht alle Kerne.
    Heavy,
}

impl ConvertLoad {
    fn of(spec: &JobSpec, profile: Profile) -> Self {
        // Vom Sender gemeldete HLS-Höhen stimmen nicht immer; dort zählt nur die Obergrenze.
        let height = match spec.variant.format {
            StreamFormat::Mp4 | StreamFormat::Ytdlp => spec.variant.height.map(u64::from),
            StreamFormat::Hls => spec.max_height.map(u64::from),
        };
        if profile.encoder.uses_gpu() {
            ConvertLoad::Gpu
        } else if height.is_some_and(|h| h <= LIGHT_HEIGHT) {
            ConvertLoad::Light
        } else {
            ConvertLoad::Heavy
        }
    }
}

/// Vergibt Plätze fürs Umcodieren in Listenreihenfolge: höchstens eine Datei auf der GPU und daneben
/// eine große oder zwei kleine auf der CPU. Wer warten muss, wird nicht von späteren überholt.
struct ConvertSlots {
    parallel: bool,
    cores: usize,
    running: Vec<ConvertLoad>,
    gpu_waits: bool,
    cpu_waits: bool,
}

impl ConvertSlots {
    fn new(parallel: bool, cores: usize, running: impl IntoIterator<Item = ConvertLoad>) -> Self {
        ConvertSlots {
            parallel,
            cores,
            running: running.into_iter().collect(),
            gpu_waits: false,
            cpu_waits: false,
        }
    }

    fn take(&mut self, load: ConvertLoad) -> bool {
        let gpu = load == ConvertLoad::Gpu;
        let mut same = self
            .running
            .iter()
            .filter(|l| (**l == ConvertLoad::Gpu) == gpu);
        let free = if !self.parallel {
            self.running.is_empty()
        } else if gpu {
            !self.gpu_waits && same.next().is_none()
        } else {
            let both_light = load == ConvertLoad::Light && self.cores >= CORES_FOR_TWO;
            !self.cpu_waits
                && match (same.next(), same.next()) {
                    (None, _) => true,
                    (Some(ConvertLoad::Light), None) => both_light,
                    _ => false,
                }
        };
        if free {
            self.running.push(load);
        } else if gpu {
            self.gpu_waits = true;
        } else {
            self.cpu_waits = true;
        }
        free
    }
}

/// Treiber und Fernzugriff können ändern, was die Grafikkarte kann.
const GPU_VALID: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GpuCheck {
    Idle,
    /// Ein Eintrag wartet auf das Ergebnis.
    Wanted,
    Running,
}

struct State {
    jobs: Vec<Job>,
    running: bool,
    active: HashMap<JobId, CancellationToken>,
    /// Laufende Umcodierungen; sie zählen nicht zur Zahl gleichzeitiger Downloads.
    converting: HashMap<JobId, (ConvertLoad, Profile)>,
    /// AV1-Encoder der Grafikkarte (`None`: kann es nicht) und wann das geprüft wurde.
    gpu: Option<(Option<Encoder>, Instant)>,
    gpu_check: GpuCheck,
    /// Voraussichtlicher Platzbedarf laufender Einträge in Bytes.
    expected: HashMap<JobId, u64>,
    next_id: JobId,
    config: QueueConfig,
    /// Außerhalb des Zeitfensters: dessen nächster Beginn (Unixzeit in ms).
    closed_until: Option<u64>,
    /// „Jetzt laden“ setzt das Zeitfenster bis zu seinem nächsten Beginn außer Kraft.
    ignore_schedule: bool,
}

impl State {
    /// Sieht nach dem Zeitfenster und liefert die jetzt gültige Datenrate.
    fn check_schedule(&mut self) -> Option<u64> {
        let now = chrono::Local::now();
        let schedule = self.config.schedule;
        let outside = schedule.filter(|s| !s.is_open(now));
        if outside.is_none() {
            self.ignore_schedule = false;
        }
        let outside = outside.filter(|_| !self.ignore_schedule);
        self.closed_until = outside
            .filter(|s| s.outside_rate.is_none())
            .map(|s| s.opens_at(now));
        let slower = outside.and_then(|s| s.outside_rate);
        [self.config.max_rate, slower].into_iter().flatten().min()
    }

    fn taken_by_others(&self, id: JobId) -> HashSet<String> {
        self.jobs
            .iter()
            .filter(|j| j.id != id && j.state != JobState::Cancelled)
            .map(|j| path_key(&j.spec.target))
            .collect()
    }

    /// Lädt schon ein anderer Eintrag in dieselbe Teildatei (etwa nach Abbrechen, erneutem
    /// Einreihen und Fortsetzen), bekommt dieser einen eigenen Namen.
    fn avoid_shared_target(&mut self, i: usize) {
        let job = &self.jobs[i];
        if job.started {
            return;
        }
        let key = path_key(&job.spec.target);
        let shared = self.jobs.iter().any(|o| {
            o.id != job.id
                && (o.started || self.active.contains_key(&o.id))
                && !o.state.is_finished()
                && path_key(&o.spec.target) == key
        });
        if shared {
            let target = free_target(&job.spec.target, &self.taken_by_others(job.id));
            self.jobs[i].spec.target = target;
        }
    }

    /// Gerät und Einstellung fürs Umcodieren. `None`: Erst muss die Grafikkarte geprüft werden.
    fn profile(&mut self, conv: ConvertSpec) -> Option<Profile> {
        if !conv.method.wants_gpu() {
            return Some(conv.method.profile(None));
        }
        match self.gpu {
            Some((gpu, at)) if at.elapsed() < GPU_VALID => Some(conv.method.profile(gpu)),
            _ => {
                if self.gpu_check == GpuCheck::Idle {
                    self.gpu_check = GpuCheck::Wanted;
                }
                None
            }
        }
    }

    /// Startet, was jetzt laufen darf. Liefert außerdem, wann der nächste wartende Eintrag fällig ist.
    fn start_due(&mut self, cores: usize) -> (Vec<(Job, CancellationToken)>, Duration) {
        let mut started = Vec::new();
        if !self.running {
            return (started, MAX_NAP);
        }
        let mut slots = ConvertSlots::new(
            self.config.parallel_convert,
            cores,
            self.converting.values().map(|(load, _)| *load),
        );
        let now = now_ms();
        let mut nap = MAX_NAP;
        for deferred in [false, true] {
            for i in 0..self.jobs.len() {
                let job = &self.jobs[i];
                let waiting = matches!(job.state, JobState::Queued | JobState::WaitingConvert);
                if !waiting || job.deferred() != deferred || self.active.contains_key(&job.id) {
                    continue;
                }
                let wait = job.wait_ms(now);
                if wait > 0 {
                    nap = nap.min(Duration::from_millis(wait));
                    continue;
                }
                let downloads = self.active.len() - self.converting.len();
                let next = if job.state == JobState::Queued {
                    if self.closed_until.is_some() || downloads >= self.config.max_parallel {
                        continue;
                    }
                    self.avoid_shared_target(i);
                    JobState::Running
                } else {
                    let conv = job.spec.convert.unwrap_or_default();
                    let Some(profile) = self.profile(conv) else {
                        continue;
                    };
                    let job = &self.jobs[i];
                    let load = ConvertLoad::of(&job.spec, profile);
                    if !slots.take(load) {
                        continue;
                    }
                    self.converting.insert(job.id, (load, profile));
                    JobState::Converting
                };
                let job = &mut self.jobs[i];
                job.state = next;
                job.retry_at = None;
                job.not_before = None;
                let token = CancellationToken::new();
                self.active.insert(job.id, token.clone());
                started.push((job.clone(), token));
                // Der Start selbst sieht noch, ob es einen früheren Versuch gab.
                job.started = true;
            }
        }
        (started, nap)
    }
}

struct Inner {
    state: Mutex<State>,
    events: broadcast::Sender<QueueEvent>,
    wake: Notify,
    client: reqwest::Client,
    store: Option<Arc<dyn JobStore>>,
    /// Hält Lesen und Speichern zusammen, damit kein älterer Stand einen neueren überschreibt.
    saving: Mutex<()>,
    refresher: OnceLock<Arc<dyn Refresher>>,
    ytdlp: OnceLock<Arc<Ytdlp>>,
    /// Beginn der Freigabezeit zu Alter und Unixzeit (Tests stellen die Uhr).
    release: fn(u32, u64) -> u64,
    /// Freier Platz an einem Ort (Tests geben ihn vor).
    free: fn(&Path) -> Option<u64>,
    limiter: Arc<Limiter>,
}

/// Verwaltet die Warteschlange. Günstig klonbar.
#[derive(Clone)]
pub struct DownloadManager {
    inner: Arc<Inner>,
}

impl DownloadManager {
    pub fn new(
        config: QueueConfig,
        client: reqwest::Client,
        store: Option<Arc<dyn JobStore>>,
    ) -> Self {
        Self::with_world(config, client, store, youth::release_ms, limit::free_space)
    }

    pub(crate) fn with_world(
        config: QueueConfig,
        client: reqwest::Client,
        store: Option<Arc<dyn JobStore>>,
        release: fn(u32, u64) -> u64,
        free: fn(&Path) -> Option<u64>,
    ) -> Self {
        let limiter = Arc::new(Limiter::default());
        limiter.set_rate(config.max_rate);
        let (events, _) = broadcast::channel(1024);
        DownloadManager {
            inner: Arc::new(Inner {
                state: Mutex::new(State {
                    jobs: Vec::new(),
                    running: false,
                    active: HashMap::new(),
                    converting: HashMap::new(),
                    gpu: None,
                    gpu_check: GpuCheck::Idle,
                    expected: HashMap::new(),
                    next_id: 1,
                    config: QueueConfig {
                        max_parallel: config.max_parallel.clamp(1, MAX_PARALLEL_LIMIT),
                        ..config
                    },
                    closed_until: None,
                    ignore_schedule: false,
                }),
                events,
                wake: Notify::new(),
                client,
                store,
                saving: Mutex::new(()),
                refresher: OnceLock::new(),
                ytdlp: OnceLock::new(),
                release,
                free,
                limiter,
            }),
        }
    }

    /// Legt fest, wer abgelaufene Adressen erneuert (einmal, vor dem ersten Start).
    pub fn set_refresher(&self, refresher: Arc<dyn Refresher>) {
        let _ = self.inner.refresher.set(refresher);
    }

    /// Legt das yt-dlp für Einträge mit [`StreamFormat::Ytdlp`] fest (einmal).
    pub fn set_ytdlp(&self, tool: Arc<Ytdlp>) {
        let _ = self.inner.ytdlp.set(tool);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<QueueEvent> {
        self.inner.events.subscribe()
    }

    fn emit(&self, e: QueueEvent) {
        let _ = self.inner.events.send(e);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.inner.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn persist(&self) {
        if let Some(store) = &self.inner.store {
            let _saving = self.inner.saving.lock().unwrap_or_else(|p| p.into_inner());
            let jobs = self.snapshot();
            store.save(&jobs);
        }
    }

    fn persist_job(&self, id: JobId) {
        if let Some(store) = &self.inner.store {
            let _saving = self.inner.saving.lock().unwrap_or_else(|p| p.into_inner());
            let job = self.lock().jobs.iter().find(|j| j.id == id).cloned();
            if let Some(job) = job {
                store.update(&job);
            }
        }
    }

    /// Ändert Einträge unter Sperre, ohne sie zu melden oder zu speichern.
    fn modify(
        &self,
        ids: &[JobId],
        mut f: impl FnMut(&mut Job, &mut HashMap<JobId, CancellationToken>),
    ) -> Vec<JobId> {
        let wanted: HashSet<JobId> = ids.iter().copied().collect();
        let mut st = self.lock();
        let State { jobs, active, .. } = &mut *st;
        jobs.iter_mut()
            .filter(|j| wanted.contains(&j.id))
            .map(|job| {
                f(job, active);
                job.id
            })
            .collect()
    }

    /// Meldet und speichert geänderte Einträge.
    fn publish(&self, changed: &[JobId]) {
        match changed {
            [] => return,
            [id] => {
                let job = self.lock().jobs.iter().find(|j| j.id == *id).cloned();
                if let Some(job) = job {
                    self.emit(QueueEvent::Changed { job: Box::new(job) });
                }
                self.persist_job(*id);
            }
            _ => {
                self.emit(QueueEvent::Reload);
                self.persist();
            }
        }
        self.inner.wake.notify_one();
    }

    /// Ändert Einträge, meldet und speichert sie; liefert die Anzahl der gefundenen.
    fn update(
        &self,
        ids: &[JobId],
        f: impl FnMut(&mut Job, &mut HashMap<JobId, CancellationToken>),
    ) -> usize {
        let changed = self.modify(ids, f);
        self.publish(&changed);
        changed.len()
    }

    /// Stellt eine gespeicherte Warteschlange wieder her (laufende → wartend).
    pub fn restore(&self, jobs: Vec<Job>) {
        let mut st = self.lock();
        for mut j in jobs {
            // In älteren Versionen gespeicherte Einträge kennen `started` nicht.
            j.started |= matches!(
                j.state,
                JobState::Running
                    | JobState::WaitingConvert
                    | JobState::Converting
                    | JobState::Failed { .. }
            ) || http::part_path(&j.spec.target).exists()
                || ytdlp::work_dir(&j.spec.target).exists();
            if j.state == JobState::Running {
                j.state = JobState::Queued;
            }
            if j.state == JobState::Converting {
                j.state = JobState::WaitingConvert;
                j.progress = Progress::default();
            }
            j.progress.bytes_per_sec = 0.0;
            st.next_id = st.next_id.max(j.id + 1);
            st.jobs.push(j);
        }
    }

    /// Fügt Downloads hinzu (Status „wartend“).
    pub fn add(&self, specs: Vec<JobSpec>) -> Vec<JobId> {
        let added: Vec<Job> = {
            let mut st = self.lock();
            specs
                .into_iter()
                .map(|spec| {
                    let mut job = Job::new(st.next_id, spec);
                    let now = now_ms();
                    job.not_before = (job.spec.item.blocked_age())
                        .map(|age| (self.inner.release)(age, now))
                        .filter(|t| *t > now);
                    st.next_id += 1;
                    st.jobs.push(job.clone());
                    job
                })
                .collect()
        };
        let ids = added.iter().map(|j| j.id).collect();
        match <[Job; 1]>::try_from(added) {
            Ok([job]) => self.emit(QueueEvent::Changed { job: Box::new(job) }),
            Err(_) => self.emit(QueueEvent::Reload),
        }
        self.persist();
        self.inner.wake.notify_one();
        ids
    }

    pub fn snapshot(&self) -> Vec<Job> {
        self.lock().jobs.clone()
    }

    /// Läuft gerade etwas, oder steht ein automatischer Versuch aus?
    pub fn is_busy(&self) -> bool {
        let st = self.lock();
        let waiting = |j: &Job| matches!(j.state, JobState::Queued | JobState::WaitingConvert);
        !st.active.is_empty() || (st.running && st.jobs.iter().any(waiting))
    }

    /// Laden pausiert wegen des Zeitfensters bis dahin (Unixzeit in ms).
    pub fn closed_until(&self) -> Option<u64> {
        self.lock().closed_until
    }

    /// Lädt trotz Zeitfenster, bis es das nächste Mal beginnt.
    pub fn ignore_schedule(&self) {
        self.lock().ignore_schedule = true;
        self.inner.wake.notify_one();
    }

    /// Wendet das Zeitfenster an: Datenrate setzen und bei dessen Ende laufende Downloads anhalten.
    /// Sie warten dann wieder und machen später an derselben Stelle weiter.
    fn apply_schedule(&self) {
        let (before, now, stop) = {
            let mut st = self.lock();
            let before = st.closed_until;
            let rate = st.check_schedule();
            self.inner.limiter.set_rate(rate);
            let mut stop = Vec::new();
            if st.closed_until.is_some() {
                let downloads = st.active.iter();
                let downloads = downloads.filter(|(id, _)| !st.converting.contains_key(*id));
                stop.extend(downloads.map(|(_, token)| token.clone()));
            }
            (before, st.closed_until, stop)
        };
        stop.iter().for_each(CancellationToken::cancel);
        if before != now {
            tracing::info!(
                "Zeitfenster: {}",
                if now.is_some() {
                    "Laden pausiert"
                } else {
                    "Laden erlaubt"
                }
            );
            self.emit(QueueEvent::Window { closed_until: now });
        }
    }

    pub fn is_running(&self) -> bool {
        self.lock().running
    }

    pub fn config(&self) -> QueueConfig {
        self.lock().config.clone()
    }

    /// Ziele aller nicht abgebrochenen Einträge als [`path_key`] (für die Kollisionsprüfung neuer Dateinamen).
    pub fn reserved_targets(&self) -> HashSet<String> {
        self.lock().taken_by_others(0)
    }

    /// Sendungen, die noch geladen oder umcodiert werden (auch pausierte), je Fassung und Sprache.
    pub fn pending_versions(&self) -> HashSet<VersionKey> {
        let st = self.lock();
        let open = |j: &&Job| !j.state.is_finished() && !matches!(j.state, JobState::Failed { .. });
        st.jobs
            .iter()
            .filter(open)
            .map(|j| version_key(&j.spec.item, &j.spec.variant))
            .collect()
    }

    /// Startet die Warteschlange; nach Fehlern wartende Einträge kommen sofort an die Reihe.
    pub fn start(&self) {
        let waited = {
            let mut st = self.lock();
            st.running = true;
            let waits = st.jobs.iter_mut().map(|j| j.retry_at.take().is_some());
            waits.filter(|w| *w).count() > 0
        };
        self.emit(QueueEvent::Running { running: true });
        if waited {
            self.emit(QueueEvent::Reload);
            self.persist();
        }
        self.inner.wake.notify_one();
    }

    /// Pausiert die Warteschlange; laufende Downloads werden unterbrochen und später fortgesetzt.
    pub fn pause_all(&self) {
        let tokens: Vec<_> = {
            let mut st = self.lock();
            st.running = false;
            st.active.values().cloned().collect()
        };
        for t in tokens {
            t.cancel();
        }
        self.emit(QueueEvent::Running { running: false });
    }

    pub fn set_max_parallel(&self, n: usize) {
        let n = n.clamp(1, MAX_PARALLEL_LIMIT);
        self.lock().config.max_parallel = n;
        self.emit(QueueEvent::Parallelism { max: n });
        self.inner.wake.notify_one();
    }

    pub fn set_config(&self, config: QueueConfig) {
        let n = config.max_parallel.clamp(1, MAX_PARALLEL_LIMIT);
        let mut state = self.lock();
        if state.config.ffmpeg != config.ffmpeg {
            state.gpu = None;
        }
        state.config = QueueConfig {
            max_parallel: n,
            ..config
        };
        drop(state);
        self.emit(QueueEvent::Parallelism { max: n });
        self.inner.wake.notify_one();
    }

    /// Pausiert laufende und wartende Einträge.
    pub fn pause(&self, ids: &[JobId]) -> usize {
        self.update(ids, |job, active| {
            if matches!(
                job.state,
                JobState::Running
                    | JobState::Queued
                    | JobState::WaitingConvert
                    | JobState::Converting
            ) {
                job.state = JobState::Paused;
                job.retry_at = None;
                if let Some(t) = active.get(&job.id) {
                    t.cancel();
                }
            }
        })
    }

    /// Setzt pausierte, fehlgeschlagene oder abgebrochene Einträge wieder auf „wartend“; nach einem
    /// Fehler wartende kommen sofort an die Reihe.
    pub fn resume(&self, ids: &[JobId]) -> usize {
        self.update(ids, |job, _| {
            if matches!(
                job.state,
                JobState::Paused | JobState::Failed { .. } | JobState::Cancelled
            ) {
                // Beim Abbrechen wurde die Teildatei gelöscht.
                job.started &= job.state != JobState::Cancelled;
                job.state = JobState::Queued;
                job.clear_errors();
            } else if job.retry_at.is_some() {
                job.clear_errors();
            }
        })
    }

    /// Bricht Einträge ab und löscht ihre Teildateien. Ist die Datei schon geladen, entfällt nur
    /// das Umcodieren.
    pub fn cancel(&self, ids: &[JobId]) -> usize {
        let changed = self.stop(ids);
        self.publish(&changed);
        changed.len()
    }

    fn stop(&self, ids: &[JobId]) -> Vec<JobId> {
        let mut parts = Vec::new();
        let changed = self.modify(ids, |job, active| {
            let token = active.get(&job.id);
            if matches!(job.state, JobState::WaitingConvert | JobState::Converting) {
                job.state = JobState::Completed;
                job.spec.convert = None;
                job.clear_errors();
                let size = std::fs::metadata(&job.spec.target).map_or(0, |m| m.len());
                job.progress = finished(size);
            } else if !job.state.is_finished() {
                job.state = JobState::Cancelled;
                job.clear_errors();
                // Läuft der Job noch, räumt der Worker nach dem Abbruch selbst auf.
                if token.is_none() {
                    parts.push((job.spec.target.clone(), job.spec.new_dirs.clone()));
                }
            } else {
                return;
            }
            if let Some(t) = token {
                t.cancel();
            }
        });
        for (target, dirs) in parts {
            self.clean_up(&target, &dirs);
        }
        changed
    }

    /// Löscht die Teildatei und die dafür angelegten, noch leeren Ordner. Ordner, in die ein
    /// anderer Eintrag noch laden will, bleiben stehen.
    fn clean_up(&self, target: &Path, new_dirs: &[PathBuf]) {
        if let Err(e) = http::remove_part(target) {
            tracing::warn!("Teildatei zu {target:?} nicht gelöscht: {e}");
        }
        let wanted: Vec<PathBuf> = (self.lock().jobs.iter())
            .filter(|j| !j.state.is_finished())
            .map(|j| j.spec.target.clone())
            .collect();
        for dir in new_dirs {
            if !wanted.iter().any(|t| t.starts_with(dir)) {
                // Schlägt bei nicht leeren Ordnern fehl; genau das ist gewollt.
                let _ = std::fs::remove_dir(dir);
            }
        }
    }

    /// Entfernt Einträge aus der Liste (bricht sie vorher ab).
    pub fn remove(&self, ids: &[JobId]) -> usize {
        let ids = self.stop(ids);
        let gone: HashSet<JobId> = ids.iter().copied().collect();
        self.lock().jobs.retain(|j| !gone.contains(&j.id));
        let n = ids.len();
        if n > 0 {
            self.emit(QueueEvent::Removed { ids });
            self.persist();
        }
        n
    }

    /// Entfernt alle fertigen und abgebrochenen Einträge.
    pub fn clear_finished(&self) -> Vec<JobId> {
        let ids: Vec<JobId> = {
            let mut st = self.lock();
            let ids = st
                .jobs
                .iter()
                .filter(|j| j.state.is_finished())
                .map(|j| j.id)
                .collect();
            st.jobs.retain(|j| !j.state.is_finished());
            ids
        };
        if !ids.is_empty() {
            self.emit(QueueEvent::Removed { ids: ids.clone() });
            self.persist();
        }
        ids
    }

    /// Verschiebt einen Eintrag an Position `to` (0 = vorne).
    pub fn move_job(&self, id: JobId, to: usize) -> bool {
        let moved = {
            let mut st = self.lock();
            match st.jobs.iter().position(|j| j.id == id) {
                Some(from) => {
                    let job = st.jobs.remove(from);
                    let to = to.min(st.jobs.len());
                    st.jobs.insert(to, job);
                    true
                }
                None => false,
            }
        };
        if moved {
            self.persist();
        }
        moved
    }

    /// Scheduler-Schleife; einmal pro Manager starten (`tokio::spawn(manager.clone().run())`).
    pub async fn run(self) {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        loop {
            self.apply_schedule();
            let (to_start, nap) = self.lock().start_due(cores);
            self.check_gpu();
            for (job, token) in to_start {
                let id = job.id;
                self.emit(QueueEvent::Changed {
                    job: Box::new(job.clone()),
                });
                self.persist_job(id);
                if job.state == JobState::Converting {
                    tokio::spawn(self.clone().convert_work(id, job.spec, token));
                } else {
                    tokio::spawn(self.clone().work(id, job, token));
                }
            }
            tokio::select! {
                _ = self.inner.wake.notified() => {}
                _ = tokio::time::sleep(nap) => {}
            }
        }
    }

    /// Prüft die Grafikkarte nebenher, wenn ein Eintrag darauf wartet.
    fn check_gpu(&self) {
        let mut state = self.lock();
        if state.gpu_check != GpuCheck::Wanted {
            return;
        }
        state.gpu_check = GpuCheck::Running;
        let configured = state.config.ffmpeg.clone();
        drop(state);
        let me = self.clone();
        tokio::spawn(async move {
            let gpu = match ffmpeg::locate(configured.as_deref()) {
                Some(f) => convert::find_gpu(&f).await,
                None => None,
            };
            tracing::info!("AV1 auf der Grafikkarte: {gpu:?}");
            let mut state = me.lock();
            state.gpu_check = GpuCheck::Idle;
            state.gpu = Some((gpu, Instant::now()));
            drop(state);
            me.inner.wake.notify_one();
        });
    }

    #[cfg(test)]
    pub(crate) fn assume_gpu(&self, gpu: Option<Encoder>) {
        self.lock().gpu = Some((gpu, Instant::now()));
    }

    fn progress_fn(&self, id: JobId) -> ProgressFn {
        let me = self.clone();
        Arc::new(move |p: Progress| {
            if let Some(job) = me.lock().jobs.iter_mut().find(|j| j.id == id) {
                job.progress = p;
            }
            me.emit(QueueEvent::Progress { id, progress: p });
        })
    }

    /// Prüft den Platz für eine Datei, die `copies`-mal Platz braucht. Berücksichtigt, was die
    /// anderen laufenden Einträge noch schreiben werden.
    fn space_fn(&self, id: JobId, target: PathBuf, copies: u64) -> SpaceFn {
        let me = self.clone();
        Arc::new(move |size| {
            let Some(free) = (me.inner.free)(&target) else {
                return Ok(());
            };
            let expected = size * copies;
            let mut state = me.lock();
            let others: f64 = state
                .jobs
                .iter()
                .filter(|j| j.id != id)
                .filter_map(|j| {
                    let left = 1.0 - j.progress.fraction.unwrap_or(0.0).min(1.0);
                    Some(*state.expected.get(&j.id)? as f64 * left)
                })
                .sum();
            let needed = expected.saturating_sub(http::part_size(&target));
            if needed + others as u64 + limit::RESERVE > free {
                return Err(DownloadError::Space { needed, free });
            }
            state.expected.insert(id, expected);
            Ok(())
        })
    }

    /// Ziele der anderen Einträge, frisch abgefragt.
    fn taken_fn(&self, id: JobId) -> TakenFn {
        let me = self.clone();
        Arc::new(move || me.lock().taken_by_others(id))
    }

    async fn convert_work(self, id: JobId, spec: JobSpec, token: CancellationToken) {
        let chosen = self.lock().converting.get(&id).map(|(_, p)| *p);
        let profile = chosen.unwrap_or(convert::Method::Av1.profile(None));
        self.update(&[id], |job, _| {
            job.original_size = std::fs::metadata(&spec.target).ok().map(|m| m.len());
            job.progress = Progress::default();
        });
        let config = self.config();
        let (progress, taken) = (self.progress_fn(id), self.taken_fn(id));
        let space = self.space_fn(id, spec.target.clone(), 1);
        let client = self.inner.client.clone();
        let result = guarded(async move {
            let ffmpeg =
                ffmpeg::locate(config.ffmpeg.as_deref()).ok_or(DownloadError::FfmpegMissing)?;
            let container = spec.convert.unwrap_or_default().container;
            if let Ok(original) = std::fs::metadata(&spec.target) {
                space(original.len())?;
            }
            convert::convert(
                &client, &ffmpeg, &spec, profile, container, &token, progress, &taken,
            )
            .await
        })
        .await;
        let max_retries = self.config().max_retries;
        self.lock().converting.remove(&id);
        if let Ok((path, size)) = &result {
            tracing::info!("Eintrag {id}: umcodiert, {size} Bytes, {path:?}");
        }
        self.finish(id, |job| match &result {
            Ok((path, size)) => {
                job.state = JobState::Completed;
                job.spec.target = path.clone();
                job.progress = finished(*size);
                job.clear_errors();
            }
            // Pausiert oder abgebrochen: Der Zustand steht schon fest.
            Err(_) if job.state != JobState::Converting => {}
            // Pause aller Downloads: beim nächsten Start von vorn umcodieren.
            Err(DownloadError::Cancelled) => {
                job.state = JobState::WaitingConvert;
                job.progress = Progress::default();
            }
            Err(e) => {
                job.progress = Progress::default();
                job.fail(e, JobState::WaitingConvert, max_retries);
            }
        });
        self.inner.wake.notify_one();
    }

    /// Gibt den Platz eines Eintrags frei und setzt im selben Schritt den neuen Zustand; dazwischen
    /// könnte er sonst ein zweites Mal starten. `false`, wenn er nicht mehr in der Liste steht.
    fn finish(&self, id: JobId, mut f: impl FnMut(&mut Job)) -> bool {
        self.lock().expected.remove(&id);
        let found = self.update(&[id], |job, active| {
            active.remove(&id);
            f(job);
        });
        if found == 0 {
            self.lock().active.remove(&id);
        }
        found > 0
    }

    /// Ein Ladeversuch. Bei einem Fehler gibt der Eintrag seinen Platz frei und kommt später
    /// wieder an die Reihe ([`Job::fail`]).
    async fn work(self, id: JobId, job: Job, token: CancellationToken) {
        let target = job.spec.target.clone();
        let new_dirs = job.spec.new_dirs.clone();
        tracing::info!("Eintrag {id}: lädt {target:?}");
        let before = http::part_size(&target);
        let max_retries = self.config().max_retries;
        let me = self.clone();
        let result = guarded(async move { me.execute(job, &token).await }).await;

        let mut remove_part = false;
        let part_size = http::part_size(&target);
        let found = self.finish(id, |job| {
            if result.is_err() && part_size == 0 {
                job.started = false;
            }
            match &result {
                Ok((path, size)) => {
                    job.state = if job.spec.convert.is_some() {
                        JobState::WaitingConvert
                    } else {
                        JobState::Completed
                    };
                    job.spec.target = path.clone();
                    job.progress = finished(*size);
                    job.clear_errors();
                }
                Err(e) => match job.state {
                    // Globale Pause: später fortsetzen.
                    JobState::Running if *e == DownloadError::Cancelled => {
                        job.state = JobState::Queued;
                    }
                    JobState::Running if matches!(e, DownloadError::Blocked { .. }) => {
                        if let DownloadError::Blocked { until, .. } = e {
                            job.not_before = Some(*until);
                        }
                        job.state = JobState::Queued;
                    }
                    JobState::Running => {
                        // Ging es seit dem letzten Versuch voran, zählt der Abbruch als erster.
                        if part_size > before + MIN_ADVANCE {
                            job.attempts = 0;
                        }
                        job.fail(e, JobState::Queued, max_retries);
                    }
                    JobState::Cancelled => remove_part = true,
                    // Inzwischen pausiert.
                    _ => {}
                },
            }
        });
        // Während des Ladens aus der Liste entfernt: Teildatei ebenfalls löschen.
        if remove_part || (!found && result.is_err()) {
            self.clean_up(&target, &new_dirs);
        }
        match &result {
            Ok((path, size)) => tracing::info!("Eintrag {id}: geladen, {size} Bytes, {path:?}"),
            Err(DownloadError::Cancelled) => tracing::info!("Eintrag {id}: angehalten"),
            Err(_) => {} // Steht schon in `Job::fail`.
        }
        self.inner.wake.notify_one();
    }
}

/// Fängt Abstürze ab, damit ein Eintrag seinen Platz nie dauerhaft belegt.
async fn guarded<T: Send + 'static>(
    work: impl Future<Output = Result<T>> + Send + 'static,
) -> Result<T> {
    match tokio::spawn(work).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Auftrag abgestürzt: {e}");
            Err(DownloadError::Content("interner Fehler".into()))
        }
    }
}

fn finished(size: u64) -> Progress {
    Progress {
        downloaded: size,
        total: Some(size),
        fraction: Some(1.0),
        bytes_per_sec: 0.0,
    }
}

/// Zeigen beide Adressen auf dieselbe Datei? Server und Zugangsdaten dürfen sich unterscheiden.
fn same_file(a: &str, b: &str) -> bool {
    let path = |u: &str| url::Url::parse(u).map(|u| u.path().to_string());
    matches!((path(a), path(b)), (Ok(a), Ok(b)) if a == b)
}

impl DownloadManager {
    /// Führt einen einzelnen Download aus (Video, danach optional Untertitel). Liefert den Pfad,
    /// denn ist das Ziel inzwischen belegt, bekommt die Datei eine Nummer.
    async fn execute(&self, job: Job, cancel: &CancellationToken) -> Result<(PathBuf, u64)> {
        let client = &self.inner.client;
        let config = self.config();
        let mut spec = job.spec;
        let part = http::part_path(&spec.target);
        let loaded = std::fs::metadata(&spec.target).map_or(0, |m| m.len());
        // Schon geladen (Absturz kurz vor der Statusänderung, gescheitertes Umcodieren). Ohne eigenen
        // früheren Versuch oder neben einer Teildatei ist es eine fremde Datei.
        let (path, size) = if job.started && loaded > 0 && !part.exists() {
            (spec.target.clone(), loaded)
        } else {
            let youth = spec.item.youth_age().is_some();
            // Nach einem Fehler am Eintrag hilft oft eine neue Adresse (HLS meldet abgelaufene
            // Segmente nur als Lücke).
            let mut renewed = youth || spec.variant.url.is_empty() || job.faults > 0;
            if renewed {
                self.renew(job.id, &mut spec, cancel).await?;
            }
            let mut tried = Vec::new();
            let size = loop {
                match self.load(job.id, &config, &spec, cancel).await {
                    Err(e) if e.is_gone() => {
                        tried.push(spec.variant.url.clone());
                        if !renewed {
                            renewed = true;
                            self.renew(job.id, &mut spec, cancel).await?;
                        }
                        if tried.contains(&spec.variant.url)
                            && !self.use_alternative(job.id, &mut spec, &tried)?
                        {
                            return Err(e);
                        }
                    }
                    result => break result?,
                }
            };
            (place(&part, &spec.target, &self.taken_fn(job.id))?, size)
        };
        if let Some(sub) = &spec.subtitle {
            for wait in SUBTITLE_WAITS {
                let Err(e) = save_subtitle(client, sub, &path, config.convert_subtitles).await
                else {
                    break;
                };
                tracing::warn!("Untertitel für {path:?} fehlgeschlagen: {e}");
                tokio::select! {
                    _ = tokio::time::sleep(RETRY_UNIT * wait) => {}
                    _ = cancel.cancelled() => break,
                }
            }
        }
        Ok((path, size))
    }

    /// Lädt das Video in die Teildatei.
    async fn load(
        &self,
        id: JobId,
        config: &QueueConfig,
        spec: &JobSpec,
        cancel: &CancellationToken,
    ) -> Result<u64> {
        let client = &self.inner.client;
        let on_progress = self.progress_fn(id);
        // HLS und yt-dlp brauchen beim Zusammenfügen kurz den doppelten Platz, das Umcodieren ebenso.
        let joined = spec.variant.format != StreamFormat::Mp4;
        let copies = 1 + u64::from(joined || spec.convert.is_some());
        let open = |j: &Job| matches!(j.state, JobState::Queued | JobState::Running);
        let open = self.lock().jobs.iter().filter(|j| open(j)).count();
        let budget = Budget {
            limiter: self.inner.limiter.clone(),
            space: self.space_fn(id, spec.target.clone(), copies),
            parallel: open.min(config.max_parallel),
        };
        match spec.variant.format {
            StreamFormat::Mp4 => {
                http::download_file(
                    client,
                    &spec.variant.url,
                    &spec.target,
                    &budget,
                    cancel,
                    on_progress,
                )
                .await
            }
            StreamFormat::Ytdlp => {
                let tool = self.inner.ytdlp.get().ok_or(DownloadError::YtdlpMissing)?;
                let ffmpeg =
                    ffmpeg::locate(config.ffmpeg.as_deref()).ok_or(DownloadError::FfmpegMissing)?;
                if let Some(secs) = spec.item.duration_secs {
                    // Vorab nicht bekannt, deshalb übliche Bitraten.
                    let bits = match spec.variant.height.unwrap_or(720) {
                        1000.. => 5_000_000,
                        700.. => 3_000_000,
                        _ => 1_500_000,
                    };
                    (budget.space)(bits / 8 * secs)?;
                }
                let share = budget.share();
                tool.download(
                    &ffmpeg,
                    &spec.variant,
                    &spec.target,
                    share.as_ref().map(|s| s.rate),
                    cancel,
                    on_progress,
                )
                .await
            }
            StreamFormat::Hls => {
                let ffmpeg =
                    ffmpeg::locate(config.ffmpeg.as_deref()).ok_or(DownloadError::FfmpegMissing)?;
                hls::download_hls(
                    client,
                    &ffmpeg,
                    &spec.variant.url,
                    &spec.target,
                    hls_limit(config.max_height, spec.max_height),
                    spec.variant.kind,
                    spec.item.duration_secs,
                    &budget,
                    cancel,
                    on_progress,
                )
                .await
            }
        }
    }

    /// Fragt den Sender nach der aktuellen Adresse und ob die Sendung gerade freigegeben ist.
    async fn renew(&self, id: JobId, spec: &mut JobSpec, cancel: &CancellationToken) -> Result<()> {
        // yt-dlp ermittelt die Adressen bei jedem Start selbst.
        if spec.variant.format == StreamFormat::Ytdlp {
            return Ok(());
        }
        let blocked = |age| {
            let now = now_ms();
            let open = (self.inner.release)(age, now);
            // Laut Uhr schon frei, laut Sender nicht: bald noch einmal fragen.
            let until = if open > now {
                open
            } else {
                now + (RETRY_UNIT * BLOCKED_WAIT).as_millis() as u64
            };
            DownloadError::Blocked { age, until }
        };
        let Some(refresher) = self.inner.refresher.get() else {
            return match spec.item.blocked_age() {
                Some(age) if (self.inner.release)(age, now_ms()) > now_ms() => Err(blocked(age)),
                _ => Ok(()),
            };
        };
        let fresh = tokio::select! {
            fresh = refresher.refresh(&spec.item) => fresh?,
            _ = cancel.cancelled() => return Err(DownloadError::Cancelled),
        };
        match fresh.restriction {
            Some(Restriction::Age { age, blocked: true }) => return Err(blocked(age)),
            Some(Restriction::Region) => return Err(DownloadError::Region),
            _ => {}
        }
        if fresh.variants.is_empty() {
            return Err(DownloadError::Gone);
        }
        let variant = find_again(&spec.variant, &fresh.variants)
            .ok_or_else(|| {
                DownloadError::Content("die gewählte Fassung gibt es nicht mehr".into())
            })?
            .clone();
        if spec.want_subtitle || spec.subtitle.is_some() {
            let best = subtitles::best_source(&fresh.subtitles).cloned();
            spec.subtitle = best.or(spec.subtitle.take());
        }
        spec.item.variants = fresh.variants;
        spec.item.subtitles = fresh.subtitles;
        spec.item.duration_secs = fresh.duration_secs.or(spec.item.duration_secs);
        // Merken, dass es eine Altersgrenze gibt; jeder weitere Versuch fragt wieder nach.
        spec.item.restriction = fresh.restriction.or(spec.item.restriction.map(|r| match r {
            Restriction::Age { age, .. } => Restriction::Age {
                age,
                blocked: false,
            },
            r => r,
        }));
        self.adopt(id, spec, variant)
    }

    /// Gibt der Sender die gewählte Datei nicht heraus, eine andere derselben Fassung nehmen, z. B.
    /// HLS statt MP4 (SRF). `false`, wenn es keine mehr gibt.
    fn use_alternative(&self, id: JobId, spec: &mut JobSpec, tried: &[String]) -> Result<bool> {
        let mut left = spec.item.variants.clone();
        left.retain(|v| !v.url.is_empty() && !tried.contains(&v.url));
        let Some(variant) = find_again(&spec.variant, &left).filter(|_| tried.len() < MAX_TRIED)
        else {
            return Ok(false);
        };
        if variant.format == StreamFormat::Hls && spec.variant.format == StreamFormat::Mp4 {
            let limit = spec.variant.height.or(spec.variant.quality.max_height());
            spec.max_height = spec.max_height.or(limit);
        }
        self.adopt(id, spec, variant.clone())?;
        Ok(true)
    }

    /// Stellt den Eintrag auf eine andere Adresse um. Eine andere Datei lässt sich nicht an der
    /// alten Stelle fortsetzen. Erst löschen, dann speichern: Nach einem Absturz dazwischen beginnt
    /// der Download nur von vorn.
    fn adopt(&self, id: JobId, spec: &mut JobSpec, variant: Variant) -> Result<()> {
        if !same_file(&spec.variant.url, &variant.url) {
            http::remove_part(&spec.target)?;
        }
        spec.variant = variant;
        self.update(&[id], |job, _| {
            let target = std::mem::take(&mut job.spec.target);
            job.spec = JobSpec {
                target,
                // Inzwischen abgewählt?
                convert: job.spec.convert,
                ..spec.clone()
            };
        });
        Ok(())
    }
}

/// Kleinere der beiden Obergrenzen (Einstellungen, Auswahl für diesen Eintrag).
fn hls_limit(config: Option<u64>, spec: Option<u32>) -> Option<u64> {
    [config, spec.map(u64::from)].into_iter().flatten().min()
}

/// Pfad der Untertiteldatei neben dem Video (`Name.de.srt`).
pub fn subtitle_path(video: &Path, ext: &str) -> PathBuf {
    let stem = video.file_stem().unwrap_or_default().to_string_lossy();
    video.with_file_name(format!("{stem}.de.{ext}"))
}

async fn save_subtitle(
    client: &reqwest::Client,
    sub: &Subtitle,
    video: &Path,
    convert: bool,
) -> Result<()> {
    let text = http::fetch_text(client, &sub.url).await?;
    let vtt = subtitles::is_vtt(&text);
    let srt = match vtt {
        _ if !convert => String::new(),
        true => subtitles::vtt_to_srt(&text),
        false => subtitles::ttml_to_srt(&text),
    };
    let (content, ext) = match srt.is_empty() {
        false => (srt, "srt"),
        true => (text, if vtt { "vtt" } else { "xml" }),
    };
    tokio::fs::write(subtitle_path(video, ext), content).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_slots_combine_only_what_is_faster() {
        use ConvertLoad::{Gpu, Heavy, Light};
        let started = |parallel, cores, running: &[ConvertLoad], waiting: &[ConvertLoad]| {
            let mut slots = ConvertSlots::new(parallel, cores, running.iter().copied());
            waiting.iter().map(|l| slots.take(*l)).collect::<Vec<_>>()
        };
        let six = |running: &[_], waiting: &[_]| started(true, 6, running, waiting);
        assert_eq!(six(&[], &[Light, Light, Light]), [true, true, false]);
        assert_eq!(six(&[], &[Heavy, Light, Gpu]), [true, false, true]);
        assert_eq!(six(&[], &[Gpu, Gpu, Light]), [true, false, true]);
        assert_eq!(
            six(&[Light], &[Heavy, Light]),
            [false, false],
            "kein Überholen"
        );
        assert_eq!(started(true, 4, &[], &[Light, Light]), [true, false]);
        assert_eq!(
            started(false, 16, &[], &[Light, Light, Gpu]),
            [true, false, false]
        );
        assert_eq!(started(false, 16, &[Gpu], &[Light]), [false]);
    }
    use crate::http::test_server::serve;
    use oerr_core::{EpisodeInfo, Provider, Quality, VariantKind};

    fn spec(url: &str, target: PathBuf) -> JobSpec {
        JobSpec {
            item: MediaItem {
                id: "t".into(),
                provider: Provider::Zdf,
                sender: "ZDF".into(),
                topic: "T".into(),
                title: "T".into(),
                episode_title: None,
                is_series: false,
                episode: EpisodeInfo::default(),
                description: String::new(),
                page_url: String::new(),
                broadcast: None,
                duration_secs: None,
                available_until: None,
                variants: vec![],
                subtitles: vec![],
                is_trailer: false,
                meta: Default::default(),
                restriction: None,
            },
            variant: Variant {
                language: "deu".into(),
                kind: VariantKind::Normal,
                quality: Quality::Hd,
                height: None,
                url: url.into(),
                format: StreamFormat::Mp4,
            },
            target,
            subtitle: None,
            max_height: None,
            convert: None,
            want_subtitle: false,
            new_dirs: vec![],
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oerr-dl-queue-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    async fn wait_until(m: &DownloadManager, f: impl Fn(&[Job]) -> bool) {
        for _ in 0..400 {
            if f(&m.snapshot()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!(
            "Zeitüberschreitung: {:#?}",
            m.snapshot().iter().map(|j| &j.state).collect::<Vec<_>>()
        );
    }

    fn manager(max: usize) -> DownloadManager {
        let m = DownloadManager::new(
            QueueConfig {
                max_parallel: max,
                ..Default::default()
            },
            reqwest::Client::new(),
            None,
        );
        tokio::spawn(m.clone().run());
        m
    }

    #[tokio::test]
    async fn respects_parallelism_and_completes_all() {
        let data: Vec<u8> = (0..400_000).map(|i| (i % 7) as u8).collect();
        let srv = serve(data.clone(), true).await;
        let dir = tmp("par");
        let m = manager(2);
        let mut events = m.subscribe();
        let specs = (0..4)
            .map(|i| {
                spec(
                    &format!("{}/v{i}.mp4", srv.base),
                    dir.join(format!("v{i}.mp4")),
                )
            })
            .collect();
        m.add(specs);
        m.start();

        let peak = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let peak2 = peak.clone();
        let observer = tokio::spawn(async move {
            let mut running = std::collections::HashSet::new();
            while let Ok(e) = events.recv().await {
                if let QueueEvent::Changed { job } = e {
                    if job.state == JobState::Running {
                        running.insert(job.id);
                    } else {
                        running.remove(&job.id);
                    }
                    peak2.fetch_max(running.len(), std::sync::atomic::Ordering::SeqCst);
                }
            }
        });
        wait_until(&m, |jobs| {
            jobs.iter().all(|j| j.state == JobState::Completed)
        })
        .await;
        for i in 0..4 {
            assert_eq!(std::fs::read(dir.join(format!("v{i}.mp4"))).unwrap(), data);
        }
        let peak = peak.load(std::sync::atomic::Ordering::SeqCst);
        assert!((1..=2).contains(&peak), "max. gleichzeitig: {peak}");
        observer.abort();
    }

    #[tokio::test]
    async fn pause_and_resume_single_job() {
        let data: Vec<u8> = (0..2_000_000).map(|i| (i % 13) as u8).collect();
        let srv = serve(data.clone(), true).await;
        let dir = tmp("pause");
        let m = manager(1);
        let target = dir.join("v.mp4");
        let id = m.add(vec![spec(&format!("{}/v.mp4", srv.base), target.clone())])[0];
        m.start();
        wait_until(&m, |j| j[0].progress.downloaded > 100_000).await;
        assert_eq!(m.pause(&[id]), 1);
        wait_until(&m, |j| j[0].state == JobState::Paused).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(http::part_path(&target).exists(), "Teildatei bleibt");
        assert_eq!(m.resume(&[id]), 1);
        wait_until(&m, |j| j[0].state == JobState::Completed).await;
        assert_eq!(std::fs::read(&target).unwrap(), data);
    }

    #[tokio::test]
    async fn pause_all_requeues_and_start_continues() {
        let data: Vec<u8> = vec![42; 1_500_000];
        let srv = serve(data.clone(), true).await;
        let dir = tmp("pauseall");
        let m = manager(2);
        m.add(vec![
            spec(&format!("{}/a.mp4", srv.base), dir.join("a.mp4")),
            spec(&format!("{}/b.mp4", srv.base), dir.join("b.mp4")),
        ]);
        m.start();
        wait_until(&m, |j| j.iter().all(|x| x.progress.downloaded > 50_000)).await;
        m.pause_all();
        wait_until(&m, |j| j.iter().all(|x| x.state == JobState::Queued)).await;
        assert!(!m.is_running());
        m.start();
        wait_until(&m, |j| j.iter().all(|x| x.state == JobState::Completed)).await;
        assert_eq!(std::fs::read(dir.join("b.mp4")).unwrap(), data);
    }

    #[tokio::test]
    async fn not_found_waits_for_retry_and_cancel_cleans_up() {
        let srv = serve(vec![1; 10], false).await;
        let dir = tmp("fail");
        let m = manager(2);
        let ids = m.add(vec![
            spec(&format!("{}/missing", srv.base), dir.join("x.mp4")),
            spec(&format!("{}/y.mp4", srv.base), dir.join("y.mp4")),
        ]);
        assert_eq!(m.pause(&ids[1..]), 1);
        m.start();
        wait_until(&m, |j| j[0].faults == 1).await;
        let job = &m.snapshot()[0];
        assert_eq!(job.last_error, Some(DownloadError::Http(404)));
        assert!(job.state == JobState::Queued && job.retry_at.is_some());
        assert_eq!(m.cancel(&ids[1..]), 1);
        assert_eq!(m.snapshot()[1].state, JobState::Cancelled);
        assert_eq!(m.clear_finished(), vec![ids[1]]);
        assert_eq!(m.snapshot().len(), 1);
    }

    #[tokio::test]
    async fn removing_a_running_job_deletes_the_part_file() {
        let srv = serve(vec![7; 2_000_000], true).await;
        let target = tmp("remove").join("v.mp4");
        let m = manager(1);
        let ids = m.add(vec![spec(&format!("{}/v.mp4", srv.base), target.clone())]);
        m.start();
        wait_until(&m, |j| j[0].progress.downloaded > 100_000).await;
        assert!(http::part_path(&target).exists());
        assert_eq!(m.remove(&ids), 1);
        for _ in 0..100 {
            if !http::part_path(&target).exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("Teildatei liegt noch da");
    }

    #[tokio::test]
    async fn empty_folders_vanish_with_the_last_download() {
        let srv = serve(vec![7; 2_000_000], true).await;
        let root = tmp("ordner");
        let (series, season) = (root.join("Serie"), root.join("Serie").join("Staffel 01"));
        let entry = |name: &str| {
            let mut s = spec(&format!("{}/{name}", srv.base), season.join(name));
            s.new_dirs = vec![season.clone(), series.clone()];
            s
        };
        let m = manager(1);
        let ids = m.add(vec![entry("a.mp4"), entry("b.mp4")]);
        m.start();
        wait_until(&m, |j| j[0].progress.downloaded > 100_000).await;
        m.pause(&ids[1..]);
        m.cancel(&ids[..1]);
        for _ in 0..100 {
            if !http::part_path(&season.join("a.mp4")).exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(
            season.exists(),
            "der zweite Eintrag braucht den Ordner noch"
        );
        std::fs::write(series.join("eigenes.txt"), "x").unwrap();
        m.remove(&ids);
        assert!(!season.exists());
        assert!(series.join("eigenes.txt").exists(), "nicht leer");
        assert!(root.exists());
    }

    #[derive(Default)]
    struct CountingStore {
        saves: std::sync::atomic::AtomicUsize,
        updates: std::sync::atomic::AtomicUsize,
    }

    impl JobStore for CountingStore {
        fn save(&self, _: &[Job]) {
            self.saves.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        fn update(&self, _: &Job) {
            self.updates
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// Sammelaktionen speichern und melden einmal, nicht je Eintrag.
    #[tokio::test]
    async fn bulk_actions_save_and_notify_once() {
        let store = Arc::new(CountingStore::default());
        let m = DownloadManager::new(
            QueueConfig::default(),
            reqwest::Client::new(),
            Some(store.clone()),
        );
        let mut events = m.subscribe();
        let dir = tmp("bulk");
        let specs = (0..3000)
            .map(|i| spec("http://x", dir.join(format!("{i}.mp4"))))
            .collect();
        let ids = m.add(specs);
        assert_eq!(m.pause(&ids), 3000);
        assert_eq!(m.resume(&ids), 3000);
        assert_eq!(m.pause(&ids[..1]), 1);
        assert_eq!(m.remove(&ids[..2000]), 2000);
        assert_eq!(m.snapshot().len(), 1000);
        let count =
            |n: &std::sync::atomic::AtomicUsize| n.load(std::sync::atomic::Ordering::SeqCst);
        assert_eq!((count(&store.saves), count(&store.updates)), (4, 1));
        let mut seen = 0;
        while events.try_recv().is_ok() {
            seen += 1;
        }
        assert_eq!(seen, 5, "keine Ereignisse verloren");
    }

    #[tokio::test]
    async fn reorder_and_parallelism_limits() {
        let m = DownloadManager::new(QueueConfig::default(), reqwest::Client::new(), None);
        let dir = tmp("order");
        let ids = m.add(
            (0..3)
                .map(|i| spec("http://x", dir.join(format!("{i}"))))
                .collect(),
        );
        assert!(m.move_job(ids[2], 0));
        assert_eq!(
            m.snapshot().iter().map(|j| j.id).collect::<Vec<_>>(),
            vec![ids[2], ids[0], ids[1]]
        );
        m.set_max_parallel(99);
        assert_eq!(m.config().max_parallel, MAX_PARALLEL_LIMIT);
        m.set_max_parallel(0);
        assert_eq!(m.config().max_parallel, 1);
    }

    #[test]
    fn subtitle_paths() {
        assert_eq!(
            subtitle_path(Path::new("/v/S01E01 - X.mp4"), "srt"),
            PathBuf::from("/v/S01E01 - X.de.srt")
        );
    }
}

// Typen und Aufrufe der Tauri-Commands (siehe src-tauri/src/commands/).
import { invoke } from '@tauri-apps/api/core'

export type Provider = 'zdf' | 'ard' | 'arte' | 'dreisat' | 'dw' | 'srf' | 'ytdlp' | 'filmliste'
export type Quality = 'low' | 'normal' | 'hd' | 'fhd' | 'uhd'
export type VariantKind = 'normal' | 'audioDescription' | 'signLanguage' | 'originalVersion' | 'clearSpeech'

export interface Variant {
  language: string
  kind: VariantKind
  quality: Quality
  height: number | null
  url: string
  format: 'mp4' | 'hls' | 'ytdlp'
}

export interface EpisodeInfo {
  season: number | null
  episode: number | null
  episodeEnd: number | null
  seasonSource: string | null
  episodeSource: string | null
}

export interface MediaItem {
  id: string
  provider: Provider
  sender: string
  topic: string
  title: string
  episodeTitle: string | null
  isSeries: boolean
  episode: EpisodeInfo
  description: string
  pageUrl: string
  broadcast: string | null
  durationSecs: number | null
  availableUntil: string | null
  variants: Variant[]
  subtitles: { language: string; url: string }[]
  isTrailer: boolean
  /** Vorschaubild und Angaben für die Metadaten der Datei. */
  meta: { imageUrl: string | null; genre: string | null; ageRating: number | null; seriesDescription: string | null }
  restriction: { kind: 'age'; age: number; blocked: boolean } | { kind: 'region' } | null
}

export interface ItemView extends MediaItem {
  fileName: string
  bestQuality: Quality | null
  downloaded: boolean
  /** Heruntergeladen, aber nicht mehr am Speicherort. */
  fileMissing: boolean
  /** Weitere Sender mit derselben Folge (zusammengefasste Doppelte). */
  alsoFrom: string[]
  /** Wegen Jugendschutz gesperrt bis (Unixzeit in ms). */
  blockedUntil: number | null
}

export interface SeriesGroup {
  name: string
  sender: string
  seasons: { season: number | null; itemIds: string[] }[]
}

export interface Facets {
  senders: [string, number][]
  series: [string, number][]
  seasons: [number, number][]
  qualities: [Quality, number][]
}

export interface ResultsView {
  items: ItemView[]
  total: number
  facets: Facets
  groups: SeriesGroup[]
  /** Zahl der zusammengefassten Doppelten. */
  merged: number
  hlsHidden: boolean
  /** Ausgeblendete Sendungen, die es nur als HLS gibt. */
  hlsOnly: number
  seasons: SeasonStatus
  /** Der Suchtext im Filter ist ein fehlerhafter regulärer Ausdruck. */
  invalidText: boolean
}

export interface SeasonStatus {
  /** Bekannte Staffeln, auch ohne bisherige Treffer. */
  known: number[]
  missing: number[]
  /** Vollständig geladen: Staffel und Zahl ihrer Folgen. */
  complete: [number, number][]
  tooMany: boolean
}

export interface Filter {
  text: string
  senders: string[]
  series: string[]
  seasons: number[]
  episodeFrom: number | null
  episodeTo: number | null
  dateFrom: string | null
  dateTo: string | null
  minDurationSecs: number | null
  maxDurationSecs: number | null
  minQuality: Quality | null
  maxQuality: Quality | null
  subtitlesOnly: boolean
  seriesOnly: boolean
  includeTrailers: boolean
  showDuplicates: boolean
  variantKinds: VariantKind[]
  excludeIds: string[]
}

export const emptyFilter = (): Filter => ({
  text: '',
  senders: [],
  series: [],
  seasons: [],
  episodeFrom: null,
  episodeTo: null,
  dateFrom: null,
  dateTo: null,
  minDurationSecs: null,
  maxDurationSecs: null,
  minQuality: null,
  maxQuality: null,
  subtitlesOnly: false,
  seriesOnly: false,
  includeTrailers: false,
  showDuplicates: false,
  variantKinds: [],
  excludeIds: [],
})

/** Ohne die Angabe steht eine Sendung immer am Ende. */
export interface Sort {
  key: 'date' | 'duration' | 'episode' | 'title'
  descending: boolean
}

export interface CollectionLink {
  provider: Provider
  title: string
  url: string
  rank: number
}

/** Sender, der Anfragen ablehnt (`waitSecs`: Pause) oder kürzlich abgelehnt hat (`null`). */
export interface Slowdown {
  provider: Provider
  waitSecs: number | null
}

export interface ProviderOutcome {
  provider: Provider
  count: number
  total: number | null
  nextPage: string | null
  collections: CollectionLink[]
  /** Alter der Trefferliste in Sekunden, falls sie aus dem Zwischenspeicher kam. */
  ageSecs: number | null
  error: string | null
}

/** Gemerkte Suche; `query` ist ein Suchbegriff oder eine Adresse. */
export interface SavedSearch {
  /** Verbindet ein Abo mit seinem Stand; ohne Abo evtl. leer. */
  id: string
  name: string
  query: string
  providers: Provider[]
  filter: Filter
  watch: Watch
}

/** Was mit neuen Folgen einer gemerkten Suche geschieht. */
export type Watch = 'off' | 'notify' | 'enqueue'

export interface WatchStatus {
  id: string
  /** Unixzeit in ms; 0 = noch nie. */
  checkedAt: number
  error: string | null
  /** Titel neuer Folgen, die noch nicht angesehen wurden. */
  news: string[]
}

/** Ereignis `watch`: Ein Abo wurde geprüft. */
export interface WatchEvent {
  status: WatchStatus[]
  message: string | null
}

export interface HistoryRow {
  itemId: string
  title: string
  file: string
  /** Unixzeit in ms. */
  finishedAt: number
  /** Sendung, Sender und Adresse fehlen bei Einträgen aus Versionen vor 0.8.0. */
  topic: string
  sender: string
  pageUrl: string
  missing: boolean
}

export interface HistoryView {
  rows: HistoryRow[]
  total: number
}

export interface ResolveOutcome {
  provider: Provider
  title: string
  count: number
  ageSecs: number | null
  seasons: { number: number; title: string; episodeCount: number }[]
}

export interface Progress {
  downloaded: number
  total: number | null
  fraction: number | null
  bytesPerSec: number
}

export type DownloadError = { kind: string; detail?: unknown }

export type JobStateName = 'queued' | 'running' | 'waitingConvert' | 'converting' | 'paused' | 'completed' | 'failed' | 'cancelled'

export interface Job {
  id: number
  spec: {
    item: MediaItem
    variant: Variant
    target: string
    subtitle: { language: string; url: string } | null
    convert: ConvertSpec | null
    maxHeight: number | null
    wantSubtitle: boolean
    newDirs: string[]
  }
  state: JobStateName
  error?: DownloadError
  progress: Progress
  attempts: number
  /** Dateigröße vor dem Umcodieren. */
  originalSize: number | null
  /** Nächster automatischer Versuch nach einem Fehler (Unixzeit in ms). */
  retryAt: number | null
  /** Freigabezeit einer gesperrten Sendung (Unixzeit in ms). */
  notBefore: number | null
  /** Grund, aus dem ein wartender Eintrag erneut versucht wird. */
  lastError: DownloadError | null
  /** Zählt nur Fehler, die vermutlich am Eintrag selbst liegen. */
  faults: number
  /** Teildatei oder Datei am Ziel stammen von diesem Eintrag. */
  started: boolean
}

export interface QueueView {
  jobs: Job[]
  running: boolean
  maxParallel: number
  ffmpegFound: boolean
  /** Außerhalb des Zeitfensters: dessen nächster Beginn (Unixzeit in ms). */
  closedUntil: number | null
}

/** Ereignis `progress`: gesammelter Fortschritt, höchstens viermal je Sekunde. */
export type ProgressEvent = { id: number; progress: Progress }[]

export type QueueEvent =
  | { type: 'changed'; job: Job }
  | { type: 'removed'; ids: number[] }
  | { type: 'reload' }
  | { type: 'running'; running: boolean }
  | { type: 'parallelism'; max: number }
  | { type: 'window'; closedUntil: number | null }

export type SeasonFallback = { mode: 'default'; season: number } | { mode: 'episodeOnly' }

/** `fallback`: nur, wenn es Fassung und Sprache nicht als MP4 gibt. */
export type HlsMode = 'never' | 'fallback' | 'always'

/** Verfahren zum Umcodieren; das Gerät wählt die App beim Start. */
export type MethodId = 'av1' | 'av1Gpu' | 'av1Small' | 'h265' | 'h265Small'

export interface MethodInfo {
  id: MethodId
  /** Gerät, auf dem es laufen würde, z. B. „Grafikkarte (AMD)“. */
  device: string
  available: boolean
  reason: string | null
}

export interface ConvertSpec {
  method: MethodId
  container: 'mkv' | 'mp4'
}

/** Vorgaben in den Einstellungen; ohne eigene Wahl gilt `defaultMethod`. */
export interface ConvertDefaults {
  method: MethodId | null
  container: ConvertSpec['container']
}

/** Tägliches Zeitfenster fürs Laden, in Minuten seit Mitternacht. */
export interface Schedule {
  from: number
  to: number
  /** Bytes/s außerhalb; `null` lädt dann nicht. */
  outsideRate: number | null
}

export interface AppSettings {
  downloadDir: string
  naming: {
    seriesTemplate: string
    defaultTemplate: string
    folderTemplate: string | null
    seasonFallback: SeasonFallback
    maxComponentBytes: number
  }
  queue: {
    maxParallel: number
    maxRetries: number
    ffmpeg: string | null
    maxHeight: number | null
    convertSubtitles: boolean
    parallelConvert: boolean
    /** Obergrenze für alle Downloads zusammen in Bytes/s. */
    maxRate: number | null
    schedule: Schedule | null
  }
  variant: { kind: VariantKind; languages: string[]; maxQuality: Quality | null }
  downloadSubtitles: boolean
  hls: HlsMode
  convert: ConvertDefaults
  /** Gesperrte Sendungen ohne Nachfrage zur Freigabezeit laden. */
  waitForRelease: boolean
  /** Unbekannte Adressen mit yt-dlp öffnen. */
  ytdlp: boolean
  /** Unterordner für neue Downloads. */
  folders: FolderChoice
  /** Mitteilung des Systems, wenn die Downloadliste abgearbeitet ist. */
  notify: boolean
}

export type VariantStatus = 'available' | 'unknown' | 'unavailable'

/** Eine Version mit exakter Auflösung (Spalte der Matrix). */
export interface VariantColumn {
  id: string
  format: Variant['format']
  kind: VariantKind
  language: string
  quality: Quality
  height: number | null
  count: number
}

export interface VariantChoice {
  itemId: string
  variantId: string
}

/** Unterordner im Download-Ordner; `perFile` wirkt nur mit `subfolders`. */
export interface FolderChoice {
  subfolders: boolean
  perFile: boolean
}

export interface CommonOption {
  format: Variant['format']
  kind: VariantKind
  language: string
  quality: Quality
  minHeight: number | null
  maxHeight: number | null
  totalSize: number | null
  uncertain: boolean
  choices: VariantChoice[]
}

export interface VariantRow {
  itemId: string
  cells: { variantId: string; size: number | null; status: VariantStatus }[]
  preferred: string | null
}

export interface VariantOverview {
  common: CommonOption[]
  columns: VariantColumn[]
  rows: VariantRow[]
}

export interface ProbeProgress {
  request: number
  done: number
  total: number
}

/** Ereignis `search`: Ein Sender hat geantwortet. */
export interface SearchProgress {
  request: number
  outcome: ProviderOutcome
}

export interface EnqueueOutcome {
  ids: number[]
  skipped: string[]
  already: string[]
  /** Gerade gesperrt; erst nach Rückfrage mit `wait` einreihen. */
  blocked: { itemId: string; title: string; age: number; until: number }[]
}

export type JobAction = 'pause' | 'resume' | 'cancel' | 'remove'

export const api = {
  licenses: () => invoke<{ title: string; text: string }[]>('licenses'),
  startNotices: () => invoke<string[]>('start_notices'),
  showLogs: () => invoke<void>('show_logs'),
  version: () => invoke<string>('app_version'),
  /** Zwischenstände kommen als Ereignis `search` mit derselben Nummer. */
  search: (query: string, providers: Provider[], request: number, fresh = false) =>
    invoke<ProviderOutcome[]>('search', { query, providers, request, fresh }),
  searchMore: (provider: Provider, query: string, page: string) =>
    invoke<ProviderOutcome>('search_more', { provider, query, page }),
  resolveUrl: (url: string, fresh = false) => invoke<ResolveOutcome>('resolve_url', { url, fresh }),
  cancelLoading: () => invoke<void>('cancel_loading'),
  slowdowns: () => invoke<Slowdown[]>('slowdowns'),
  loadSeasons: (filter: Filter) => invoke<{ loaded: number; errors: string[] }>('load_seasons', { filter }),
  clearResults: () => invoke<void>('clear_results'),
  recent: (kind: 'query' | 'url') => invoke<string[]>('recent', { kind }),
  savedSearches: () => invoke<SavedSearch[]>('saved_searches'),
  saveSearches: (searches: SavedSearch[]) => invoke<void>('save_searches', { searches }),
  watchStatus: () => invoke<WatchStatus[]>('watch_status'),
  watchCheck: () => invoke<void>('watch_check'),
  watchRead: (id: string) => invoke<void>('watch_read', { id }),
  history: (text: string) => invoke<HistoryView>('history', { text }),
  autostart: () => invoke<boolean>('autostart'),
  setAutostart: (on: boolean) => invoke<void>('set_autostart', { on }),
  freeSpace: () => invoke<number | null>('free_space'),
  queryResults: (filter: Filter, hideDownloaded: boolean, sort: Sort | null) =>
    invoke<ResultsView>('query_results', { filter, hideDownloaded, sort }),
  /** Sieht nach, ob geladene Dateien noch da sind; `true` bei Änderungen. */
  checkFiles: () => invoke<boolean>('check_files'),
  enqueue: (itemIds: string[], filter: Filter, wait = false) => invoke<EnqueueOutcome>('enqueue', { itemIds, filter, wait }),
  checkVariants: (itemIds: string[], filter: Filter, request: number) =>
    invoke<VariantOverview>('check_variants', { itemIds, filter, request }),
  enqueueVariants: (choices: VariantChoice[], convert: MethodId | null, folders: FolderChoice, wait = false) =>
    invoke<EnqueueOutcome>('enqueue_variants', { choices, convert, folders, wait }),
  previewTarget: (itemId: string, folders: FolderChoice) => invoke<string | null>('preview_target', { itemId, folders }),
  encoders: (refresh = false) => invoke<MethodInfo[]>('encoders', { refresh }),
  queueView: () => invoke<QueueView>('queue_view'),
  queueStart: () => invoke<void>('queue_start'),
  queuePause: () => invoke<void>('queue_pause'),
  /** Lädt trotz Zeitfenster. */
  queueIgnoreSchedule: () => invoke<void>('queue_ignore_schedule'),
  setParallel: (max: number) => invoke<void>('set_parallel', { max }),
  jobAction: (ids: number[], action: JobAction) => invoke<void>('job_action', { ids, action }),
  jobMove: (id: number, to: number) => invoke<boolean>('job_move', { id, to }),
  clearFinished: () => invoke<number[]>('queue_clear_finished'),
  getSettings: () => invoke<AppSettings>('get_settings'),
  saveSettings: (settings: AppSettings) => invoke<AppSettings>('save_settings', { settings }),
  previewFileName: (itemId: string, naming: AppSettings['naming']) =>
    invoke<string | null>('preview_file_name', { itemId, naming }),
  ytdlpStatus: (check: boolean) => invoke<{ installed: string | null; update: string | null }>('ytdlp_status', { check }),
  ytdlpInstall: () => invoke<string>('ytdlp_install'),
  reveal: (path: string) => invoke<void>('reveal', { path }),
  forgetDownload: (itemId: string) => invoke<void>('forget_download', { itemId }),
}

export const REPO_URL = 'https://github.com/cgdd-code/oerr-dl'

/** Erkennt Mediathek-Adressen im Suchfeld. */
export const isUrl = (s: string) => /^https?:\/\//i.test(s.trim())

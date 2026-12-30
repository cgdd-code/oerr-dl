// Globaler UI-Zustand (zustand). Rust hält die Treffer; die UI hält Filter, Auswahl und Queue-Spiegel.
import { listen } from '@tauri-apps/api/event'
import { create } from 'zustand'
import { useShallow } from 'zustand/react/shallow'
import {
  api,
  emptyFilter,
  isUrl,
  type AppSettings,
  type CollectionLink,
  type MethodId,
  type EnqueueOutcome,
  type FolderChoice,
  type Filter,
  type HistoryRow,
  type Job,
  type ProgressEvent,
  type Provider,
  type ProviderOutcome,
  type QueueEvent,
  type ResultsView,
  type SavedSearch,
  type SearchProgress,
  type Slowdown,
  type Sort,
  type VariantChoice,
  type WatchEvent,
  type WatchStatus,
} from '../api'

import type { Menu } from '../components/ContextMenu'
import { clamp, loadPrefs, QUEUE, SIDEBAR, storePrefs, type Prefs } from './prefs'

export const ALL_PROVIDERS: Provider[] = ['zdf', 'ard', 'arte', 'dreisat', 'dw', 'srf']
export const providerLabel: Record<Provider, string> = {
  zdf: 'ZDF',
  ard: 'ARD',
  arte: 'ARTE',
  dreisat: '3sat',
  dw: 'DW',
  srf: 'SRF',
  ytdlp: 'yt-dlp',
  filmliste: 'Filmliste',
}

export type View = 'list' | 'tree'

interface Toast {
  id: number
  kind: 'info' | 'error'
  text: string
}

interface State {
  query: string
  providers: Provider[]
  busy: boolean
  lastQuery: string
  outcomes: ProviderOutcome[]
  collections: CollectionLink[]
  resolvedTitle: string | null
  /** Woher die Treffer stammen, wenn sie nicht neu abgefragt wurden: Eingabe und Zeitpunkt (ms). */
  cached: { input: string; at: number } | null
  slowdowns: Slowdown[]
  /** Sender, deren Antwort auf die laufende Suche noch fehlt. */
  pending: Provider[]
  filter: Filter
  hideDownloaded: boolean
  results: ResultsView | null
  selected: Set<string>
  view: View
  sort: Sort | null
  /** Größe und Zustand der Bereiche; `sidebar` und `queue` in Pixeln. */
  layout: Pick<Prefs, 'sidebar' | 'sidebarOpen' | 'queue' | 'queueOpen'>
  jobs: Job[]
  running: boolean
  maxParallel: number
  ffmpegFound: boolean
  /** Das Zeitfenster hält das Laden bis dahin an (Unixzeit in ms). */
  closedUntil: number | null
  settings: AppSettings | null
  settingsOpen: boolean
  /** Sendungen, für die das Versions-Auswahlfenster offen ist. */
  choosing: string[] | null
  /** Rückfrage zu gesperrten Sendungen; `add` reiht sie trotzdem ein. */
  blocked: { items: EnqueueOutcome['blocked']; add: () => Promise<EnqueueOutcome> } | null
  /** yt-dlp: neuere Version verfügbar bzw. Einrichtung läuft. */
  ytdlpUpdate: string | null
  ytdlpBusy: boolean
  saved: SavedSearch[]
  /** Stand der Abos je ID. */
  watch: Record<string, WatchStatus>
  historyOpen: boolean
  /** Offene Anleitung: Abschnitt (Sprungmarke, leer = Anfang) oder `null`. */
  help: string | null
  menu: { x: number; y: number; items: Menu } | null
  toasts: Toast[]
  /** Meldungen vom Programmstart; bleiben stehen, bis sie bestätigt sind. */
  notices: string[]

  setQuery: (q: string) => void
  toggleProvider: (p: Provider) => void
  submit: (input?: string, filter?: Filter, fresh?: boolean) => Promise<void>
  searchProgress: (p: SearchProgress) => void
  runSaved: (s: SavedSearch) => Promise<void>
  saveSearches: (list: SavedSearch[]) => Promise<void>
  applyWatch: (e: WatchEvent) => void
  setHistoryOpen: (open: boolean) => void
  setHelp: (section: string | null) => void
  /** Öffnet die Seite einer Sendung aus dem Verlauf und dann die Auswahl der Version. */
  loadAgain: (row: HistoryRow) => Promise<void>
  setMenu: (menu: State['menu']) => void
  loadMore: () => Promise<void>
  loadSeasons: () => Promise<void>
  openCollection: (c: CollectionLink) => Promise<void>
  setFilter: (patch: Partial<Filter>) => void
  resetFilter: () => void
  setHideDownloaded: (v: boolean) => void
  refresh: () => Promise<void>
  setSelected: (ids: Set<string>) => void
  setView: (v: View) => void
  setSort: (sort: Sort | null) => void
  setLayout: (patch: Partial<State['layout']>) => void
  /** Prüft im Hintergrund, ob geladene Dateien noch da sind. */
  checkFiles: () => Promise<void>
  enqueue: (ids: string[]) => Promise<void>
  enqueueVariants: (choices: VariantChoice[], convert: MethodId | null, folders: FolderChoice) => Promise<boolean>
  setChoosing: (ids: string[] | null) => void
  answerBlocked: (wait: boolean, always: boolean) => Promise<void>
  loadQueue: () => Promise<void>
  applyEvent: (e: QueueEvent) => void
  applyProgress: (list: ProgressEvent) => void
  loadSettings: () => Promise<void>
  saveSettings: (s: AppSettings) => Promise<void>
  setSettingsOpen: (v: boolean) => void
  checkYtdlp: () => Promise<void>
  installYtdlp: () => Promise<void>
  dismissYtdlp: () => void
  toast: (text: string, kind?: Toast['kind']) => void
  dismiss: (id: number) => void
}

let toastId = 0
let refreshSeq = 0
/** Nummer der jüngsten Suche, Adresse oder Nachladung; ältere Antworten gelten nicht mehr. */
let loadSeq = 0
/** Räumt die vorigen Treffer weg, sobald die laufende Suche erste eigene hat. */
let startSearch: (() => void) | null = null
let queueSeq = 0
const TYPING_PAUSE = 150
let typing: ReturnType<typeof setTimeout> | undefined
let checkingFiles = false
let queueChanges = 0

const message = (e: unknown) => (typeof e === 'string' ? e : e instanceof Error ? e.message : String(e))

/** So meldet der Kern einen Abbruch durch den Nutzer. */
const CANCELLED = 'Laden abgebrochen'

function reportFailure(e: unknown, toast: State['toast']) {
  const text = message(e)
  toast(text, text === CANCELLED ? 'info' : 'error')
}

function reportAdded({ ids, skipped, already }: EnqueueOutcome, toast: State['toast']) {
  if (ids.length) toast(`${ids.length} zur Downloadliste hinzugefügt`)
  if (already.length) {
    const what = already.length > 3 ? `${already.length} Sendungen` : already.join(', ')
    toast(`Schon in der Downloadliste, nicht erneut hinzugefügt: ${what}`)
  }
  if (skipped.length) toast(`Übersprungen, keine passende Version: ${skipped.join(', ')}`, 'error')
}

const prefs = loadPrefs()

export const useStore = create<State>((set, get) => ({
  query: '',
  providers: prefs.providers,
  busy: false,
  lastQuery: '',
  outcomes: [],
  collections: [],
  resolvedTitle: null,
  cached: null,
  slowdowns: [],
  pending: [],
  filter: emptyFilter(),
  hideDownloaded: false,
  results: null,
  selected: new Set(),
  view: prefs.view,
  sort: prefs.sort,
  layout: { sidebar: prefs.sidebar, sidebarOpen: prefs.sidebarOpen, queue: prefs.queue, queueOpen: prefs.queueOpen },
  jobs: [],
  running: false,
  maxParallel: 3,
  ffmpegFound: true,
  closedUntil: null,
  settings: null,
  settingsOpen: false,
  choosing: null,
  blocked: null,
  ytdlpUpdate: null,
  ytdlpBusy: false,
  saved: [],
  watch: {},
  historyOpen: false,
  help: null,
  menu: null,
  toasts: [],
  notices: [],

  setQuery: (query) => set({ query }),
  toggleProvider: (p) =>
    set((s) => ({
      providers: s.providers.includes(p) ? s.providers.filter((x) => x !== p) : [...s.providers, p],
    })),

  submit: async (input, filter, fresh = false) => {
    const text = (input ?? get().query).trim()
    if (!text) return
    // Bricht im Kern alles Laufende ab; was davon noch eintrifft, gilt hier nicht mehr.
    const request = ++loadSeq
    const url = isUrl(text)
    const cached = (secs: number | null) => (secs === null ? null : { input: text, at: Date.now() - secs * 1000 })
    // Ob weiter langsam geladen wird, meldet erst die nächste Abfrage.
    set((s) => ({
      busy: true,
      query: text,
      selected: new Set(),
      slowdowns: s.slowdowns.filter((x) => x.waitSecs !== null),
      pending: url ? [] : [...s.providers],
    }))
    try {
      if (url) {
        const r = await api.resolveUrl(text, fresh)
        if (request !== loadSeq) return
        set({ resolvedTitle: r.title, outcomes: [], collections: [], lastQuery: '', cached: cached(r.ageSecs), filter: filter ?? emptyFilter() })
        get().toast(`${r.title}: ${r.count} Sendungen gefunden`)
      } else {
        startSearch = () => set({ outcomes: [], collections: [], lastQuery: text, resolvedTitle: null, cached: null, filter: filter ?? emptyFilter() })
        const outcomes = await api.search(text, get().providers, request, fresh)
        if (request !== loadSeq) return
        startSearch?.()
        startSearch = null
        set((s) => ({
          outcomes,
          // Während der Suche schon gesetzte Filter bleiben.
          filter: s.filter,
          cached: cached(outcomes.reduce<number | null>((max, o) => (o.ageSecs === null ? max : Math.max(max ?? 0, o.ageSecs)), null)),
          collections: outcomes.flatMap((o) => o.collections).sort((a, b) => a.rank - b.rank),
        }))
        for (const o of outcomes) {
          if (o.error) get().toast(`${providerLabel[o.provider]}: ${o.error}`, 'error')
        }
      }
      await get().refresh()
      void get().checkFiles()
    } catch (e) {
      if (request === loadSeq) reportFailure(e, get().toast)
    } finally {
      if (request === loadSeq) set({ busy: false, pending: [] })
    }
  },
  searchProgress: ({ request, outcome }) => {
    if (request !== loadSeq) return
    startSearch?.()
    startSearch = null
    set((s) => ({ outcomes: [...s.outcomes, outcome], pending: s.pending.filter((p) => p !== outcome.provider) }))
    void get().refresh()
  },

  runSaved: async (s) => {
    set({ providers: s.providers })
    const status = get().watch[s.id]
    if (status?.news.length) {
      set({ watch: { ...get().watch, [s.id]: { ...status, news: [] } } })
      void api.watchRead(s.id)
    }
    await get().submit(s.query, s.filter)
  },
  applyWatch: ({ status, message: text }) => {
    set({ watch: Object.fromEntries(status.map((s) => [s.id, s])) })
    if (text) get().toast(text)
  },
  setHistoryOpen: (historyOpen) => set({ historyOpen }),
  setHelp: (help) => set({ help }),
  loadAgain: async (row) => {
    await get().submit(row.pageUrl || row.title)
    if (get().results?.items.some((i) => i.id === row.itemId)) set({ choosing: [row.itemId] })
  },
  saveSearches: async (saved) => {
    const before = get().saved
    set({ saved })
    try {
      await api.saveSearches(saved)
    } catch (e) {
      set({ saved: before })
      get().toast(message(e), 'error')
    }
  },
  setMenu: (menu) => set({ menu }),

  loadMore: async () => {
    const { outcomes, lastQuery } = get()
    const pending = outcomes.filter((o) => o.nextPage)
    if (!pending.length) return
    const request = ++loadSeq
    set({ busy: true })
    const failures: string[] = []
    const updated = await Promise.all(
      pending.map((o) =>
        api.searchMore(o.provider, lastQuery, o.nextPage!).catch((e) => {
          // Die Seite bleibt gemerkt, damit sich das Laden wiederholen lässt.
          failures.push(message(e) === CANCELLED ? CANCELLED : `${providerLabel[o.provider]}: ${message(e)}`)
          return o
        }),
      ),
    )
    if (request !== loadSeq) return
    for (const text of new Set(failures)) reportFailure(text, get().toast)
    set({ outcomes: outcomes.map((o) => updated.find((u) => u.provider === o.provider) ?? o) })
    await get().refresh()
    if (request === loadSeq) set({ busy: false })
  },

  loadSeasons: async () => {
    const request = ++loadSeq
    set({ busy: true })
    try {
      const { errors } = await api.loadSeasons(get().filter)
      if (request !== loadSeq) return
      for (const e of errors) get().toast(e, 'error')
    } catch (e) {
      if (request === loadSeq) reportFailure(e, get().toast)
    }
    if (request !== loadSeq) return
    // Auch nach einem Abbruch sind manche Staffeln schon da.
    await get().refresh()
    if (request === loadSeq) set({ busy: false })
  },

  openCollection: async (c) => {
    await get().submit(c.url)
  },

  setFilter: (patch) => {
    set((s) => ({ filter: { ...s.filter, ...patch } }))
    clearTimeout(typing)
    // Beim Tippen erst abfragen, wenn eine kurze Pause entsteht.
    if (Object.keys(patch).every((k) => k === 'text')) typing = setTimeout(() => void get().refresh(), TYPING_PAUSE)
    else void get().refresh()
  },
  resetFilter: () => {
    set({ filter: emptyFilter() })
    void get().refresh()
  },
  setHideDownloaded: (hideDownloaded) => {
    set({ hideDownloaded })
    void get().refresh()
  },

  refresh: async () => {
    const seq = ++refreshSeq
    try {
      const results = await api.queryResults(get().filter, get().hideDownloaded, get().sort)
      if (seq !== refreshSeq) return // veraltete Antwort
      const visible = new Set(results.items.map((i) => i.id))
      const selected = new Set([...get().selected].filter((id) => visible.has(id)))
      set({ results, selected })
    } catch (e) {
      get().toast(message(e), 'error')
    }
  },

  setSelected: (selected) => set({ selected }),
  setView: (view) => set({ view }),
  setSort: (sort) => {
    set({ sort })
    void get().refresh()
  },
  setLayout: (patch) =>
    set(({ layout }) => {
      const next = { ...layout, ...patch }
      return { layout: { ...next, sidebar: clamp(next.sidebar, SIDEBAR), queue: clamp(next.queue, QUEUE) } }
    }),
  checkFiles: async () => {
    // Ein schlafendes Laufwerk braucht lange; dann nicht noch weitere Prüfungen anstellen.
    if (checkingFiles) return
    checkingFiles = true
    try {
      if (await api.checkFiles()) await get().refresh()
    } finally {
      checkingFiles = false
    }
  },

  enqueue: async (ids) => {
    if (!ids.length) return
    try {
      const filter = get().filter
      const out = await api.enqueue(ids, filter)
      reportAdded(out, get().toast)
      if (out.blocked.length) {
        set({ blocked: { items: out.blocked, add: () => api.enqueue(out.blocked.map((b) => b.itemId), filter, true) } })
      }
    } catch (e) {
      get().toast(message(e), 'error')
    }
  },
  enqueueVariants: async (choices, convert, folders) => {
    try {
      const out = await api.enqueueVariants(choices, convert, folders)
      reportAdded(out, get().toast)
      if (out.blocked.length) {
        const waiting = new Set(out.blocked.map((b) => b.itemId))
        set({ blocked: { items: out.blocked, add: () => api.enqueueVariants(choices.filter((c) => waiting.has(c.itemId)), convert, folders, true) } })
      }
      return true
    } catch (e) {
      get().toast(message(e), 'error')
      return false
    }
  },
  setChoosing: (choosing) => set({ choosing }),
  answerBlocked: async (wait, always) => {
    const asked = get().blocked
    set({ blocked: null })
    if (!asked || !wait) return
    try {
      reportAdded(await asked.add(), get().toast)
      const settings = get().settings
      if (always && settings) set({ settings: await api.saveSettings({ ...settings, waitForRelease: true }) })
    } catch (e) {
      get().toast(message(e), 'error')
    }
  },

  loadQueue: async () => {
    const seq = ++queueSeq
    const before = queueChanges
    const q = await api.queueView()
    if (seq !== queueSeq) return // veraltete Antwort
    // Während des Ladens kam eine Änderung dazu, die in der Antwort fehlen kann.
    if (before !== queueChanges) void get().loadQueue()
    set({ jobs: q.jobs, running: q.running, maxParallel: q.maxParallel, ffmpegFound: q.ffmpegFound, closedUntil: q.closedUntil })
  },

  applyEvent: (e) => {
    switch (e.type) {
      case 'reload':
        get().loadQueue().catch((err) => get().toast(message(err), 'error'))
        break
      case 'changed':
        queueChanges++
        set((s) => {
          const i = s.jobs.findIndex((j) => j.id === e.job.id)
          const jobs = i < 0 ? [...s.jobs, e.job] : s.jobs.map((j) => (j.id === e.job.id ? e.job : j))
          return { jobs }
        })
        if (e.job.state === 'completed' || e.job.state === 'waitingConvert') refreshSoon()
        break
      case 'removed':
        queueChanges++
        set((s) => {
          const gone = new Set(e.ids)
          return { jobs: s.jobs.filter((j) => !gone.has(j.id)) }
        })
        break
      case 'running':
        set({ running: e.running })
        break
      case 'parallelism':
        set({ maxParallel: e.max })
        break
      case 'window':
        set({ closedUntil: e.closedUntil })
        break
    }
  },

  applyProgress: (list) =>
    set((s) => {
      const news = new Map(list.map((p) => [p.id, p.progress]))
      return {
        jobs: s.jobs.map((j) => {
          const progress = news.get(j.id)
          return progress ? { ...j, progress } : j
        }),
      }
    }),

  loadSettings: async () => set({ settings: await api.getSettings() }),
  saveSettings: async (s) => {
    try {
      const settings = await api.saveSettings(s)
      set({ settings, maxParallel: settings.queue.maxParallel })
      await get().loadQueue()
      await get().refresh()
      get().toast('Einstellungen gespeichert')
      if (settings.ytdlp && !(await api.ytdlpStatus(false)).installed) void get().installYtdlp()
    } catch (e) {
      get().toast(message(e), 'error')
    }
  },
  setSettingsOpen: (settingsOpen) => set({ settingsOpen }),

  checkYtdlp: async () => {
    if (!get().settings?.ytdlp) return
    // Ohne Netz bleibt einfach die vorhandene Version.
    const status = await api.ytdlpStatus(true).catch(() => null)
    if (status && !status.installed) await get().installYtdlp()
    else set({ ytdlpUpdate: status?.update ?? null })
  },
  installYtdlp: async () => {
    if (get().ytdlpBusy) return
    set({ ytdlpBusy: true })
    try {
      const version = await api.ytdlpInstall()
      set({ ytdlpUpdate: null })
      get().toast(`yt-dlp ${version} ist eingerichtet`)
    } catch (e) {
      get().toast(`yt-dlp: ${message(e)}`, 'error')
    } finally {
      set({ ytdlpBusy: false })
    }
  },
  dismissYtdlp: () => set({ ytdlpUpdate: null }),

  toast: (text, kind = 'info') => {
    const id = ++toastId
    set((s) => ({ toasts: [...s.toasts, { id, kind, text }] }))
    setTimeout(() => get().dismiss(id), kind === 'error' ? 8000 : 3500)
  },
  dismiss: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
}))

/** Einmal beim Start: Queue/Einstellungen laden und Events abonnieren. */
let initialized = false
/** Nur die genannten Felder; sonst zeichnet jede Fortschrittsmeldung alle Komponenten neu. */
export function usePick<K extends keyof State>(...keys: K[]): Pick<State, K> {
  return useStore(useShallow((s) => Object.fromEntries(keys.map((k) => [k, s[k]])) as Pick<State, K>))
}

/** Werden viele Downloads kurz nacheinander fertig, genügt eine Abfrage der Treffer. */
let refreshTimer: ReturnType<typeof setTimeout> | null = null
function refreshSoon() {
  refreshTimer ??= setTimeout(() => {
    refreshTimer = null
    void useStore.getState().refresh()
    // Eine zuvor fehlende Datei kann gerade neu geladen worden sein.
    void useStore.getState().checkFiles()
  }, 500)
}

export async function initStore() {
  if (initialized) return
  initialized = true
  const s = useStore.getState()
  await Promise.all([s.loadQueue(), s.loadSettings()])
  await listen<QueueEvent>('queue', (ev) => useStore.getState().applyEvent(ev.payload))
  await listen<ProgressEvent>('progress', (ev) => useStore.getState().applyProgress(ev.payload))
  await listen<SearchProgress>('search', (ev) => useStore.getState().searchProgress(ev.payload))
  await listen<Slowdown[]>('slowdowns', (ev) => useStore.setState({ slowdowns: ev.payload }))
  await listen<WatchEvent>('watch', (ev) => useStore.getState().applyWatch(ev.payload))
  void s.checkYtdlp()
  useStore.setState({ notices: await api.startNotices() })
  useStore.setState({ saved: await api.savedSearches() })
  useStore.getState().applyWatch({ status: await api.watchStatus(), message: null })
}

/** Merkt sich das Aussehen; gebündelt, weil sich die Größen beim Ziehen laufend ändern. */
let prefsTimer: ReturnType<typeof setTimeout> | undefined
useStore.subscribe((s, before) => {
  if (s.view === before.view && s.sort === before.sort && s.layout === before.layout && s.providers === before.providers) return
  clearTimeout(prefsTimer)
  prefsTimer = setTimeout(() => {
    const { view, sort, layout, providers } = useStore.getState()
    storePrefs({ view, sort, providers, ...layout })
  }, 300)
})

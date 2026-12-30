// Aussehen des Fensters: nur für diesen Rechner und nur für die Oberfläche von Belang.
import type { Provider, Sort } from '../api'

export interface Prefs {
  view: 'list' | 'tree'
  providers: Provider[]
  sort: Sort | null
  sidebar: number
  sidebarOpen: boolean
  queue: number
  queueOpen: boolean
}

export const SIDEBAR = { min: 180, max: 480 }
export const QUEUE = { min: 110, max: 900 }

const KEY = 'oerr-dl.ansicht'
const PROVIDERS: Provider[] = ['zdf', 'ard', 'arte', 'dreisat', 'dw', 'srf']

export const defaultPrefs = (): Prefs => ({
  view: 'list',
  providers: [...PROVIDERS],
  sort: null,
  sidebar: 250,
  sidebarOpen: true,
  queue: 260,
  queueOpen: true,
})

export const clamp = (n: number, { min, max }: { min: number; max: number }) => Math.min(max, Math.max(min, Math.round(n)))

/** Gespeicherte Werte über die Vorgaben; Unbrauchbares zählt nicht. */
export function readPrefs(raw: string | null): Prefs {
  const prefs = defaultPrefs()
  let stored: Partial<Record<keyof Prefs, unknown>>
  try {
    stored = (JSON.parse(raw ?? '{}') as typeof stored) ?? {}
  } catch {
    return prefs
  }
  if (stored.view === 'tree') prefs.view = 'tree'
  if (Array.isArray(stored.providers)) {
    const known = PROVIDERS.filter((p) => (stored.providers as unknown[]).includes(p))
    if (known.length) prefs.providers = known
  }
  const sort = stored.sort as Sort | null | undefined
  if (sort && ['date', 'duration', 'episode', 'title'].includes(sort.key)) prefs.sort = { key: sort.key, descending: !!sort.descending }
  if (Number.isFinite(stored.sidebar)) prefs.sidebar = clamp(stored.sidebar as number, SIDEBAR)
  if (Number.isFinite(stored.queue)) prefs.queue = clamp(stored.queue as number, QUEUE)
  if (stored.sidebarOpen === false) prefs.sidebarOpen = false
  if (stored.queueOpen === false) prefs.queueOpen = false
  return prefs
}

export function loadPrefs(): Prefs {
  try {
    return readPrefs(localStorage.getItem(KEY))
  } catch {
    return defaultPrefs()
  }
}

export function storePrefs(prefs: Prefs) {
  try {
    localStorage.setItem(KEY, JSON.stringify(prefs))
  } catch {
    // Dann gilt beim nächsten Start eben die Vorgabe.
  }
}

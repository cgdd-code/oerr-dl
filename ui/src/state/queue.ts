// Übersicht der Downloadliste: Gruppen, Gesamtfortschritt, Restzeit.
import type { Job } from '../api'

export type QueueTab = 'all' | 'open' | 'failed' | 'done'

/** Fehler sind auch wartende Einträge, die nach einem Fehler erneut versucht werden. */
export function inTab(job: Job, tab: QueueTab): boolean {
  const done = job.state === 'completed' || job.state === 'cancelled'
  switch (tab) {
    case 'all':
      return true
    case 'done':
      return done
    case 'failed':
      return job.state === 'failed' || (!done && job.lastError != null)
    case 'open':
      return !done && job.state !== 'failed'
  }
}

export interface QueueSummary {
  counts: Record<QueueTab, number>
  active: number
  converting: number
  /** Einträge, die „Starten“ in Gang setzt. */
  startable: number
  rate: number
  /** Anteil 0–1 über alle nicht abgebrochenen Einträge; `null`, wenn nichts offen ist. */
  fraction: number | null
  /** Geschätzte Ladezeit für alles Offene, ohne Umcodieren. */
  etaSecs: number | null
}

/** Ein Durchgang, weil die Liste bei jeder Fortschrittsmeldung neu ausgewertet wird. */
export function summarize(jobs: Job[]): QueueSummary {
  const s: QueueSummary = { counts: { all: jobs.length, open: 0, failed: 0, done: 0 }, active: 0, converting: 0, startable: 0, rate: 0, fraction: null, etaSecs: null }
  let share = 0
  let counted = 0
  let knownBytes = 0
  let known = 0
  let left = 0
  let unknown = 0
  for (const j of jobs) {
    for (const tab of ['open', 'failed', 'done'] as const) if (inTab(j, tab)) s.counts[tab]++
    const p = j.progress
    if (j.state === 'running') {
      s.active++
      s.rate += p.bytesPerSec
    }
    const converts = j.state === 'converting' || j.state === 'waitingConvert'
    if (converts) s.converting++
    if (j.state === 'queued' || j.state === 'waitingConvert') s.startable++
    if (j.state === 'cancelled' || j.state === 'failed') continue
    counted++
    // Geladen, aber noch nicht umcodiert: Der Fortschritt zählt dort das Umcodieren.
    share += j.state === 'completed' || converts ? 1 : (p.fraction ?? 0)
    const size = j.originalSize ?? p.total ?? (p.fraction && p.fraction > 0.01 ? p.downloaded / p.fraction : null)
    if (size) {
      knownBytes += size
      known++
    }
    if (j.state === 'running' || j.state === 'queued') {
      if (size) left += Math.max(0, size - p.downloaded)
      else unknown++
    }
  }
  if (s.counts.open && counted) s.fraction = share / counted
  if (s.rate > 1 && (known || !unknown)) s.etaSecs = (left + (known ? (unknown * knownBytes) / known : 0)) / s.rate
  return s
}

import { expect, test } from 'vitest'
import type { Job } from '../api'
import { queue } from '../contract'
import { inTab, summarize } from './queue'

const job = (id: number, patch: Partial<Job>): Job => ({ ...queue.jobs[0], id, lastError: null, originalSize: null, ...patch })
const progress = (downloaded: number, total: number | null, bytesPerSec = 0) => ({
  downloaded,
  total,
  fraction: total && downloaded / total,
  bytesPerSec,
})

test('wartende Wiederholungen zählen als offen und als Fehler', () => {
  const again = job(1, { state: 'queued', lastError: { kind: 'network' } })
  expect((['all', 'open', 'failed', 'done'] as const).filter((t) => inTab(again, t))).toEqual(['all', 'open', 'failed'])
  const done = job(2, { state: 'completed', lastError: { kind: 'network' } })
  expect((['open', 'failed', 'done'] as const).filter((t) => inTab(done, t))).toEqual(['done'])
})

test('Gesamtfortschritt und Restzeit schätzen Unbekanntes aus dem Bekannten', () => {
  const s = summarize([
    job(1, { state: 'completed', progress: progress(100, 100) }),
    job(2, { state: 'running', progress: progress(50, 100, 10) }),
    job(3, { state: 'queued', progress: progress(0, null) }),
    job(4, { state: 'cancelled', progress: progress(10, 100) }),
  ])
  expect(s.fraction).toBeCloseTo(0.5)
  expect(s.etaSecs).toBeCloseTo(15) // 50 Rest + 100 geschätzt bei 10/s
  expect(s.counts).toEqual({ all: 4, open: 2, failed: 0, done: 2 })
})

test('ohne Offenes gibt es weder Fortschritt noch Restzeit', () => {
  const s = summarize([job(1, { state: 'completed', progress: progress(1, 1) })])
  expect([s.fraction, s.etaSecs, s.startable]).toEqual([null, null, 0])
})

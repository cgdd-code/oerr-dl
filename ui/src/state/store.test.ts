import { beforeEach, expect, test, vi } from 'vitest'

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }))

import type { ProviderOutcome } from '../api'
import { queue, results, searchProgress } from '../contract'
import { useStore } from './store'

/** Antworten des nachgestellten Kerns je Command. */
let core: Record<string, (args: Record<string, unknown>) => unknown>
const initial = useStore.getState()
const state = () => useStore.getState()
const calls = (command: string) => invoke.mock.calls.filter(([c]) => c === command)

function later<T>() {
  let resolve!: (v: T) => void
  let reject!: (e: unknown) => void
  const promise = new Promise<T>((a, b) => ([resolve, reject] = [a, b]))
  return { promise, resolve, reject }
}
const outcome = (patch: Partial<ProviderOutcome>): ProviderOutcome => ({ ...searchProgress.outcome, error: null, ageSecs: null, ...patch })

beforeEach(() => {
  vi.useFakeTimers()
  invoke.mockReset()
  core = { query_results: () => results, check_files: () => false }
  invoke.mockImplementation(async (command: string, args: Record<string, unknown>) => core[command]?.(args))
  useStore.setState(initial, true)
})

test('eine überholte Suche ändert nichts mehr', async () => {
  const [old, fresh] = [later<ProviderOutcome[]>(), later<ProviderOutcome[]>()]
  core.search = ({ query }) => (query === 'alt' ? old.promise : fresh.promise)
  const first = state().submit('alt')
  const second = state().submit('neu')
  fresh.resolve([outcome({ provider: 'ard' })])
  await second
  old.reject('Laden abgebrochen')
  await first
  expect(state().lastQuery).toBe('neu')
  expect(state().outcomes.map((o) => o.provider)).toEqual(['ard'])
  expect([state().busy, state().toasts]).toEqual([false, []])
})

test('jeder Sender erscheint, sobald er geantwortet hat', async () => {
  const all = later<ProviderOutcome[]>()
  core.search = () => all.promise
  const done = state().submit('a')
  const request = calls('search')[0][1].request as number
  state().searchProgress({ request: request - 1, outcome: outcome({ provider: 'srf' }) })
  expect(state().outcomes).toEqual([])
  state().searchProgress({ request, outcome: outcome({ provider: 'zdf' }) })
  expect(state().outcomes).toHaveLength(1)
  expect(state().pending).not.toContain('zdf')
  expect(state().busy).toBe(true)
  all.resolve([outcome({ provider: 'zdf' })])
  await done
  expect([state().busy, state().pending]).toEqual([false, []])
})

test('scheitert das Nachladen, bleibt der Knopf und der Grund erscheint', async () => {
  useStore.setState({ outcomes: [outcome({ provider: 'zdf', nextPage: '2' })], lastQuery: 'a' })
  core.search_more = () => Promise.reject('Zeitüberschreitung')
  await state().loadMore()
  expect(state().outcomes[0].nextPage).toBe('2')
  expect(state().toasts.map((t) => t.text)).toEqual(['ZDF: Zeitüberschreitung'])
})

test('Tippen im Textfilter fragt nur einmal ab, andere Filter sofort', async () => {
  for (const text of ['t', 'ta', 'tat']) state().setFilter({ text })
  expect(calls('query_results')).toHaveLength(0)
  await vi.advanceTimersByTimeAsync(200)
  expect(calls('query_results')).toHaveLength(1)
  expect(calls('query_results')[0][1]).toMatchObject({ filter: { text: 'tat' } })
  state().setFilter({ seriesOnly: true })
  expect(calls('query_results')).toHaveLength(2)
})

test('gebündelter Fortschritt ändert nur die genannten Einträge', () => {
  useStore.setState({ jobs: queue.jobs })
  const progress = { downloaded: 5, total: 10, fraction: 0.5, bytesPerSec: 1 }
  state().applyProgress([{ id: 2, progress }, { id: 999, progress }])
  expect(state().jobs[1].progress).toEqual(progress)
  expect(state().jobs[0]).toBe(queue.jobs[0])
  expect(state().jobs).toHaveLength(queue.jobs.length)
})

test('nach verschwundenen Dateien wird nur bei Änderung neu abgefragt', async () => {
  await state().checkFiles()
  expect(calls('query_results')).toHaveLength(0)
  core.check_files = () => true
  await state().checkFiles()
  expect(calls('query_results')).toHaveLength(1)
})

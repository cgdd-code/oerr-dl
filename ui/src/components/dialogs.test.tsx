// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }))
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), confirm: vi.fn(async () => false) }))

import { history, queue, results, saved, settings } from '../contract'
import { useStore } from '../state/store'
import { HelpButton, HelpDialog } from './HelpDialog'
import { HistoryDialog } from './HistoryDialog'
import { Modal } from './Modal'
import { QueuePanel } from './QueuePanel'
import { SavedSearches } from './SavedSearches'
import { ScheduleSettings } from './ScheduleSettings'

beforeEach(() => {
  invoke.mockReset()
  invoke.mockResolvedValue(null)
})
afterEach(cleanup)

test('Esc schließt nur das oberste Fenster', () => {
  const [below, above] = [vi.fn(), vi.fn()]
  const { rerender } = render(<Modal label="unten" onClose={below}><button>a</button></Modal>)
  rerender(
    <Modal label="unten" onClose={below}>
      <button>a</button>
      <Modal label="oben" onClose={above}><button>b</button></Modal>
    </Modal>,
  )
  fireEvent.keyDown(document.body, { key: 'Escape' })
  expect([below.mock.calls.length, above.mock.calls.length]).toEqual([0, 1])
})

test('Tab bleibt im Fenster', () => {
  render(<><button>außen</button><Modal label="x" onClose={vi.fn()}><button>erster</button><button>letzter</button></Modal></>)
  screen.getByText('letzter').focus()
  fireEvent.keyDown(document.activeElement!, { key: 'Tab' })
  expect(document.activeElement).toBe(screen.getByText('erster'))
  fireEvent.keyDown(document.activeElement!, { key: 'Tab', shiftKey: true })
  expect(document.activeElement).toBe(screen.getByText('letzter'))
})

test('ein Klick daneben schließt, außer bei wichtigen Rückfragen', () => {
  const onClose = vi.fn()
  const { container, rerender } = render(<Modal label="x" sticky onClose={onClose}>a</Modal>)
  fireEvent.mouseDown(container.querySelector('.modal-backdrop')!)
  expect(onClose).not.toHaveBeenCalled()
  rerender(<Modal label="x" onClose={onClose}>a</Modal>)
  fireEvent.mouseDown(container.querySelector('.modal-backdrop')!)
  expect(onClose).toHaveBeenCalledOnce()
})

test('die Downloadliste zeigt Anzahlen und lässt sich einklappen', () => {
  useStore.setState({ jobs: queue.jobs, settings })
  render(<QueuePanel />)
  const tab = (name: RegExp) => screen.getByRole('button', { name })
  expect(tab(/^Alle \d/).textContent).toBe('Alle 8')
  expect(tab(/^Fertig \d/).textContent).toBe('Fertig 2')
  fireEvent.click(tab(/^Fertig \d/))
  expect(tab(/^Fertig \d/).getAttribute('aria-pressed')).toBe('true')
  fireEvent.click(tab(/einklappen/))
  expect(screen.queryByRole('button', { name: /^Alle \d/ })).toBeNull()
})

test('der Verlauf lässt sich durchsuchen und öffnet Sendungen erneut', async () => {
  const submit = vi.fn(async () => {})
  useStore.setState({ historyOpen: true, submit, results })
  invoke.mockImplementation(async (cmd: string) => (cmd === 'history' ? history : null))
  render(<HistoryDialog />)
  await screen.findByText(/verschoben oder gelöscht/)
  fireEvent.change(screen.getByLabelText('Verlauf durchsuchen'), { target: { value: 'krimi' } })
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('history', { text: 'krimi' }))
  fireEvent.click(screen.getByLabelText('Erneut laden'))
  expect(submit).toHaveBeenCalledWith(history.rows[0].pageUrl)
  await vi.waitFor(() => expect(useStore.getState().historyOpen).toBe(false))
})

test('ein Abo bekommt eine ID, meldet Neues und gilt nach dem Öffnen als gelesen', async () => {
  useStore.setState({ saved: [{ ...saved, id: '' }], submit: vi.fn(async () => {}) })
  render(<SavedSearches />)
  fireEvent.click(screen.getByLabelText('Merkliste'))
  fireEvent.change(screen.getByLabelText(/^Neue Folgen/), { target: { value: 'enqueue' } })
  const [entry] = useStore.getState().saved
  expect(entry.watch).toBe('enqueue')
  expect(entry.id).not.toBe('')
  const status = [{ id: entry.id, checkedAt: Date.now(), error: null, news: ['Folge 1', 'Folge 2'] }]
  act(() => useStore.getState().applyWatch({ status, message: null }))
  fireEvent.click((await screen.findByText('2 neu')).parentElement!.querySelector('.name')!)
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('watch_read', { id: entry.id }))
  expect(useStore.getState().watch[entry.id].news).toEqual([])
})

test('das Zeitfenster rechnet Uhrzeiten um', () => {
  const onChange = vi.fn()
  render(<ScheduleSettings value={{ from: 1320, to: 360, outsideRate: null }} onChange={onChange} />)
  expect((screen.getByLabelText('Beginn') as HTMLInputElement).value).toBe('22:00')
  fireEvent.change(screen.getByLabelText('Ende'), { target: { value: '07:30' } })
  expect(onChange).toHaveBeenCalledWith({ from: 1320, to: 450, outsideRate: null })
})

test('die Anleitung öffnet am passenden Abschnitt, führt weiter und zurück', () => {
  Element.prototype.scrollIntoView = vi.fn()
  useStore.setState({ help: null })
  render(<><HelpButton topic="schedule" /><HelpDialog /></>)
  fireEvent.click(screen.getByLabelText('In der Anleitung nachlesen'))
  const page = () => screen.getByRole('heading', { level: 2, name: (n) => n !== 'Anleitung' }).textContent
  expect(page()).toBe('Über Nacht laden')
  expect(Element.prototype.scrollIntoView).toHaveBeenCalled()
  fireEvent.click(screen.getByRole('button', { name: 'Jugendschutzes' }))
  expect(page()).toBe('Wörterbuch')
  fireEvent.click(screen.getByText('Zurück'))
  expect(page()).toBe('Über Nacht laden')
  fireEvent.change(screen.getByLabelText('In der Anleitung suchen'), { target: { value: 'av1' } })
  fireEvent.click(screen.getAllByRole('button', { name: /^AV1/ })[0])
  expect(page()).toBe('Wörterbuch')
  fireEvent.keyDown(document.body, { key: 'Escape' })
  expect(useStore.getState().help).toBeNull()
})

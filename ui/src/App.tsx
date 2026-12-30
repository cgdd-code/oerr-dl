import { useEffect, useState } from 'react'
import { emptyFilter, isUrl, type ItemView, type Sort } from './api'
import { AppInfo } from './components/AppInfo'
import { BlockedDialog } from './components/BlockedDialog'
import { ContextMenu } from './components/ContextMenu'
import { DetailsDialog } from './components/DetailsDialog'
import { FilterSidebar } from './components/FilterSidebar'
import { HelpDialog } from './components/HelpDialog'
import { HistoryDialog } from './components/HistoryDialog'
import { Icon } from './components/Icon'
import { QueuePanel } from './components/QueuePanel'
import { ResultsList } from './components/ResultsList'
import { SearchBar } from './components/SearchBar'
import { SeasonLoadButton } from './components/SeasonLoader'
import { SeriesTree } from './components/SeriesTree'
import { CachedNote, SlowdownNote } from './components/LoadNotes'
import { SettingsDialog } from './components/SettingsDialog'
import { Splitter } from './components/Splitter'
import { VariantDialog } from './components/VariantDialog'
import { listen } from '@tauri-apps/api/event'
import { HELP } from './help'
import { QUEUE, SIDEBAR } from './state/prefs'
import { initStore, providerLabel, usePick, useStore } from './state/store'

export default function App() {
  const [details, setDetails] = useState<ItemView | null>(null)
  const toasts = useStore((s) => s.toasts)
  const layout = useStore((s) => s.layout)
  const setLayout = useStore((s) => s.setLayout)
  const { sidebar, sidebarOpen, queue, queueOpen } = layout
  const dismiss = useStore((s) => s.dismiss)

  useEffect(() => {
    initStore().catch((e) => useStore.getState().toast(String(e), 'error'))
    // Adresse einfügen (⌘V außerhalb von Eingabefeldern) oder ins Fenster ziehen → auflösen
    const onPaste = (e: ClipboardEvent) => {
      const t = e.target as HTMLElement
      if (t.closest('input, textarea')) return
      const text = e.clipboardData?.getData('text') ?? ''
      if (isUrl(text)) void useStore.getState().submit(text)
    }
    const onDragOver = (e: DragEvent) => {
      if (e.dataTransfer?.types.includes('text/uri-list')) e.preventDefault()
    }
    const onDrop = (e: DragEvent) => {
      const text = e.dataTransfer?.getData('text/uri-list') || e.dataTransfer?.getData('text/plain') || ''
      if (isUrl(text)) {
        e.preventDefault()
        void useStore.getState().submit(text.split('\n')[0])
      }
    }
    // Dateien können inzwischen im Finder verschoben oder gelöscht worden sein.
    const onFocus = () => {
      if (useStore.getState().results) void useStore.getState().checkFiles()
    }
    const openHelp = () => useStore.getState().setHelp(HELP.start)
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'F1') return
      e.preventDefault()
      if (useStore.getState().help === null) openHelp()
    }
    // Menü „Hilfe“ auf dem Mac
    const unlisten = listen('help', openHelp)
    window.addEventListener('keydown', onKey)
    window.addEventListener('focus', onFocus)
    window.addEventListener('paste', onPaste)
    window.addEventListener('dragover', onDragOver)
    window.addEventListener('drop', onDrop)
    return () => {
      void unlisten.then((stop) => stop())
      window.removeEventListener('keydown', onKey)
      window.removeEventListener('focus', onFocus)
      window.removeEventListener('paste', onPaste)
      window.removeEventListener('dragover', onDragOver)
      window.removeEventListener('drop', onDrop)
    }
  }, [])

  return (
    <div className="app" style={{ '--sidebar': `${sidebar}px`, '--queue': queueOpen ? `min(${queue}px, 65vh)` : 'auto' } as React.CSSProperties}>
      <header>
        <SearchBar />
        <StartNotices />
        <YtdlpNotice />
        <SlowdownNote />
      </header>
      <div className={`workspace ${sidebarOpen ? '' : 'narrow'}`}>
        {sidebarOpen ? (
          <FilterSidebar />
        ) : (
          <aside className="sidebar-strip">
            <button className="icon" title="Filter einblenden" aria-label="Filter einblenden" onClick={() => setLayout({ sidebarOpen: true })}>
              <Icon name="right" />
            </button>
            <FilterHint />
          </aside>
        )}
        {sidebarOpen && (
          <Splitter label="Breite der Filter" axis="x" grow={1} value={sidebar} limits={SIDEBAR} onChange={(n) => setLayout({ sidebar: n })} />
        )}
        <main className="center">
          <ResultsHeader />
          <ResultsBody onDetails={setDetails} />
        </main>
      </div>
      <div className="bottom">
        {queueOpen && (
          <Splitter label="Höhe der Downloadliste" axis="y" grow={-1} value={queue} limits={QUEUE} onChange={(n) => setLayout({ queue: n })} />
        )}
        <QueuePanel />
        <div className="toasts" role="status">
          {toasts.map((t) => (
            <div key={t.id} className={`toast ${t.kind}`} onClick={() => dismiss(t.id)}>
              {t.text}
            </div>
          ))}
        </div>
      </div>
      <SettingsDialog />
      <HistoryDialog />
      <VariantDialog />
      <BlockedDialog />
      <ContextMenu />
      {details && <DetailsDialog item={details} onClose={() => setDetails(null)} />}
      <HelpDialog />
    </div>
  )
}

/** Bei eingeklappten Filtern zeigen, dass welche wirken. */
function FilterHint() {
  const filter = useStore((s) => s.filter)
  const active = JSON.stringify(filter) !== JSON.stringify(emptyFilter())
  return <span className={`strip-label ${active ? 'on' : ''}`}>{active ? 'Filter aktiv' : 'Filter'}</span>
}

function ResultsHeader() {
  const { results, selected, setSelected, view, setView, setChoosing, outcomes, pending, loadMore, busy, collections, openCollection, resolvedTitle } = usePick('results', 'selected', 'setSelected', 'view', 'setView', 'setChoosing', 'outcomes', 'pending', 'loadMore', 'busy', 'collections', 'openCollection', 'resolvedTitle')
  if (!results) return null
  const shown = results.items.length
  const more = outcomes.some((o) => o.nextPage)
  return (
    <div className="results-head">
      <div className="line">
        <strong>{resolvedTitle ?? 'Treffer'}</strong>
        <span className="muted">
          {shown === results.total ? `${shown}` : `${shown} von ${results.total}`}
          {outcomes.length > 0 &&
            ` · ${outcomes.map((o) => `${providerLabel[o.provider]} ${o.error ? 'Fehler' : `${o.count}${o.total != null ? `/${o.total}` : ''}`}`).join(', ')}`}
          {pending.length > 0 && ` · sucht noch: ${pending.map((p) => providerLabel[p]).join(', ')} …`}
        </span>
        <span className="spacer" />
        {view === 'list' && <SortSelect />}
        <div className="segmented">
          <button className={view === 'list' ? 'on' : ''} onClick={() => setView('list')}>
            Liste
          </button>
          <button className={view === 'tree' ? 'on' : ''} onClick={() => setView('tree')}>
            Serien
          </button>
        </div>
        <button onClick={() => setSelected(selected.size === shown ? new Set() : new Set(results.items.map((i) => i.id)))} disabled={!shown}>
          {selected.size === shown && shown ? 'Keine' : 'Alle'} auswählen
        </button>
        <button className="primary" disabled={!selected.size} onClick={() => setChoosing(results.items.filter((i) => selected.has(i.id)).map((i) => i.id))}>
          <Icon name="download" /> Zur Downloadliste{selected.size ? ` (${selected.size})` : ''} …
        </button>
      </div>
      {collections.length > 0 && (
        <div className="collections">
          <span className="muted">Serien &amp; Sammlungen:</span>
          {collections.slice(0, 12).map((c) => (
            <button key={c.url} className="chip" title={c.url} disabled={busy} onClick={() => void openCollection(c)}>
              {providerLabel[c.provider]} · {c.title}
            </button>
          ))}
        </div>
      )}
      <HiddenNote />
      <CachedNote />
      <div className="more">
        {more && (
          <button className="link" disabled={busy} onClick={() => void loadMore()}>
            Weitere Treffer laden …
          </button>
        )}
        <SeasonLoadButton />
      </div>
    </div>
  )
}

const sortLabels: Record<Sort['key'], [up: string, down: string]> = {
  date: ['Datum, älteste zuerst', 'Datum, neueste zuerst'],
  duration: ['Dauer, kürzeste zuerst', 'Dauer, längste zuerst'],
  episode: ['Staffel und Folge', 'Staffel und Folge, rückwärts'],
  title: ['Titel A–Z', 'Titel Z–A'],
}

function SortSelect() {
  const { sort, setSort } = usePick('sort', 'setSort')
  return (
    <select
      aria-label="Sortierung"
      title="Sortierung"
      value={sort ? `${sort.key}:${sort.descending}` : ''}
      onChange={(e) => {
        const [key, descending] = e.target.value.split(':')
        setSort(key ? { key: key as Sort['key'], descending: descending === 'true' } : null)
      }}
    >
      <option value="">Reihenfolge der Sender</option>
      {Object.entries(sortLabels).flatMap(([key, labels]) =>
        labels.map((label, i) => (
          <option key={label} value={`${key}:${i === 1}`}>
            {label}
          </option>
        )),
      )}
    </select>
  )
}

/** Was beim Start mit den gespeicherten Daten geschah. */
function StartNotices() {
  const notices = useStore((s) => s.notices)
  if (!notices.length) return null
  return (
    <div className="notice" role="alert">
      <div>
        {notices.map((n) => (
          <p key={n}>{n}</p>
        ))}
      </div>
      <button onClick={() => useStore.setState({ notices: [] })}>Verstanden</button>
    </div>
  )
}

/** Bietet eine neue Version von yt-dlp an. */
function YtdlpNotice() {
  const { ytdlpUpdate, ytdlpBusy, installYtdlp, dismissYtdlp } = usePick('ytdlpUpdate', 'ytdlpBusy', 'installYtdlp', 'dismissYtdlp')
  if (ytdlpBusy) return <div className="notice">yt-dlp wird geladen und geprüft …</div>
  if (!ytdlpUpdate) return null
  return (
    <div className="notice">
      <span>yt-dlp {ytdlpUpdate} ist verfügbar.</span>
      <button className="primary" onClick={() => void installYtdlp()}>
        Aktualisieren
      </button>
      <button onClick={dismissYtdlp}>Später</button>
    </div>
  )
}

/** Dezenter Hinweis, was in der Liste fehlt und warum. */
function HiddenNote() {
  const { results, setSettingsOpen } = usePick('results', 'setSettingsOpen')
  if (!results || (!results.merged && !results.hlsHidden)) return null
  const { merged, hlsHidden, hlsOnly } = results
  return (
    <p className="hint">
      {merged > 0 && `${merged} ${merged === 1 ? 'Doppelter' : 'Doppelte'} zusammengefasst`}
      {merged > 0 && hlsHidden && ' · '}
      {hlsHidden && (
        <button className="link quiet" title="In den Einstellungen ändern" onClick={() => setSettingsOpen(true)}>
          HLS-Versionen ausgeblendet
          {hlsOnly > 0 && ` · ${hlsOnly} ${hlsOnly === 1 ? 'Sendung' : 'Sendungen'} nur als HLS`}
        </button>
      )}
    </p>
  )
}

function ResultsBody({ onDetails }: { onDetails: (i: ItemView) => void }) {
  const { results, view, busy } = usePick('results', 'view', 'busy')
  if (!results) {
    return (
      <div className="welcome">
        <h1>oerr-dl</h1>
        <p>Suche in den Mediatheken von ZDF, ARD, ARTE, 3sat, DW und SRF – oder füge eine Adresse ein, z. B.</p>
        <code>https://www.zdf.de/serien/das-traumschiff-104?staffel=1</code>
        <button onClick={() => useStore.getState().setHelp(HELP.start)}>
          <Icon name="help" /> Neu hier? Zur Anleitung
        </button>
        <p className="muted">Adressen kannst du auch einfach ins Fenster ziehen oder mit {navigator.userAgent.includes('Mac') ? '⌘V' : 'Strg+V'} einfügen.</p>
        <AppInfo />
      </div>
    )
  }
  if (!results.items.length) {
    return (
      <div className="welcome muted">
        {busy ? 'Lädt …' : results.total ? 'Keine Treffer für die aktuellen Filter.' : 'Nichts gefunden.'}
      </div>
    )
  }
  return view === 'list' ? <ResultsList onDetails={onDetails} /> : <SeriesTree onDetails={onDetails} />
}

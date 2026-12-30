import { ask } from '@tauri-apps/plugin-dialog'
import { useVirtualizer } from '@tanstack/react-virtual'
import { useEffect, useMemo, useRef, useState } from 'react'
import { api, type Job, type JobAction } from '../api'
import { bytes, clock, errorText, eta, jobEta, resolution, retryText, sizeChange, stateLabel, versionLabel, releaseText } from '../format'
import { copyText } from '../state/menus'
import { clickSelect, groupState, toggleGroup } from '../state/selection'
import { inTab, summarize, type QueueTab } from '../state/queue'
import { usePick, useStore } from '../state/store'
import { openMenu, type Menu } from './ContextMenu'
import { HelpButton } from './HelpDialog'
import { Icon } from './Icon'
import { DRAG_TYPE } from './ResultsList'
import { TriCheck } from './TriCheck'

const canPause: Job['state'][] = ['running', 'queued', 'waitingConvert', 'converting']
const canResume = (j: Job) => ['paused', 'failed', 'cancelled'].includes(j.state) || (canPause.includes(j.state) && j.retryAt != null)
const inConversion = (j: Job) => j.state === 'converting' || j.state === 'waitingConvert'

const tabs: [QueueTab, string][] = [
  ['all', 'Alle'],
  ['open', 'Offen'],
  ['failed', 'Fehler'],
  ['done', 'Fertig'],
]

const JOB_DRAG = 'application/x-oerr-job'

/** Downloadliste: globaler Start/Pause, Parallelität, Aktionen je Eintrag, Reihenfolge per Drag & Drop. */
export function QueuePanel() {
  const { jobs: all, running, maxParallel, ffmpegFound, closedUntil, enqueue, toast, layout, setLayout } = usePick('jobs', 'running', 'maxParallel', 'ffmpegFound', 'closedUntil', 'enqueue', 'toast', 'layout', 'setLayout')
  const [tab, setTab] = useState<QueueTab>('all')
  const summary = useMemo(() => summarize(all), [all])
  // Ist der gewählte Bereich leer geworden, wieder alles zeigen.
  const shownTab = summary.counts[tab] ? tab : 'all'
  const jobs = useMemo(() => (shownTab === 'all' ? all : all.filter((j) => inTab(j, shownTab))), [all, shownTab])
  const open = layout.queueOpen
  const [over, setOver] = useState(false)
  const [picked, setPicked] = useState<Set<number>>(new Set())
  const [anchor, setAnchor] = useState<number | null>(null)
  const act = (ids: number[], action: JobAction) => void api.jobAction(ids, action).catch((e) => toast(String(e), 'error'))

  // Nur sichtbare Zeilen zeichnen; bei tausend Einträgen bliebe die Oberfläche sonst hängen.
  const list = useRef<HTMLDivElement>(null)
  const rows = useVirtualizer({
    count: jobs.length,
    getScrollElement: () => list.current,
    estimateSize: () => 58,
    getItemKey: (i) => jobs[i].id,
    overscan: 8,
  })

  const order = jobs.map((j) => j.id)
  // Entfernte und gerade nicht gezeigte Einträge fallen automatisch aus der Auswahl.
  const chosen = jobs.filter((j) => picked.has(j.id))
  const chosenIds = chosen.map((j) => j.id)
  const selected = new Set(chosenIds)
  const pick = (id: number, shift: boolean) => {
    const r = clickSelect(order, selected, anchor, id, { meta: true, shift })
    setPicked(r.selected)
    setAnchor(r.anchor)
  }
  const remove = async (list: Job[]) => {
    const partial = list.filter((j) => j.state === 'running' || (!['completed', 'cancelled', 'waitingConvert', 'converting'].includes(j.state) && j.progress.downloaded > 0))
    if (partial.length) {
      const text = `${partial.length === 1 ? 'Ein Download ist' : `${partial.length} Downloads sind`} noch nicht fertig. Beim Entfernen werden die bereits geladenen Teile gelöscht.`
      if (!(await ask(text, { title: 'Aus der Downloadliste entfernen?', kind: 'warning', okLabel: 'Entfernen', cancelLabel: 'Abbrechen' }))) return
    }
    act(list.map((j) => j.id), 'remove')
  }
  const move = (id: number, to: number) => void api.jobMove(id, to).then(() => useStore.getState().loadQueue()).catch((e) => toast(String(e), 'error'))

  /** Auf einem ausgewählten Eintrag gilt das Menü für die ganze Auswahl. */
  const menu = (job: Job): Menu => {
    const list = selected.has(job.id) ? chosen : [job]
    const ids = list.map((j) => j.id)
    const n = list.length > 1 ? ` (${list.length})` : ''
    const one = list.length === 1
    const page = job.spec.item.pageUrl
    return [
      { label: `Pausieren${n}`, disabled: !list.some((j) => canPause.includes(j.state)), action: () => act(ids, 'pause') },
      { label: `Fortsetzen${n}`, disabled: !list.some(canResume), action: () => act(ids, 'resume') },
      {
        label: (list.every(inConversion) ? 'Nicht umcodieren, Original behalten' : 'Abbrechen') + n,
        disabled: list.every((j) => j.state === 'completed' || j.state === 'cancelled'),
        action: () => act(ids, 'cancel'),
      },
      null,
      { label: 'An den Anfang', disabled: !one || all[0]?.id === job.id, action: () => move(job.id, 0) },
      { label: 'Ans Ende', disabled: !one || all[all.length - 1]?.id === job.id, action: () => move(job.id, all.length - 1) },
      null,
      { label: 'Im Ordner zeigen', disabled: !one || job.state !== 'completed', action: () => void api.reveal(job.spec.target) },
      { label: 'Adresse der Sendung kopieren', disabled: !one || !page, action: () => copyText(page) },
      null,
      { label: `Aus der Liste entfernen${n}`, action: () => void remove(list) },
    ]
  }

  const needsFfmpeg = !ffmpegFound && all.some((j) => j.spec.variant.format !== 'mp4' && !['completed', 'cancelled'].includes(j.state))

  return (
    <section
      className={`queue ${over ? 'drop' : ''} ${open ? '' : 'closed'}`}
      onDragOver={(e) => {
        if (e.dataTransfer.types.includes(DRAG_TYPE)) {
          e.preventDefault()
          setOver(true)
        }
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        setOver(false)
        const raw = e.dataTransfer.getData(DRAG_TYPE)
        if (raw) void enqueue(JSON.parse(raw) as string[])
      }}
    >
      <header className="queue-head">
        <button
          className="icon"
          title={open ? 'Downloadliste einklappen' : 'Downloadliste ausklappen'}
          aria-label={open ? 'Downloadliste einklappen' : 'Downloadliste ausklappen'}
          onClick={() => setLayout({ queueOpen: !open })}
        >
          <Icon name={open ? 'down' : 'up'} />
        </button>
        {open && jobs.length > 0 && (
          <TriCheck state={groupState(order, selected)} onChange={() => setPicked(toggleGroup(order, selected))} label="Alle auswählen" />
        )}
        <strong>Downloads</strong>
        <HelpButton topic="queue" />
        {open && all.length > 0 && (
          <div className="segmented" role="group" aria-label="Einträge zeigen">
            {tabs.map(([id, label]) => (
              <button key={id} className={shownTab === id ? 'on' : ''} aria-pressed={shownTab === id} disabled={!summary.counts[id]} onClick={() => setTab(id)}>
                {label} <span className="muted">{summary.counts[id]}</span>
              </button>
            ))}
          </div>
        )}
        <span className="muted">
          {summary.fraction != null && `${Math.floor(summary.fraction * 100)} %`}
          {summary.active > 0 && ` · ${summary.active} aktiv`}
          {summary.converting > 0 && ` · ${summary.converting} zum Umcodieren`}
          {summary.rate > 0 && ` · ${bytes(summary.rate)}/s`}
          {summary.etaSecs != null && <span title="Geschätzt, ohne Umcodieren"> · noch ca. {eta(summary.etaSecs)}</span>}
          <FreeSpace first={summary.fraction == null} />
        </span>
        <span className="spacer" />
        {open && chosen.length > 0 && (
          <div className="queue-picked">
            <span className="muted">{chosen.length} ausgewählt:</span>
            <button disabled={!chosen.some((j) => canPause.includes(j.state))} onClick={() => act(chosenIds, 'pause')}>
              Pausieren
            </button>
            <button
              disabled={!chosen.some((j) => ['paused', 'failed', 'cancelled'].includes(j.state))}
              onClick={() => act(chosenIds, 'resume')}
            >
              Fortsetzen
            </button>
            <button onClick={() => void remove(chosen)}>Entfernen</button>
          </div>
        )}
        <label className="parallel" title="Gleichzeitige Downloads">
          parallel
          <input
            type="number"
            min={1}
            max={10}
            value={maxParallel}
            onChange={(e) => void api.setParallel(Number(e.target.value) || 1)}
          />
        </label>
        {running ? (
          <button onClick={() => void api.queuePause()}>
            <Icon name="pause" /> Alle pausieren
          </button>
        ) : (
          <button className="primary" disabled={!summary.startable} onClick={() => void api.queueStart()}>
            <Icon name="play" /> Starten
          </button>
        )}
        <button
          disabled={!all.some((j) => j.state === 'failed')}
          onClick={() => act(all.filter((j) => j.state === 'failed').map((j) => j.id), 'resume')}
          title="Fehlgeschlagene erneut versuchen"
        >
          <Icon name="retry" /> Fehler erneut
        </button>
        <button disabled={!summary.counts.done} onClick={() => void api.clearFinished()}>
          Fertige entfernen
        </button>
      </header>
      {closedUntil != null && running && summary.active === 0 && all.some((j) => j.state === 'queued') && (
        <div className="notice">
          <span>Geladen wird erst wieder ab {clock(closedUntil)} Uhr (Zeitfenster in den Einstellungen).</span>
          <button onClick={() => void api.queueIgnoreSchedule()}>Jetzt laden</button>
        </div>
      )}
      {needsFfmpeg && (
        <div className="notice">
          Für HLS-Streams (z. B. ARTE) wird <b>ffmpeg</b> benötigt. Installieren (macOS: <code>brew install ffmpeg</code>) oder
          Pfad in den Einstellungen angeben.
        </div>
      )}
      {!open ? null : jobs.length === 0 ? (
        <div className="queue-empty">
          <span>
            Treffer hierher ziehen oder mit <Icon name="download" /> hinzufügen.
          </span>
        </div>
      ) : (
        <div className="jobs" ref={list}>
          <div role="list" style={{ height: rows.getTotalSize(), position: 'relative' }}>
            {rows.getVirtualItems().map((row) => {
              const j = jobs[row.index]
              return (
                <JobRow
                  key={j.id}
                  job={j}
                  index={row.index}
                  drop={(id) => move(id, all.findIndex((x) => x.id === j.id))}
                  count={jobs.length}
                  top={row.start}
                  measure={rows.measureElement}
                  act={act}
                  picked={selected.has(j.id)}
                  onPick={(shift) => pick(j.id, shift)}
                  onRemove={() => void remove([j])}
                  menu={() => menu(j)}
                />
              )
            })}
          </div>
        </div>
      )}
    </section>
  )
}

/** Freier Platz im Download-Ordner; ändert sich auch ohne Zutun der App. */
function FreeSpace({ first }: { first: boolean }) {
  const [free, setFree] = useState<number | null>(null)
  const dir = useStore((s) => s.settings?.downloadDir)
  useEffect(() => {
    const load = () => void api.freeSpace().then(setFree).catch(() => setFree(null))
    load()
    const timer = setInterval(load, 15_000)
    return () => clearInterval(timer)
  }, [dir])
  return free == null ? null : <>{first ? '' : ' · '}{bytes(free)} frei</>
}

function JobRow({
  job,
  index,
  count,
  top,
  measure,
  act,
  picked,
  drop,
  onPick,
  onRemove,
  menu,
}: {
  job: Job
  index: number
  count: number
  top: number
  measure: (el: HTMLElement | null) => void
  act: (ids: number[], a: JobAction) => void
  picked: boolean
  /** Eintrag `id` an diese Stelle setzen. */
  drop: (id: number) => void
  onPick: (shift: boolean) => void
  onRemove: () => void
  menu: () => Menu
}) {
  const p = job.progress
  const pct = job.state === 'completed' ? 100 : p.fraction != null ? Math.round(p.fraction * 1000) / 10 : null
  const busy = job.state === 'running' || job.state === 'converting'
  const waiting = job.state === 'queued' || job.state === 'waitingConvert'
  const name = job.spec.target.split(/[\\/]/).pop()
  return (
    <div
      ref={measure}
      data-index={index}
      role="listitem"
      aria-setsize={count}
      aria-posinset={index + 1}
      style={{ transform: `translateY(${top}px)` }}
      className={`job ${job.state} ${picked ? 'picked' : ''}`}
      draggable
      onDragStart={(e) => e.dataTransfer.setData(JOB_DRAG, String(job.id))}
      onDragOver={(e) => {
        if (e.dataTransfer.types.includes(JOB_DRAG)) e.preventDefault()
      }}
      onDrop={(e) => {
        const id = Number(e.dataTransfer.getData(JOB_DRAG))
        if (id && id !== job.id) {
          e.stopPropagation()
          drop(id)
        }
      }}
      onDoubleClick={() => job.state === 'completed' && void api.reveal(job.spec.target)}
      onContextMenu={(e) => openMenu(e, menu())}
    >
      <input
        type="checkbox"
        aria-label={`${name} auswählen`}
        checked={picked}
        onChange={(e) => onPick((e.nativeEvent as MouseEvent).shiftKey)}
        onDoubleClick={(e) => e.stopPropagation()}
      />
      <div className="job-main">
        <div className="job-title" title={job.spec.target}>
          {name}
        </div>
        <div className="bar" aria-label="Fortschritt">
          <div className="fill" style={{ width: `${pct ?? (busy ? 100 : 0)}%` }} data-indeterminate={pct == null && busy} />
        </div>
        <div className="job-sub">
          <span className={`state ${job.state}`}>{stateLabel[job.state]}</span>
          {job.state === 'failed' && <span className="err">{errorText(job.error)}</span>}
          {waiting && releaseText(job) && <span className="retry">{releaseText(job)}</span>}
          {waiting && !releaseText(job) && job.lastError && <span className="retry">{retryText(job)}</span>}
          {job.state === 'running' && (
            <>
              {pct != null && <span>{pct.toLocaleString('de-DE')} %</span>}
              <span>
                {bytes(p.downloaded)}
                {p.total ? ` / ${bytes(p.total)}` : ''}
              </span>
              {p.bytesPerSec > 0 && <span>{bytes(p.bytesPerSec)}/s</span>}
              {jobEta(job) != null && <span>noch {eta(jobEta(job))}</span>}
            </>
          )}
          {job.state === 'converting' && (
            <>
              {pct != null && <span>{pct.toLocaleString('de-DE')} %</span>}
              {p.downloaded > 0 && <span>bisher {bytes(p.downloaded)}</span>}
            </>
          )}
          {job.attempts > 0 && job.state !== 'completed' && <span>Versuch {job.attempts + 1}</span>}
          {job.state === 'completed' && (
            <span>{job.originalSize && job.spec.convert ? sizeChange(job.originalSize, p.downloaded) : bytes(p.downloaded)}</span>
          )}
          <span className="muted">
            {versionLabel(job.spec.variant)} · {resolution(job.spec.variant.quality, job.spec.variant.height)}
          </span>
        </div>
      </div>
      <div className="job-actions">
        {canPause.includes(job.state) && (
          <button className="icon" title="Pausieren" aria-label="Pausieren" onClick={() => act([job.id], 'pause')}><Icon name="pause" /></button>
        )}
        {(job.state === 'paused' || job.state === 'failed' || job.state === 'cancelled' || (waiting && job.retryAt != null)) && (
          <button className="icon" title={job.state === 'paused' ? 'Fortsetzen' : 'Jetzt erneut versuchen'} onClick={() => act([job.id], 'resume')}>
            <Icon name={job.state === 'paused' ? 'play' : 'retry'} />
          </button>
        )}
        {job.state === 'completed' && (
          <button className="icon" title="Im Ordner zeigen" aria-label="Im Ordner zeigen" onClick={() => void api.reveal(job.spec.target)}><Icon name="folder" /></button>
        )}
        {job.state !== 'completed' && job.state !== 'cancelled' && (
          <button className="icon" title={job.state === 'converting' || job.state === 'waitingConvert' ? 'Nicht umcodieren, Original behalten' : 'Abbrechen'} onClick={() => act([job.id], 'cancel')}><Icon name="close" /></button>
        )}
        <button className="icon" title="Aus Liste entfernen" aria-label="Aus Liste entfernen" onClick={onRemove}><Icon name="trash" /></button>
      </div>
    </div>
  )
}

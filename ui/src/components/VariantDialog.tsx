import { listen } from '@tauri-apps/api/event'
import { useEffect, useState } from 'react'
import { api, type CommonOption, type FolderChoice, type MethodId, type MethodInfo, type ProbeProgress, type VariantOverview } from '../api'
import { bytes, episodeTag, formatLabel, kindLabel, qualityLabel, resolution, variantFilterText, versionLabel } from '../format'
import { effectivePicks, filterChoices, noMatrixFilter, visibleColumns, type MatrixFilter, type Picks } from '../state/matrix'
import { defaultMethod, methodHint, methodName } from '../state/convert'
import { usePick, useStore } from '../state/store'
import { FolderChecks } from './FolderChecks'
import { HelpButton } from './HelpDialog'
import { Icon } from './Icon'
import { Modal } from './Modal'

let requestId = 0

/** Auswahl der Version vor dem Einreihen: gemeinsam für alle oder je Datei. */
export function VariantDialog() {
  const choosing = useStore((s) => s.choosing)
  return choosing?.length ? <VariantForm key={choosing.join('|')} itemIds={choosing} /> : null
}

function VariantForm({ itemIds }: { itemIds: string[] }) {
  const { filter, results, ffmpegFound, settings, setChoosing, enqueueVariants } = usePick('filter', 'results', 'ffmpegFound', 'settings', 'setChoosing', 'enqueueVariants')
  const [progress, setProgress] = useState<ProbeProgress | null>(null)
  const [overview, setOverview] = useState<VariantOverview | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [picks, setPicks] = useState<Picks>({})
  const [matrixFilter, setMatrixFilter] = useState<MatrixFilter>(noMatrixFilter)
  const [saving, setSaving] = useState(false)
  const [convert, setConvert] = useState(false)
  const [method, setMethod] = useState<MethodId | null>(null)
  const [folders, setFolders] = useState<FolderChoice>(settings?.folders ?? { subfolders: true, perFile: false })

  // Der Filter kann sich bei offenem Fenster nicht ändern; geprüft wird genau einmal.
  useEffect(() => {
    const request = ++requestId
    let alive = true
    const unlisten = listen<ProbeProgress>('probe', (e) => {
      if (alive && e.payload.request === request) setProgress(e.payload)
    })
    api
      .checkVariants(itemIds, filter, request)
      .then((o) => {
        if (alive) setOverview(o)
      })
      .catch((e) => alive && setError(String(e)))
    return () => {
      alive = false
      void unlisten.then((stop) => stop())
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const close = () => setChoosing(null)

  const add = async (choices: CommonOption['choices']) => {
    setSaving(true)
    if (await enqueueVariants(choices, convert ? method : null, folders)) close()
    else setSaving(false)
  }

  const n = itemIds.length
  const filterText = variantFilterText(filter)
  const current = overview ? effectivePicks(overview, picks, matrixFilter) : {}
  const chosen = Object.entries(current).flatMap(([itemId, variantId]) => (variantId ? [{ itemId, variantId }] : []))
  const needsFfmpeg = !ffmpegFound && overview?.columns.some((c) => c.format !== 'mp4')

  return (
    <Modal label="Zur Downloadliste" wide onClose={close}>
        <h2>
          Zur Downloadliste
          <HelpButton topic="versions" />
        </h2>
        {filterText && <p className="hint">Filter links angewendet: {filterText}</p>}
        {error && <p className="err">{error}</p>}
        {!overview && !error && (
          <div className="checking">
            <span>Verfügbare Versionen werden geprüft{progress ? ` (${progress.done} von ${progress.total})` : ''} …</span>
            <progress value={progress?.done} max={progress?.total} />
          </div>
        )}
        {overview && (
          <>
            {overview.columns.length > 0 && <FolderOptions itemId={itemIds[0]} value={folders} onChange={setFolders} />}
            {overview.columns.length > 0 && (
              <ConvertChoice
                on={convert}
                setOn={setConvert}
                method={method}
                setMethod={setMethod}
                preferred={settings?.convert.method ?? null}
                container={settings?.convert.container ?? 'mkv'}
              />
            )}
            {needsFfmpeg && (
              <p className="hint">
                Diese Versionen brauchen <b>ffmpeg</b>, das nicht gefunden wurde (macOS: <code>brew install ffmpeg</code>).
              </p>
            )}
            {overview.common.length > 0 ? (
              <section className="common">
                <h3>{n === 1 ? 'Verfügbare Versionen' : `Für alle ${n} Dateien verfügbar`}</h3>
                {overview.common.map((o) => (
                  <button key={`${o.format}${o.kind}${o.language}${o.quality}`} disabled={saving} onClick={() => void add(o.choices)}>
                    <span>
                      {versionLabel(o)} · <b>{resolution(o.quality, o.minHeight, o.maxHeight)}</b>
                      {o.uncertain && <span className="muted"> · nicht sicher prüfbar</span>}
                    </span>
                    <span className="muted">{bytes(o.totalSize)}</span>
                    <span className="add"><Icon name="download" /> {n === 1 ? 'Hinzufügen' : 'Alle hinzufügen'}</span>
                  </button>
                ))}
              </section>
            ) : (
              <p>
                {overview.columns.length === 0
                  ? `Keine Version verfügbar${filterText ? ', die zu den Filtern passt' : ''}.`
                  : 'Es gibt keine Version, die für alle Dateien verfügbar ist. Wähle sie unten pro Datei.'}
              </p>
            )}
            {overview.columns.length > 0 && (
              <details className="per-file" open={overview.common.length === 0}>
                <summary>Version pro Datei wählen</summary>
                <MatrixFilterBar columns={overview.columns} value={matrixFilter} onChange={setMatrixFilter} />
                <Matrix
                  overview={{ ...overview, columns: visibleColumns(overview.columns, matrixFilter) }}
                  picks={current}
                  setPicks={(p) => setPicks({ ...picks, ...p })}
                  title={(id) => titleOf(results?.items.find((i) => i.id === id))}
                />
                <button className="primary" disabled={!chosen.length || saving} onClick={() => void add(chosen)}>
                  <Icon name="download" /> Auswahl hinzufügen ({chosen.length} von {n})
                </button>
              </details>
            )}
          </>
        )}
        <footer>
          <button onClick={close}>Abbrechen</button>
        </footer>
    </Modal>
  )
}

function FolderOptions({ itemId, value, onChange }: { itemId: string; value: FolderChoice; onChange: (f: FolderChoice) => void }) {
  const [example, setExample] = useState<string | null>(null)
  useEffect(() => {
    let alive = true
    api.previewTarget(itemId, value).then(
      (p) => alive && setExample(p),
      () => alive && setExample(null),
    )
    return () => {
      alive = false
    }
  }, [itemId, value])

  return (
    <section className="folders">
      <FolderChecks value={value} onChange={onChange} />
      {example && <p className="muted">Beispiel: {example}</p>}
    </section>
  )
}

function ConvertChoice(props: {
  on: boolean
  setOn: (v: boolean) => void
  method: MethodId | null
  setMethod: (m: MethodId) => void
  preferred: MethodId | null
  container: string
}) {
  const { on, setOn, method, setMethod, preferred, container } = props
  const [methods, setMethods] = useState<MethodInfo[] | null>(null)
  useEffect(() => {
    let alive = true
    const done = (list: MethodInfo[]) => {
      if (!alive) return
      setMethods(list)
      const first = defaultMethod(list, preferred)
      if (first) setMethod(first)
    }
    api.encoders().then(done, () => done([]))
    return () => {
      alive = false
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])
  const none = !!methods && !methods.some((m) => m.available)

  return (
    <section className="convert">
      <label className="check">
        <input type="checkbox" checked={on} disabled={!methods || none} onChange={(e) => setOn(e.target.checked)} />
        Nach dem Laden umcodieren
      </label>
      <HelpButton topic="convert" />
      {!methods && <span className="muted">Verfahren werden geprüft …</span>}
      {none && <span className="muted">kein Verfahren verfügbar, siehe Einstellungen</span>}
      {on && method && methods && (
        <>
          <div className="convert-options" role="radiogroup" aria-label="Verfahren">
            {methods.map((m) => (
              <label key={m.id} className={`check ${m.available ? '' : 'muted'}`}>
                <input type="radio" name="method" checked={method === m.id} disabled={!m.available} onChange={() => setMethod(m.id)} />
                <span>
                  {methodName(m.id, methods)}
                  <small>{methodHint(m)}</small>
                </span>
              </label>
            ))}
          </div>
          <span className="muted">
            Ergebnis als {container.toUpperCase()}. Das Original wird danach ersetzt.
          </span>
        </>
      )}
    </section>
  )
}

function titleOf(item: Parameters<typeof itemTitle>[0] | undefined): string {
  return item ? itemTitle(item) : ''
}

function itemTitle(item: { episode: Parameters<typeof episodeTag>[0]; episodeTitle: string | null; title: string }): string {
  return [episodeTag(item.episode), item.episodeTitle ?? item.title].filter(Boolean).join(' ')
}

function MatrixFilterBar(props: { columns: VariantOverview['columns']; value: MatrixFilter; onChange: (f: MatrixFilter) => void }) {
  const { columns, value, onChange } = props
  const choices = filterChoices(columns)
  const group = <K extends keyof MatrixFilter>(key: K, label: (v: MatrixFilter[K][number]) => string) => {
    const options = choices[key] as MatrixFilter[K][number][]
    const active = value[key] as MatrixFilter[K][number][]
    if (!options.length) return null
    return (
      <span className="chips">
        {options.map((v) => (
          <button
            key={v}
            className={`chip ${active.includes(v) ? 'on' : ''}`}
            aria-pressed={active.includes(v)}
            onClick={() => onChange({ ...value, [key]: active.includes(v) ? active.filter((x) => x !== v) : [...active, v] })}
          >
            {label(v)}
          </button>
        ))}
      </span>
    )
  }
  if (!Object.values(choices).some((c) => c.length)) return null
  return (
    <div className="matrix-filter">
      <span className="muted">Nur</span>
      {group('formats', (v) => formatLabel[v])}
      {group('kinds', (v) => kindLabel[v])}
      {group('qualities', (v) => qualityLabel[v])}
    </div>
  )
}

function Matrix(props: { overview: VariantOverview; picks: Picks; setPicks: (p: Picks) => void; title: (itemId: string) => string }) {
  const { overview, picks, setPicks, title } = props
  const { columns, rows } = overview
  const pickColumn = (id: string) =>
    setPicks(Object.fromEntries(rows.filter((r) => r.cells.some((c) => c.variantId === id)).map((r) => [r.itemId, id])))

  return (
    <div className="matrix">
      <table>
        <thead>
          <tr>
            <th>Datei</th>
            <th>
              <button className="link" onClick={() => setPicks(Object.fromEntries(rows.map((r) => [r.itemId, null])))}>
                nicht laden
              </button>
            </th>
            {columns.map((c) => (
              <th key={c.id}>
                <button className="link" title="Überall wählen, wo verfügbar" onClick={() => pickColumn(c.id)}>
                  {versionLabel(c)}
                  <br />
                  <b>{resolution(c.quality, c.height)}</b>
                </button>
                <div className="muted">
                  {c.count} von {rows.length}
                </div>
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr key={r.itemId}>
              <th scope="row" title={title(r.itemId)}>
                {title(r.itemId)}
              </th>
              <td>
                <input type="radio" name={r.itemId} aria-label="nicht laden" checked={!picks[r.itemId]} onChange={() => setPicks({ [r.itemId]: null })} />
              </td>
              {columns.map((c) => {
                const cell = r.cells.find((x) => x.variantId === c.id)
                return (
                  <td key={c.id}>
                    {cell ? (
                      <label title={cell.status === 'unknown' ? 'Verfügbarkeit nicht sicher prüfbar' : undefined}>
                        <input
                          type="radio"
                          name={r.itemId}
                          aria-label={`${versionLabel(c)} ${resolution(c.quality, c.height)}`}
                          checked={picks[r.itemId] === c.id}
                          onChange={() => setPicks({ [r.itemId]: c.id })}
                        />
                        <span className="muted">
                          {bytes(cell.size)}
                          {cell.status === 'unknown' && ' ?'}
                        </span>
                      </label>
                    ) : (
                      <span className="muted">–</span>
                    )}
                  </td>
                )
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

import { useState } from 'react'
import { api, isUrl, type SavedSearch, type Watch } from '../api'
import { ageText } from '../format'
import { HelpButton } from './HelpDialog'
import { Icon } from './Icon'
import { usePick } from '../state/store'

/** Merkliste: Suche samt Sendern und Filtern speichern und wieder ausführen. */
export function SavedSearches() {
  const { saved, watch, saveSearches, runSaved, query, lastQuery, resolvedTitle, providers, filter, results } = usePick('saved', 'watch', 'saveSearches', 'runSaved', 'query', 'lastQuery', 'resolvedTitle', 'providers', 'filter', 'results')
  const [open, setOpen] = useState(false)
  const [editing, setEditing] = useState<{ index: number; name: string } | null>(null)
  // Gemerkt wird, was gerade angezeigt wird, nicht was halb getippt im Suchfeld steht.
  const current = resolvedTitle ? query.trim() : lastQuery
  const canAdd = !!results && !!current && (!resolvedTitle || isUrl(current))

  const add = () => {
    const base = resolvedTitle ?? lastQuery
    let name = base
    for (let n = 2; saved.some((s) => s.name === name); n++) name = `${base} (${n})`
    void saveSearches([...saved, { id: crypto.randomUUID(), name, query: current, providers, filter, watch: 'off' }])
    setEditing({ index: saved.length, name })
  }
  const rename = () => {
    if (!editing) return
    const name = editing.name.trim()
    if (name) void saveSearches(saved.map((s, i) => (i === editing.index ? { ...s, name } : s)))
    setEditing(null)
  }
  const subscribe = (index: number, mode: Watch) =>
    void saveSearches(saved.map((s, i) => (i === index ? { ...s, id: s.id || crypto.randomUUID(), watch: mode } : s)))
  const [checking, setChecking] = useState(false)
  const check = async () => {
    setChecking(true)
    await api.watchCheck().catch(() => {})
    setChecking(false)
  }
  const watching = saved.some((s) => s.watch !== 'off')
  const news = saved.reduce((n, s) => n + (watch[s.id]?.news.length ?? 0), 0)
  const run = (s: SavedSearch) => {
    setOpen(false)
    void runSaved(s)
  }

  return (
    <div className="saved" onKeyDown={(e) => e.key === 'Escape' && setOpen(false)}>
      <button type="button" className="icon" title={news ? `Merkliste, ${news} neu` : 'Merkliste'} aria-label="Merkliste" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Icon name="star" filled={saved.length > 0} />
        {news > 0 && <span className="count">{news}</span>}
      </button>
      {open && (
        <>
          <div className="saved-backdrop" onMouseDown={() => setOpen(false)} />
          <div className="saved-panel" role="dialog" aria-label="Merkliste">
            <div className="saved-top">
              <button type="button" className="primary" disabled={!canAdd} onClick={add}>
                Aktuelle Suche merken
              </button>
              <span className="spacer" />
              <HelpButton topic="watch" onOpen={() => setOpen(false)} />
            </div>
            {!saved.length && <p className="hint">Noch nichts gemerkt. Gespeichert werden Suchbegriff oder Adresse, Sender und Filter.</p>}
            <ul>
              {saved.map((s, i) => (
                <li key={i}>
                  <div className="entry">
                  {editing?.index === i ? (
                    <input
                      autoFocus
                      aria-label="Name"
                      value={editing.name}
                      onFocus={(e) => e.target.select()}
                      onChange={(e) => setEditing({ index: i, name: e.target.value })}
                      onBlur={rename}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') {
                          e.preventDefault()
                          rename()
                        } else if (e.key === 'Escape') {
                          e.stopPropagation()
                          setEditing(null)
                        }
                      }}
                    />
                  ) : (
                    <button type="button" className="link name" title={s.query} onClick={() => run(s)}>
                      {s.name}
                    </button>
                  )}
                  {!!watch[s.id]?.news.length && (
                    <span className="count" title={watch[s.id].news.join('\n')}>
                      {watch[s.id].news.length} neu
                    </span>
                  )}
                  <button type="button" className="icon" title="Umbenennen" onClick={() => setEditing({ index: i, name: s.name })}>
                    <Icon name="edit" />
                  </button>
                  <button type="button" className="icon" title="Löschen" onClick={() => void saveSearches(saved.filter((_, k) => k !== i))}>
                    <Icon name="trash" />
                  </button>
                  </div>
                  <div className="entry">
                    <select aria-label={`Neue Folgen: ${s.name}`} value={s.watch} onChange={(e) => subscribe(i, e.target.value as Watch)}>
                      <option value="off">nicht abonniert</option>
                      <option value="notify">neue Folgen melden</option>
                      <option value="enqueue">neue Folgen laden</option>
                    </select>
                    {s.watch !== 'off' && <WatchNote id={s.id} />}
                  </div>
                </li>
              ))}
            </ul>
            {watching && (
              <div className="entry">
                <p className="hint">Geprüft wird alle 6 Stunden, solange das Programm läuft. Als neu gilt, was nach dem Abonnieren dazukommt. Am zuverlässigsten ist die Adresse der Serie.</p>
                <button type="button" disabled={checking} onClick={() => void check()}>
                  {checking ? 'Prüft …' : 'Jetzt prüfen'}
                </button>
              </div>
            )}
          </div>
        </>
      )}
    </div>
  )
}

/** Wann ein Abo zuletzt geprüft wurde, oder was dabei schiefging. */
function WatchNote({ id }: { id: string }) {
  const status = usePick('watch').watch[id]
  if (!status?.checkedAt) return <small className="muted">wird gleich geprüft</small>
  // Beim Öffnen der Liste genau genug; sie zählt nicht mit.
  // oxlint-disable-next-line react/purity
  const age = ageText(Date.now() - status.checkedAt)
  return status.error ? (
    <small className="error-text" title={status.error}>
      Fehler {age}: {status.error}
    </small>
  ) : (
    <small className="muted">geprüft {age}</small>
  )
}

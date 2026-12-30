import { openUrl } from '@tauri-apps/plugin-opener'
import { useEffect, useMemo, useRef, useState } from 'react'
import { chapterOf, chapters, HELP, inline, search, type Block } from '../help'
import { usePick, useStore } from '../state/store'
import { Icon, paths, type IconName } from './Icon'
import { Modal } from './Modal'

/** Kleines „?“, das die Anleitung am passenden Abschnitt öffnet. */
export function HelpButton({ topic, onOpen }: { topic: keyof typeof HELP; onOpen?: () => void }) {
  const { setHelp } = usePick('setHelp')
  return (
    <button
      type="button"
      className="help"
      title="In der Anleitung nachlesen"
      aria-label="In der Anleitung nachlesen"
      onClick={(e) => {
        e.preventDefault()
        onOpen?.()
        setHelp(HELP[topic])
      }}
    >
      ?
    </button>
  )
}

export function HelpDialog() {
  const help = useStore((s) => s.help)
  return help === null ? null : <Help key={help} start={help} />
}

function Help({ start }: { start: string }) {
  const { setHelp } = usePick('setHelp')
  /** Besuchte Stellen, die aktuelle zuletzt. */
  const [trail, setTrail] = useState([start])
  const [query, setQuery] = useState('')
  const at = trail.at(-1)!
  const chapter = chapterOf(at)
  const hits = useMemo(() => search(query), [query])
  const page = useRef<HTMLDivElement>(null)
  const close = () => setHelp(null)
  const go = (id: string) => {
    setQuery('')
    setTrail((t) => (t.at(-1) === id ? t : [...t, id]))
  }

  useEffect(() => {
    if (query || !page.current) return
    const target = [...page.current.querySelectorAll('h3')].find((h) => h.id === `hilfe-${at}`)
    if (target) target.scrollIntoView({ block: 'start' })
    else page.current.scrollTop = 0
  }, [at, query])

  return (
    <Modal label="Anleitung" wide onClose={close}>
      <div className="help-head">
        <h2>Anleitung</h2>
        <span className="spacer" />
        <input type="search" autoFocus placeholder="In der Anleitung suchen" aria-label="In der Anleitung suchen" value={query} onChange={(e) => setQuery(e.target.value)} />
      </div>
      <div className="help-body">
        <nav aria-label="Inhalt">
          {chapters.map((c) => (
            <button key={c.id} className={!query && c === chapter ? 'on' : ''} aria-current={!query && c === chapter ? 'page' : undefined} onClick={() => go(c.id)}>
              {c.title}
            </button>
          ))}
        </nav>
        <div className="help-page" ref={page} tabIndex={0} aria-label={query ? 'Suchergebnisse' : chapter.title}>
          {query.trim() ? (
            hits.length ? (
              hits.map((h) => (
                <button key={h.id} className="help-hit" onClick={() => go(h.id)}>
                  <b>{h.title}</b>
                  {h.chapter !== h.title && <span className="muted"> · {h.chapter}</span>}
                  <small className="muted">{h.excerpt}</small>
                </button>
              ))
            ) : (
              <p className="muted">Nichts gefunden. Versuche ein anderes oder kürzeres Wort.</p>
            )
          ) : (
            <>
              <h2>{chapter.title}</h2>
              {chapter.blocks.map((b, i) => (
                <BlockView key={i} block={b} go={go} />
              ))}
            </>
          )}
        </div>
      </div>
      <footer>
        <button disabled={trail.length < 2} onClick={() => setTrail(trail.slice(0, -1))}>
          Zurück
        </button>
        <span className="spacer" />
        <button onClick={close}>Schließen</button>
      </footer>
    </Modal>
  )
}

function BlockView({ block: b, go }: { block: Block; go: (id: string) => void }) {
  const text = (t: string) => <Text text={t} go={go} />
  switch (b.kind) {
    case 'heading':
      return <h3 id={`hilfe-${b.id}`}>{b.text}</h3>
    case 'note':
      return <p className="help-note">{text(b.text)}</p>
    case 'text':
      return <p>{text(b.text)}</p>
    case 'list': {
      const items = b.items.map((t, i) => <li key={i}>{text(t)}</li>)
      return b.ordered ? <ol>{items}</ol> : <ul>{items}</ul>
    }
    case 'table':
      return (
        <table className="container-help">
          <thead>
            <tr>
              {b.head.map((c, i) => (
                <th key={i}>{text(c)}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {b.rows.map((r, i) => (
              <tr key={i}>
                {r.map((c, k) => (
                  <td key={k}>{text(c)}</td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      )
  }
}

function Text({ text, go }: { text: string; go: (id: string) => void }) {
  return inline(text).map((p, i) => {
    switch (p.kind) {
      case 'bold':
        return <b key={i}>{p.text}</b>
      case 'code':
        return <code key={i}>{p.text}</code>
      case 'icon':
        return p.name in paths ? (
          <span key={i} className="help-icon" role="img" aria-label={p.text} title={p.text}>
            <Icon name={p.name as IconName} />
          </span>
        ) : (
          p.text
        )
      case 'link':
        return (
          <button key={i} type="button" className="link" onClick={() => (p.href.startsWith('#') ? go(p.href.slice(1)) : void openUrl(p.href))}>
            {p.text}
          </button>
        )
      default:
        return p.text
    }
  })
}

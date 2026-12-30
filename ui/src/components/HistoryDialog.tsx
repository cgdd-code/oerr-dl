import { useEffect, useState } from 'react'
import { api, type HistoryRow, type HistoryView } from '../api'
import { dateTime } from '../format'
import { usePick, useStore } from '../state/store'
import { Icon } from './Icon'
import { Modal } from './Modal'

export function HistoryDialog() {
  const open = useStore((s) => s.historyOpen)
  return open ? <History /> : null
}

/** Alles, was fertig geladen wurde, neueste zuerst. */
function History() {
  const { setHistoryOpen, loadAgain, refresh, toast } = usePick('setHistoryOpen', 'loadAgain', 'refresh', 'toast')
  const [text, setText] = useState('')
  const [view, setView] = useState<HistoryView | null>(null)
  const close = () => setHistoryOpen(false)

  useEffect(() => {
    let alive = true
    const timer = setTimeout(
      () =>
        api
          .history(text)
          .then((v) => alive && setView(v))
          .catch((e) => alive && toast(String(e), 'error')),
      text ? 150 : 0,
    )
    return () => {
      alive = false
      clearTimeout(timer)
    }
  }, [text, toast])

  const forget = async (row: HistoryRow) => {
    try {
      await api.forgetDownload(row.itemId)
      setView((v) => v && { rows: v.rows.filter((r) => r.itemId !== row.itemId), total: v.total - 1 })
      void refresh()
    } catch (e) {
      toast(String(e), 'error')
    }
  }

  return (
    <Modal label="Verlauf" wide onClose={close}>
      <h2>Verlauf</h2>
      <input type="search" autoFocus placeholder="Titel, Sendung, Sender oder Dateiname" aria-label="Verlauf durchsuchen" value={text} onChange={(e) => setText(e.target.value)} />
      <div className="history">
        {!view ? (
          <p className="muted">Lädt …</p>
        ) : !view.rows.length ? (
          <p className="muted">{text ? 'Nichts gefunden.' : 'Noch nichts geladen.'}</p>
        ) : (
          <ul>
            {view.rows.map((r) => (
              <li key={r.itemId}>
                <div className="what">
                  <span title={r.title}>{r.title}</span>
                  <small className="muted" title={r.file}>
                    {[dateTime(r.finishedAt), r.sender, r.topic !== r.title && r.topic].filter(Boolean).join(' · ')}
                    {r.missing && ' · Datei verschoben oder gelöscht'}
                  </small>
                </div>
                <button className="icon" title="Im Ordner zeigen" aria-label="Im Ordner zeigen" disabled={r.missing} onClick={() => void api.reveal(r.file).catch((e) => toast(String(e), 'error'))}>
                  <Icon name="folder" />
                </button>
                <button
                  className="icon"
                  title={r.pageUrl ? 'Erneut laden …' : 'Sendung suchen, um sie erneut zu laden'}
                  aria-label="Erneut laden"
                  onClick={() => {
                    close()
                    void loadAgain(r)
                  }}
                >
                  <Icon name="retry" />
                </button>
                <button className="icon" title="Vermerk entfernen (die Datei bleibt)" aria-label="Vermerk entfernen" onClick={() => void forget(r)}>
                  <Icon name="close" />
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>
      <footer>
        {view && (
          <span className="muted">
            {view.rows.length < view.total ? `Die neuesten ${view.rows.length} von ${view.total}; ältere über die Suche` : `${view.total} ${view.total === 1 ? 'Eintrag' : 'Einträge'}`}
          </span>
        )}
        <span className="spacer" />
        <button onClick={close}>Schließen</button>
      </footer>
    </Modal>
  )
}

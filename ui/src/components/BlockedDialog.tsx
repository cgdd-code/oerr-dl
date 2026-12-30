import { useState } from 'react'
import { blockedText } from '../format'
import { usePick } from '../state/store'
import { Modal } from './Modal'

/** Rückfrage: Gesperrte Sendungen erst zur Freigabezeit laden? */
export function BlockedDialog() {
  const { blocked, answerBlocked } = usePick('blocked', 'answerBlocked')
  const [always, setAlways] = useState(false)
  if (!blocked) return null
  const { items } = blocked
  const one = items.length === 1
  return (
    <Modal label="Gesperrte Sendungen" sticky onClose={() => void answerBlocked(false, false)}>
        <h2>{one ? 'Diese Sendung ist noch gesperrt' : `${items.length} Sendungen sind noch gesperrt`}</h2>
        <p>
          Der Sender gibt sie wegen des Jugendschutzes nur nachts frei. {one ? 'Sie wartet' : 'Sie warten'} dann in der
          Downloadliste, alles andere läuft weiter.
        </p>
        <ul className="blocked-list">
          {items.map((b) => (
            <li key={b.itemId}>
              {b.title} <span className="muted">– {blockedText(b.until, b.age)}</span>
            </li>
          ))}
        </ul>
        <p className="hint">Dafür muss die App zur Freigabezeit laufen und die Downloadliste gestartet sein.</p>
        <label className="check">
          <input type="checkbox" checked={always} onChange={(e) => setAlways(e.target.checked)} />
          Immer so machen
        </label>
        <footer>
          <button onClick={() => void answerBlocked(false, false)}>Nicht hinzufügen</button>
          <button className="primary" autoFocus onClick={() => void answerBlocked(true, always)}>
            Zur Freigabezeit laden
          </button>
        </footer>
    </Modal>
  )
}

import { useEffect, useState } from 'react'
import { ageText, slowdownText } from '../format'
import { providerLabel, usePick } from '../state/store'

/** Erklärt zurückhaltend, dass und warum ein Sender das Laden bremst. */
export function SlowdownNote() {
  const { slowdowns, busy } = usePick('slowdowns', 'busy')
  // Das bloße Langsamerwerden ist nur interessant, solange man darauf wartet.
  const shown = slowdowns.filter((s) => busy || s.waitSecs !== null)
  if (!shown.length) return null
  return (
    <p className="hint slowdown" role="status">
      {shown.map((s) => slowdownText(providerLabel[s.provider], s.waitSecs)).join(' ')}
    </p>
  )
}

/** Zeigt, dass Treffer aus dem Zwischenspeicher kommen, und fragt auf Wunsch neu ab. */
export function CachedNote() {
  const { cached, submit, busy, filter } = usePick('cached', 'submit', 'busy', 'filter')
  const [now, setNow] = useState(Date.now)
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 30_000)
    return () => clearInterval(timer)
  }, [cached])
  if (!cached) return null
  return (
    <p className="hint">
      Stand: {ageText(Math.max(now, cached.at) - cached.at)} ·{' '}
      <button className="link quiet" disabled={busy} onClick={() => void submit(cached.input, filter, true)}>
        neu abfragen
      </button>
    </p>
  )
}

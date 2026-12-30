import { seasonLoadBlocker } from '../state/seasons'
import { usePick } from '../state/store'

/** Lädt alle links gewählten Staffeln vollständig; ausgegraut mit Begründung, wenn das nicht geht. */
export function SeasonLoadButton() {
  const { results, busy, filter, loadSeasons } = usePick('results', 'busy', 'filter', 'loadSeasons')
  if (!results) return null
  const blocker = seasonLoadBlocker(results.seasons, filter.seasons)
  return (
    <span title={blocker ?? `Lädt alle Folgen von Staffel ${results.seasons.missing.join(', ')}`}>
      <button className="link" disabled={busy || blocker != null} onClick={() => void loadSeasons()}>
        Ausgewählte Staffeln laden
      </button>
    </span>
  )
}

/** Bestätigt in der Seitenleiste, welche gewählten Staffeln vollständig sind. */
export function CompleteSeasons() {
  const { results } = usePick('results')
  if (!results?.seasons.complete.length) return null
  return (
    <div className="season-loader">
      {results.seasons.complete.map(([season, n]) => (
        <p key={season} className="hint">
          Staffel {season} vollständig: {n} {n === 1 ? 'Folge' : 'Folgen'}
        </p>
      ))}
    </div>
  )
}

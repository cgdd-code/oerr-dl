import type { ItemView } from '../api'
import { blockedText } from '../format'

/** „geladen“ und, falls die Datei nicht mehr am Speicherort liegt, zusätzlich „verschoben/entfernt“. */
export function DownloadedBadge({ item }: { item: ItemView }) {
  if (!item.downloaded) return null
  return (
    <>
      <span className="badge ok">geladen</span>
      {item.fileMissing && <span className="badge gone">verschoben/entfernt</span>}
    </>
  )
}

/** Jugendschutz- oder Ländersperre. */
export function RestrictionBadge({ item }: { item: ItemView }) {
  const r = item.restriction
  if (r?.kind === 'region') {
    return <span className="badge gone" title="Der Sender gibt diese Sendung an deinem Standort nicht heraus.">Ländersperre</span>
  }
  if (r?.kind !== 'age') return null
  return <span className="badge">{item.blockedUntil ? blockedText(item.blockedUntil, r.age) : `FSK ${r.age}`}</span>
}

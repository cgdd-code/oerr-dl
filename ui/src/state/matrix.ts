// Eingrenzung der Versions-Matrix und die daraus folgende Auswahl je Datei.
import type { Quality, Variant, VariantKind, VariantOverview, VariantRow } from '../api'

/** Leere Liste = keine Einschränkung. */
export interface MatrixFilter {
  formats: Variant['format'][]
  kinds: VariantKind[]
  qualities: Quality[]
}

export const noMatrixFilter: MatrixFilter = { formats: [], kinds: [], qualities: [] }

/** Eigene Wahl je Datei: Versions-ID oder `null` = nicht laden. Ohne Eintrag gilt der Vorschlag. */
export type Picks = Record<string, string | null>

const allows = <T>(list: T[], v: T) => !list.length || list.includes(v)
const unique = <T>(list: T[]) => [...new Set(list)]

export function visibleColumns(columns: VariantOverview['columns'], f: MatrixFilter) {
  return columns.filter((c) => allows(f.formats, c.format) && allows(f.kinds, c.kind) && allows(f.qualities, c.quality))
}

/** Werte, nach denen sich eingrenzen lässt; Gruppen mit nur einem Wert entfallen. */
export function filterChoices(columns: VariantOverview['columns']): MatrixFilter {
  const several = <T>(list: T[]) => (list.length > 1 ? list : [])
  const order: Quality[] = ['uhd', 'fhd', 'hd', 'normal', 'low']
  return {
    formats: several(unique(columns.map((c) => c.format))),
    kinds: several(unique(columns.map((c) => c.kind))),
    qualities: several(order.filter((q) => columns.some((c) => c.quality === q))),
  }
}

/** Geltende Version einer Datei: eigene Wahl, sonst Vorschlag, sonst die beste sichtbare. */
function effective(row: VariantRow, pick: string | null | undefined, visible: VariantOverview['columns']): string | null {
  if (pick === null) return null
  const offered = visible.filter((c) => row.cells.some((cell) => cell.variantId === c.id))
  const wanted = [pick, row.preferred].find((id) => id && offered.some((c) => c.id === id))
  if (wanted) return wanted
  const best = [...offered].sort((a, b) => (b.height ?? 0) - (a.height ?? 0))
  return best[0]?.id ?? null
}

/** Auswahl aller Dateien unter dem aktuellen Matrix-Filter. */
export function effectivePicks(overview: VariantOverview, picks: Picks, f: MatrixFilter): Record<string, string | null> {
  const visible = visibleColumns(overview.columns, f)
  return Object.fromEntries(overview.rows.map((r) => [r.itemId, effective(r, picks[r.itemId], visible)]))
}

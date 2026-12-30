// Serienansicht als flache Liste, damit nur sichtbare Zeilen gezeichnet werden müssen.
import type { ItemView, ResultsView } from '../api'

export type TreeRow =
  | { kind: 'series'; key: string; name: string; sender: string; ids: string[] }
  | { kind: 'season'; key: string; season: number | null; ids: string[] }
  | { kind: 'item'; key: string; item: ItemView }

export function treeRows({ items, groups }: Pick<ResultsView, 'items' | 'groups'>, collapsed: Set<string>): TreeRow[] {
  const byId = new Map(items.map((i) => [i.id, i]))
  const rows: TreeRow[] = []
  for (const g of groups) {
    const key = `${g.sender}|${g.name}`
    rows.push({ kind: 'series', key, name: g.name, sender: g.sender, ids: g.seasons.flatMap((s) => s.itemIds) })
    if (collapsed.has(key)) continue
    for (const s of g.seasons) {
      const seasonKey = `${key}|${s.season}`
      rows.push({ kind: 'season', key: seasonKey, season: s.season, ids: s.itemIds })
      if (collapsed.has(seasonKey)) continue
      for (const id of s.itemIds) {
        const item = byId.get(id)
        if (item) rows.push({ kind: 'item', key: `${seasonKey}|${id}`, item })
      }
    }
  }
  return rows
}

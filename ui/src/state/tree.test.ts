import { expect, test } from 'vitest'
import { results } from '../contract'
import { treeRows } from './tree'

test('Zugeklapptes behält seine Kennungen, zeigt aber keine Zeilen', () => {
  const all = treeRows(results, new Set())
  expect(all.map((r) => r.kind)).toEqual(results.groups.flatMap(() => ['series', 'season', 'item']))
  const closed = treeRows(results, new Set(all.filter((r) => r.kind === 'series').map((r) => r.key)))
  expect(closed).toHaveLength(results.groups.length)
  expect(closed.flatMap((r) => (r.kind === 'series' ? r.ids : []))).toHaveLength(results.items.length)
})

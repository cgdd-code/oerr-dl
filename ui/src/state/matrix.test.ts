import { describe, expect, it } from 'vitest'
import type { VariantColumn, VariantOverview } from '../api'
import { effectivePicks, filterChoices, noMatrixFilter, visibleColumns } from './matrix'

const column = (id: string, patch: Partial<VariantColumn>): VariantColumn => ({
  id,
  format: 'mp4',
  kind: 'normal',
  language: 'deu',
  quality: 'hd',
  height: 720,
  count: 1,
  ...patch,
})
const columns = [
  column('hd', {}),
  column('sd', { quality: 'normal', height: 540 }),
  column('adSd', { kind: 'audioDescription', quality: 'normal', height: 540 }),
  column('adHd', { kind: 'audioDescription' }),
]
const row = (itemId: string, ids: string[]) => ({
  itemId,
  cells: ids.map((variantId) => ({ variantId, size: null, status: 'available' as const })),
  preferred: ids[0],
})
const overview: VariantOverview = {
  common: [],
  columns,
  rows: [row('a', ['hd', 'sd', 'adSd', 'adHd']), row('b', ['hd', 'sd'])],
}
const onlyAd = { ...noMatrixFilter, kinds: ['audioDescription' as const] }

describe('Matrix-Filter', () => {
  it('blendet Spalten aus und bietet nur sinnvolle Gruppen an', () => {
    expect(visibleColumns(columns, onlyAd).map((c) => c.id)).toEqual(['adSd', 'adHd'])
    expect(filterChoices(columns)).toEqual({ formats: [], kinds: ['normal', 'audioDescription'], qualities: ['hd', 'normal'] })
  })
  it('ohne Filter gelten Vorschlag und eigene Wahl', () => {
    expect(effectivePicks(overview, { b: 'sd' }, noMatrixFilter)).toEqual({ a: 'hd', b: 'sd' })
  })
  it('wechselt zur besten sichtbaren Version oder lässt die Datei aus', () => {
    expect(effectivePicks(overview, { b: 'sd' }, onlyAd)).toEqual({ a: 'adHd', b: null })
  })
  it('„nicht laden“ bleibt bestehen', () => {
    expect(effectivePicks(overview, { a: null }, onlyAd).a).toBeNull()
  })
})

import { describe, expect, it } from 'vitest'
import { arrowSelect, clickSelect, groupState, toggleGroup } from './selection'

const order = ['a', 'b', 'c', 'd', 'e']
const none = { meta: false, shift: false }

describe('clickSelect', () => {
  it('Einzelklick ersetzt Auswahl', () => {
    const r = clickSelect(order, new Set(['a', 'b']), 'a', 'c', none)
    expect([...r.selected]).toEqual(['c'])
    expect(r.anchor).toBe('c')
  })
  it('Meta schaltet um', () => {
    const r = clickSelect(order, new Set(['a']), 'a', 'c', { meta: true, shift: false })
    expect([...r.selected].sort()).toEqual(['a', 'c'])
    expect([...clickSelect(order, r.selected, 'c', 'a', { meta: true, shift: false }).selected]).toEqual(['c'])
  })
  it('Shift wählt Bereich in beide Richtungen', () => {
    expect([...clickSelect(order, new Set(['b']), 'b', 'd', { meta: false, shift: true }).selected]).toEqual(['b', 'c', 'd'])
    expect([...clickSelect(order, new Set(['d']), 'd', 'b', { meta: false, shift: true }).selected]).toEqual(['b', 'c', 'd'])
  })
})

describe('mit Zahlen (Downloadliste)', () => {
  it('ID 0 taugt als Anker', () => {
    expect([...clickSelect([0, 1, 2], new Set([0]), 0, 2, { meta: true, shift: true }).selected]).toEqual([0, 1, 2])
  })
})

describe('Gruppen', () => {
  it('Tri-State und Umschalten', () => {
    expect(groupState(['a', 'b'], new Set())).toBe('none')
    expect(groupState(['a', 'b'], new Set(['a']))).toBe('some')
    expect(groupState(['a', 'b'], new Set(['a', 'b', 'c']))).toBe('all')
    expect([...toggleGroup(['a', 'b'], new Set(['a']))].sort()).toEqual(['a', 'b'])
    expect([...toggleGroup(['a', 'b'], new Set(['a', 'b', 'c']))]).toEqual(['c'])
  })
})

describe('arrowSelect', () => {
  const order = ['a', 'b', 'c', 'd']
  const none = { meta: false, shift: false }
  it('geht Zeile für Zeile und bleibt am Rand stehen', () => {
    expect(arrowSelect(order, new Set(), null, null, 1, none)?.cursor).toBe('a')
    expect(arrowSelect(order, new Set(), null, null, -1, none)?.cursor).toBe('d')
    const end = arrowSelect(order, new Set(['d']), 'd', 'd', 1, none)
    expect([end?.cursor, [...(end?.selected ?? [])]]).toEqual(['d', ['d']])
    expect(arrowSelect([], new Set(), null, null, 1, none)).toBeNull()
  })
  it('erweitert mit Shift ab dem Anker und lässt mit ⌘ die Auswahl stehen', () => {
    const grown = arrowSelect(order, new Set(['b']), 'b', 'c', 1, { meta: false, shift: true })
    expect([...grown!.selected]).toEqual(['b', 'c', 'd'])
    const moved = arrowSelect(order, new Set(['b']), 'b', 'b', 1, { meta: true, shift: false })
    expect([moved!.cursor, [...moved!.selected]]).toEqual(['c', ['b']])
  })
})

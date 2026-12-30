import { describe, expect, it } from 'vitest'
import type { SeasonStatus } from '../api'
import { seasonLoadBlocker } from './seasons'

const status = (patch: Partial<SeasonStatus>): SeasonStatus => ({ known: [1, 2, 3], missing: [], complete: [], tooMany: false, ...patch })

describe('seasonLoadBlocker', () => {
  it('erlaubt das Laden, sobald eine gewählte Staffel unvollständig ist', () => {
    expect(seasonLoadBlocker(status({ missing: [1, 2] }), [1, 2])).toBeNull()
    expect(seasonLoadBlocker(status({ missing: [2], complete: [[1, 8]] }), [1, 2])).toBeNull()
  })
  it('nennt sonst den Grund', () => {
    expect(seasonLoadBlocker(status({}), [])).toMatch('Staffeln wählen')
    expect(seasonLoadBlocker(status({ known: [] }), [])).toMatch('keine Staffeln bekannt')
    expect(seasonLoadBlocker(status({ missing: [1], tooMany: true }), [1])).toMatch('eine Serie wählen')
    expect(seasonLoadBlocker(status({ complete: [[1, 8]] }), [1])).toMatch('vollständig')
    expect(seasonLoadBlocker(status({ known: [] }), [4])).toMatch('nicht möglich')
  })
})

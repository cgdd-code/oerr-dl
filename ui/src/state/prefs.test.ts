import { expect, test } from 'vitest'
import { defaultPrefs, readPrefs } from './prefs'

test('Unbrauchbares fällt einzeln auf die Vorgabe zurück', () => {
  expect(readPrefs(null)).toEqual(defaultPrefs())
  expect(readPrefs('kein json')).toEqual(defaultPrefs())
  expect(readPrefs('null')).toEqual(defaultPrefs())
  const p = readPrefs(JSON.stringify({ view: 'tree', providers: ['arte', 'gibtsnicht'], sort: { key: 'farbe' }, sidebar: 9999, queue: 'x', queueOpen: false }))
  expect(p).toEqual({ ...defaultPrefs(), view: 'tree', providers: ['arte'], sidebar: 480, queueOpen: false })
})

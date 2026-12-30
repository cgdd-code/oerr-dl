import { expect, test } from 'vitest'
import type { MethodInfo } from '../api'
import { defaultMethod, methodHint, methodName } from './convert'

const list = (gpu: boolean): MethodInfo[] => [
  { id: 'av1', device: 'Prozessor', available: true, reason: null },
  { id: 'av1Gpu', device: 'Grafikkarte', available: gpu, reason: gpu ? null : 'kein AV1' },
  { id: 'av1Small', device: gpu ? 'Grafikkarte (AMD)' : 'Prozessor', available: true, reason: null },
]

test('Vorauswahl: eigene Wahl, sonst Grafikkarte, sonst Prozessor', () => {
  expect(defaultMethod(list(true), null)).toBe('av1Gpu')
  expect(defaultMethod(list(false), null)).toBe('av1')
  expect(defaultMethod(list(true), 'av1')).toBe('av1')
  expect(defaultMethod(list(false), 'av1Gpu')).toBe('av1')
  expect(defaultMethod(list(true), 'h265')).toBe('av1Gpu')
  expect(defaultMethod([], null)).toBeNull()
})

test('Beschriftung nennt Gerät und Grund', () => {
  expect(list(true).map((m) => methodName(m.id, list(true)))).toEqual(['AV1 – Prozessor (Qualität)', 'AV1 – Grafikkarte (schnell)', 'AV1 – Platzsparer extrem'])
  expect(methodName('av1', [{ id: 'av1', device: 'Prozessor', available: true, reason: null }])).toBe('AV1')
  expect(methodHint(list(false)[1])).toBe('Nicht verfügbar: kein AV1')
  expect(methodHint(list(true)[2])).toContain('Grafikkarte (AMD)')
})

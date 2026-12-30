import { describe, expect, it } from 'vitest'
import { emptyFilter } from './api'
import { ageText, bytes, duration, episodeTag, eta, resolution, retryText, sizeChange, slowdownText, variantFilterText, versionLabel } from './format'

describe('format', () => {
  it('episodeTag', () => {
    const e = (season: number | null, episode: number | null, episodeEnd: number | null = null) => ({
      season, episode, episodeEnd, seasonSource: null, episodeSource: null,
    })
    expect(episodeTag(e(1, 3))).toBe('S01E03')
    expect(episodeTag(e(null, 12))).toBe('E12')
    expect(episodeTag(e(2, 1, 2))).toBe('S02E01-E02')
    expect(episodeTag(e(5, null))).toBe('S05')
    expect(episodeTag(e(null, null))).toBe('')
  })
  it('sizeChange', () => {
    const mb = 1024 * 1024
    expect(sizeChange(200 * mb, 100 * mb)).toBe('200,0 MB → 100,0 MB (−50 %)')
    expect(sizeChange(100 * mb, 110 * mb)).toBe('100,0 MB → 110,0 MB (+10 %)')
  })
  it('retryText', () => {
    const at = new Date(2026, 0, 2, 3, 15).getTime()
    const lastError = { kind: 'http', detail: 503 }
    expect(retryText({ lastError, retryAt: at })).toBe('Server: HTTP 503 – neuer Versuch um 03:15')
    expect(retryText({ lastError, retryAt: null })).toBe('Server: HTTP 503 – neuer Versuch folgt')
    expect(retryText({ lastError: null, retryAt: null })).toBe('')
  })
  it('duration/bytes/eta', () => {
    expect(duration(5400)).toBe('1 h 30 min')
    expect(duration(600)).toBe('10 min')
    expect(bytes(1536)).toBe('2 KB')
    expect(bytes(1024 * 1024 * 1.5)).toBe('1,5 MB')
    expect(eta(30)).toBe('30 s')
    expect(eta(3700)).toBe('1 h 02 min')
  })
})

describe('Versionen', () => {
  it('beschriftet Version und Auflösung', () => {
    expect(versionLabel({ format: 'mp4', kind: 'normal', language: 'deu' })).toBe('MP4 · Normalfassung · deu')
    expect(resolution('hd', 720)).toBe('HD (720p)')
    expect(resolution('fhd', 1072, 1080)).toBe('Full HD (1072–1080p)')
    expect(resolution('hd', null)).toBe('HD')
  })
  it('nennt nur Filter, die Versionen einschränken', () => {
    expect(variantFilterText({ ...emptyFilter(), text: 'x', seasons: [1] })).toBe('')
    expect(variantFilterText({ ...emptyFilter(), maxQuality: 'hd', variantKinds: ['audioDescription'] })).toBe(
      'höchstens HD, nur Audiodeskription',
    )
  })
})

describe('Hinweise beim Laden', () => {
  it('nennt das Alter in Minuten', () => {
    expect(ageText(59_000)).toBe('gerade eben')
    expect(ageText(12.9 * 60_000)).toBe('vor 12 Min.')
  })
  it('unterscheidet Pause und langsameres Laden', () => {
    expect(slowdownText('ZDF', 20)).toContain('20 s')
    expect(slowdownText('ZDF', null)).toContain('langsamer')
  })
})

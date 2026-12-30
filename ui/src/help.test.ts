import { expect, test } from 'vitest'
import source from '../../docs/anleitung.md?raw'
import { paths } from './components/Icon'
import { chapterOf, chapters, HELP, inline, parse, search, slug } from './help'

const files = import.meta.glob<string>('../../docs/symbole/*.svg', { query: '?raw', import: 'default', eager: true })
const ids = chapters.flatMap((c) => [c.id, ...c.blocks.flatMap((b) => (b.kind === 'heading' ? [b.id] : []))])

test('jede Überschrift hat eine eigene Sprungmarke', () => {
  expect(ids.filter((id, i) => ids.indexOf(id) !== i)).toEqual([])
  expect(slug('Fassung & Qualität?')).toBe('fassung--qualität')
})

test('alle Verweise und Sprünge aus der App treffen einen Abschnitt', () => {
  const links = [...source.matchAll(/(?<!!)\[[^\]]+\]\(([^)]+)\)/g)].map((m) => m[1])
  expect(links.length).toBeGreaterThan(40)
  expect(links.filter((l) => !/^https:\/\//.test(l) && !(l[0] === '#' && ids.includes(l.slice(1))))).toEqual([])
  expect(Object.values(HELP).filter((id) => id && !ids.includes(id))).toEqual([])
})

test('Symbole gibt es in der App und als Bild für GitHub', () => {
  const used = [...source.matchAll(/symbole\/(\w+)\.svg/g)].map((m) => m[1])
  for (const name of new Set(used)) {
    expect(files[`../../docs/symbole/${name}.svg`]).toContain(`d="${paths[name as keyof typeof paths]}"`)
  }
  expect(Object.keys(files).length).toBe(new Set(used).size)
})

test('es bleibt kein Markdown unübersetzt stehen', () => {
  const texts = chapters.flatMap((c) =>
    c.blocks.flatMap((b) => {
      if (b.kind === 'heading') return []
      if (b.kind === 'table') {
        expect(b.rows.filter((r) => r.length !== b.head.length)).toEqual([])
        return [b.head, ...b.rows].flat()
      }
      return b.kind === 'list' ? b.items : [b.text]
    }),
  )
  const left = texts.flatMap(inline).filter((p) => p.kind === 'text' && /\*\*|\]\(|`|^#/.test(p.text))
  expect(left).toEqual([])
})

test('liest Listen, Hinweise und Tabellen', () => {
  const [c] = parse('## A b\n\n1. eins\n2. **zwei**\n\n> Hinweis\n\n| x | y |\n|---|---|\n| 1 | 2 |')
  expect(c.blocks).toEqual([
    { kind: 'list', ordered: true, items: ['eins', '**zwei**'] },
    { kind: 'note', text: 'Hinweis' },
    { kind: 'table', head: ['x', 'y'], rows: [['1', '2']] },
  ])
})

test('Windows-Zeilenenden ändern nichts', () => {
  expect(parse(source.replace(/\r?\n/g, '\r\n'))).toEqual(chapters)
  expect(chapters.length).toBeGreaterThan(10)
})

test('die Suche findet Abschnitte, Überschriften zuerst', () => {
  expect(search('av1')[0].title).toBe('AV1')
  expect(search('Zeitfenster')[0].id).toBe('zeitfenster-festlegen')
  expect(search('gibtesnicht')).toEqual([])
  expect(chapterOf('hls').title).toBe('Wörterbuch')
  expect(chapterOf('unbekannt')).toBe(chapters[0])
})

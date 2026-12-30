// Liest die Anleitung (docs/anleitung.md). Unterstützt nur, was dort vorkommt: Überschriften,
// Absätze, Listen, Tabellen, Hinweise (>), Fettes, Code, Links und die Symbole aus docs/symbole.
import source from '../../docs/anleitung.md?raw'

/** Sprungziele aus der Oberfläche; ein Test prüft, dass es sie gibt. */
export const HELP = {
  start: '',
  watch: 'serien-abonnieren',
  schedule: 'zeitfenster-festlegen',
  convert: 'platz-sparen-durch-umcodieren',
  versions: 'welche-version-soll-ich-nehmen',
  queue: 'die-downloadliste',
} as const

export type Inline =
  | { kind: 'text' | 'bold' | 'code'; text: string }
  | { kind: 'link'; text: string; href: string }
  | { kind: 'icon'; text: string; name: string }

export type Block =
  | { kind: 'heading'; text: string; id: string }
  | { kind: 'text' | 'note'; text: string }
  | { kind: 'list'; ordered: boolean; items: string[] }
  | { kind: 'table'; head: string[]; rows: string[][] }

export interface Chapter {
  id: string
  title: string
  blocks: Block[]
}

/** Sprungmarke wie auf GitHub. */
export const slug = (title: string) =>
  title
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s-]/gu, '')
    .replace(/\s/g, '-')

export function inline(text: string): Inline[] {
  const out: Inline[] = []
  const token = /!\[([^\]]*)\]\(symbole\/(\w+)\.svg\)|\[([^\]]+)\]\(([^)]+)\)|\*\*(.+?)\*\*|`([^`]+)`/g
  let at = 0
  for (const m of text.matchAll(token)) {
    if (m.index > at) out.push({ kind: 'text', text: text.slice(at, m.index) })
    if (m[2]) out.push({ kind: 'icon', text: m[1], name: m[2] })
    else if (m[4]) out.push({ kind: 'link', text: m[3], href: m[4] })
    else if (m[5]) out.push({ kind: 'bold', text: m[5] })
    else out.push({ kind: 'code', text: m[6] })
    at = m.index + m[0].length
  }
  if (at < text.length) out.push({ kind: 'text', text: text.slice(at) })
  return out
}

const cells = (line: string) => line.replace(/^\||\|$/g, '').split('|').map((c) => c.trim())

export function parse(markdown: string): Chapter[] {
  const chapters: Chapter[] = []
  // Unter Windows ausgecheckte Dateien haben andere Zeilenenden.
  for (const part of markdown.replaceAll('\r\n', '\n').split(/\n{2,}/)) {
    const lines = part.trim().split('\n')
    const first = lines[0]
    const heading = /^(#{1,3}) (.+)$/.exec(first)
    if (heading) {
      const [, marks, title] = heading
      if (marks.length < 3) chapters.push({ id: slug(title), title, blocks: [] })
      else chapters.at(-1)?.blocks.push({ kind: 'heading', text: title, id: slug(title) })
      continue
    }
    const blocks = chapters.at(-1)?.blocks
    if (!first || !blocks) continue
    const item = /^(-|\d+\.) /
    if (item.test(first)) {
      const items: string[] = []
      for (const l of lines) {
        if (item.test(l)) items.push(l.replace(item, ''))
        else items[items.length - 1] += ` ${l.trim()}`
      }
      blocks.push({ kind: 'list', ordered: first[0] !== '-', items })
    } else if (first.startsWith('|')) {
      blocks.push({ kind: 'table', head: cells(first), rows: lines.slice(2).map(cells) })
    } else if (first.startsWith('>')) {
      blocks.push({ kind: 'note', text: lines.map((l) => l.replace(/^> ?/, '')).join(' ') })
    } else {
      blocks.push({ kind: 'text', text: lines.join(' ') })
    }
  }
  return chapters
}

export const chapters = parse(source)

/** Kapitel, in dem eine Sprungmarke liegt; unbekannte führen an den Anfang. */
export const chapterOf = (id: string): Chapter =>
  chapters.find((c) => c.id === id || c.blocks.some((b) => b.kind === 'heading' && b.id === id)) ?? chapters[0]

const plain = (text: string) =>
  inline(text)
    .map((i) => i.text)
    .join('')

function blockText(b: Block): string {
  if (b.kind === 'list') return b.items.map(plain).join(' ')
  if (b.kind === 'table') return [b.head, ...b.rows].map((r) => r.map(plain).join(' ')).join(' ')
  return plain(b.text)
}

export interface Hit {
  id: string
  chapter: string
  title: string
  /** Textstelle um den ersten Treffer. */
  excerpt: string
}

/** Sucht in Abschnitten: Alle Wörter müssen vorkommen, Treffer in der Überschrift zuerst. */
export function search(query: string, list = chapters): Hit[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean)
  if (!words.length) return []
  const hits: (Hit & { rank: number })[] = []
  for (const c of list) {
    const sections: { id: string; title: string; text: string }[] = [{ id: c.id, title: c.title, text: '' }]
    for (const b of c.blocks) {
      if (b.kind === 'heading') sections.push({ id: b.id, title: b.text, text: '' })
      else sections.at(-1)!.text += `${blockText(b)} `
    }
    for (const s of sections) {
      const title = s.title.toLowerCase()
      const text = s.text.toLowerCase()
      if (!words.every((w) => title.includes(w) || text.includes(w))) continue
      const at = Math.max(0, text.indexOf(words[0]) - 40)
      const from = at ? s.text.indexOf(' ', at) + 1 : 0
      const excerpt = `${from ? '… ' : ''}${s.text.slice(from, from + 140).trim()}${s.text.length > from + 140 ? ' …' : ''}`
      const rank = title === words.join(' ') ? 0 : words.every((w) => title.includes(w)) ? 1 : 2
      hits.push({ id: s.id, chapter: c.title, title: s.title, excerpt, rank })
    }
  }
  return hits.sort((a, b) => a.rank - b.rank)
}

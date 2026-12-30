import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { ItemView, Quality, VariantKind } from '../api'
import { Thumb } from './Thumb'
import { blockedText, date, duration, episodeTag, kindLabel, resolution } from '../format'

const DELAY_MS = 400
const GAP = 14

interface Shown {
  item: ItemView
  x: number
  y: number
}

/** Steuert den Infokasten: `bind(item)` an die Zeile, `card` an <HoverCard>. */
export function useHoverCard() {
  const [shown, setShown] = useState<Shown | null>(null)
  const timer = useRef<number | undefined>(undefined)
  const hide = useCallback(() => {
    window.clearTimeout(timer.current)
    setShown(null)
  }, [])
  useEffect(() => () => window.clearTimeout(timer.current), [])
  const bind = (item: ItemView) => ({
    onMouseEnter: (e: React.MouseEvent) => {
      const { clientX: x, clientY: y } = e
      window.clearTimeout(timer.current)
      timer.current = window.setTimeout(() => setShown({ item, x, y }), DELAY_MS)
    },
    onMouseLeave: hide,
    onMouseDown: hide,
  })
  return { card: { shown }, bind, hide }
}

/** Zusatzinformationen neben dem Mauszeiger; zeigt nur vorhandene Angaben und fängt keine Klicks ab. */
export function HoverCard({ shown }: { shown: Shown | null }) {
  const ref = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const el = ref.current
    if (!el || !shown) return
    const { width, height } = el.getBoundingClientRect()
    const left = Math.min(shown.x + GAP, window.innerWidth - width - 8)
    const below = shown.y + GAP
    const top = below + height > window.innerHeight - 8 ? shown.y - GAP - height : below
    el.style.left = `${Math.max(8, left)}px`
    el.style.top = `${Math.max(8, top)}px`
  }, [shown])
  const versions = useMemo(() => (shown ? versionSummary(shown.item) : []), [shown])
  if (!shown) return null

  const it = shown.item
  const facts = [
    ['Serie / Thema', it.topic],
    ['Folge', episodeTag(it.episode)],
    ['Sender', it.sender],
    ['Auch bei', it.alsoFrom.join(', ')],
    ['Gesendet', date(it.broadcast)],
    ['Dauer', duration(it.durationSecs)],
    ['Verfügbar bis', date(it.availableUntil)],
    ['Jugendschutz', it.restriction?.kind === 'age' ? (it.blockedUntil ? blockedText(it.blockedUntil, it.restriction.age) : `FSK ${it.restriction.age}`) : ''],
    ['Untertitel', [...new Set(it.subtitles.map((s) => s.language))].join(', ')],
    ['Dateiname', it.fileName],
  ].filter(([, value]) => value)

  return (
    <div className="hover-card" ref={ref} role="tooltip">
      <Thumb item={it} />
      <strong>{it.episodeTitle ?? it.title}</strong>
      {it.description && <p>{it.description}</p>}
      <dl>
        {facts.map(([label, value]) => (
          <div key={label}>
            <dt>{label}</dt>
            <dd>{value}</dd>
          </div>
        ))}
        {versions.map(([kind, text]) => (
          <div key={kind}>
            <dt>{kindLabel[kind]}</dt>
            <dd>{text}</dd>
          </div>
        ))}
      </dl>
    </div>
  )
}

/** Je Fassung die Auflösungen laut Sender (ungeprüft), beste zuerst. */
function versionSummary(item: ItemView): [VariantKind, string][] {
  const order: Quality[] = ['uhd', 'fhd', 'hd', 'normal', 'low']
  const byKind = new Map<VariantKind, ItemView['variants']>()
  for (const v of item.variants) byKind.set(v.kind, [...(byKind.get(v.kind) ?? []), v])
  return [...byKind].map(([kind, vs]) => {
    const sorted = [...vs].sort((a, b) => order.indexOf(a.quality) - order.indexOf(b.quality) || (b.height ?? 0) - (a.height ?? 0))
    return [kind, [...new Set(sorted.map((v) => resolution(v.quality, v.height)))].join(', ')]
  })
}

import { useVirtualizer } from '@tanstack/react-virtual'
import { useRef, useState } from 'react'
import type { ItemView } from '../api'
import { date, duration, episodeTag, qualityLabel } from '../format'
import { itemMenu } from '../state/menus'
import { arrowSelect, clickSelect } from '../state/selection'
import { useStore } from '../state/store'
import { openMenu } from './ContextMenu'
import { DownloadedBadge, RestrictionBadge } from './DownloadedBadge'
import { HoverCard, useHoverCard } from './HoverCard'
import { Icon } from './Icon'

export const DRAG_TYPE = 'application/x-oerr-items'

/** Virtuelle Trefferliste mit Mehrfachauswahl, Doppelklick = Details, Ziehen in die Downloadliste. */
export function ResultsList({ onDetails }: { onDetails: (item: ItemView) => void }) {
  const items = useStore((s) => s.results?.items ?? [])
  const selected = useStore((s) => s.selected)
  const setSelected = useStore((s) => s.setSelected)
  const enqueue = useStore((s) => s.enqueue)
  const [anchor, setAnchor] = useState<string | null>(null)
  const hover = useHoverCard()
  const parent = useRef<HTMLDivElement>(null)
  const v = useVirtualizer({
    count: items.length,
    getScrollElement: () => parent.current,
    estimateSize: () => 56,
    overscan: 12,
  })
  const order = items.map((i) => i.id)
  /** Zeile, von der die Pfeiltasten ausgehen. */
  const [cursor, setCursor] = useState<string | null>(null)
  const click = (id: string, mods: { meta: boolean; shift: boolean }) => {
    const r = clickSelect(order, selected, anchor, id, mods)
    setSelected(r.selected)
    setAnchor(r.anchor)
    setCursor(id)
  }

  return (
    <div className="results" ref={parent} tabIndex={0} aria-label="Trefferliste, Pfeiltasten wählen aus" onScroll={hover.hide} onKeyDown={(e) => {
      if ((e.metaKey || e.ctrlKey) && e.key === 'a') {
        e.preventDefault()
        setSelected(new Set(order))
      } else if (e.target !== e.currentTarget) {
        // Tasten auf Knöpfen und Kästchen in der Zeile gehören diesen.
      } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault()
        hover.hide()
        const r = arrowSelect(order, selected, anchor, cursor, e.key === 'ArrowDown' ? 1 : -1, { shift: e.shiftKey, meta: e.metaKey || e.ctrlKey })
        if (!r) return
        setSelected(r.selected)
        setAnchor(r.anchor)
        setCursor(r.cursor)
        v.scrollToIndex(order.indexOf(r.cursor))
      } else if (e.key === ' ' && cursor && order.includes(cursor)) {
        e.preventDefault()
        click(cursor, { meta: true, shift: false })
      } else if (e.key === 'Enter' && selected.size) {
        void enqueue([...selected])
      } else if (e.key === 'Escape') {
        setSelected(new Set())
      }
    }}>
      <HoverCard {...hover.card} />
      <div style={{ height: v.getTotalSize(), position: 'relative' }}>
        {v.getVirtualItems().map((row) => {
          const it = items[row.index]
          const sel = selected.has(it.id)
          return (
            <div
              key={it.id}
              className={`row ${sel ? 'selected' : ''} ${it.id === cursor ? 'cursor' : ''} ${it.downloaded ? 'done' : ''}`}
              style={{ transform: `translateY(${row.start}px)`, height: row.size }}
              {...hover.bind(it)}
              draggable
              onDragStart={(e) => {
                hover.hide()
                const ids = sel ? [...selected] : [it.id]
                e.dataTransfer.setData(DRAG_TYPE, JSON.stringify(ids))
                e.dataTransfer.effectAllowed = 'copy'
              }}
              onClick={(e) => {
                click(it.id, { meta: e.metaKey || e.ctrlKey, shift: e.shiftKey })
              }}
              onDoubleClick={() => onDetails(it)}
              onContextMenu={(e) => {
                hover.hide()
                openMenu(e, itemMenu(it, onDetails))
              }}
            >
              <input
                type="checkbox"
                checked={sel}
                onClick={(e) => e.stopPropagation()}
                onChange={() => click(it.id, { meta: true, shift: false })}
              />
              <span className="tag">{episodeTag(it.episode)}</span>
              <div className="main">
                <div className="title">
                  <span className="text">{it.episodeTitle ?? it.title}</span>
                  <DownloadedBadge item={it} />
                  <RestrictionBadge item={it} />
                  {it.isTrailer && <span className="badge">Trailer</span>}
                </div>
                <div className="sub">
                  <span className="sender">{it.sender}</span>
                  {it.topic && <span>{it.topic}</span>}
                </div>
              </div>
              <span className="meta">{date(it.broadcast)}</span>
              <span className="meta">{duration(it.durationSecs)}</span>
              <span className="meta q">
                {it.bestQuality ? qualityLabel[it.bestQuality] : ''}
                {it.variants.some((x) => x.format === 'hls') && !it.variants.some((x) => x.format === 'mp4') ? ' · HLS' : ''}
                {it.subtitles.length ? ' · UT' : ''}
              </span>
              <button
                className="icon"
                title="Zur Downloadliste" aria-label="Zur Downloadliste"
                onClick={(e) => {
                  e.stopPropagation()
                  void enqueue([it.id])
                }}
              >
                <Icon name="download" />
              </button>
            </div>
          )
        })}
      </div>
    </div>
  )
}

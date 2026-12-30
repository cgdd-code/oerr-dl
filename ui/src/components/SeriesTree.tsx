import { useVirtualizer } from '@tanstack/react-virtual'
import { useMemo, useRef, useState } from 'react'
import type { ItemView } from '../api'
import { duration, episodeTag } from '../format'
import { groupMenu, itemMenu } from '../state/menus'
import { groupState, toggleGroup } from '../state/selection'
import { useStore } from '../state/store'
import { treeRows } from '../state/tree'
import { openMenu } from './ContextMenu'
import { DownloadedBadge, RestrictionBadge } from './DownloadedBadge'
import { HoverCard, useHoverCard } from './HoverCard'
import { Icon } from './Icon'
import { TriCheck } from './TriCheck'

/** Baum Serie → Staffel → Folge mit Tri-State-Checkboxen. Gezeichnet wird nur, was zu sehen ist. */
export function SeriesTree({ onDetails }: { onDetails: (item: ItemView) => void }) {
  const results = useStore((s) => s.results)
  const selected = useStore((s) => s.selected)
  const setSelected = useStore((s) => s.setSelected)
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set())
  const hover = useHoverCard()
  const parent = useRef<HTMLDivElement>(null)
  const rows = useMemo(() => (results ? treeRows(results, collapsed) : []), [results, collapsed])
  const v = useVirtualizer({
    count: rows.length,
    getScrollElement: () => parent.current,
    estimateSize: () => 28,
    getItemKey: (i) => rows[i].key,
    overscan: 20,
  })
  const fold = (key: string) =>
    setCollapsed((c) => {
      const n = new Set(c)
      if (n.has(key)) n.delete(key)
      else n.add(key)
      return n
    })
  const twisty = (key: string) => (
    <button className="twisty" aria-expanded={!collapsed.has(key)} aria-label={collapsed.has(key) ? 'Aufklappen' : 'Zuklappen'} onClick={() => fold(key)}>
      <Icon name={collapsed.has(key) ? 'right' : 'down'} />
    </button>
  )

  return (
    <div className="tree" ref={parent} onScroll={hover.hide}>
      <HoverCard {...hover.card} />
      <div style={{ height: v.getTotalSize(), position: 'relative' }}>
        {v.getVirtualItems().map(({ index, key, start, size }) => {
          const row = rows[index]
          const style = { transform: `translateY(${start}px)`, height: size }
          if (row.kind !== 'item') {
            const { ids } = row
            return (
              <div key={key} style={style} className={`tree-node ${row.kind}`} onContextMenu={(e) => openMenu(e, groupMenu(ids))}>
                {twisty(row.key)}
                <TriCheck state={groupState(ids, selected)} onChange={() => setSelected(toggleGroup(ids, selected))} />
                {row.kind === 'series' ? <strong>{row.name}</strong> : <span>{row.season != null ? `Staffel ${row.season}` : 'Ohne Staffel'}</span>}
                <span className="muted">
                  {row.kind === 'series' ? `${row.sender} · ${ids.length} ${ids.length === 1 ? 'Sendung' : 'Sendungen'}` : ids.length}
                </span>
              </div>
            )
          }
          const it = row.item
          return (
            <div
              key={key}
              style={style}
              className={`tree-node leaf ${it.downloaded ? 'done' : ''}`}
              {...hover.bind(it)}
              onDoubleClick={() => onDetails(it)}
              onContextMenu={(e) => {
                hover.hide()
                openMenu(e, itemMenu(it, onDetails))
              }}
            >
              <TriCheck state={selected.has(it.id) ? 'all' : 'none'} onChange={() => setSelected(toggleGroup([it.id], selected))} />
              <span className="tag">{episodeTag(it.episode)}</span>
              <span className="title">
                <span className="text">{it.episodeTitle ?? it.title}</span>
                <DownloadedBadge item={it} />
                <RestrictionBadge item={it} />
              </span>
              <span className="muted">{duration(it.durationSecs)}</span>
            </div>
          )
        })}
      </div>
    </div>
  )
}

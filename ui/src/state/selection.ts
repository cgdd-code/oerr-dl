// Mausauswahl wie im Finder: Klick, ⌘/Strg-Klick (umschalten), Shift-Klick (Bereich).

export interface ClickMods {
  meta: boolean
  shift: boolean
}

export function clickSelect<T>(
  order: T[],
  current: Set<T>,
  anchor: T | null,
  id: T,
  mods: ClickMods,
): { selected: Set<T>; anchor: T } {
  if (mods.shift && anchor != null && order.includes(anchor)) {
    const a = order.indexOf(anchor)
    const b = order.indexOf(id)
    const [from, to] = a <= b ? [a, b] : [b, a]
    const range = order.slice(from, to + 1)
    const base = mods.meta ? new Set(current) : new Set<T>()
    for (const r of range) base.add(r)
    return { selected: base, anchor }
  }
  if (mods.meta) {
    const next = new Set(current)
    if (next.has(id)) next.delete(id)
    else next.add(id)
    return { selected: next, anchor: id }
  }
  return { selected: new Set([id]), anchor: id }
}

/** Zustand einer Gruppen-Checkbox (alle / einige / keine ausgewählt). */
export function groupState<T>(ids: T[], selected: Set<T>): 'all' | 'some' | 'none' {
  const n = ids.filter((i) => selected.has(i)).length
  return n === 0 ? 'none' : n === ids.length ? 'all' : 'some'
}

export function toggleGroup<T>(ids: T[], selected: Set<T>): Set<T> {
  const next = new Set(selected)
  if (groupState(ids, selected) === 'all') ids.forEach((i) => next.delete(i))
  else ids.forEach((i) => next.add(i))
  return next
}

/** Pfeiltasten: Auswahl folgt der Zeile, mit Shift wächst sie, mit ⌘/Strg wandert nur die Zeile. */
export function arrowSelect<T>(
  order: T[],
  current: Set<T>,
  anchor: T | null,
  cursor: T | null,
  step: 1 | -1,
  mods: ClickMods,
): { selected: Set<T>; anchor: T; cursor: T } | null {
  if (!order.length) return null
  const at = cursor == null ? -1 : order.indexOf(cursor)
  const next = at < 0 ? (step > 0 ? 0 : order.length - 1) : Math.min(order.length - 1, Math.max(0, at + step))
  const id = order[next]
  if (mods.meta && !mods.shift) return { selected: current, anchor: anchor ?? id, cursor: id }
  return { ...clickSelect(order, current, anchor ?? cursor, id, { meta: false, shift: mods.shift }), cursor: id }
}

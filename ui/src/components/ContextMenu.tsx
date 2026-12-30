import { useEffect, useLayoutEffect, useRef } from 'react'
import { useStore } from '../state/store'

export interface MenuItem {
  label: string
  action: () => void
  disabled?: boolean
}

/** `null` ergibt eine Trennlinie. */
export type Menu = (MenuItem | null)[]

/** Öffnet ein Menü an der Mausposition. */
export function openMenu(e: React.MouseEvent, items: Menu) {
  e.preventDefault()
  e.stopPropagation()
  useStore.getState().setMenu({ x: e.clientX, y: e.clientY, items })
}

/** Das eine offene Kontextmenü. */
export function ContextMenu() {
  const menu = useStore((s) => s.menu)
  const setMenu = useStore((s) => s.setMenu)
  const ref = useRef<HTMLDivElement>(null)

  useLayoutEffect(() => {
    const el = ref.current
    if (!el || !menu) return
    const { width, height } = el.getBoundingClientRect()
    el.style.left = `${Math.max(4, Math.min(menu.x, window.innerWidth - width - 4))}px`
    el.style.top = `${Math.max(4, Math.min(menu.y, window.innerHeight - height - 4))}px`
    el.querySelector<HTMLButtonElement>('button:enabled')?.focus()
  }, [menu])

  useEffect(() => {
    if (!menu) return
    const close = () => setMenu(null)
    const outside = (e: Event) => {
      if (!ref.current?.contains(e.target as Node)) close()
    }
    window.addEventListener('mousedown', outside, true)
    window.addEventListener('wheel', outside, true)
    window.addEventListener('blur', close)
    window.addEventListener('resize', close)
    return () => {
      window.removeEventListener('mousedown', outside, true)
      window.removeEventListener('wheel', outside, true)
      window.removeEventListener('blur', close)
      window.removeEventListener('resize', close)
    }
  }, [menu, setMenu])

  if (!menu) return null
  const move = (step: number) => {
    const all = [...(ref.current?.querySelectorAll<HTMLButtonElement>('button:enabled') ?? [])]
    const i = all.indexOf(document.activeElement as HTMLButtonElement)
    all[(i + step + all.length) % all.length]?.focus()
  }
  return (
    <div
      ref={ref}
      className="context-menu"
      role="menu"
      onContextMenu={(e) => e.preventDefault()}
      onKeyDown={(e) => {
        if (e.key === 'Escape' || e.key === 'Tab') setMenu(null)
        else if (e.key === 'ArrowDown') move(1)
        else if (e.key === 'ArrowUp') move(-1)
        else return
        e.preventDefault()
      }}
    >
      {menu.items.map((m, i) =>
        m ? (
          <button
            key={i}
            role="menuitem"
            disabled={m.disabled}
            onClick={() => {
              setMenu(null)
              m.action()
            }}
          >
            {m.label}
          </button>
        ) : (
          <hr key={i} />
        ),
      )}
    </div>
  )
}

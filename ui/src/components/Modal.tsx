import { useEffect, useRef, type ReactNode } from 'react'

const FOCUSABLE = 'button:enabled, input:enabled, select:enabled, textarea:enabled, summary, a[href], [tabindex="0"]'

/** Offene Fenster, das oberste zuletzt. Nur dieses reagiert auf Tasten. */
const open: symbol[] = []

/** Fenster über der App: Esc und ein Klick daneben schließen es, Tab bleibt darin. */
export function Modal(props: {
  label: string
  onClose: () => void
  wide?: boolean
  /** Ein Klick daneben schließt nicht. */
  sticky?: boolean
  children: ReactNode
}) {
  const { label, onClose, wide, sticky, children } = props
  const box = useRef<HTMLDivElement>(null)
  const close = useRef(onClose)
  useEffect(() => {
    close.current = onClose
  })

  useEffect(() => {
    const me = Symbol(label)
    open.push(me)
    const before = document.activeElement as HTMLElement | null
    if (!box.current?.contains(before)) box.current?.focus()
    const onKey = (e: KeyboardEvent) => {
      // Andere Eingaben im Fenster (Kontextmenü, Umbenennen) dürfen Esc für sich behalten.
      if (open.at(-1) !== me || e.defaultPrevented) return
      if (e.key === 'Escape') {
        e.preventDefault()
        close.current()
      } else if (e.key === 'Tab' && box.current) {
        const all = [...box.current.querySelectorAll<HTMLElement>(FOCUSABLE)]
        const active = document.activeElement
        const edge = e.shiftKey ? all[0] : all.at(-1)
        const outside = !box.current.contains(active) || active === box.current
        if (all.length && (active === edge || outside)) {
          e.preventDefault()
          ;(e.shiftKey ? all.at(-1) : all[0])?.focus()
        }
      }
    }
    window.addEventListener('keydown', onKey)
    return () => {
      open.splice(open.indexOf(me), 1)
      window.removeEventListener('keydown', onKey)
      before?.focus()
    }
  }, [label])

  return (
    <div className="modal-backdrop" onMouseDown={(e) => !sticky && e.target === e.currentTarget && onClose()}>
      <div className={`modal ${wide ? 'wide' : ''}`} role="dialog" aria-modal="true" aria-label={label} tabIndex={-1} ref={box}>
        {children}
      </div>
    </div>
  )
}

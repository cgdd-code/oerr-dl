import { useRef } from 'react'

/** Trennlinie zum Ziehen; Pfeiltasten gehen auch. `grow` gibt an, in welche Richtung der Bereich wächst. */
export function Splitter(props: {
  label: string
  axis: 'x' | 'y'
  value: number
  grow: 1 | -1
  limits: { min: number; max: number }
  onChange: (value: number) => void
}) {
  const { label, axis, value, grow, limits, onChange } = props
  const start = useRef<{ at: number; value: number } | null>(null)
  const at = (e: React.PointerEvent) => (axis === 'x' ? e.clientX : e.clientY)
  return (
    <div
      className={`splitter ${axis}`}
      role="separator"
      aria-label={label}
      aria-orientation={axis === 'x' ? 'vertical' : 'horizontal'}
      aria-valuenow={value}
      aria-valuemin={limits.min}
      aria-valuemax={limits.max}
      tabIndex={0}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId)
        start.current = { at: at(e), value }
      }}
      onPointerMove={(e) => {
        if (start.current) onChange(start.current.value + (at(e) - start.current.at) * grow)
      }}
      onPointerUp={() => (start.current = null)}
      onPointerCancel={() => (start.current = null)}
      onKeyDown={(e) => {
        const step = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[e.key]
        if (!step) return
        e.preventDefault()
        onChange(value + step * grow * 20)
      }}
    />
  )
}

import { useEffect, useRef } from 'react'

/** Checkbox mit drittem Zustand für „teilweise ausgewählt“. */
export function TriCheck({ state, onChange, label }: { state: 'all' | 'some' | 'none'; onChange: () => void; label?: string }) {
  const ref = useRef<HTMLInputElement>(null)
  useEffect(() => {
    if (ref.current) ref.current.indeterminate = state === 'some'
  }, [state])
  return <input ref={ref} type="checkbox" aria-label={label} title={label} checked={state === 'all'} onChange={onChange} />
}

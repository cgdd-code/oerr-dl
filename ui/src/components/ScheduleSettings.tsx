import type { Schedule } from '../api'
import { pad } from '../format'
import { HelpButton } from './HelpDialog'

const NIGHT: Schedule = { from: 22 * 60, to: 6 * 60, outsideRate: null }
const MB = 1048576

const toTime = (minutes: number) => `${pad(Math.floor(minutes / 60))}:${pad(minutes % 60)}`
const toMinutes = (time: string) => {
  const [h, m] = time.split(':').map(Number)
  return h * 60 + m
}

/** Zeitfenster fürs Laden. */
export function ScheduleSettings({ value, onChange }: { value: Schedule | null; onChange: (s: Schedule | null) => void }) {
  const time = (key: 'from' | 'to', label: string) => (
    <input type="time" aria-label={label} required value={toTime(value![key])} onChange={(e) => e.target.value && onChange({ ...value!, [key]: toMinutes(e.target.value) })} />
  )
  return (
    <div className="folders">
      <label className="check">
        <input type="checkbox" checked={!!value} onChange={(e) => onChange(e.target.checked ? NIGHT : null)} />
        Nur zu bestimmten Zeiten laden
        <HelpButton topic="schedule" />
      </label>
      {value && (
        <div className="schedule">
          von {time('from', 'Beginn')} bis {time('to', 'Ende')} Uhr, sonst
          <select
            aria-label="Außerhalb der Zeiten"
            value={value.outsideRate == null ? 'pause' : 'slow'}
            onChange={(e) => onChange({ ...value, outsideRate: e.target.value === 'slow' ? MB : null })}
          >
            <option value="pause">gar nicht</option>
            <option value="slow">langsamer</option>
          </select>
          {value.outsideRate != null && (
            <>
              höchstens
              <input
                type="number"
                aria-label="MB/s außerhalb der Zeiten"
                min={0.1}
                step={0.1}
                value={Math.round((value.outsideRate / MB) * 100) / 100}
                onChange={(e) => Number(e.target.value) > 0 && onChange({ ...value, outsideRate: Math.round(Number(e.target.value) * MB) })}
              />
              MB/s
            </>
          )}
        </div>
      )}
      {value && <p className="hint">Umcodiert wird auch außerhalb der Zeiten. Der Rechner bleibt wach, solange noch etwas auf das Laden wartet.</p>}
    </div>
  )
}

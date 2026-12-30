// Auswahl und Beschriftung der Umcodier-Verfahren.
import type { MethodId, MethodInfo } from '../api'

/** Eigene Wahl, sonst die Grafikkarte, wenn sie AV1 kann, sonst das erste verfügbare Verfahren. */
export function defaultMethod(list: MethodInfo[], chosen: MethodId | null): MethodId | null {
  const usable = list.filter((m) => m.available).map((m) => m.id)
  return [chosen, 'av1Gpu' as const].find((id) => id && usable.includes(id)) ?? usable[0] ?? null
}

const names: Record<MethodId, string> = {
  av1: 'AV1 – Prozessor (Qualität)',
  av1Gpu: 'AV1 – Grafikkarte (schnell)',
  av1Small: 'AV1 – Platzsparer extrem',
  h265: 'H.265 10-Bit',
  h265Small: 'H.265 10-Bit – Platzsparer extrem',
}

/** Ohne Alternative auf der Grafikkarte (Mac) genügt „AV1“. */
export const methodName = (id: MethodId, list: MethodInfo[]) =>
  id === 'av1' && !list.some((m) => m.id === 'av1Gpu') ? 'AV1' : names[id]

const small = 'Immer höchstens 360p, sehr kleine Dateien, deutlich reduzierte Bildqualität. Ton: Opus 42 kbit/s'
const hints: Record<MethodId, string> = {
  av1: 'Ungefähr gleiche Qualität, spart meist am meisten, braucht am längsten. Ton: Opus 64 kbit/s',
  av1Gpu: 'Viel schneller als auf dem Prozessor, dafür größere Dateien oder etwas weniger Qualität. Klappt es nicht, übernimmt der Prozessor. Ton: Opus 64 kbit/s',
  av1Small: small,
  h265: 'Ungefähr gleiche Qualität, etwas weicher als AV1, dafür schneller. Ton: Opus 64 kbit/s',
  h265Small: small,
}

export function methodHint(m: MethodInfo): string {
  if (!m.available) return `Nicht verfügbar: ${m.reason}`
  return m.id === 'av1Small' ? `${hints[m.id]}. Läuft hier auf: ${m.device}` : hints[m.id]
}

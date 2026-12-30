import type { SeasonStatus } from '../api'

/** Warum sich die links gewählten Staffeln gerade nicht laden lassen; `null` = Laden ist möglich. */
export function seasonLoadBlocker(status: SeasonStatus, selected: number[]): string | null {
  if (!selected.length) {
    return status.known.length
      ? 'Links unter „Staffel“ eine oder mehrere Staffeln wählen'
      : 'Für diese Treffer sind keine Staffeln bekannt'
  }
  if (status.missing.length) return status.tooMany ? 'Bitte links zuerst eine Serie wählen' : null
  if (status.complete.length) return 'Gewählte Staffeln sind vollständig'
  return 'Für die gewählten Staffeln ist gezieltes Laden nicht möglich'
}

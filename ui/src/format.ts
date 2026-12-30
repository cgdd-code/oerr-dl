// Anzeige-Helfer (deutsch).
import type { DownloadError, EpisodeInfo, Filter, Job, Quality, Variant, VariantKind } from './api'

export function episodeTag(e: EpisodeInfo): string {
  if (e.episode == null) return e.season != null ? `S${pad(e.season)}` : ''
  const s = e.season != null ? `S${pad(e.season)}` : ''
  const end = e.episodeEnd != null && e.episodeEnd > e.episode ? `-E${pad(e.episodeEnd)}` : ''
  return `${s}E${pad(e.episode)}${end}`
}

export const pad = (n: number) => String(n).padStart(2, '0')

export function duration(secs: number | null): string {
  if (secs == null) return ''
  const h = Math.floor(secs / 3600)
  const m = Math.round((secs % 3600) / 60)
  return h > 0 ? `${h} h ${pad(m)} min` : `${m} min`
}

export function date(iso: string | null): string {
  if (!iso) return ''
  const d = new Date(iso)
  return Number.isNaN(d.getTime()) ? '' : d.toLocaleDateString('de-DE', { day: '2-digit', month: '2-digit', year: 'numeric' })
}

export function bytes(n: number | null | undefined): string {
  if (n == null) return ''
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let v = n
  let i = 0
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024
    i++
  }
  return `${v.toFixed(i >= 2 ? 1 : 0).replace('.', ',')} ${units[i]}`
}

export function eta(secs: number | null): string {
  if (secs == null || !Number.isFinite(secs)) return ''
  if (secs < 60) return `${Math.round(secs)} s`
  if (secs < 3600) return `${Math.round(secs / 60)} min`
  return `${Math.floor(secs / 3600)} h ${pad(Math.round((secs % 3600) / 60))} min`
}

export function jobEta(job: Job): number | null {
  const p = job.progress
  if (p.bytesPerSec <= 1) return null
  const total = p.total ?? (p.fraction && p.fraction > 0.01 ? p.downloaded / p.fraction : null)
  return total == null ? null : Math.max(0, (total - p.downloaded) / p.bytesPerSec)
}

export const qualityLabel: Record<Quality, string> = {
  low: 'niedrig',
  normal: 'SD',
  hd: 'HD',
  fhd: 'Full HD',
  uhd: 'UHD',
}

export const kindLabel: Record<VariantKind, string> = {
  normal: 'Normalfassung',
  audioDescription: 'Audiodeskription',
  signLanguage: 'Gebärdensprache',
  originalVersion: 'Originalfassung',
  clearSpeech: 'Klare Sprache',
}

/** Auflösung, z. B. „HD (720p)“ oder bei leicht abweichenden Dateien „Full HD (1072–1080p)“. */
export function resolution(quality: Quality, min: number | null, max: number | null = min): string {
  if (min == null || max == null) return qualityLabel[quality]
  return `${qualityLabel[quality]} (${min === max ? '' : `${min}–`}${max}p)`
}

export const formatLabel: Record<Variant['format'], string> = { mp4: 'MP4', hls: 'HLS', ytdlp: 'yt-dlp' }

type Version = Pick<Variant, 'format' | 'kind' | 'language'>

/** Beschriftung ohne Auflösung, z. B. „MP4 · Normalfassung · deu“. */
export const versionLabel = (v: Version) =>
  [formatLabel[v.format], kindLabel[v.kind], v.language === 'und' ? '' : v.language].filter(Boolean).join(' · ')

/** Aktive Filter, die die wählbaren Versionen einschränken (leer = keine). */
export function variantFilterText(f: Filter): string {
  const parts: string[] = []
  if (f.minQuality) parts.push(`mindestens ${qualityLabel[f.minQuality]}`)
  if (f.maxQuality) parts.push(`höchstens ${qualityLabel[f.maxQuality]}`)
  if (f.variantKinds.length) parts.push(`nur ${f.variantKinds.map((k) => kindLabel[k]).join(' oder ')}`)
  return parts.join(', ')
}

export const stateLabel: Record<Job['state'], string> = {
  queued: 'Wartend',
  running: 'Lädt',
  waitingConvert: 'Wartet aufs Umcodieren',
  converting: 'Wird umcodiert',
  paused: 'Pausiert',
  completed: 'Fertig',
  failed: 'Fehler',
  cancelled: 'Abgebrochen',
}

/** Ergebnis des Umcodierens, z. B. „682,0 MB → 334,0 MB (−51 %)“. */
export function sizeChange(before: number, after: number): string {
  const pct = Math.round((after / before - 1) * 100)
  const sign = pct > 0 ? '+' : pct < 0 ? '−' : ''
  return `${bytes(before)} → ${bytes(after)} (${sign}${Math.abs(pct)} %)`
}

/** Hinweis auf den nächsten automatischen Versuch, z. B. „Netzwerk: … – neuer Versuch um 03:15“. */
export function retryText(job: Pick<Job, 'retryAt' | 'lastError'>): string {
  if (!job.lastError) return ''
  const at = job.retryAt && new Date(job.retryAt).toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' })
  return `${errorText(job.lastError)} – neuer Versuch${at ? ` um ${at}` : ' folgt'}`
}

export const clock = (ms: number) => new Date(ms).toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' })

/** „gesperrt bis 22:00 (FSK 16)“ */
export const blockedText = (until: number, age: number) => `gesperrt bis ${clock(until)} (FSK ${age})`

/** Hinweis an einem Eintrag, der auf die Freigabezeit wartet. */
export function releaseText(job: Pick<Job, 'notBefore' | 'spec'>, now = Date.now()): string {
  if (!job.notBefore || job.notBefore <= now) return ''
  const r = job.spec.item.restriction
  return `bis ${clock(job.notBefore)}${r?.kind === 'age' ? ` (FSK ${r.age})` : ''}`
}

export function errorText(e: DownloadError | null | undefined): string {
  if (!e) return ''
  switch (e.kind) {
    case 'http':
      return `Server: HTTP ${e.detail}`
    case 'ffmpegMissing':
      return 'ffmpeg fehlt'
    case 'convert':
      return `Umcodieren fehlgeschlagen, Original bleibt: ${e.detail}`
    case 'content':
      return `Unbrauchbare Antwort: ${e.detail}`
    case 'io':
      return `Datei: ${e.detail}`
    case 'space': {
      const { needed, free } = e.detail as { needed: number; free: number }
      return `Zu wenig Speicherplatz (braucht ${bytes(needed)}, frei ${bytes(free)})`
    }
    case 'ytdlpMissing':
      return 'yt-dlp ist nicht eingerichtet (siehe Einstellungen)'
    case 'gone':
      return 'nicht mehr in der Mediathek'
    case 'region':
      return 'an diesem Standort nicht abrufbar (Ländersperre)'
    case 'network':
      return `Netzwerk: ${e.detail}`
    default:
      return `${e.kind}${e.detail ? `: ${e.detail}` : ''}`
  }
}

/** „29.12.2026, 18:05“ */
export const dateTime = (ms: number) => (ms ? new Date(ms).toLocaleString('de-DE', { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }) : '')

/** „vor 12 Min.“ für ein Alter in Millisekunden. */
export function ageText(ms: number): string {
  const minutes = Math.floor(ms / 60_000)
  if (minutes >= 120) return `vor ${Math.floor(minutes / 60)} Std.`
  return minutes < 1 ? 'gerade eben' : `vor ${minutes} Min.`
}

/** Hinweis, dass ein Sender bremst; `waitSecs` ist die Pause bis zum nächsten Versuch. */
export function slowdownText(sender: string, waitSecs: number | null): string {
  return waitSecs === null
    ? `${sender} lässt nur eine begrenzte Zahl von Anfragen zu, daher wird langsamer geladen.`
    : `${sender} nimmt gerade keine Anfragen an (zu viele in kurzer Zeit). Nächster Versuch nach ${waitSecs} s Pause.`
}

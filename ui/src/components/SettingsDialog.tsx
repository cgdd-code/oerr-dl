import { ask, open } from '@tauri-apps/plugin-dialog'
import { useEffect, useState } from 'react'
import { api, type AppSettings, type HlsMode, type Quality, type VariantKind } from '../api'
import { qualityLabel } from '../format'
import { usePick, useStore } from '../state/store'
import { ConvertSettings } from './ConvertSettings'
import { AppInfo } from './AppInfo'
import { FolderChecks } from './FolderChecks'
import { Modal } from './Modal'
import { ScheduleSettings } from './ScheduleSettings'

export function SettingsDialog() {
  const settings = useStore((s) => s.settings)
  const settingsOpen = useStore((s) => s.settingsOpen)
  return settingsOpen && settings ? <SettingsForm initial={settings} /> : null
}

function SettingsForm({ initial }: { initial: AppSettings }) {
  const { setSettingsOpen, saveSettings, results, toast } = usePick('setSettingsOpen', 'saveSettings', 'results', 'toast')
  const [draft, setDraft] = useState<AppSettings>(initial)
  const [preview, setPreview] = useState<string | null>(null)

  const [ytdlpVersion, setYtdlpVersion] = useState<string | null>(null)
  useEffect(() => {
    api.ytdlpStatus(false).then((s) => setYtdlpVersion(s.installed)).catch(() => {})
  }, [])

  // Gilt im System, nicht in den Einstellungen der App. `null`: noch nicht bekannt.
  const [autostart, setAutostart] = useState<{ before: boolean; now: boolean } | null>(null)
  useEffect(() => {
    api.autostart().then((on) => setAutostart({ before: on, now: on })).catch(() => {})
  }, [])
  const autostartChanged = !!autostart && autostart.now !== autostart.before

  const sample = results?.items.find((i) => i.isSeries) ?? results?.items[0]
  const sampleId = sample?.id
  useEffect(() => {
    if (!sampleId) return
    let alive = true
    api
      .previewFileName(sampleId, draft.naming)
      .then((p) => alive && setPreview(p))
      .catch(() => alive && setPreview(null))
    return () => {
      alive = false
    }
  }, [draft.naming, sampleId])

  const set = (patch: Partial<AppSettings>) => setDraft({ ...draft, ...patch })
  const naming = (patch: Partial<AppSettings['naming']>) => set({ naming: { ...draft.naming, ...patch } })
  const queue = (patch: Partial<AppSettings['queue']>) => set({ queue: { ...draft.queue, ...patch } })
  const variant = (patch: Partial<AppSettings['variant']>) => set({ variant: { ...draft.variant, ...patch } })
  const fallback = draft.naming.seasonFallback

  /** Esc und der Klick daneben passieren leicht aus Versehen. */
  const close = async () => {
    const changed = autostartChanged || JSON.stringify(draft) !== JSON.stringify(initial)
    const question = { title: 'Änderungen verwerfen?', kind: 'warning', okLabel: 'Verwerfen', cancelLabel: 'Weiter bearbeiten' } as const
    if (!changed || (await ask('Die geänderten Einstellungen sind noch nicht gespeichert.', question))) setSettingsOpen(false)
  }

  return (
    <Modal label="Einstellungen" onClose={() => void close()}>
        <h2>Einstellungen</h2>

        <fieldset>
          <legend>Speichern</legend>
          <label className="field">
            Download-Ordner
            <div className="row-input">
              <input value={draft.downloadDir} onChange={(e) => set({ downloadDir: e.target.value })} />
              <button
                onClick={async () => {
                  const dir = await open({ directory: true, defaultPath: draft.downloadDir || undefined })
                  if (typeof dir === 'string') set({ downloadDir: dir })
                }}
              >
                Wählen …
              </button>
            </div>
          </label>
          <label className="field">
            Dateiname für Serienfolgen
            <input value={draft.naming.seriesTemplate} onChange={(e) => naming({ seriesTemplate: e.target.value })} />
          </label>
          <label className="field">
            Dateiname für andere Sendungen
            <input value={draft.naming.defaultTemplate} onChange={(e) => naming({ defaultTemplate: e.target.value })} />
          </label>
          <FolderChecks value={draft.folders} onChange={(folders) => set({ folders })} />
          <label className="field">
            Eigene Ordnervorlage (leer = automatisch), z. B. <code>{'{series}/Staffel {season}'}</code>
            <input value={draft.naming.folderTemplate ?? ''} disabled={!draft.folders.subfolders} onChange={(e) => naming({ folderTemplate: e.target.value || null })} />
          </label>
          <p className="hint">
            Platzhalter: {'{sxxeyy} {series} {title} {topic} {date} {sender} {season} {episode}'}
          </p>
          <label className="check">
            <input
              type="checkbox"
              checked={fallback.mode === 'default'}
              onChange={(e) => naming({ seasonFallback: e.target.checked ? { mode: 'default', season: 1 } : { mode: 'episodeOnly' } })}
            />
            Fehlende Staffel als „S01“ annehmen (sonst nur „E12“)
          </label>
          {sampleId && preview && (
            <p className="preview">
              Beispiel: <code>{preview}</code>
            </p>
          )}
        </fieldset>

        <fieldset>
          <legend>Fassung &amp; Qualität</legend>
          <label className="field">
            Bevorzugte Fassung
            <select value={draft.variant.kind} onChange={(e) => variant({ kind: e.target.value as VariantKind })}>
              <option value="normal">Normal</option>
              <option value="audioDescription">Audiodeskription</option>
              <option value="signLanguage">Gebärdensprache</option>
              <option value="originalVersion">Originalfassung</option>
              <option value="clearSpeech">Klare Sprache</option>
            </select>
          </label>
          <label className="field">
            Höchstens
            <select value={draft.variant.maxQuality ?? ''} onChange={(e) => variant({ maxQuality: (e.target.value || null) as Quality | null })}>
              <option value="">beste verfügbare</option>
              {(['uhd', 'fhd', 'hd', 'normal', 'low'] as Quality[]).map((q) => (
                <option key={q} value={q}>
                  {qualityLabel[q]}
                </option>
              ))}
            </select>
          </label>
          <label className="field">
            HLS-Versionen anzeigen
            <select value={draft.hls} onChange={(e) => set({ hls: e.target.value as HlsMode })}>
              <option value="fallback">nur wenn es kein MP4 gibt</option>
              <option value="never">nie (ohne ARTE)</option>
              <option value="always">immer</option>
            </select>
          </label>
          <p className="hint">HLS lädt langsamer, bietet bei manchen Sendungen aber eine höhere Auflösung als MP4. ARTE gibt es nur als HLS.</p>
          <label className="check">
            <input type="checkbox" checked={draft.downloadSubtitles} onChange={(e) => set({ downloadSubtitles: e.target.checked })} />
            Untertitel mitladen (als .srt)
          </label>
        </fieldset>

        <fieldset>
          <legend>Downloads</legend>
          <label className="field">
            Gleichzeitige Downloads: {draft.queue.maxParallel}
            <input type="range" min={1} max={10} value={draft.queue.maxParallel} onChange={(e) => queue({ maxParallel: Number(e.target.value) })} />
          </label>
          <label className="field">
            Höchstens MB/s für alle Downloads zusammen (leer = unbegrenzt)
            <input
              type="number"
              min={0.1}
              step={0.1}
              value={draft.queue.maxRate != null ? Math.round((draft.queue.maxRate / 1048576) * 100) / 100 : ''}
              onChange={(e) => queue({ maxRate: Number(e.target.value) > 0 ? Math.round(Number(e.target.value) * 1048576) : null })}
            />
          </label>
          <p className="hint">Bei yt-dlp gilt die Grenze nur ungefähr und erst ab dem nächsten Start eines Eintrags.</p>
          <ScheduleSettings value={draft.queue.schedule} onChange={(schedule) => queue({ schedule })} />
          <label className="field">
            Wiederholungen bei Fehlern
            <input type="number" min={0} max={10} value={draft.queue.maxRetries} onChange={(e) => queue({ maxRetries: Number(e.target.value) })} />
          </label>
          <label className="check">
            <input type="checkbox" checked={draft.waitForRelease} onChange={(e) => set({ waitForRelease: e.target.checked })} />
            Wegen Jugendschutz gesperrte Sendungen ohne Nachfrage zur Freigabezeit laden
          </label>
          <label className="check">
            <input type="checkbox" checked={draft.notify} onChange={(e) => set({ notify: e.target.checked })} />
            Mitteilung anzeigen, wenn die Downloadliste abgearbeitet ist
          </label>
          <label className="check">
            <input type="checkbox" checked={!!autostart?.now} disabled={!autostart} onChange={(e) => autostart && setAutostart({ ...autostart, now: e.target.checked })} />
            Nach dem Anmelden im Hintergrund starten und angefangene Downloads fortsetzen
          </label>
          <label className="field">
            ffmpeg-Pfad (leer = automatisch suchen)
            <input value={draft.queue.ffmpeg ?? ''} onChange={(e) => queue({ ffmpeg: e.target.value || null })} />
          </label>
        </fieldset>

        <fieldset>
          <legend>Weitere Seiten</legend>
          <label className="check">
            <input type="checkbox" checked={draft.ytdlp} onChange={(e) => set({ ytdlp: e.target.checked })} />
            Andere Adressen mit yt-dlp öffnen (z. B. ORF ON)
          </label>
          <p className="hint">
            {ytdlpVersion
              ? `Eingerichtet ist yt-dlp ${ytdlpVersion}. `
              : 'Beim Einschalten wird das Programm yt-dlp von GitHub geladen (etwa 40 MB) und geprüft. '}
            Beim Start der App wird nach einer neuen Version gesehen. Kopierschutz, Länder- und Alterssperren werden nicht umgangen.
          </p>
        </fieldset>

        <ConvertSettings
          value={draft.convert}
          onChange={(convert) => set({ convert })}
          parallel={draft.queue.parallelConvert}
          onParallel={(parallelConvert) => queue({ parallelConvert })}
        />

        <AppInfo />

        <footer>
          <button onClick={() => setSettingsOpen(false)}>Abbrechen</button>
          <button
            className="primary"
            onClick={async () => {
              if (autostartChanged) await api.setAutostart(autostart.now).catch((e) => toast(String(e), 'error'))
              await saveSettings(draft)
              setSettingsOpen(false)
            }}
          >
            Speichern
          </button>
        </footer>
    </Modal>
  )
}

import { useEffect, useState } from 'react'
import { api, type ConvertDefaults, type MethodId, type MethodInfo } from '../api'
import { defaultMethod, methodName } from '../state/convert'
import { HelpButton } from './HelpDialog'
import { Icon } from './Icon'

/** Einstellungen fürs Umcodieren: verfügbare Verfahren, Standard und Dateiformat. */
export function ConvertSettings(props: {
  value: ConvertDefaults
  onChange: (v: ConvertDefaults) => void
  parallel: boolean
  onParallel: (v: boolean) => void
}) {
  const { value, onChange, parallel, onParallel } = props
  const [methods, setMethods] = useState<MethodInfo[] | null>(null)
  const [help, setHelp] = useState(false)
  const load = (refresh: boolean) => api.encoders(refresh).then(setMethods, () => setMethods([]))
  useEffect(() => void load(false), [])
  const chosen = defaultMethod(methods ?? [], value.method)
  const mac = !!methods?.some((m) => m.id === 'h265')

  return (
    <fieldset>
      <legend>
        Umcodieren
        <HelpButton topic="convert" />
      </legend>
      <p className="hint">
        Verkleinert Dateien nach dem Laden. Einschalten lässt es sich je Auswahl im Fenster „Zur Downloadliste“. Der Ton wird zu Opus
        mit 64 kbit/s, beim Platzsparer mit 42 kbit/s.
        {mac && ' H.265 läuft immer über die Grafikeinheit des Macs (VideoToolbox).'}
      </p>
      <div className="encoders">
        <div className="encoders-head">
          <span>Verfahren auf diesem Gerät</span>
          <button disabled={!methods} onClick={() => {
              setMethods(null)
              void load(true)
            }}>
            Erneut prüfen
          </button>
        </div>
        {!methods && <span className="muted">Verfahren werden mit einem Testbild geprüft …</span>}
        <ul>
          {methods?.map((m) => (
            <li key={m.id} className={m.available ? '' : 'muted'}>
              <span className={m.available ? 'ok' : 'err'}><Icon name={m.available ? 'check' : 'close'} /></span>
              <span>{methodName(m.id, methods)}</span>
              <span className="muted">{m.available ? m.device : `nicht verfügbar: ${m.reason}`}</span>
            </li>
          ))}
        </ul>
      </div>
      <label className="field">
        Standard-Verfahren
        <select value={chosen ?? ''} disabled={!chosen} onChange={(e) => onChange({ ...value, method: e.target.value as MethodId })}>
          {methods?.map((m) => (
            <option key={m.id} value={m.id} disabled={!m.available}>
              {methodName(m.id, methods)}
            </option>
          ))}
        </select>
      </label>
      <div className="field">
        <span className="with-help">
          <label htmlFor="container">Dateiformat</label>
          <button
            className="help"
            aria-label="Vor- und Nachteile von MKV und MP4"
            title="Vor- und Nachteile"
            aria-expanded={help}
            onClick={() => setHelp(!help)}
          >
            ?
          </button>
        </span>
        <select
          id="container"
          value={value.container}
          onChange={(e) => onChange({ ...value, container: e.target.value as ConvertDefaults['container'] })}
        >
          <option value="mkv">MKV</option>
          <option value="mp4">MP4</option>
        </select>
      </div>
      {help && <ContainerHelp />}
      <label className="check">
        <input type="checkbox" checked={parallel} onChange={(e) => onParallel(e.target.checked)} />
        Mehrere Dateien gleichzeitig umcodieren, wenn das schneller ist
      </label>
      <p className="hint">
        Zwei kleine Dateien (bis 576p, ab 6 Prozessorkernen) laufen gleichzeitig, größere einzeln. Eine Datei auf der Grafikkarte läuft
        zusätzlich nebenher. Andere Programme haben weiterhin Vorrang.
      </p>
    </fieldset>
  )
}

function ContainerHelp() {
  return (
    <table className="container-help">
      <thead>
        <tr>
          <th />
          <th>MKV</th>
          <th>MP4</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <th scope="row">Vorteile</th>
          <td>
            Offenes Format, nimmt beliebige Metadaten auf (z. B. Mediathek-Link, Verfügbarkeit, Altersfreigabe). Untertitel bleiben als
            SRT erhalten. Gut für VLC, IINA, Kodi und Plex.
          </td>
          <td>
            Weiter verbreitet. QuickTime und die Finder-Vorschau öffnen es, sofern das Gerät AV1 bzw. H.265 abspielen kann.
          </td>
        </tr>
        <tr>
          <th scope="row">Nachteile</th>
          <td>QuickTime und die Finder-Vorschau öffnen es nicht, manche Fernseher ebenfalls nicht.</td>
          <td>
            Nur feste Metadatenfelder, weitere Angaben landen im Kommentar. Untertitel verlieren Formatierungen. Opus-Ton in MP4 kennen
            ältere Geräte oft nicht.
          </td>
        </tr>
        <tr>
          <th scope="row">Gleich</th>
          <td colSpan={2}>Bild- und Tonqualität sowie die Dateigröße hängen nicht vom Format ab.</td>
        </tr>
      </tbody>
    </table>
  )
}

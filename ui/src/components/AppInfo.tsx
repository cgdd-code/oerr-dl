import { openUrl } from '@tauri-apps/plugin-opener'
import { useEffect, useState } from 'react'
import { api, REPO_URL } from '../api'
import { useStore } from '../state/store'
import { Modal } from './Modal'

/** App-Version, Link zum Quellcode und Lizenzen. */
export function AppInfo() {
  const [version, setVersion] = useState('')
  const [licenses, setLicenses] = useState(false)
  useEffect(() => {
    api.version().then(setVersion).catch(() => {})
  }, [])
  return (
    <>
      <p className="muted app-info">
        oerr-dl {version} ·{' '}
        <button type="button" className="link" title={REPO_URL} onClick={() => void openUrl(REPO_URL)}>
          Projektseite auf GitHub
        </button>{' '}
        ·{' '}
        <button type="button" className="link" onClick={() => setLicenses(true)}>
          Lizenzen
        </button>{' '}
        ·{' '}
        <button
          type="button"
          className="link"
          title="Öffnet den Ordner mit den Protokollen der letzten 7 Tage"
          onClick={() => void api.showLogs().catch((e) => useStore.getState().toast(String(e), 'error'))}
        >
          Protokoll zeigen
        </button>
      </p>
      {licenses && <LicenseDialog onClose={() => setLicenses(false)} />}
    </>
  )
}

function LicenseDialog({ onClose }: { onClose: () => void }) {
  const [list, setList] = useState<{ title: string; text: string }[]>([])
  const [shown, setShown] = useState(0)
  useEffect(() => {
    api.licenses().then(setList).catch(() => {})
  }, [])
  return (
    <Modal label="Lizenzen" wide onClose={onClose}>
        <h2>Lizenzen</h2>
        <div className="segmented">
          {list.map((l, i) => (
            <button key={l.title} className={i === shown ? 'on' : ''} onClick={() => setShown(i)}>
              {l.title}
            </button>
          ))}
        </div>
        <pre key={shown} className="license-text" tabIndex={0}>
          {list[shown]?.text}
        </pre>
        <footer>
          <button onClick={onClose}>Schließen</button>
        </footer>
    </Modal>
  )
}

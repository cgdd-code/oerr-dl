import type { FolderChoice } from '../api'

/** Auswahl der Unterordner, gleich in den Einstellungen und im Fenster „Zur Downloadliste“. */
export function FolderChecks({ value, onChange }: { value: FolderChoice; onChange: (f: FolderChoice) => void }) {
  return (
    <>
      <label className="check">
        <input type="checkbox" checked={value.subfolders} onChange={(e) => onChange({ ...value, subfolders: e.target.checked })} />
        Unterordner im Download-Ordner anlegen (Serie/Staffel oder Thema)
      </label>
      <label className="check nested">
        <input
          type="checkbox"
          checked={value.subfolders && value.perFile}
          disabled={!value.subfolders}
          onChange={(e) => onChange({ ...value, perFile: e.target.checked })}
        />
        Für jede Datei einen eigenen Unterordner anlegen
      </label>
    </>
  )
}

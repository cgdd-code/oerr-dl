import { openUrl } from '@tauri-apps/plugin-opener'
import type { ItemView } from '../api'
import { date, duration, episodeTag, formatLabel, kindLabel, resolution } from '../format'
import { useStore } from '../state/store'
import { Modal } from './Modal'
import { Thumb } from './Thumb'

export function DetailsDialog({ item, onClose }: { item: ItemView; onClose: () => void }) {
  const enqueue = useStore((s) => s.enqueue)
  return (
    <Modal label="Details" onClose={onClose}>
        <h2>
          {episodeTag(item.episode) && <span className="tag">{episodeTag(item.episode)}</span>} {item.episodeTitle ?? item.title}
        </h2>
        <p className="muted">
          {item.sender} · {item.topic} · {date(item.broadcast)} · {duration(item.durationSecs)}
          {item.availableUntil && ` · verfügbar bis ${date(item.availableUntil)}`}
        </p>
        <Thumb item={item} />
        <p className="description">{item.description || 'Keine Beschreibung.'}</p>
        <p>
          Dateiname: <code>{item.fileName}</code>
        </p>
        <table className="variants">
          <thead>
            <tr>
              <th>Fassung</th>
              <th>Sprache</th>
              <th>Qualität</th>
              <th>Format</th>
            </tr>
          </thead>
          <tbody>
            {item.variants.map((v) => (
              <tr key={v.url}>
                <td>{kindLabel[v.kind]}</td>
                <td>{v.language}</td>
                <td>{resolution(v.quality, v.height)}</td>
                <td>{formatLabel[v.format]}</td>
              </tr>
            ))}
          </tbody>
        </table>
        <footer>
          {item.pageUrl && (
            <button className="link" onClick={() => void openUrl(item.pageUrl)}>
              In der Mediathek öffnen
            </button>
          )}
          <span className="spacer" />
          <button onClick={onClose}>Schließen</button>
          <button
            className="primary"
            onClick={() => {
              void enqueue([item.id])
              onClose()
            }}
          >
            Zur Downloadliste
          </button>
        </footer>
    </Modal>
  )
}

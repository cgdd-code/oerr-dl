// Inhalt der Kontextmenüs für Treffer; die Downloadliste baut ihres selbst.
import { openUrl } from '@tauri-apps/plugin-opener'
import { api, type ItemView } from '../api'
import type { Menu } from '../components/ContextMenu'
import { useStore } from './store'

export function copyText(text: string) {
  const { toast } = useStore.getState()
  navigator.clipboard.writeText(text).then(
    () => toast('Adresse kopiert'),
    () => toast('Kopieren hat nicht geklappt', 'error'),
  )
}

/** Laden und Auswählen für eine oder mehrere Sendungen. */
export function groupMenu(ids: string[]): Menu {
  const { enqueue, setChoosing, selected, setSelected } = useStore.getState()
  const all = ids.every((id) => selected.has(id))
  const n = ids.length > 1 ? ` (${ids.length})` : ''
  return [
    { label: `Zur Downloadliste${n}`, action: () => void enqueue(ids) },
    { label: `Version wählen …${n}`, action: () => setChoosing(ids) },
    null,
    {
      label: all ? 'Auswahl aufheben' : 'Auswählen',
      action: () => setSelected(new Set(all ? [...selected].filter((id) => !ids.includes(id)) : [...selected, ...ids])),
    },
  ]
}

/** Ist die Zeile Teil der Auswahl, gelten Laden und Version wählen für die ganze Auswahl. */
export function itemMenu(item: ItemView, onDetails: (item: ItemView) => void): Menu {
  const { selected, setFilter, refresh } = useStore.getState()
  const menu = groupMenu(selected.has(item.id) ? [...selected] : [item.id])
  menu.push(
    null,
    { label: 'Details …', action: () => onDetails(item) },
    { label: 'Nur diese Serie zeigen', disabled: !item.topic, action: () => setFilter({ series: [item.topic] }) },
    null,
    { label: 'Seite im Browser öffnen', disabled: !item.pageUrl, action: () => void openUrl(item.pageUrl) },
    { label: 'Adresse kopieren', disabled: !item.pageUrl, action: () => copyText(item.pageUrl) },
  )
  if (item.downloaded) {
    menu.push(null, { label: 'Vermerk „geladen“ entfernen', action: () => void api.forgetDownload(item.id).then(refresh) })
  }
  return menu
}

import { useState } from 'react'
import type { MediaItem } from '../api'

/** Vorschaubild des Senders; ohne Bild oder ohne Netz bleibt der Platz einfach weg. */
export function Thumb({ item }: { item: Pick<MediaItem, 'meta'> }) {
  const url = item.meta.imageUrl
  const [broken, setBroken] = useState<string | null>(null)
  if (!url || broken === url) return null
  return <img className="thumb" src={url} alt="" referrerPolicy="no-referrer" onError={() => setBroken(url)} />
}

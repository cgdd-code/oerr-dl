/** Symbole als Linien auf 24 × 24, für dieses Projekt gezeichnet; sehen auf jedem System gleich aus. */
export const paths = {
  download: 'M12 4v11M7 10.5l5 5 5-5M5 20h14',
  pause: 'M8.5 5v14M15.5 5v14',
  play: 'M7.5 4.5v15l12-7.5z',
  retry: 'M19.5 12a7.5 7.5 0 1 1-2.2-5.3L20 9.4M20 4.5v4.9h-4.9',
  close: 'M6 6l12 12M18 6L6 18',
  trash: 'M4.5 7h15M9.5 7V4.5h5V7M6.5 7l.9 12.5h9.2L17.5 7M10.2 10.5v5.5M13.8 10.5v5.5',
  folder: 'M3.5 18.5v-13h6l2 2.5h9v10.5z',
  star: 'M12 3.8l2.5 5.2 5.7.8-4.1 4 1 5.7-5.1-2.7-5.1 2.7 1-5.7-4.1-4 5.7-.8z',
  settings: 'M4 7h9M17 7h3M4 17h3M11 17h9M15 4.7a2.3 2.3 0 1 0 0 4.6 2.3 2.3 0 0 0 0-4.6zM9 14.7a2.3 2.3 0 1 0 0 4.6 2.3 2.3 0 0 0 0-4.6z',
  edit: 'M5 19l1-4.2L16.3 4.5l3.2 3.2L9.2 18z',
  down: 'M6 9.5l6 6 6-6',
  up: 'M6 14.5l6-6 6 6',
  right: 'M9.5 6l6 6-6 6',
  left: 'M14.5 6l-6 6 6 6',
  history: 'M4.5 12a7.5 7.5 0 1 0 2.2-5.3L4 9.4M4 4.5v4.9h4.9M12 8v4.5l3 1.8',
  check: 'M5 12.5l4.5 4.5L19 7.5',
  help: 'M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM9.5 9.6a2.5 2.5 0 1 1 3.6 2.3c-.7.4-1.1.9-1.1 1.7v.2M12 16.6v.1',
} as const

export type IconName = keyof typeof paths

export function Icon({ name, filled }: { name: IconName; filled?: boolean }) {
  return (
    <svg className="glyph" viewBox="0 0 24 24" aria-hidden="true" data-filled={filled || undefined}>
      <path d={paths[name]} />
    </svg>
  )
}

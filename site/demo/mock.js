// Ersetzt für die Bildschirmfotos der Projektseite das Rust-Backend. Alle Sendungen, Zahlen und Bilder sind erfunden.
{
  const P = new URLSearchParams(location.search)
  const scene = P.get('s') || 'inselwerft'
  const callbacks = []
  const handlers = {}
  const MB = 1024 * 1024

  // Selbst gezeichnetes Vorschaubild: Küste mit Kran und Halle, je Folge ein anderer Himmel.
  const art = (n) => {
    const h = (195 + n * 23) % 360
    return 'data:image/svg+xml,' + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 180"><defs><linearGradient id="g" x2="0" y2="1"><stop stop-color="hsl(${h} 55% 62%)"/><stop offset="1" stop-color="hsl(${h + 25} 75% 88%)"/></linearGradient></defs><path fill="url(#g)" d="M0 0h320v180H0z"/><circle cx="${60 + n * 22}" cy="52" r="17" fill="#fff6d8"/><path d="M0 118q70-36 150-12t170-14v88H0z" fill="hsl(${h} 25% 48%)"/><path d="M0 142h320v38H0z" fill="hsl(${h} 45% 34%)"/><path d="M168 142v-34l28-14 28 14v34zM232 142v-26h44v26z" fill="#7b3b30"/><path d="M96 142V62h7v80zM70 62h84v6H70zM146 68v32" stroke="#20303d" stroke-width="2" fill="#20303d"/><path d="M36 146h64l-10 14H48z" fill="#f4f1e8"/></svg>`)
  }
  const variant = (height, kind = 'normal') => ({ language: 'deu', kind, quality: height >= 1080 ? 'fhd' : height >= 720 ? 'hd' : 'normal', height, url: 'https://example.org/' + height, format: 'mp4' })
  const base = (id, o) => ({
    id, provider: 'zdf', sender: 'ZDF', topic: '', title: '', episodeTitle: null, isSeries: false,
    episode: { season: null, episode: null, episodeEnd: null, seasonSource: null, episodeSource: null },
    description: '', pageUrl: 'https://example.org/' + id, broadcast: null, durationSecs: 2700, availableUntil: '2027-06-30T23:59:00',
    variants: [variant(1080), variant(720), variant(540)], subtitles: [{ language: 'deu', url: 'x' }], isTrailer: false, restriction: null,
    meta: { imageUrl: null, genre: null, ageRating: null, seriesDescription: null }, fileName: '', bestQuality: 'fhd',
    downloaded: false, fileMissing: false, alsoFrom: [], blockedUntil: null, ...o,
  })

  const TITLES = ['Der letzte Kran', 'Salz und Eisen', 'Die Bürgschaft', 'Sturmflut', 'Ein Schiff ohne Namen', 'Niedrigwasser', 'Die Erbin', 'Stapellauf']
  const SERIES = 'Die Inselwerft'
  const episodes = TITLES.map((t, i) =>
    base('insel' + (i + 1), {
      topic: SERIES, title: t, episodeTitle: t, isSeries: true,
      episode: { season: 1, episode: i + 1, episodeEnd: null, seasonSource: 'api', episodeSource: 'api' },
      description: 'Auf der kleinen Werft wird das Geld knapp. Marta sucht einen Käufer für das alte Fährschiff, doch ihr Bruder hat eigene Pläne.',
      broadcast: `2026-${i < 4 ? '10' : '11'}-${String(6 + (i % 4) * 7).padStart(2, '0')}T20:15:00`,
      durationSecs: [2640, 2700, 2580, 2760, 2700, 2640, 2700, 2820][i],
      meta: { imageUrl: art(i), genre: 'Serie', ageRating: 12, seriesDescription: null },
      fileName: `S01E0${i + 1} - ${SERIES} - ${t}.mp4`,
    }),
  )
  const mixed = [
    ['ard', 'ARD – BR', 'Gartenlust', 'Der Garten im Winter', 1740, 'fhd', '2026-12-13'],
    ['zdf', 'ZDF', 'Stadt, Land, Beet', 'Ein Garten auf dem Dach', 2640, 'fhd', '2026-12-09'],
    ['arte', 'ARTE', 'Gärten am Wasser', 'Terrassen über dem Meer', 1560, 'hd', '2026-12-06'],
    ['dreisat', '3sat', 'Grüne Räume', 'Hinter der Mauer', 5340, 'fhd', '2026-11-29'],
    ['srf', 'SRF', 'Berggärten', 'Kräuter auf 1800 Metern', 3000, 'fhd', '2026-11-22'],
    ['dw', 'DW', 'Pflanzenkunde', 'Warum Moos kaum Wasser braucht', 720, 'hd', '2026-11-20'],
    ['ard', 'ARD – NDR', 'Gartenlust', 'Hecken richtig schneiden', 1740, 'fhd', '2026-11-15'],
    ['ard', 'ARD – SWR', 'Der Nutzgarten', 'Kartoffeln, Kohl und Kürbis', 2700, 'fhd', '2026-11-08'],
    ['zdf', 'ZDF', 'Stadt, Land, Beet', 'Der Hinterhof', 2640, 'fhd', '2026-11-02'],
  ].map(([provider, sender, topic, title, durationSecs, bestQuality, day], i) =>
    base('garten' + i, {
      provider, sender, topic, title, durationSecs, bestQuality, broadcast: day + 'T18:30:00', downloaded: i === 6, fileName: `${topic} - ${title}.mp4`,
      description: 'Drei Häuser, ein Flachdach und sehr viel Erde: Nachbarn legen gemeinsam einen Garten an und erleben ihr erstes Jahr zwischen Hagel und Tomaten.',
      meta: { imageUrl: art(i + 3), genre: 'Dokumentation', ageRating: null, seriesDescription: null },
      variants: provider === 'arte' ? [{ ...variant(720), format: 'hls' }] : [variant(1080), variant(720), variant(540)],
    }),
  )

  let complete = P.has('voll')
  const garden = scene === 'garten'
  const view = ({ filter }) => {
    const all = garden ? mixed : complete ? episodes : episodes.slice(2, 6)
    const items = all.filter((i) => (!filter.series.length || filter.series.includes(i.topic)) && (!filter.senders.length || filter.senders.includes(i.sender)))
    const count = (key) => Object.entries(all.reduce((m, i) => ({ ...m, [i[key]]: (m[i[key]] || 0) + 1 }), {}))
    return {
      items, total: all.length, merged: 0, hlsHidden: false, hlsOnly: 0, invalidText: false,
      facets: { senders: count('sender'), series: count('topic'), seasons: garden ? [] : [[1, all.length]], qualities: [['fhd', all.length]] },
      groups: [{ name: SERIES, sender: 'ZDF', seasons: [{ season: 1, itemIds: items.map((i) => i.id) }] }],
      seasons: garden ? { known: [], missing: [], complete: [], tooMany: false } : { known: [1], missing: complete ? [] : [1], complete: complete ? [[1, 8]] : [], tooMany: false },
    }
  }

  // Größen passen zu 45 Minuten in SD (540p) und zum Verfahren „Platzsparer extrem“.
  const SD = [338, 351, 329, 362, 347, 341, 355, 371].map((n) => n * MB)
  const SMALL = [76.2, 81.4, 72.9, 84.1, 78.6, 77.3, 80.2, 86.5].map((n) => n * MB)
  const job = (i, state, part = 0) => {
    const it = episodes[i]
    const done = state === 'completed'
    const total = done ? SMALL[i] : SD[i]
    const fraction = done || state === 'waitingConvert' ? 1 : part
    return {
      id: i + 1, state, attempts: 0, faults: 0, started: true, retryAt: null, notBefore: null, lastError: null,
      originalSize: done || state === 'converting' ? SD[i] : null,
      spec: { item: it, variant: variant(540), target: `/Filme/oerr-dl/${SERIES}/Staffel 01/${done ? it.fileName.replace('.mp4', '.mkv') : it.fileName}`, subtitle: null, convert: { method: 'av1Small', container: 'mkv' }, maxHeight: null, wantSubtitle: true, newDirs: [] },
      progress: { downloaded: total * fraction, total, fraction, bytesPerSec: state === 'running' ? (9.4 - i) * MB : 0 },
    }
  }
  const queues = {
    laden: [job(0, 'converting', 0.38), job(1, 'waitingConvert'), job(2, 'running', 0.81), job(3, 'running', 0.46), job(4, 'running', 0.12), job(5, 'queued'), job(6, 'queued'), job(7, 'queued')],
    umcodieren: [job(0, 'completed'), job(1, 'completed'), job(2, 'completed'), job(3, 'converting', 0.72), job(4, 'converting', 0.35), job(5, 'waitingConvert'), job(6, 'waitingConvert'), job(7, 'waitingConvert')],
    fertig: episodes.map((_, i) => job(i, 'completed')),
    bereit: episodes.map((_, i) => job(i, 'queued')),
  }
  const queue = queues[P.get('q')] || []

  const overview = ({ itemIds }) => {
    const heights = [[1080, 3.1], [720, 1.9], [540, 1]]
    const size = (id, f) => SD[Number(id.replace(/\D/g, '')) - 1] * f
    return {
      common: heights.map(([h, f]) => ({ format: 'mp4', kind: 'normal', language: 'deu', quality: variant(h).quality, minHeight: h, maxHeight: h, totalSize: itemIds.reduce((n, id) => n + size(id, f), 0), uncertain: false, choices: itemIds.map((itemId) => ({ itemId, variantId: 'v' + h })) })),
      columns: heights.map(([h]) => ({ id: 'v' + h, format: 'mp4', kind: 'normal', language: 'deu', quality: variant(h).quality, height: h, count: itemIds.length })),
      rows: itemIds.map((itemId) => ({ itemId, preferred: 'v1080', cells: heights.map(([h, f]) => ({ variantId: 'v' + h, size: size(itemId, f), status: 'available' })) })),
    }
  }
  const filter = { text: '', senders: [], series: [], seasons: [], episodeFrom: null, episodeTo: null, dateFrom: null, dateTo: null, minDurationSecs: null, maxDurationSecs: null, minQuality: null, maxQuality: null, subtitlesOnly: false, seriesOnly: false, includeTrailers: false, showDuplicates: false, variantKinds: [], excludeIds: [] }
  const commands = {
    app_version: P.get('v') || '', recent: [], start_notices: [], check_files: false, slowdowns: [], free_space: 212 * 1024 * MB, licenses: [], autostart: true,
    saved_searches: [
      { id: 'a', name: SERIES, query: 'https://example.org/inselwerft', providers: ['zdf'], filter, watch: 'enqueue' },
      { id: 'b', name: 'Gartensendungen', query: 'Garten', providers: ['ard', 'zdf', 'srf'], filter, watch: 'notify' },
      { id: 'c', name: 'Dokus über das Meer', query: 'Meer', providers: ['arte', 'dreisat'], filter, watch: 'off' },
    ],
    watch_status: [{ id: 'a', checkedAt: Date.now() - 36e5, error: null, news: [] }, { id: 'b', checkedAt: Date.now() - 36e5, error: null, news: ['Der Garten im Winter', 'Ein Garten auf dem Dach'] }],
    search: ({ providers }) => providers.map((provider) => {
      const count = garden ? mixed.filter((i) => i.provider === provider).length : provider === 'zdf' ? 4 : 0
      return { provider, count, total: count, nextPage: null, collections: !garden && provider === 'zdf' ? [{ provider, title: SERIES, url: 'https://example.org/inselwerft', rank: 1 }] : [], ageSecs: null, error: null }
    }),
    load_seasons: () => ((complete = true), { loaded: 4, errors: [] }),
    query_results: view,
    queue_view: { jobs: queue, running: P.get('q') !== 'bereit' && queue.length > 0, maxParallel: 3, ffmpegFound: true, closedUntil: null },
    get_settings: {
      downloadDir: '/Filme/oerr-dl',
      naming: { seriesTemplate: '{sxxeyy} - {series} - {title}', defaultTemplate: '{topic} - {title}', folderTemplate: null, seasonFallback: { mode: 'default', season: 1 }, maxComponentBytes: 200 },
      queue: { maxParallel: 3, maxRetries: 3, ffmpeg: null, maxHeight: null, convertSubtitles: true, parallelConvert: true, maxRate: null, schedule: { from: 1320, to: 360, outsideRate: null } },
      variant: { kind: 'normal', languages: ['deu'], maxQuality: null }, folders: { subfolders: true, perFile: false }, notify: true, downloadSubtitles: true, hls: 'fallback',
      convert: { method: null, container: 'mkv' }, waitForRelease: false, ytdlp: false,
    },
    encoders: [['av1', 'Prozessor'], ['h265', 'Grafikkarte'], ['h265Small', 'Grafikkarte'], ['av1Small', 'Prozessor']].map(([id, device]) => ({ id, device, available: true, reason: null })),
    preview_target: () => `${SERIES}/Staffel 01/${episodes[0].fileName}`,
    preview_file_name: episodes[0].fileName,
    check_variants: overview,
    ytdlp_status: { installed: null, update: null },
  }
  window.__TAURI_INTERNALS__ = {
    transformCallback: (f) => callbacks.push(f) - 1,
    invoke: async (name, args) => {
      if (name === 'plugin:event|listen') handlers[args.event] = args.handler
      const result = commands[name]
      return typeof result === 'function' ? result(args) : result === undefined ? null : structuredClone(result)
    },
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
  }
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} }
}

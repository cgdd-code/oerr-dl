// Baut die Projektseite (Deutsch und Englisch) nach dist/site: node site/bauen.mjs
// Ohne Abhängigkeiten; die fertigen Seiten laden nichts von fremden Servern.
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const root = join(here, '..')
const out = join(root, 'dist/site')
const read = (...p) => readFileSync(join(...p), 'utf8')
const version = read(root, 'Cargo.toml').match(/\[workspace\.package\][^[]*?version = "(.+?)"/s)[1]

const URL_ = 'https://cgdd-code.github.io/oerr-dl/'
const REPO = 'https://github.com/cgdd-code/oerr-dl'
const file = (name) => `${REPO}/releases/download/v${version}/oerr-dl_${version}_${name}`
const links = { repo: REPO, releases: `${REPO}/releases/latest`, mac: file('aarch64.dmg'), windows: file('x64-setup.exe'), version }

const pages = {
  start: {
    de: { path: '', title: 'oerr-dl: Mediathek-Downloader für Mac und Windows', description: 'Sendungen und ganze Serien aus den Mediatheken von ARD, ZDF, ARTE, 3sat, DW und SRF suchen, laden und verkleinern. Kostenlos, quelloffen, ohne Konto.' },
    en: { path: 'en/', title: 'oerr-dl: download from ARD, ZDF, ARTE and more', description: 'Free, open-source app for Mac and Windows. Search the online libraries of ARD, ZDF, ARTE, 3sat, DW and SRF, save shows or whole seasons and shrink them.' },
  },
  serie: {
    de: { path: 'serie-laden/', title: 'Serie aus der Mediathek laden: Anleitung für den Mac', description: 'Schritt für Schritt mit Bildern: eine Serie mit 8 Folgen aus der Mediathek laden und mit AV1 auf dem Mac stark verkleinern. Für Einsteiger erklärt.' },
    en: { path: 'en/download-a-series/', title: 'How to download a series from a German Mediathek (Mac)', description: 'Illustrated beginner’s guide: find a series with 8 episodes, download it from a German broadcaster’s Mediathek and shrink it with AV1 on a Mac.' },
  },
  faq: {
    de: { path: 'faq/', title: 'Fragen und Antworten zu oerr-dl', description: 'Darf ich Sendungen aus der Mediathek laden? Warum warnt mein Rechner? Welche Qualität passt? Antworten zu oerr-dl, verständlich erklärt.' },
    en: { path: 'en/faq/', title: 'oerr-dl: questions and answers', description: 'Is downloading allowed? Why does my computer show a warning? Which quality should I choose? Plain answers about the Mediathek app oerr-dl.' },
  },
}
const ui = {
  de: {
    skip: 'Zum Inhalt', home: 'Übersicht', serie: 'Serie laden', faq: 'Fragen', other: 'English', nav: 'Hauptmenü',
    next: { start: ['Neugierig?', 'Die Beispiel-Anleitung zeigt jeden Klick.', 'serie', 'Serie laden: so geht es'], serie: ['Noch Fragen?', 'Zu Rechten, Qualität und Fehlermeldungen.', 'faq', 'Fragen und Antworten'], faq: ['Lieber zusehen?', 'Eine Serie mit 8 Folgen, Schritt für Schritt.', 'serie', 'Zur Anleitung'] },
    mac: 'Für Mac laden', issues: 'Fehler melden', all: 'Alle Versionen', licence: 'Lizenz (GPL 3.0)',
    foot: 'oerr-dl ist ein unabhängiges, privates Projekt und gehört zu keinem Sender. Sendernamen und Marken gehören ihren Inhabern. Alle Sendungen und Vorschaubilder auf den Bildschirmfotos sind erfunden.',
    privacy: 'Diese Website setzt keine Cookies, enthält keine Statistik und lädt nichts von anderen Servern. Sie liegt bei GitHub Pages; GitHub verarbeitet beim Aufruf technisch notwendige Daten wie deine IP-Adresse.',
    caption: 'Bildschirmfoto: ',
  },
  en: {
    skip: 'Skip to content', home: 'Overview', serie: 'Download a series', faq: 'Questions', other: 'Deutsch', nav: 'Main menu',
    next: { start: ['Curious?', 'The example guide shows every click.', 'serie', 'How to download a series'], serie: ['Any questions?', 'About rights, quality and error messages.', 'faq', 'Questions and answers'], faq: ['Prefer to see it?', 'A series with 8 episodes, step by step.', 'serie', 'Open the guide'] },
    mac: 'Download for Mac', issues: 'Report a problem', all: 'All versions', licence: 'Licence (GPL 3.0)',
    foot: 'oerr-dl is an independent, private project and not affiliated with any broadcaster. Broadcaster names and trademarks belong to their owners. All shows and preview pictures in the screenshots are made up.',
    privacy: 'This website sets no cookies, contains no statistics and loads nothing from other servers. It is hosted on GitHub Pages; GitHub processes technically necessary data such as your IP address when you visit.',
    caption: 'Screenshot: ',
  },
}

const esc = (s) => s.replaceAll('&', '&amp;').replaceAll('"', '&quot;').replaceAll('<', '&lt;')
const plain = (html) => html.replace(/<[^>]+>/g, ' ').replaceAll('&amp;', '&').replace(/\s+/g, ' ').replace(/ ([.,:;)“”])/g, '$1').trim()

function render(name, lang) {
  const page = pages[name][lang]
  const t = ui[lang]
  const up = '../'.repeat(page.path.split('/').length - 1)
  const to = (n, l = lang) => up + pages[n][l].path || './'
  const own = { ...links, start: to('start'), serie: to('serie'), faq: to('faq') }
  const body = read(here, 'seiten', `${name}.${lang}.html`)
    .replace(/\{\{bild ([^|}]+)\|([^|}]+)(\|sofort)?\}\}/g, (_, img, alt, now) => {
      if (!existsSync(join(here, 'bilder', img + '.webp'))) throw new Error(`Bild fehlt: ${img}`)
      const load = now ? 'fetchpriority="high"' : 'loading="lazy" decoding="async"'
      return `<figure><a class="frame" href="${up}bilder/${img}.webp"><img src="${up}bilder/${img}-klein.webp" srcset="${up}bilder/${img}-klein.webp 910w, ${up}bilder/${img}.webp 1820w" sizes="(max-width:860px) 100vw, 700px" width="1820" height="1260" ${load} alt="${esc(t.caption + alt)}"></a></figure>`
    })
    .replace(/\{\{(\w+)\}\}/g, (_, key) => own[key] ?? fail(`${name}.${lang}: {{${key}}}`))

  const url = URL_ + page.path
  const image = `${URL_}bilder/og-${lang}.png`
  const data = [
    { '@type': 'WebPage', '@id': url, url, name: page.title, description: page.description, inLanguage: lang, isPartOf: { '@type': 'WebSite', name: 'oerr-dl', url: URL_ } },
  ]
  if (name === 'start')
    data.push({ '@type': 'SoftwareApplication', name: 'oerr-dl', url, description: page.description, applicationCategory: 'MultimediaApplication', operatingSystem: 'macOS (Apple Silicon), Windows 10, Windows 11', softwareVersion: version, downloadUrl: links.releases, license: 'https://www.gnu.org/licenses/gpl-3.0.html', isAccessibleForFree: true, offers: { '@type': 'Offer', price: '0', priceCurrency: 'EUR' }, screenshot: `${URL_}bilder/staffel.webp`, sameAs: REPO })
  else
    data.push({ '@type': 'BreadcrumbList', itemListElement: [['oerr-dl', URL_ + pages.start[lang].path], [page.title, url]].map(([n, item], i) => ({ '@type': 'ListItem', position: i + 1, name: n, item })) })
  if (name === 'faq')
    data.push({ '@type': 'FAQPage', inLanguage: lang, mainEntity: [...body.matchAll(/<summary>(.*?)<\/summary>(.*?)<\/details>/gs)].map(([, q, a]) => ({ '@type': 'Question', name: plain(q), acceptedAnswer: { '@type': 'Answer', text: plain(a) } })) })
  if (name === 'serie')
    data.push({ '@type': 'HowTo', name: page.title, description: page.description, inLanguage: lang, step: [...body.matchAll(/<section id="(.+?)"><h2>(.+?)<\/h2>(.*?)<\/section>/gs)].slice(0, -1).map(([, id, n, text], i) => ({ '@type': 'HowToStep', position: i + 1, name: plain(n), url: `${url}#${id}`, text: plain(text) })) })

  const alternates = [...['de', 'en'].map((l) => [l, l]), ['x-default', 'en']].map(([h, l]) => `<link rel="alternate" hreflang="${h}" href="${URL_ + pages[name][l].path}">`).join('\n')
  const other = lang === 'de' ? 'en' : 'de'
  const item = (n, label) => `<a href="${to(n)}"${n === name ? ' aria-current="page"' : ''}>${label}</a>`
  const [h, p, target, label] = t.next[name]
  return `<!doctype html>
<html lang="${lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>${esc(page.title)}</title>
<meta name="description" content="${esc(page.description)}">
<link rel="canonical" href="${url}">
${alternates}
<meta property="og:type" content="website">
<meta property="og:site_name" content="oerr-dl">
<meta property="og:locale" content="${lang === 'de' ? 'de_DE' : 'en_GB'}">
<meta property="og:title" content="${esc(page.title)}">
<meta property="og:description" content="${esc(page.description)}">
<meta property="og:url" content="${url}">
<meta property="og:image" content="${image}">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta name="twitter:card" content="summary_large_image">
<meta name="theme-color" content="#1d4a86">
<link rel="icon" href="${up}icon.png" type="image/png">
<link rel="apple-touch-icon" href="${up}icon.png">
<style>${css}</style>
<script type="application/ld+json">${JSON.stringify({ '@context': 'https://schema.org', '@graph': data }).replaceAll('<', '\\u003c')}</script>
</head>
<body>
<a class="skip" href="#inhalt">${t.skip}</a>
<header class="top"><nav class="wrap" aria-label="${t.nav}"><a class="brand" href="${to('start')}"><img src="${up}icon.png" width="32" height="32" alt="">oerr-dl</a>${item('start', t.home)}${item('serie', t.serie)}${item('faq', t.faq)}<a href="${REPO}">GitHub</a><a class="lang" href="${to(name, other)}" hreflang="${other}" lang="${other}">${t.other}</a></nav></header>
<main id="inhalt">
${body.trim()}
</main>
<aside class="next"><div class="wrap"><div><h2>${h}</h2><p>${p}</p></div><p class="buttons"><a class="button" href="${to(target)}">${label}</a><a class="button second" href="${name === 'start' ? links.releases : to('start')}">${name === 'start' ? t.all : t.home}</a></p></div></aside>
<footer class="wrap"><nav aria-label="Links"><a href="${REPO}">GitHub</a><a href="${links.releases}">${t.all}</a><a href="${REPO}/issues">${t.issues}</a><a href="${REPO}/blob/main/LICENSE">${t.licence}</a></nav>
<p>${t.foot}</p><p>${t.privacy}</p></footer>
</body>
</html>
`
}
function fail(what) {
  throw new Error(`Unbekannter Platzhalter in ${what}`)
}

const css = read(here, 'stil.css').replace(/\n+/g, '')
rmSync(out, { recursive: true, force: true })
mkdirSync(out, { recursive: true })
cpSync(join(here, 'bilder'), join(out, 'bilder'), { recursive: true })
cpSync(join(root, 'src-tauri/icons/128x128@2x.png'), join(out, 'icon.png'))
const all = []
for (const [name, langs] of Object.entries(pages))
  for (const lang of Object.keys(langs)) {
    const dir = join(out, langs[lang].path)
    mkdirSync(dir, { recursive: true })
    writeFileSync(join(dir, 'index.html'), render(name, lang))
    all.push([URL_ + langs[lang].path, langs])
  }
const alt = (langs) => ['de', 'en'].map((l) => `<xhtml:link rel="alternate" hreflang="${l}" href="${URL_ + langs[l].path}"/>`).join('')
writeFileSync(join(out, 'sitemap.xml'), `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">\n${all.map(([u, l]) => `<url><loc>${u}</loc>${alt(l)}</url>`).join('\n')}\n</urlset>\n`)
writeFileSync(join(out, '404.html'), `<!doctype html><html lang="de"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><meta name="robots" content="noindex"><title>Seite nicht gefunden</title><style>${css}</style><main class="wrap head"><h1>Diese Seite gibt es nicht</h1><p class="lead"><a href="/oerr-dl/">Zur Startseite von oerr-dl</a></p><p lang="en"><a href="/oerr-dl/en/">This page does not exist. Go to the English home page</a></p></main></html>\n`)
console.log(`${all.length} Seiten für Version ${version} in dist/site`)

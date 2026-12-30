// Bildschirmfotos der Projektseite: startet die echte Oberfläche mit erfundenen Daten (mock.js) und fotografiert sie.
// Aufruf: npm --prefix ui run build && PLAYWRIGHT=<Ordner mit playwright> node site/demo/bilder.mjs
import { readFileSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { createRequire } from 'node:module'
import { dirname, extname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const dist = join(here, '../../ui/dist')
const out = process.env.OUT ?? join(here, '../bilder')
const { chromium } = createRequire(resolve(process.env.PLAYWRIGHT ?? '.', 'x.js'))('playwright')
const version = readFileSync(join(here, '../../Cargo.toml'), 'utf8').match(/\[workspace\.package\][^[]*?version = "(.+?)"/s)[1]

const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml' }
const server = createServer((req, res) => {
  const path = new URL(req.url, 'http://x').pathname
  try {
    let body = readFileSync(path === '/mock.js' ? join(here, 'mock.js') : join(dist, path === '/' ? 'index.html' : path))
    if (path === '/') body = body.toString().replace('<head>', '<head><script src="/mock.js"></script>')
    res.writeHead(200, { 'content-type': types[extname(path)] ?? 'text/html' }).end(body)
  } catch {
    res.writeHead(404).end()
  }
}).listen(0, '127.0.0.1')
await new Promise((r) => server.once('listening', r))
const base = `http://127.0.0.1:${server.address().port}/`

const search = async (p, text) => {
  await p.fill('.search-input', text)
  await p.click('.searchbar button[type=submit]')
  await p.waitForSelector('.results .row')
}
const series = (p) => search(p, 'Die Inselwerft')
const chooseSeason = async (p) => {
  await p.locator('.sidebar label', { hasText: 'Die Inselwerft' }).click()
  await p.locator('.sidebar .chip', { hasText: /^1/ }).first().click()
}
const all = (p) => p.getByRole('button', { name: 'Alle auswählen' }).click()

/** Name: [Adresse, Handlung, Optionen] */
const shots = {
  garten: ['s=garten', async (p) => { await search(p, 'Garten'); await p.locator('.results .row').nth(1).hover({ position: { x: 420, y: 30 } }); await p.waitForSelector('.hover-card .thumb') }],
  suche: ['', series],
  staffel: ['', async (p) => { await series(p); await chooseSeason(p); await p.getByRole('button', { name: 'Ausgewählte Staffeln laden' }).click(); await p.waitForFunction(() => document.querySelectorAll('.results .row').length === 8); await all(p) }],
  version: ['voll', async (p) => { await series(p); await all(p); await p.click('.results-head button.primary'); await p.getByLabel('Nach dem Laden umcodieren').check(); await p.getByLabel(/^AV1 – Platzsparer extrem/).check() }],
  laden: ['voll&q=laden', series, { queue: 490 }],
  umcodieren: ['voll&q=umcodieren', series, { queue: 490 }],
  fertig: ['voll&q=fertig', series, { queue: 490 }],
  abo: ['s=garten', async (p) => { await search(p, 'Garten'); await p.click('.saved > button') }],
  hilfe: ['s=garten', async (p) => { await search(p, 'Garten'); await p.keyboard.press('F1'); await p.getByRole('button', { name: 'Platz sparen durch Umcodieren' }).first().click() }],
}
const only = process.argv.slice(2)
const browser = await chromium.launch()
await Promise.all(
  Object.entries(shots).filter(([name]) => !only.length || only.includes(name)).map(async ([name, [query, act, o = {}]]) => {
    const page = await browser.newPage({ viewport: { width: 1040, height: 720 }, deviceScaleFactor: 2, locale: 'de-DE', timezoneId: 'Europe/Berlin' })
    page.on('pageerror', (e) => console.error(name, e.message))
    await page.addInitScript((queue) => localStorage.setItem('oerr-dl.ansicht', JSON.stringify({ queue })), o.queue ?? 190)
    await page.goto(`${base}?v=${version}&${query}`)
    await act(page)
    // Chromium zeigt Datumsfelder in der Sprache des Systems; auf dem Foto soll es Deutsch sein.
    await page.evaluate(() => document.querySelectorAll('input[type=date]').forEach((i) => Object.assign(i, { type: 'text', placeholder: 'tt.mm.jjjj' })))
    await page.waitForTimeout(400)
    if (await page.locator('.toast').count()) console.error(name, await page.locator('.toast').allTextContents())
    const png = (await page.screenshot()).toString('base64')
    const tool = await browser.newPage()
    for (const [suffix, width] of [['', 1820], ['-klein', 910]]) {
      const webp = await tool.evaluate(async ([data, width]) => {
        const img = new Image()
        img.src = 'data:image/png;base64,' + data
        await img.decode()
        const c = Object.assign(document.createElement('canvas'), { width, height: (width * 720) / 1040 })
        const ctx = c.getContext('2d')
        ctx.imageSmoothingQuality = 'high'
        ctx.drawImage(img, 0, 0, c.width, c.height)
        return c.toDataURL('image/webp', 0.84).split(',')[1]
      }, [png, width])
      writeFileSync(join(out, name + suffix + '.webp'), Buffer.from(webp, 'base64'))
    }
    if (process.env.PNG) writeFileSync(join(process.env.PNG, name + '.png'), Buffer.from(png, 'base64'))
    await tool.close()
    await page.close()
  }),
)

// Vorschaubilder für geteilte Links
const icon = readFileSync(join(here, '../../src-tauri/icons/128x128@2x.png')).toString('base64')
const picture = readFileSync(join(out, 'staffel.webp')).toString('base64')
for (const [lang, title, sub] of [
  ['de', 'Sendungen aus der Mediathek auf deinem Rechner', 'Kostenlos für Mac und Windows'],
  ['en', 'Save shows from German-language broadcasters', 'Free for Mac and Windows'],
]) {
  const page = await browser.newPage({ viewport: { width: 1200, height: 630 } })
  await page.setContent(`<body style="margin:0;height:630px;overflow:hidden;position:relative;background:#1d4a86;color:#fff;font-family:-apple-system,'Segoe UI',sans-serif">
    <div style="position:absolute;left:64px;top:64px;width:500px"><img width="104" src="data:image/png;base64,${icon}" style="border-radius:24px;box-shadow:0 0 0 2px #ffffff55">
    <div style="font-size:34px;font-weight:700;margin:26px 0 14px;color:#ffb01f">oerr-dl</div><div style="font-size:54px;line-height:1.1;font-weight:750">${title}</div><div style="font-size:28px;margin-top:24px;color:#d6e4f7">${sub}</div></div>
    <img src="data:image/webp;base64,${picture}" style="position:absolute;left:620px;top:90px;width:1000px;border-radius:14px;box-shadow:0 24px 70px #0007">`)
  await page.waitForTimeout(200)
  await page.screenshot({ path: join(out, `og-${lang}.png`) })
}
await browser.close()
server.close()

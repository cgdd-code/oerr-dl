// Entfernt fremde Texte aus den aufgezeichneten Sender-Antworten in tests/fixtures: Beschreibungen, Bildnachweise,
// Namen und ganze Webseiten sind urheberrechtlich geschützt oder personenbezogen und für die Tests nicht nötig.
// Titel, Kennungen und Adressen bleiben. Nach jeder neuen Aufzeichnung ausführen; mit --check wird nur geprüft.
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', 'tests', 'fixtures')
const TEXT = 'Platzhalter: Text für die Veröffentlichung entfernt.'
const PROSE =
  /synopsis|description|teaser_?text|^teaser$|caption|^lead|^text|alt(text)?$|producer|imageSource|copyright|persons?|credits?|cast|crew|mailto|imageTitle|^nol_c(7|9|15)$|^co$/i
// Innerhalb von Bild- und Personenangaben auch Titel, Namen und Quellen.
const CREDIT = /image|^aspect\d|actor|crew|author/i
const CREDIT_TEXT = /^(title|name|role|source|function)$/i
const isLink = (s) => /^(https?:|urn:|\/\/|\/|[\w-]+$)/.test(s)

function clean(value, key, credit = false) {
  if (Array.isArray(value)) return value.map((v) => clean(v, key, credit))
  if (value && typeof value === 'object')
    return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, clean(v, k, credit || CREDIT.test(key))]))
  if (typeof value !== 'string' || value === '') return value
  if (credit && CREDIT_TEXT.test(key) && !/^(https?:|urn:|\/)/.test(value)) return TEXT
  if (isLink(value)) return value
  if (/ Film von /.test(value)) return value.replace(/ Film von .*/s, ' Film von …')
  // Lange Fließtexte auch unter unbekannten Namen.
  return PROSE.test(key) || (value.length > 160 && value.split(' ').length > 15) ? TEXT : value
}

/** Von Webseiten bleibt nur, was die Provider daraus lesen; Zugangstoken werden ersetzt. */
function cleanPage(html) {
  const parts = []
  if (/appToken/.test(html))
    parts.push('<script>{"appToken":{"apiToken":"beispieltoken","expiresAt":"2099-01-01T00:00:00.000Z"}}</script>')
  else if (/apiToken/.test(html)) parts.push("<script>apiToken: 'beispieltoken'</script>")
  for (const id of new Set([...html.matchAll(/subCollectionId(?:=|\\u003d)(RC-\d{6})/g)].map((m) => m[1])))
    parts.push(`<a href="?subCollectionId=${id}"></a>`)
  return `<!doctype html>\n${parts.join('\n')}\n`
}

const check = process.argv.includes('--check')
const dirty = []
for (const dir of readdirSync(ROOT, { withFileTypes: true })) {
  if (!dir.isDirectory() || dir.name === 'media') continue
  for (const name of readdirSync(join(ROOT, dir.name))) {
    if (name === 'index.json' || !/\.(json|html)$/.test(name)) continue
    const file = join(ROOT, dir.name, name)
    const old = readFileSync(file, 'utf8')
    const fresh = name.endsWith('.html') ? cleanPage(old) : JSON.stringify(clean(JSON.parse(old), '')) + '\n'
    if (fresh === old) continue
    dirty.push(`${dir.name}/${name}`)
    if (!check) writeFileSync(file, fresh)
  }
}
if (check && dirty.length) {
  console.error(`Fremde Texte in den Fixtures, bitte node scripts/clean-fixtures.mjs ausführen:\n${dirty.join('\n')}`)
  process.exit(1)
}
console.log(check ? 'Fixtures sind bereinigt.' : `${dirty.length} Dateien bereinigt.`)

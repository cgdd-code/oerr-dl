// Lizenztexte der npm-Pakete, die in der Oberfläche landen (für THIRD-PARTY-LICENSES).
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const ui = join(dirname(fileURLToPath(import.meta.url)), '..', 'ui')
const read = (dir) => JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'))

/** Wie Node: erst im Paket selbst, dann in den Ordnern darüber. */
function find(name, from) {
  for (let dir = from; dir.length >= ui.length; dir = dirname(dir)) {
    const hit = join(dir, 'node_modules', name)
    if (existsSync(join(hit, 'package.json'))) return hit
  }
  throw new Error(`${name} fehlt – zuerst „npm --prefix ui ci“ ausführen`)
}

const found = new Map()
function visit(name, from) {
  const dir = find(name, from)
  if (found.has(dir)) return
  const pkg = read(dir)
  found.set(dir, pkg)
  for (const dep of Object.keys(pkg.dependencies ?? {})) visit(dep, dir)
}
for (const name of Object.keys(read(ui).dependencies)) visit(name, ui)

const entries = [...found].sort(([, a], [, b]) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0))
for (const [dir, pkg] of entries) {
  const files = readdirSync(dir).filter((f) => /^(licen[cs]e|copying|notice)/i.test(f)).sort()
  if (!files.some((f) => !/^notice/i.test(f))) throw new Error(`${pkg.name}: kein Lizenztext gefunden`)
  const repo = typeof pkg.repository === 'string' ? pkg.repository : pkg.repository?.url
  console.log('='.repeat(80))
  console.log(`${pkg.license}\n\n- ${pkg.name} ${pkg.version}${repo ? ` (${repo})` : ''}\n`)
  for (const f of files) console.log(readFileSync(join(dir, f), 'utf8').replaceAll('\r\n', '\n').trim() + '\n')
}

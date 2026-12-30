import type { Quality, VariantKind } from '../api'
import { kindLabel, qualityLabel } from '../format'
import { usePick } from '../state/store'
import { Icon } from './Icon'
import { CompleteSeasons } from './SeasonLoader'

const FILTER_KINDS: VariantKind[] = ['audioDescription', 'signLanguage', 'originalVersion', 'clearSpeech']
const QUALITIES: Quality[] = ['low', 'normal', 'hd', 'fhd', 'uhd']

function toggle<T>(list: T[], v: T): T[] {
  return list.includes(v) ? list.filter((x) => x !== v) : [...list, v]
}

const num = (s: string) => (s.trim() === '' ? null : Math.max(0, Number(s)))

export function FilterSidebar() {
  const { filter, setFilter, resetFilter, results, hideDownloaded, setHideDownloaded, setLayout } = usePick('filter', 'setFilter', 'resetFilter', 'results', 'hideDownloaded', 'setHideDownloaded', 'setLayout')
  const f = results?.facets
  // Auch bekannte Staffeln ohne bisherige Treffer anbieten; sie lassen sich gezielt laden.
  const found = new Map(f?.seasons)
  const seasons = [...new Set([...found.keys(), ...(results?.seasons.known ?? []), ...filter.seasons])].sort((a, b) => a - b)
  const contradictory =
    filter.minQuality && filter.maxQuality && QUALITIES.indexOf(filter.minQuality) > QUALITIES.indexOf(filter.maxQuality)
  if (!results || results.total === 0) {
    return <aside className="sidebar empty">Filter erscheinen nach einer Suche.</aside>
  }
  return (
    <aside className="sidebar">
      <div className="sidebar-head">
        <button className="icon" title="Filter ausblenden" aria-label="Filter ausblenden" onClick={() => setLayout({ sidebarOpen: false })}>
          <Icon name="left" />
        </button>
        <strong>Filter</strong>
        <span className="spacer" />
        <button className="link" onClick={resetFilter}>
          zurücksetzen
        </button>
      </div>
      <input
        type="search"
        placeholder="In Treffern filtern (-wort schließt aus)"
        title="Alle Wörter müssen vorkommen. -wort schließt aus, &quot;genaue Wortfolge&quot;, /regulärer Ausdruck/"
        aria-invalid={results.invalidText}
        value={filter.text}
        onChange={(e) => setFilter({ text: e.target.value })}
      />

      {results.invalidText && <p className="hint err">Der Ausdruck zwischen den Schrägstrichen ist fehlerhaft und wird nicht angewendet.</p>}

      <Section title="Sender">
        {f?.senders.map(([s, n]) => (
          <Check key={s} label={s} count={n} checked={filter.senders.includes(s)} onChange={() => setFilter({ senders: toggle(filter.senders, s) })} />
        ))}
      </Section>

      {!!f?.series.length && (
        <Section title="Serie / Thema" scroll>
          {f.series.map(([s, n]) => (
            <Check key={s} label={s} count={n} checked={filter.series.includes(s)} onChange={() => setFilter({ series: toggle(filter.series, s) })} />
          ))}
        </Section>
      )}

      {seasons.length > 0 && (
        <Section title="Staffel">
          <div className="chips">
            {seasons.map((s) => (
              <button
                key={s}
                className={`chip ${filter.seasons.includes(s) ? 'on' : ''} ${found.has(s) ? '' : 'unloaded'}`}
                title={found.has(s) ? `${found.get(s)} Treffer` : 'Noch keine Treffer geladen'}
                onClick={() => setFilter({ seasons: toggle(filter.seasons, s) })}
              >
                {s}
              </button>
            ))}
          </div>
          <CompleteSeasons />
          <div className="range">
            Folge
            <input type="number" min={0} placeholder="von" value={filter.episodeFrom ?? ''} onChange={(e) => setFilter({ episodeFrom: num(e.target.value) })} />
            –
            <input type="number" min={0} placeholder="bis" value={filter.episodeTo ?? ''} onChange={(e) => setFilter({ episodeTo: num(e.target.value) })} />
          </div>
        </Section>
      )}

      <Section title="Zeitraum">
        <div className="range">
          <input type="date" value={filter.dateFrom ?? ''} onChange={(e) => setFilter({ dateFrom: e.target.value || null })} />
          –
          <input type="date" value={filter.dateTo ?? ''} onChange={(e) => setFilter({ dateTo: e.target.value || null })} />
        </div>
      </Section>

      <Section title="Dauer (Minuten)">
        <div className="range">
          <input
            type="number"
            min={0}
            placeholder="min"
            value={filter.minDurationSecs != null ? filter.minDurationSecs / 60 : ''}
            onChange={(e) => setFilter({ minDurationSecs: num(e.target.value) != null ? num(e.target.value)! * 60 : null })}
          />
          –
          <input
            type="number"
            min={0}
            placeholder="max"
            value={filter.maxDurationSecs != null ? filter.maxDurationSecs / 60 : ''}
            onChange={(e) => setFilter({ maxDurationSecs: num(e.target.value) != null ? num(e.target.value)! * 60 : null })}
          />
        </div>
      </Section>

      <Section title="Qualität mindestens">
        <select value={filter.minQuality ?? ''} onChange={(e) => setFilter({ minQuality: (e.target.value || null) as Quality | null })}>
          <option value="">egal</option>
          {QUALITIES.slice(1).map((q) => (
            <option key={q} value={q}>
              {qualityLabel[q]}
              {f?.qualities.find(([x]) => x === q) ? ` (${f.qualities.find(([x]) => x === q)![1]})` : ''}
            </option>
          ))}
        </select>
      </Section>

      <Section title="Qualität höchstens">
        <select value={filter.maxQuality ?? ''} onChange={(e) => setFilter({ maxQuality: (e.target.value || null) as Quality | null })}>
          <option value="">egal</option>
          {QUALITIES.slice(0, -1).map((q) => (
            <option key={q} value={q}>
              {qualityLabel[q]}
            </option>
          ))}
        </select>
        {contradictory && <p className="hint">„Mindestens“ liegt über „höchstens“ – so passt keine Version.</p>}
      </Section>

      <Section title="Fassungen">
        {FILTER_KINDS.map((k) => (
          <Check
            key={k}
            label={`nur mit ${kindLabel[k]}`}
            checked={filter.variantKinds.includes(k)}
            onChange={() => setFilter({ variantKinds: toggle(filter.variantKinds, k) })}
          />
        ))}
      </Section>

      <Section title="Weitere">
        <Check label="nur Serienfolgen" checked={filter.seriesOnly} onChange={() => setFilter({ seriesOnly: !filter.seriesOnly })} />
        <Check label="nur mit Untertiteln" checked={filter.subtitlesOnly} onChange={() => setFilter({ subtitlesOnly: !filter.subtitlesOnly })} />
        <Check label="Trailer anzeigen" checked={filter.includeTrailers} onChange={() => setFilter({ includeTrailers: !filter.includeTrailers })} />
        <Check label="Doppelte anzeigen" checked={filter.showDuplicates} onChange={() => setFilter({ showDuplicates: !filter.showDuplicates })} />
        <Check label="Heruntergeladene ausblenden" checked={hideDownloaded} onChange={() => setHideDownloaded(!hideDownloaded)} />
      </Section>
    </aside>
  )
}

function Section({ title, children, scroll }: { title: string; children: React.ReactNode; scroll?: boolean }) {
  return (
    <details className="section" open>
      <summary>{title}</summary>
      <div className={scroll ? 'scroll' : undefined}>{children}</div>
    </details>
  )
}

function Check({ label, count, checked, onChange }: { label: string; count?: number; checked: boolean; onChange: () => void }) {
  return (
    <label className="check">
      <input type="checkbox" checked={checked} onChange={onChange} />
      <span className="label">{label}</span>
      {count != null && <span className="count">{count}</span>}
    </label>
  )
}

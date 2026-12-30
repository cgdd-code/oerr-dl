import { useEffect, useState } from 'react'
import { api, isUrl } from '../api'
import { HELP } from '../help'
import { Icon } from './Icon'
import { SavedSearches } from './SavedSearches'
import { ALL_PROVIDERS, providerLabel, usePick } from '../state/store'

/** Suchfeld für Begriffe oder Mediathek-Adressen (auch per Drag & Drop / Einfügen). */
export function SearchBar() {
  const { query, setQuery, submit, busy, providers, toggleProvider, setSettingsOpen, setHistoryOpen, setHelp } = usePick('query', 'setQuery', 'submit', 'busy', 'providers', 'toggleProvider', 'setSettingsOpen', 'setHistoryOpen', 'setHelp')
  const [recent, setRecent] = useState<string[]>([])

  useEffect(() => {
    void Promise.all([api.recent('query'), api.recent('url')])
      .then(([q, u]) => setRecent([...u.slice(0, 5), ...q.slice(0, 10)]))
      .catch(() => {})
  }, [busy])

  const url = isUrl(query)
  const canSubmit = !!query.trim() && (url || providers.length > 0)
  return (
    <form
      className="searchbar"
      onSubmit={(e) => {
        e.preventDefault()
        void submit()
      }}
    >
      <input
        className="search-input"
        type="search"
        list="recent-searches"
        placeholder="Suchbegriff oder Mediathek-Adresse (z. B. https://www.zdf.de/serien/…)"
        value={query}
        autoFocus
        onChange={(e) => setQuery(e.target.value)}
        onKeyDown={(e) => {
          // Auch während des Ladens: Die neue Suche löst die alte ab.
          if (e.key === 'Enter' && busy && canSubmit) {
            e.preventDefault()
            void submit()
          }
        }}
      />
      <datalist id="recent-searches">
        {recent.map((r) => (
          <option key={r} value={r} />
        ))}
      </datalist>
      <div className="provider-toggles" role="group" aria-label="Sender" aria-disabled={url}>
        {ALL_PROVIDERS.map((p) => (
          <label key={p} className={`chip ${providers.includes(p) ? 'on' : ''}`} title={url ? 'Bei Adressen wird der Sender erkannt' : undefined}>
            <input type="checkbox" checked={providers.includes(p)} disabled={url} onChange={() => toggleProvider(p)} />
            {providerLabel[p]}
          </label>
        ))}
      </div>
      {busy ? (
        <button type="button" title="Bricht nur das Laden der Treffer ab, nicht die Downloads" onClick={() => void api.cancelLoading()}>
          Abbrechen
        </button>
      ) : (
        <button className="primary" type="submit" disabled={!canSubmit}>
          {url ? 'Adresse öffnen' : 'Suchen'}
        </button>
      )}
      <SavedSearches />
      <button type="button" className="icon" title="Verlauf" aria-label="Verlauf" onClick={() => setHistoryOpen(true)}>
        <Icon name="history" />
      </button>
      <button type="button" className="icon" title="Einstellungen" aria-label="Einstellungen" onClick={() => setSettingsOpen(true)}>
        <Icon name="settings" />
      </button>
      <button type="button" className="icon" title="Anleitung (F1)" aria-label="Anleitung" onClick={() => setHelp(HELP.start)}>
        <Icon name="help" />
      </button>
    </form>
  )
}

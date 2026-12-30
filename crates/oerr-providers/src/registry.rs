//! Registry aller Provider: Zuordnung von URLs und parallele Suche über mehrere Sender.

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use futures::stream::FuturesUnordered;
use oerr_core::{MediaItem, Provider};
use tokio::sync::watch;

use crate::http::{HttpClient, ReqwestClient};
use crate::polite::{self, Polite, Slowdown};
use crate::util::{UNRELATED, title_rank, youth_restriction};
use crate::{
    CollectionLink, MediaProvider, ProviderError, Resolved, Result, SearchPage, ard, arte, dreisat,
    dw, srf, zdf,
};

/// Ergebnis einer Suche bei einem einzelnen Sender.
#[derive(Debug)]
pub struct ProviderSearch {
    pub provider: Provider,
    pub result: Result<SearchPage>,
    /// Alter der Trefferliste, falls sie nicht neu abgefragt wurde.
    pub age: Option<Duration>,
}

/// Sammlung der verfügbaren Provider.
pub struct Registry {
    providers: Vec<Arc<dyn MediaProvider>>,
    slowdowns: watch::Receiver<Vec<Slowdown>>,
}

impl Registry {
    /// Alle Provider mit gemeinsamem HTTP-Client.
    pub fn new(http: Arc<dyn HttpClient>) -> Self {
        Registry {
            providers: vec![
                Arc::new(zdf::Zdf::new(http.clone())),
                Arc::new(ard::Ard::new(http.clone())),
                Arc::new(arte::Arte::new(http.clone())),
                Arc::new(dreisat::Dreisat::new(http.clone())),
                Arc::new(dw::Dw::new(http.clone())),
                Arc::new(srf::Srf::new(http)),
            ],
            slowdowns: watch::channel(vec![]).1,
        }
    }

    /// Produktive Registry: merkt sich Antworten und wartet, wenn ein Sender Anfragen ablehnt.
    pub fn with_default_client() -> Self {
        let http = Polite::new(ReqwestClient::new());
        let slowdowns = http.status();
        Registry {
            slowdowns,
            ..Self::new(Arc::new(http))
        }
    }

    /// Sender, die gerade bremsen.
    pub fn slowdowns(&self) -> watch::Receiver<Vec<Slowdown>> {
        self.slowdowns.clone()
    }

    pub fn providers(&self) -> impl Iterator<Item = Provider> + '_ {
        self.providers.iter().map(|p| p.provider())
    }

    pub fn get(&self, provider: Provider) -> Option<Arc<dyn MediaProvider>> {
        self.providers
            .iter()
            .find(|p| p.provider() == provider)
            .cloned()
    }

    /// Provider, der eine Seiten-URL auflösen kann.
    pub fn for_url(&self, url: &str) -> Option<Arc<dyn MediaProvider>> {
        self.providers.iter().find(|p| p.handles_url(url)).cloned()
    }

    /// Löst eine URL mit dem passenden Provider auf.
    pub async fn resolve_url(&self, url: &str) -> Result<Resolved> {
        let p = self
            .for_url(url)
            .ok_or_else(|| ProviderError::UnsupportedUrl(url.to_string()))?;
        p.resolve_url(url).await
    }

    /// Holt eine Sendung neu, siehe [`MediaProvider::refresh`].
    pub async fn refresh(&self, item: &MediaItem) -> Result<MediaItem> {
        let provider = self
            .get(item.provider)
            .ok_or_else(|| ProviderError::UnsupportedUrl(item.page_url.clone()))?;
        let mut fresh = polite::fresh(provider.refresh(item)).await?;
        // Nicht jede Antwort nennt die Altersgrenze (ARTE).
        if fresh.restriction.is_none() {
            fresh.restriction = youth_restriction(None, item.youth_age());
        }
        Ok(fresh)
    }

    /// Sucht parallel bei den gewählten Sendern (leer = alle). Fehler einzelner Sender
    /// werden je Sender zurückgegeben und brechen die übrigen Suchen nicht ab. `on_done` erhält
    /// jede Antwort, sobald sie da ist, noch ohne die bewerteten Serienvorschläge.
    pub async fn search(
        &self,
        query: &str,
        providers: &[Provider],
        mut on_done: impl FnMut(&ProviderSearch),
    ) -> Vec<ProviderSearch> {
        let selected: Vec<_> = self
            .providers
            .iter()
            .filter(|p| providers.is_empty() || providers.contains(&p.provider()))
            .cloned()
            .collect();
        let mut running: FuturesUnordered<_> = (selected.iter().enumerate())
            .map(|(i, p)| async move {
                let (result, age) =
                    polite::with_age(polite::impatient(p.search(query, None))).await;
                let found = ProviderSearch {
                    provider: p.provider(),
                    result,
                    age,
                };
                (i, found)
            })
            .collect();
        let mut found = Vec::new();
        while let Some((i, search)) = running.next().await {
            on_done(&search);
            found.push((i, search));
        }
        found.sort_by_key(|(i, _)| *i);
        let mut found: Vec<ProviderSearch> = found.into_iter().map(|(_, s)| s).collect();
        suggest(
            query,
            found.iter_mut().filter_map(|s| s.result.as_mut().ok()),
        );
        found
    }
}

/// Bestimmt die Serienvorschläge: ergänzt die Serien, zu denen gefundene Folgen gehören, und
/// lässt Titel ohne Bezug zum Suchbegriff weg, sobald es irgendwo passende gibt.
fn suggest<'a>(query: &str, pages: impl Iterator<Item = &'a mut SearchPage>) {
    let mut pages: Vec<_> = pages.collect();
    for page in &mut pages {
        for c in &mut page.collections {
            c.title = c.title.trim().to_string();
            c.rank = title_rank(query, &c.title);
        }
        for s in &page.series {
            let rank = title_rank(query, &s.title);
            if rank < UNRELATED && !page.collections.iter().any(|c| c.url == s.url) {
                page.collections.push(CollectionLink {
                    provider: s.provider,
                    title: s.title.clone(),
                    url: s.url.clone(),
                    rank,
                });
            }
        }
    }
    let related = |c: &CollectionLink| c.rank < UNRELATED;
    let any = pages.iter().any(|p| p.collections.iter().any(related));
    for page in &mut pages {
        page.collections.retain(|c| !any || related(c));
        page.collections.sort_by_key(|c| c.rank);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::FixtureClient;

    fn link(title: &str) -> CollectionLink {
        CollectionLink {
            provider: Provider::Zdf,
            title: title.into(),
            url: title.into(),
            rank: 0,
        }
    }

    #[test]
    fn suggestions_match_the_query() {
        let mut zdf = SearchPage {
            collections: vec![link("James Bond 007"), link("Luftkrieg ")],
            ..Default::default()
        };
        let mut ard = SearchPage {
            series: ["Verrückt nach Meer", "Mare TV"]
                .map(|title| crate::SeriesLink {
                    provider: Provider::Ard,
                    title: title.into(),
                    url: title.into(),
                    seasons: vec![1],
                })
                .to_vec(),
            ..Default::default()
        };
        // Ohne passenden Titel bleibt, was der Sender selbst vorschlägt.
        suggest("verrückt nach Meer", [&mut zdf].into_iter());
        assert_eq!(zdf.collections.len(), 2);
        suggest("verrückt nach Meer", [&mut zdf, &mut ard].into_iter());
        assert!(zdf.collections.is_empty());
        assert_eq!(ard.collections.len(), 1);
        assert_eq!(ard.collections[0].title, "Verrückt nach Meer");
        assert_eq!(ard.collections[0].rank, 0);
    }

    #[test]
    fn url_routing() {
        let r = Registry::new(Arc::new(FixtureClient::open("/nonexistent")));
        let p = |u: &str| r.for_url(u).map(|p| p.provider());
        assert_eq!(
            p("https://www.zdf.de/serien/das-traumschiff-104?staffel=1"),
            Some(Provider::Zdf)
        );
        assert_eq!(
            p("https://www.ardmediathek.de/video/x/y/z/abc"),
            Some(Provider::Ard)
        );
        assert_eq!(
            p("https://www.arte.tv/de/videos/RC-022917/x/"),
            Some(Provider::Arte)
        );
        assert_eq!(
            p("https://www.3sat.de/kultur/kulturzeit"),
            Some(Provider::Dreisat)
        );
        assert_eq!(
            p("https://www.dw.com/de/x/video-80269062"),
            Some(Provider::Dw)
        );
        assert_eq!(p("https://www.srf.ch/news"), None);
        assert_eq!(p("https://example.org/"), None);
    }

    #[tokio::test]
    async fn search_reports_errors_per_provider() {
        let r = Registry::new(Arc::new(FixtureClient::open("/nonexistent")));
        let mut reported = Vec::new();
        let wanted = [Provider::Ard, Provider::Arte];
        let results = r.search("x", &wanted, |s| reported.push(s.provider)).await;
        assert_eq!(reported.len(), 2);
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|s| s.result.is_err()));
    }
}

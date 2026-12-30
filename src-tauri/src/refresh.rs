//! Verbindet die Warteschlange mit den Sendern: holt abgelaufene Stream-Adressen neu.

use std::sync::Arc;

use futures::future::BoxFuture;
use oerr_core::MediaItem;
use oerr_downloader::{DownloadError, Refresher, Result};
use oerr_providers::{HttpError, ProviderError, Registry};

pub struct ProviderRefresher(pub Arc<Registry>);

impl Refresher for ProviderRefresher {
    fn refresh<'a>(&'a self, item: &'a MediaItem) -> BoxFuture<'a, Result<MediaItem>> {
        Box::pin(async { self.0.refresh(item).await.map_err(translate) })
    }
}

fn translate(e: ProviderError) -> DownloadError {
    match e {
        ProviderError::NotFound => DownloadError::Gone,
        ProviderError::Http(e) if e.is_unavailable() => DownloadError::Gone,
        ProviderError::Http(HttpError::Status { status, .. }) => DownloadError::Http(status),
        ProviderError::Http(e) => DownloadError::Network(e.to_string()),
        ProviderError::Busy => DownloadError::Network(e.to_string()),
        e => DownloadError::Content(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oerr_core::{Restriction, StreamFormat};
    use oerr_downloader::{DownloadManager, JobSpec, JobState};
    use std::time::Duration;

    /// Live, tagsüber: Der Sender entscheidet, auch wenn der Eintrag nichts von der Sperre weiß.
    /// Daneben wird eine abgelaufene Adresse erneuert und der Download damit begonnen.
    #[tokio::test]
    #[ignore = "Netzwerk"]
    async fn live_sender_decides() {
        const URLS: [&str; 3] = [
            "https://www.ardmediathek.de/video/Y3JpZDovL3pkZi5kZS9QUk9EMS9TQ01TX2NlMzYwNDBjLWRiMzAtNGU0YS04MTQxLTNjOTMzZTM2ZTVkOA",
            "https://www.zdf.de/video/dokus/das-grosse-grauen-100/das-grosse-grauen---deutsche-serienmoerder-100",
            "https://www.zdf.de/video/serien/das-traumschiff-104/bangkok-112",
        ];
        let dir = std::env::temp_dir().join(format!("oerr-live-refresh-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let registry = Arc::new(Registry::with_default_client());
        let mut wish = None;
        let mut specs = vec![];
        for (n, url) in URLS.iter().enumerate().rev() {
            let mut item = registry.resolve_url(url).await.unwrap().items.remove(0);
            if let Some(Restriction::Age { blocked, .. }) = &mut item.restriction {
                assert!(*blocked, "nur tagsüber aussagekräftig");
                *blocked = false;
            }
            let mp4 = item.variants.iter().find(|v| v.format == StreamFormat::Mp4);
            let mut variant = mp4.cloned().or(wish.clone()).unwrap();
            variant.url = if n == 2 {
                "https://rodlzdf-a.akamaihd.net/none/abgelaufen.mp4".into()
            } else {
                String::new()
            };
            wish = Some(variant.clone());
            specs.push(JobSpec {
                item,
                variant,
                target: dir.join(format!("{n}.mp4")),
                subtitle: None,
                max_height: None,
                convert: None,
                want_subtitle: false,
                new_dirs: vec![],
            });
        }
        let m = DownloadManager::new(Default::default(), oerr_downloader::default_client(), None);
        m.set_refresher(Arc::new(ProviderRefresher(registry)));
        tokio::spawn(m.clone().run());
        m.add(specs);
        m.start();
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let j = m.snapshot();
            if j[0].progress.downloaded > 0 && j[1..].iter().all(|j| j.not_before.is_some()) {
                break;
            }
        }
        let jobs = m.snapshot();
        for j in &jobs {
            eprintln!(
                "{}: {:?}, wartet bis {:?}, {} Bytes, {:?}",
                j.spec.item.title, j.state, j.not_before, j.progress.downloaded, j.last_error
            );
        }
        m.pause_all();
        assert!(jobs[0].progress.downloaded > 0);
        for j in &jobs[1..] {
            assert_eq!(j.state, JobState::Queued);
            assert!(j.not_before.is_some() && j.progress.downloaded == 0);
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}

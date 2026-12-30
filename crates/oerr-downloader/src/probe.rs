//! Prüft vor dem Download, ob Versionen wirklich abrufbar sind, und liest die in HLS-Streams
//! enthaltenen Auflösungen aus.

use std::collections::HashMap;
use std::time::Duration;

use futures::StreamExt;
use oerr_core::availability::{CheckedVariant, VariantStatus};
use oerr_core::{Quality, StreamFormat, Variant};
use reqwest::StatusCode;
use reqwest::header::{CONTENT_LENGTH, CONTENT_RANGE, RANGE};

use crate::error::{DownloadError, Result, Retry};
use crate::{hls, http};

const CONCURRENCY: usize = 12;
const TIMEOUT: Duration = Duration::from_secs(10);

/// Prüft alle Versionen und liefert die Ergebnisse je URL. `on_done` erhält die Zahl der
/// bereits geprüften URLs.
pub async fn probe_all(
    client: &reqwest::Client,
    variants: Vec<Variant>,
    on_done: impl Fn(usize),
) -> HashMap<String, Vec<CheckedVariant>> {
    let mut results = HashMap::new();
    let mut checks = futures::stream::iter(variants.into_iter().map(|v| {
        let client = client.clone();
        async move { (v.url.clone(), probe(&client, v).await) }
    }))
    .buffer_unordered(CONCURRENCY);
    while let Some((url, checked)) = checks.next().await {
        results.insert(url, checked);
        on_done(results.len());
    }
    results
}

/// Prüft eine Version. Ein HLS-Stream ergibt einen Eintrag je enthaltener Auflösung.
pub async fn probe(client: &reqwest::Client, variant: Variant) -> Vec<CheckedVariant> {
    let check = async {
        match variant.format {
            StreamFormat::Mp4 => file_size(client, &variant.url).await.map(|s| (s, vec![])),
            // Hat yt-dlp gerade erst ermittelt.
            StreamFormat::Ytdlp => Ok((None, vec![])),
            StreamFormat::Hls => {
                let playlist = http::fetch_text(client, &variant.url).await?;
                Ok((None, hls::heights(&playlist)?))
            }
        }
    };
    let result = tokio::time::timeout(TIMEOUT, check)
        .await
        .unwrap_or_else(|_| Err(DownloadError::Network("Zeitüberschreitung".into())));
    let (status, size, heights) = match result {
        Ok((size, heights)) => (VariantStatus::Available, size, heights),
        Err(e) if e.retry() == Retry::Always => (VariantStatus::Unknown, None, vec![]),
        Err(_) => (VariantStatus::Unavailable, None, vec![]),
    };
    if heights.is_empty() {
        return vec![CheckedVariant {
            variant,
            status,
            size,
        }];
    }
    heights
        .into_iter()
        .map(|h| CheckedVariant {
            variant: Variant {
                quality: Quality::from_height(h),
                height: Some(h),
                ..variant.clone()
            },
            status,
            size,
        })
        .collect()
}

/// Dateigröße per `HEAD`; lehnt der Server das ab, per `GET` auf das erste Byte.
async fn file_size(client: &reqwest::Client, url: &str) -> Result<Option<u64>> {
    let header = |resp: &reqwest::Response, name| {
        resp.headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    let resp = client.head(url).send().await?;
    if !matches!(
        resp.status(),
        StatusCode::METHOD_NOT_ALLOWED | StatusCode::NOT_IMPLEMENTED
    ) {
        if !resp.status().is_success() {
            return Err(DownloadError::Http(resp.status().as_u16()));
        }
        return Ok(header(&resp, CONTENT_LENGTH).and_then(|l| l.parse().ok()));
    }
    let resp = client.get(url).header(RANGE, "bytes=0-0").send().await?;
    if !resp.status().is_success() {
        return Err(DownloadError::Http(resp.status().as_u16()));
    }
    Ok(header(&resp, CONTENT_RANGE).and_then(|r| http::total_from_content_range(&r)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::test_server::serve;
    use oerr_core::VariantKind;

    fn variant(url: String, format: StreamFormat) -> Variant {
        Variant {
            language: "deu".into(),
            kind: VariantKind::Normal,
            quality: Quality::Hd,
            height: Some(720),
            url,
            format,
        }
    }

    #[tokio::test]
    async fn checks_files() {
        let srv = serve(vec![0; 1234], false).await;
        let client = reqwest::Client::new();
        let urls = ["ok.mp4", "nohead.mp4", "missing.mp4"].map(|p| format!("{}/{p}", srv.base));
        let dead = "http://127.0.0.1:1/x.mp4".to_string();
        let done = std::cell::Cell::new(0);
        let results = probe_all(
            &client,
            urls.iter()
                .chain([&dead])
                .map(|u| variant(u.clone(), StreamFormat::Mp4))
                .collect(),
            |n| done.set(n),
        )
        .await;
        let get = |u: &String| (results[u][0].status, results[u][0].size);
        assert_eq!(get(&urls[0]), (VariantStatus::Available, Some(1234)));
        assert_eq!(get(&urls[1]), (VariantStatus::Available, Some(1234)));
        assert_eq!(get(&urls[2]), (VariantStatus::Unavailable, None));
        assert_eq!(get(&dead), (VariantStatus::Unknown, None));
        assert_eq!(done.get(), 4);
    }

    #[tokio::test]
    async fn expands_hls_heights() {
        let master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1,RESOLUTION=640x360\na.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=2,RESOLUTION=1920x1080\nb.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=3,RESOLUTION=1920x1080\nc.m3u8\n";
        let srv = serve(master.into(), false).await;
        let v = variant(format!("{}/m.m3u8", srv.base), StreamFormat::Hls);
        let checked = probe(&reqwest::Client::new(), v).await;
        let got: Vec<_> = checked
            .iter()
            .map(|c| (c.variant.height, c.variant.quality))
            .collect();
        assert_eq!(got, [(Some(1080), Quality::Fhd), (Some(360), Quality::Low)]);
    }
}

//! Direkter HTTP-Download (MP4) mit Fortsetzung über `Range` und Abbruch per Token.
//!
//! Während des Downloads wird in `<ziel>.part` geschrieben; erst nach vollständigem Empfang
//! benennt die Warteschlange sie um. Ein Abbruch (Pause) lässt die `.part`-Datei für die Fortsetzung liegen –
//! auch über Programm-Neustarts, Strom- oder Netzausfälle hinweg.

use std::path::{Path, PathBuf};

use futures::StreamExt;
use reqwest::StatusCode;
use reqwest::header::{CONTENT_RANGE, CONTENT_TYPE, RANGE};
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio_util::sync::CancellationToken;

use crate::error::{DownloadError, Result};
use crate::limit::Budget;
use crate::progress::{Progress, ProgressFn, Reporter};

/// Pfad der Teildatei zu einem Ziel.
pub fn part_path(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    target.with_file_name(name)
}

/// Bisher geladene Bytes zu einem Ziel.
pub(crate) fn part_size(target: &Path) -> u64 {
    let file = std::fs::metadata(part_path(target)).map_or(0, |m| m.len());
    file + crate::ytdlp::loaded(target)
}

/// Löscht alles bisher Geladene zu einem Ziel.
pub(crate) fn remove_part(target: &Path) -> std::io::Result<()> {
    crate::ytdlp::remove_work_dir(target);
    match std::fs::remove_file(part_path(target)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Gesamtgröße aus `Content-Range: bytes 100-199/1234`.
pub(crate) fn total_from_content_range(v: &str) -> Option<u64> {
    v.rsplit('/').next()?.trim().parse().ok()
}

/// Beginn aus `Content-Range: bytes 100-199/1234`.
fn start_from_content_range(v: &str) -> Option<u64> {
    v.trim()
        .strip_prefix("bytes ")?
        .split('-')
        .next()?
        .parse()
        .ok()
}

/// Löscht eine Teildatei, die nicht zum Video passt; der nächste Versuch beginnt von vorn.
async fn discard<T>(part: &Path) -> Result<T> {
    tokio::fs::remove_file(part).await?;
    Err(DownloadError::Network(
        "Teildatei passte nicht zum Video, beginne von vorn".into(),
    ))
}

/// Lädt `url` vollständig in die Teildatei zu `target`. Gibt die Dateigröße zurück.
pub async fn download_file(
    client: &reqwest::Client,
    url: &str,
    target: &Path,
    budget: &Budget,
    cancel: &CancellationToken,
    on_progress: ProgressFn,
) -> Result<u64> {
    if let Some(dir) = target.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let part = part_path(target);
    let existing = tokio::fs::metadata(&part)
        .await
        .map(|m| m.len())
        .unwrap_or(0);

    let mut req = client.get(url);
    if existing > 0 {
        req = req.header(RANGE, format!("bytes={existing}-"));
    }
    let resp = tokio::select! {
        r = req.send() => r?,
        _ = cancel.cancelled() => return Err(DownloadError::Cancelled),
    };
    let status = resp.status();

    // Bereits vollständig (Server kann den Rest-Bereich nicht liefern).
    let content_range = resp
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let range_total = content_range.as_deref().and_then(total_from_content_range);
    if status == StatusCode::RANGE_NOT_SATISFIABLE && existing > 0 {
        if range_total == Some(existing) {
            return Ok(existing);
        }
        return discard(&part).await;
    }
    if !status.is_success() {
        return Err(DownloadError::Http(status.as_u16()));
    }

    let is_html = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|t| t.to_ascii_lowercase().starts_with("text/html"));
    if is_html {
        return Err(DownloadError::Content("Webseite statt Video".into()));
    }

    let resumed = status == StatusCode::PARTIAL_CONTENT && existing > 0;
    if resumed
        && content_range
            .as_deref()
            .and_then(start_from_content_range)
            .is_some_and(|s| s != existing)
    {
        return discard(&part).await;
    }
    let (mut downloaded, total) = if resumed {
        let total = range_total.or_else(|| resp.content_length().map(|l| l + existing));
        (existing, total)
    } else {
        (0, resp.content_length())
    };

    if let Some(total) = total {
        (budget.space)(total)?;
    }

    let file = tokio::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(resumed)
        .truncate(!resumed)
        .open(&part)
        .await?;
    let mut writer = BufWriter::with_capacity(256 * 1024, file);
    let mut reporter = Reporter::new(on_progress);
    let mut stream = resp.bytes_stream();

    loop {
        let chunk = tokio::select! {
            c = stream.next() => c,
            _ = cancel.cancelled() => {
                writer.flush().await?;
                return Err(DownloadError::Cancelled);
            }
        };
        let Some(chunk) = chunk else { break };
        let chunk = match chunk {
            Ok(c) => c,
            Err(e) => {
                // Schon Geladenes sichern; der nächste Versuch setzt dahinter an.
                writer.flush().await?;
                return Err(e.into());
            }
        };
        writer.write_all(&chunk).await?;
        downloaded += chunk.len() as u64;
        tokio::select! {
            _ = budget.limiter.take(chunk.len()) => {}
            _ = cancel.cancelled() => {} // beendet gleich die Schleife
        }
        reporter.report(
            Progress {
                downloaded,
                total,
                fraction: total.map(|t| downloaded as f64 / t.max(1) as f64),
                bytes_per_sec: 0.0,
            },
            false,
        );
    }
    writer.flush().await?;
    drop(writer);

    if let Some(t) = total
        && downloaded < t
    {
        // Verbindung vorzeitig beendet → Teildatei bleibt für Fortsetzung.
        return Err(DownloadError::Network(format!(
            "unvollständig: {downloaded} von {t} Bytes"
        )));
    }
    if downloaded == 0 {
        return Err(DownloadError::Content("leere Datei".into()));
    }
    reporter.report(
        Progress {
            downloaded,
            total: Some(downloaded),
            fraction: Some(1.0),
            bytes_per_sec: 0.0,
        },
        true,
    );
    Ok(downloaded)
}

/// Lädt eine kleine Textdatei (z. B. Untertitel).
pub async fn fetch_text(client: &reqwest::Client, url: &str) -> Result<String> {
    let resp = client.get(url).send().await?;
    if !resp.status().is_success() {
        return Err(DownloadError::Http(resp.status().as_u16()));
    }
    Ok(resp.text().await?)
}

#[cfg(test)]
pub(crate) mod test_server {
    //! Minimaler HTTP-Server mit Range-Unterstützung für Tests.
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    pub struct Server {
        pub base: String,
    }

    /// Liefert `body` unter jedem Pfad; `slow` drosselt (für Abbruch-Tests); `/missing` → 404,
    /// `HEAD /nohead` → 405.
    pub async fn serve(body: Vec<u8>, slow: bool) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let body = Arc::new(body);
        let requests = Arc::new(AtomicUsize::new(0));
        let counter = requests.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let body = body.clone();
                counter.fetch_add(1, Ordering::SeqCst);
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let head_only = req.starts_with("HEAD ");
                    if head_only && req.contains(" /nohead") {
                        let _ = sock
                            .write_all(
                                b"HTTP/1.1 405 Method Not Allowed\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                            )
                            .await;
                        return;
                    }
                    if req.contains(" /missing") {
                        let _ = sock
                            .write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
                            .await;
                        return;
                    }
                    let start = req
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("range: bytes=")
                                .map(str::to_string)
                        })
                        .and_then(|r| r.split('-').next()?.parse::<usize>().ok());
                    let total = body.len();
                    let (status, from) = match start {
                        Some(s) if s >= total => {
                            let _ = sock
                                .write_all(format!("HTTP/1.1 416 Range Not Satisfiable\r\ncontent-range: bytes */{total}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n").as_bytes())
                                .await;
                            return;
                        }
                        Some(s) => ("206 Partial Content", s),
                        None => ("200 OK", 0),
                    };
                    let mut head = format!(
                        "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n",
                        total - from
                    );
                    if start.is_some() {
                        head.push_str(&format!(
                            "content-range: bytes {from}-{}/{total}\r\n",
                            total - 1
                        ));
                    }
                    head.push_str("\r\n");
                    if sock.write_all(head.as_bytes()).await.is_err() || head_only {
                        return;
                    }
                    for chunk in body[from..].chunks(16 * 1024) {
                        if sock.write_all(chunk).await.is_err() {
                            return;
                        }
                        if slow {
                            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                        }
                    }
                });
            }
        });
        let _ = requests;
        Server { base }
    }
}

#[cfg(test)]
mod tests {
    use super::test_server::serve;
    use super::*;
    use std::sync::{Arc, Mutex};

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oerr-dl-http-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn body(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i % 251) as u8).collect()
    }

    #[tokio::test]
    async fn downloads_completely() {
        let data = body(300_000);
        let srv = serve(data.clone(), false).await;
        let dir = tmp("complete");
        let target = dir.join("video.mp4");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s2 = seen.clone();
        let n = download_file(
            &reqwest::Client::new(),
            &format!("{}/v.mp4", srv.base),
            &target,
            &Budget::default(),
            &CancellationToken::new(),
            Arc::new(move |p| s2.lock().unwrap().push(p)),
        )
        .await
        .unwrap();
        assert_eq!(n, 300_000);
        assert_eq!(std::fs::read(part_path(&target)).unwrap(), data);
        assert_eq!(seen.lock().unwrap().last().unwrap().fraction, Some(1.0));
    }

    #[tokio::test]
    async fn cancel_then_resume_with_range() {
        let data = body(2_000_000);
        let srv = serve(data.clone(), true).await;
        let dir = tmp("resume");
        let target = dir.join("video.mp4");
        let url = format!("{}/v.mp4", srv.base);
        let client = reqwest::Client::new();

        let cancel = CancellationToken::new();
        let c2 = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            c2.cancel();
        });
        let err = download_file(
            &client,
            &url,
            &target,
            &Budget::default(),
            &cancel,
            Arc::new(|_| {}),
        )
        .await
        .unwrap_err();
        assert_eq!(err, DownloadError::Cancelled);
        let partial = std::fs::metadata(part_path(&target)).unwrap().len();
        assert!(partial > 0 && partial < 2_000_000, "Teildatei: {partial}");

        let n = download_file(
            &client,
            &url,
            &target,
            &Budget::default(),
            &CancellationToken::new(),
            Arc::new(|_| {}),
        )
        .await
        .unwrap();
        assert_eq!(n, 2_000_000);
        assert_eq!(
            std::fs::read(part_path(&target)).unwrap(),
            data,
            "Inhalt nach Fortsetzung korrekt"
        );
    }

    #[tokio::test]
    async fn http_errors_are_reported() {
        let srv = serve(body(10), false).await;
        let dir = tmp("err");
        let err = download_file(
            &reqwest::Client::new(),
            &format!("{}/missing", srv.base),
            &dir.join("x.mp4"),
            &Budget::default(),
            &CancellationToken::new(),
            Arc::new(|_| {}),
        )
        .await
        .unwrap_err();
        assert_eq!(err, DownloadError::Http(404));
        assert!(err.is_gone());
        assert_eq!(err.retry(), crate::error::Retry::Few);
    }

    #[test]
    fn content_range_parsing() {
        assert_eq!(total_from_content_range("bytes 100-199/1234"), Some(1234));
        assert_eq!(total_from_content_range("bytes */1234"), Some(1234));
        assert_eq!(start_from_content_range("bytes 100-199/1234"), Some(100));
        assert_eq!(start_from_content_range("bytes */1234"), None);
        assert_eq!(
            part_path(Path::new("/a/b.mp4")),
            PathBuf::from("/a/b.mp4.part")
        );
    }
}

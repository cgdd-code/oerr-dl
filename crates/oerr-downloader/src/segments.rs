//! HLS-Streams Stück für Stück laden, damit sich ein unterbrochener Download fortsetzen lässt.
//!
//! Bild und Ton landen je in einer Datei im Arbeitsordner neben dem Ziel (`<Ziel>.parts`). Daneben
//! steht, wie weit sie vollständig sind; ein angefangenes Stück wird beim Fortsetzen verworfen.
//! Zusammengefügt wird am Ende mit ffmpeg (siehe `hls.rs`). Was sich nicht einfach aneinanderhängen
//! lässt (verschlüsselt, live, mit Sprüngen), lehnt [`Track::parse`] ab.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures::StreamExt;
use m3u8_rs::{ByteRange, KeyMethod, Playlist};
use reqwest::StatusCode;
use reqwest::header::{CONTENT_RANGE, CONTENT_TYPE, RANGE};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::error::{DownloadError, Result, Retry};
use crate::http::total_from_content_range;
use crate::limit::Budget;
use crate::progress::{Progress, Reporter};
use crate::ytdlp::work_dir;

/// Benachbarte Bytebereiche werden bis zu dieser Größe mit einer Anfrage geholt. So viel geht bei
/// einer Unterbrechung höchstens verloren.
const MAX_PIECE: u64 = 2 * 1024 * 1024;
/// Wartezeiten zwischen den Versuchen für ein einzelnes Stück.
const WAITS: [Duration; 2] = if cfg!(test) {
    [Duration::from_millis(10), Duration::from_millis(20)]
} else {
    [Duration::from_secs(1), Duration::from_secs(4)]
};

/// Beginn und Länge innerhalb einer Datei.
type Span = (u64, u64);

#[derive(Debug, Clone, PartialEq)]
struct Piece {
    url: String,
    span: Option<Span>,
    secs: f64,
}

/// Bild- oder Tonspur aus einer Playlist mit Segmenten.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Track {
    pieces: Vec<Piece>,
    /// Mit Kopf (`EXT-X-MAP`), also fMP4; sonst muss es MPEG-TS sein.
    has_head: bool,
}

impl Track {
    /// `None`, wenn sich die Stücke nicht einfach aneinanderhängen lassen.
    pub fn parse(playlist: &str, base: &str) -> Option<Track> {
        let Ok(Playlist::MediaPlaylist(list)) = m3u8_rs::parse_playlist_res(playlist.as_bytes())
        else {
            return None;
        };
        if !list.end_list || list.i_frames_only || list.segments.is_empty() {
            return None;
        }
        let base = Url::parse(base).ok()?;
        let mut pieces: Vec<Piece> = Vec::new();
        let mut has_head = false;
        for (i, s) in list.segments.iter().enumerate() {
            let encrypted = s.key.as_ref().is_some_and(|k| k.method != KeyMethod::None);
            if encrypted || (i > 0 && (s.discontinuity || s.map.is_some())) {
                return None;
            }
            if let Some(map) = &s.map {
                has_head = true;
                push(&mut pieces, &base, &map.uri, map.byte_range.as_ref(), 0.0)?;
            }
            let secs = f64::from(s.duration);
            push(&mut pieces, &base, &s.uri, s.byte_range.as_ref(), secs)?;
        }
        Some(Track { pieces, has_head })
    }

    /// Größe in Bytes, falls die Playlist sie nennt.
    pub fn size(&self) -> Option<u64> {
        self.pieces.iter().map(|p| Some(p.span?.1)).sum()
    }

    fn secs(&self) -> f64 {
        self.pieces.iter().map(|p| p.secs).sum()
    }

    /// Kennung des Inhalts. Server und Zugangsdaten dürfen sich beim Fortsetzen geändert haben.
    fn fingerprint(&self) -> String {
        let mut hash = Sha256::new();
        for p in &self.pieces {
            let path = Url::parse(&p.url).map(|u| u.path().to_string());
            hash.update(format!("{path:?} {:?}\n", p.span));
        }
        hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// Hängt ein Stück an oder verlängert das letzte, wenn es in derselben Datei direkt anschließt.
fn push(
    pieces: &mut Vec<Piece>,
    base: &Url,
    uri: &str,
    range: Option<&ByteRange>,
    secs: f64,
) -> Option<()> {
    let url = base.join(uri).ok()?.to_string();
    let last = pieces.last_mut().filter(|p| p.url == url);
    let end = last.as_ref().and_then(|p| p.span).map(|(at, len)| at + len);
    // Ohne Angabe beginnt der Bereich, wo der vorige endet.
    let span = match range {
        Some(r) => Some((r.offset.or(end)?, r.length)),
        None => None,
    };
    if let (Some(last), Some((at, len))) = (last, span)
        && let Some((_, total)) = &mut last.span
        && end == Some(at)
        && *total + len <= MAX_PIECE
    {
        *total += len;
        last.secs += secs;
        return Some(());
    }
    pieces.push(Piece { url, span, secs });
    Some(())
}

/// Ergebnis: die geladenen Spuren, oder der Server spielt nicht mit.
pub(crate) enum Loaded {
    Files(Vec<PathBuf>),
    /// Liefert keine Bytebereiche oder etwas anderes als fMP4 und MPEG-TS.
    Unsupported,
}

/// Lädt alle Spuren (Bild zuerst) in den Arbeitsordner zu `target` und setzt dabei Angefangenes fort.
pub(crate) async fn load(
    client: &reqwest::Client,
    tracks: &[Track],
    target: &Path,
    bits_per_sec: u64,
    budget: &Budget,
    cancel: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<Loaded> {
    let dir = work_dir(target);
    tokio::fs::create_dir_all(&dir).await?;
    let total = tracks.iter().map(Track::size).sum::<Option<u64>>();
    let secs = tracks.first().map_or(0.0, Track::secs);
    (budget.space)(total.unwrap_or((secs * bits_per_sec as f64 / 8.0) as u64))?;

    // Ohne Größenangaben zählt die Laufzeit; der Ton macht nur einen kleinen Teil aus.
    let weight = |i: usize| match (tracks.len(), i) {
        (1, _) => 1.0,
        (_, 0) => 0.95,
        (n, _) => 0.05 / (n - 1) as f64,
    };
    let (mut bytes, mut share) = (0, 0.0);
    let mut files = Vec::new();
    for (i, track) in tracks.iter().enumerate() {
        let file = dir.join(format!("video.hls{i}"));
        let mut out = Output::open(&file, track).await?;
        let mut secs: f64 = track.pieces[..out.done].iter().map(|p| p.secs).sum();
        let track_secs = track.secs().max(0.001);
        for piece in &track.pieces[out.done..] {
            let (before, begun) = (bytes, out.len);
            let mut report = |len: u64| {
                let downloaded = before + len;
                let fraction = match total {
                    Some(t) => downloaded as f64 / t.max(1) as f64,
                    None => share + weight(i) * secs / track_secs,
                };
                reporter.report(
                    Progress {
                        downloaded,
                        total,
                        fraction: Some(fraction.min(1.0)),
                        bytes_per_sec: 0.0,
                    },
                    false,
                );
            };
            let mut waits = WAITS.iter();
            loop {
                match fetch(client, piece, &mut out, budget, cancel, &mut report).await {
                    Ok(true) => break,
                    Ok(false) => return Ok(Loaded::Unsupported),
                    Err(e) => {
                        out.rewind(begun).await?;
                        // Fehlende Stücke gleich noch einmal zu verlangen lohnt sich; für alles
                        // andere hat die Warteschlange die passenden Wartezeiten.
                        let again = e.is_gone() || e.retry() == Retry::Always;
                        let Some(wait) = waits.next().filter(|_| again) else {
                            return Err(e);
                        };
                        tokio::select! {
                            _ = tokio::time::sleep(*wait) => {}
                            _ = cancel.cancelled() => return Err(DownloadError::Cancelled),
                        }
                    }
                }
            }
            if begun == 0 && !track.has_head && !starts_like_ts(&file).await? {
                return Ok(Loaded::Unsupported);
            }
            out.finish_piece().await?;
            secs += piece.secs;
        }
        bytes += out.len;
        share += weight(i);
        files.push(file);
    }
    Ok(Loaded::Files(files))
}

/// MPEG-TS besteht aus Paketen, die mit `0x47` beginnen.
async fn starts_like_ts(file: &Path) -> Result<bool> {
    use tokio::io::AsyncReadExt;
    let mut first = [0u8; 1];
    let n = tokio::fs::File::open(file).await?.read(&mut first).await?;
    Ok(n == 1 && first[0] == 0x47)
}

/// Lädt ein Stück ans Ende der Datei. `false`, wenn der Server keine Bytebereiche liefert.
async fn fetch(
    client: &reqwest::Client,
    piece: &Piece,
    out: &mut Output,
    budget: &Budget,
    cancel: &CancellationToken,
    report: &mut impl FnMut(u64),
) -> Result<bool> {
    let mut req = client.get(&piece.url);
    if let Some((at, len)) = piece.span {
        req = req.header(RANGE, format!("bytes={at}-{}", at + len - 1));
    }
    let resp = tokio::select! {
        r = req.send() => r?,
        _ = cancel.cancelled() => return Err(DownloadError::Cancelled),
    };
    let status = resp.status();
    if !status.is_success() {
        return Err(DownloadError::Http(status.as_u16()));
    }
    let header = |name| resp.headers().get(name).and_then(|v| v.to_str().ok());
    if header(CONTENT_TYPE).is_some_and(|t| t.to_ascii_lowercase().starts_with("text/html")) {
        return Err(DownloadError::Content("Webseite statt Video".into()));
    }
    let whole = |at: u64, len: u64| {
        // Der Bereich kann die ganze Datei sein; dann ist auch eine Antwort ohne Bereich richtig.
        at == 0 && resp.content_length() == Some(len)
    };
    if let Some((at, len)) = piece.span
        && status != StatusCode::PARTIAL_CONTENT
        && !whole(at, len)
    {
        return Ok(false);
    }
    let expected = match piece.span {
        Some((at, len)) => {
            let range = header(CONTENT_RANGE).unwrap_or_default();
            let right = range.is_empty()
                || (range.starts_with(&format!("bytes {at}-{}/", at + len - 1))
                    && total_from_content_range(range).is_none_or(|t| t >= at + len));
            if !right {
                return Ok(false);
            }
            Some(len)
        }
        None => resp.content_length(),
    };
    let begun = out.len;
    let mut stream = resp.bytes_stream();
    loop {
        let chunk = tokio::select! {
            c = stream.next() => c,
            _ = cancel.cancelled() => return Err(DownloadError::Cancelled),
        };
        let Some(chunk) = chunk.transpose()? else {
            break;
        };
        out.write(&chunk).await?;
        tokio::select! {
            _ = budget.limiter.take(chunk.len()) => {}
            _ = cancel.cancelled() => {} // beendet gleich die Schleife
        }
        report(out.len);
    }
    let got = out.len - begun;
    if got == 0 || expected.is_some_and(|e| e != got) {
        return Err(DownloadError::Network(format!(
            "Teilstück unvollständig: {got} Bytes"
        )));
    }
    out.flush().await?;
    Ok(true)
}

/// Datei einer Spur samt Buchführung (`<Datei>.stand`): Kennung, dann je fertigem Stück die Dateigröße.
struct Output {
    data: BufWriter<tokio::fs::File>,
    journal: tokio::fs::File,
    /// Vollständige Stücke.
    done: usize,
    len: u64,
}

impl Output {
    async fn open(file: &Path, track: &Track) -> Result<Output> {
        let journal_path = file.with_extension(format!(
            "{}.stand",
            file.extension().unwrap_or_default().to_string_lossy()
        ));
        let stored = tokio::fs::read_to_string(&journal_path)
            .await
            .unwrap_or_default();
        let on_disk = tokio::fs::metadata(file).await.map_or(0, |m| m.len());
        let fingerprint = track.fingerprint();
        let mut sizes: Vec<u64> = Vec::new();
        // Nur ganze Zeilen: Ein Absturz kann mitten in der letzten passiert sein.
        let whole = &stored[..stored.rfind('\n').map_or(0, |i| i + 1)];
        let mut lines = whole.lines();
        if lines.next() == Some(fingerprint.as_str()) {
            let known = lines.map_while(|l| l.parse().ok());
            sizes = known.take_while(|size| *size <= on_disk).collect();
            sizes.truncate(track.pieces.len());
        }
        let len = sizes.last().copied().unwrap_or(0);
        let data = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(file)
            .await?;
        let mut text = format!("{fingerprint}\n");
        for s in &sizes {
            text += &format!("{s}\n");
        }
        tokio::fs::write(&journal_path, text).await?;
        let journal = tokio::fs::OpenOptions::new()
            .append(true)
            .open(&journal_path)
            .await?;
        let mut out = Output {
            data: BufWriter::with_capacity(256 * 1024, data),
            journal,
            done: sizes.len(),
            len,
        };
        out.rewind(len).await?;
        Ok(out)
    }

    async fn write(&mut self, chunk: &[u8]) -> Result<()> {
        self.data.write_all(chunk).await?;
        self.len += chunk.len() as u64;
        Ok(())
    }

    async fn flush(&mut self) -> Result<()> {
        Ok(self.data.flush().await?)
    }

    /// Verwirft alles nach `len`.
    async fn rewind(&mut self, len: u64) -> Result<()> {
        use tokio::io::AsyncSeekExt;
        self.data.flush().await?;
        self.data.get_ref().set_len(len).await?;
        self.data.seek(std::io::SeekFrom::Start(len)).await?;
        self.len = len;
        Ok(())
    }

    async fn finish_piece(&mut self) -> Result<()> {
        self.flush().await?;
        self.done += 1;
        self.journal
            .write_all(format!("{}\n", self.len).as_bytes())
            .await?;
        Ok(self.journal.flush().await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://host/a/v.m3u8?token=1";

    #[test]
    fn neighbouring_ranges_become_one_request() {
        // So liefert ARTE: eine Datei, je Segment ein Bereich.
        let list = "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-VERSION:7\n\
            #EXT-X-MAP:URI=\"v.mp4\",BYTERANGE=\"100@0\"\n\
            #EXTINF:6.000,\n#EXT-X-BYTERANGE:200@100\nv.mp4\n\
            #EXTINF:6.000,\n#EXT-X-BYTERANGE:300\nv.mp4\n\
            #EXTINF:6.000,\n#EXT-X-BYTERANGE:2097000@600\nv.mp4\n#EXT-X-ENDLIST\n";
        let t = Track::parse(list, BASE).unwrap();
        let spans: Vec<_> = t.pieces.iter().map(|p| (p.span.unwrap(), p.secs)).collect();
        assert_eq!(spans, [((0, 600), 12.0), ((600, 2_097_000), 6.0)]);
        assert_eq!(t.pieces[0].url, "https://host/a/v.mp4");
        assert_eq!((t.has_head, t.size()), (true, Some(2_097_600)));
    }

    #[test]
    fn separate_segments_keep_their_order() {
        let list = "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6.0,\ns1.ts\n\
            #EXTINF:2.0,\nhttps://cdn/s2.ts\n#EXT-X-ENDLIST\n";
        let t = Track::parse(list, BASE).unwrap();
        let urls: Vec<_> = t.pieces.iter().map(|p| p.url.as_str()).collect();
        assert_eq!(urls, ["https://host/a/s1.ts", "https://cdn/s2.ts"]);
        assert_eq!((t.has_head, t.size(), t.secs()), (false, None, 8.0));
    }

    #[test]
    fn anything_special_is_left_to_ffmpeg() {
        let head = "#EXTM3U\n#EXT-X-TARGETDURATION:6\n";
        for body in [
            "#EXTINF:6.0,\ns1.ts\n", // live
            "#EXT-X-KEY:METHOD=AES-128,URI=\"k\",IV=0x1\n#EXTINF:6.0,\ns1.ts\n#EXT-X-ENDLIST\n",
            "#EXTINF:6.0,\ns1.ts\n#EXT-X-DISCONTINUITY\n#EXTINF:6.0,\ns2.ts\n#EXT-X-ENDLIST\n",
        ] {
            assert_eq!(Track::parse(&format!("{head}{body}"), BASE), None, "{body}");
        }
    }

    #[test]
    fn new_token_is_the_same_content() {
        let list = |seg: &str| {
            format!("#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6.0,\n{seg}\n#EXT-X-ENDLIST\n")
        };
        let print = |seg| Track::parse(&list(seg), BASE).unwrap().fingerprint();
        assert_eq!(print("s1.ts?t=1"), print("https://other/a/s1.ts?t=2"));
        assert_ne!(print("s1.ts"), print("s2.ts"));
    }

    /// Nach einem Absturz gilt nur, was Buchführung und Datei gemeinsam belegen.
    #[tokio::test]
    async fn resume_point_survives_a_crash() {
        let dir = std::env::temp_dir().join(format!("oerr-segments-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("video.hls0");
        let journal = dir.join("video.hls0.stand");
        let list = "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6.0,\ns1.ts\n#EXTINF:6.0,\ns2.ts\n\
            #EXTINF:6.0,\ns3.ts\n#EXT-X-ENDLIST\n";
        let track = Track::parse(list, BASE).unwrap();
        let print = track.fingerprint();
        let state = |out: &Output| (out.done, out.len);

        std::fs::write(&file, [1u8; 250]).unwrap();
        std::fs::write(&journal, format!("{print}\n100\n200\n25")).unwrap();
        assert_eq!(state(&Output::open(&file, &track).await.unwrap()), (2, 200));
        assert_eq!(std::fs::metadata(&file).unwrap().len(), 200);

        // Buchführung weiter als die Daten.
        std::fs::write(&file, [1u8; 150]).unwrap();
        assert_eq!(state(&Output::open(&file, &track).await.unwrap()), (1, 100));

        // Anderer Inhalt: von vorn.
        std::fs::write(&journal, "anderes\n100\n").unwrap();
        assert_eq!(state(&Output::open(&file, &track).await.unwrap()), (0, 0));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

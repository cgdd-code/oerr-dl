//! HLS: beste Variante (und passende Tonspur) aus der Master-Playlist wählen, laden und per ffmpeg
//! verlustfrei (`-c copy`) in eine MP4-Datei bringen.
//!
//! Üblicherweise lädt `segments.rs` die Stücke selbst, sodass sich der Download fortsetzen lässt;
//! ffmpeg fügt sie am Ende zusammen. Nur ungewöhnliche Streams liest ffmpeg direkt aus dem Netz, und
//! diese beginnen nach einer Unterbrechung von vorn.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use m3u8_rs::{AlternativeMediaType, Playlist};
use oerr_core::VariantKind;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::error::{DownloadError, Result};
use crate::ffmpeg;
use crate::http::part_path;
use crate::limit::Budget;
use crate::progress::{Progress, ProgressFn, Reporter};
use crate::segments::{self, Loaded, Track};

/// Gewählte Streams aus einer HLS-Playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlsSelection {
    pub video: String,
    /// Separate Tonspur (`EXT-X-MEDIA TYPE=AUDIO`), falls die Variante eine nutzt.
    pub audio: Option<String>,
    pub height: Option<u64>,
    /// Bit/s laut Playlist.
    pub bandwidth: Option<u64>,
}

/// In der Master-Playlist enthaltene Auflösungen (absteigend, ohne Duplikate); leer, wenn die
/// Playlist direkt Segmente enthält oder keine Auflösungen nennt.
pub fn heights(playlist: &str) -> Result<Vec<u32>> {
    let parsed = m3u8_rs::parse_playlist_res(playlist.as_bytes())
        .map_err(|_| DownloadError::Playlist("nicht lesbar".into()))?;
    let Playlist::MasterPlaylist(master) = parsed else {
        return Ok(vec![]);
    };
    let heights: std::collections::BTreeSet<u32> = master
        .variants
        .iter()
        .filter(|v| !v.is_i_frame)
        .filter_map(|v| u32::try_from(v.resolution?.height).ok())
        .collect();
    Ok(heights.into_iter().rev().collect())
}

/// Wählt die höchste Auflösung (≤ `max_height`) und die zur Fassung passende Tonspur.
pub fn select(
    playlist: &str,
    base: &str,
    max_height: Option<u64>,
    kind: VariantKind,
) -> Result<HlsSelection> {
    let base_url = Url::parse(base).map_err(|e| DownloadError::Playlist(e.to_string()))?;
    let abs = |uri: &str| -> Result<String> {
        base_url
            .join(uri)
            .map(|u| u.to_string())
            .map_err(|e| DownloadError::Playlist(e.to_string()))
    };
    let parsed = m3u8_rs::parse_playlist_res(playlist.as_bytes())
        .map_err(|_| DownloadError::Playlist("nicht lesbar".into()))?;
    let master = match parsed {
        Playlist::MediaPlaylist(_) => {
            return Ok(HlsSelection {
                video: base.to_string(),
                audio: None,
                height: None,
                bandwidth: None,
            });
        }
        Playlist::MasterPlaylist(m) => m,
    };
    let height = |v: &m3u8_rs::VariantStream| v.resolution.map(|r| r.height);
    let variant = master
        .variants
        .iter()
        .filter(|v| !v.is_i_frame)
        .max_by_key(|v| {
            let h = height(v).unwrap_or(0);
            let within = max_height.is_none_or(|m| h <= m);
            // Bei gleicher Auflösung H.264: das spielen alle Geräte ab, H.265 (`hev1`) z. B.
            // QuickTime nicht.
            let h264 = v.codecs.as_deref().is_none_or(|c| c.contains("avc"));
            (
                within,
                if within { h } else { u64::MAX - h },
                h264,
                v.bandwidth,
            )
        })
        .ok_or_else(|| DownloadError::Playlist("keine Variante".into()))?;

    let audio = match &variant.audio {
        Some(group) => {
            let candidates: Vec<_> = master
                .alternatives
                .iter()
                .filter(|a| a.media_type == AlternativeMediaType::Audio && &a.group_id == group)
                .filter(|a| a.uri.is_some())
                .collect();
            let is_german = |a: &&m3u8_rs::AlternativeMedia| {
                a.language.as_deref().is_some_and(|l| {
                    matches!(l.to_ascii_lowercase().as_str(), "de" | "deu" | "ger")
                })
            };
            let is_ad = |a: &&m3u8_rs::AlternativeMedia| {
                let n = a.name.to_lowercase();
                n.contains("audiodeskription")
                    || n.contains("audio description")
                    || n.ends_with(" ad")
            };
            let is_clear = |a: &&m3u8_rs::AlternativeMedia| {
                let n = a.name.to_lowercase();
                n.contains("klare sprache") || n.contains("clear speech")
            };
            let (want_ad, want_clear) = (
                kind == VariantKind::AudioDescription,
                kind == VariantKind::ClearSpeech,
            );
            // Originalfassung: Standardspur des Streams statt der deutschen.
            let original = kind == VariantKind::OriginalVersion;
            candidates
                .iter()
                .max_by_key(|a| {
                    (
                        is_ad(a) == want_ad,
                        is_clear(a) == want_clear,
                        original || is_german(a),
                        a.default,
                    )
                })
                .and_then(|a| a.uri.as_deref())
                .map(abs)
                .transpose()?
        }
        None => None,
    };
    Ok(HlsSelection {
        video: abs(&variant.uri)?,
        audio,
        height: height(variant),
        bandwidth: Some(variant.average_bandwidth.unwrap_or(variant.bandwidth)).filter(|b| *b > 0),
    })
}

/// Antwortet der Server so lange nicht, bricht ffmpeg die Anfrage ab.
const NET_TIMEOUT: Duration = Duration::from_millis(if cfg!(test) { 1000 } else { 60_000 });

/// Bit/s, falls die Playlist nichts dazu sagt (etwa 720p).
const USUAL_BANDWIDTH: u64 = 4_000_000;

/// Meldungen, nach denen ffmpeg trotz fehlender Teile weitermacht und Erfolg meldet.
fn is_gap(line: &str) -> bool {
    line.contains("failed too many times, skipping") || line.contains("Stream ends prematurely")
}

/// ffmpeg-Argumente für den verlustfreien Remux nach MP4.
/// `rate` begrenzt ungefähr die Datenrate (Bytes/s): ffmpeg kennt nur Vielfache der Abspielgeschwindigkeit.
pub fn ffmpeg_args(sel: &HlsSelection, output: &Path, rate: Option<u64>) -> Vec<String> {
    let mut args: Vec<String> = [
        "-hide_banner",
        "-nostdin",
        "-loglevel",
        // Übersprungene Segmente meldet ffmpeg nur als Warnung.
        "warning",
        "-y",
        "-progress",
        "pipe:1",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let timeout = NET_TIMEOUT.as_micros().to_string();
    let mut network = ["-rw_timeout", &timeout, "-seg_max_retry", "3"]
        .map(String::from)
        .to_vec();
    if let Some(rate) = rate {
        let speed = rate as f64 * 8.0 / sel.bandwidth.unwrap_or(USUAL_BANDWIDTH) as f64;
        network.extend(["-readrate".into(), format!("{:.3}", speed.max(0.01))]);
    }
    network.push("-i".into());
    args.extend(network.clone());
    args.push(sel.video.clone());
    if let Some(audio) = &sel.audio {
        args.extend(network);
        args.push(audio.clone());
        args.extend(["-map".into(), "0:v:0".into(), "-map".into(), "1:a:0".into()]);
    } else {
        args.extend([
            "-map".into(),
            "0:v:0?".into(),
            "-map".into(),
            "0:a:0?".into(),
        ]);
    }
    args.extend(
        ["-c", "copy", "-movflags", "+faststart", "-f", "mp4"]
            .iter()
            .map(|s| s.to_string()),
    );
    args.push(output.to_string_lossy().into_owned());
    args
}

/// Lädt einen HLS-Stream über ffmpeg in die Teildatei zu `target`.
#[allow(clippy::too_many_arguments)] // flache Signatur passend zu `http::download_file`
pub async fn download_hls(
    client: &reqwest::Client,
    ffmpeg: &Path,
    url: &str,
    target: &Path,
    max_height: Option<u64>,
    kind: VariantKind,
    duration_secs: Option<u64>,
    budget: &Budget,
    cancel: &CancellationToken,
    on_progress: ProgressFn,
) -> Result<u64> {
    let playlist = tokio::select! {
        text = crate::http::fetch_text(client, url) => text?,
        _ = cancel.cancelled() => return Err(DownloadError::Cancelled),
    };
    let selection = select(&playlist, url, max_height, kind)?;
    if let Some(dir) = target.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let part = part_path(target);
    let mut reporter = Reporter::new(on_progress);
    if let Some(tracks) = tracks(client, url, &playlist, &selection, cancel).await? {
        let bits = selection.bandwidth.unwrap_or(USUAL_BANDWIDTH);
        let loaded = segments::load(client, &tracks, target, bits, budget, cancel, &mut reporter);
        match loaded.await? {
            Loaded::Files(files) => {
                let len = join(ffmpeg, &files, &part, cancel).await;
                if !matches!(len, Err(DownloadError::Cancelled)) {
                    // Fertig, oder die Stücke taugen nichts: Beim nächsten Versuch von vorn.
                    crate::ytdlp::remove_work_dir(target);
                }
                return done(len?, &mut reporter);
            }
            Loaded::Unsupported => {
                tracing::info!("Stream nicht stückweise ladbar, ffmpeg liest ihn direkt");
                crate::ytdlp::remove_work_dir(target);
            }
        }
    }
    let share = budget.share();
    if let (Some(bits), Some(secs)) = (selection.bandwidth, duration_secs) {
        (budget.space)(bits / 8 * secs)?;
    }
    let args = ffmpeg_args(&selection, &part, share.as_ref().map(|s| s.rate));
    let run = ffmpeg::run(
        ffmpeg,
        &args,
        duration_secs.map(|d| d as f64),
        cancel,
        &mut reporter,
        is_gap,
    );
    let result = match run.await {
        Ok(gaps) if gaps.is_empty() => Ok(()),
        Ok(gaps) => Err(DownloadError::Content(format!(
            "Stream unvollständig ({})",
            gaps[0]
        ))),
        Err(DownloadError::Ffmpeg(tail)) => Err(classify_ffmpeg_error(&tail)),
        Err(e) => Err(e),
    };
    if let Err(e) = result {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(e);
    }
    done(tokio::fs::metadata(&part).await?.len(), &mut reporter)
}

fn done(len: u64, reporter: &mut Reporter) -> Result<u64> {
    reporter.report(
        Progress {
            downloaded: len,
            total: Some(len),
            fraction: Some(1.0),
            bytes_per_sec: 0.0,
        },
        true,
    );
    Ok(len)
}

/// Die Spuren, falls sie sich stückweise laden lassen.
async fn tracks(
    client: &reqwest::Client,
    url: &str,
    playlist: &str,
    selection: &HlsSelection,
    cancel: &CancellationToken,
) -> Result<Option<Vec<Track>>> {
    let mut tracks = Vec::new();
    for source in std::iter::once(&selection.video).chain(&selection.audio) {
        let fetched;
        let text = if source == url {
            playlist
        } else {
            fetched = tokio::select! {
                text = crate::http::fetch_text(client, source) => text?,
                _ = cancel.cancelled() => return Err(DownloadError::Cancelled),
            };
            &fetched
        };
        let Some(track) = Track::parse(text, source) else {
            return Ok(None);
        };
        tracks.push(track);
    }
    Ok(Some(tracks))
}

/// Fügt die geladenen Spuren zu einer MP4-Datei zusammen; liefert deren Größe.
async fn join(
    ffmpeg: &Path,
    files: &[PathBuf],
    part: &Path,
    cancel: &CancellationToken,
) -> Result<u64> {
    let mut args: Vec<OsString> = ["-hide_banner", "-nostdin", "-loglevel", "error", "-y"]
        .map(OsString::from)
        .to_vec();
    args.extend(["-progress", "pipe:1"].map(OsString::from));
    for file in files {
        args.extend(["-i".into(), file.into()]);
    }
    let map = match files.len() {
        1 => ["-map", "0:v:0?", "-map", "0:a:0?"],
        _ => ["-map", "0:v:0", "-map", "1:a:0"],
    };
    args.extend(map.map(OsString::from));
    args.extend(["-c", "copy", "-movflags", "+faststart", "-f", "mp4"].map(OsString::from));
    args.push(part.into());
    // Der Fortschritt steht schon auf 100 %.
    let mut silent = Reporter::new(Arc::new(|_| {}));
    let result = ffmpeg::run(ffmpeg, &args, None, cancel, &mut silent, |_| false).await;
    if let Err(e) = result {
        let _ = tokio::fs::remove_file(part).await;
        return Err(e);
    }
    Ok(tokio::fs::metadata(part).await?.len())
}

fn classify_ffmpeg_error(tail: &str) -> DownloadError {
    for code in [403u16, 404, 410] {
        if tail.contains(&format!("{code}")) && tail.to_lowercase().contains("http") {
            return DownloadError::Http(code);
        }
    }
    DownloadError::Ffmpeg(if tail.is_empty() {
        "unbekannter Fehler".into()
    } else {
        tail.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MASTER: &str = "#EXTM3U
#EXT-X-VERSION:6
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aud\",LANGUAGE=\"fr\",NAME=\"Français\",DEFAULT=YES,URI=\"audio_fr.m3u8\"
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aud\",LANGUAGE=\"de\",NAME=\"Deutsch (Audiodeskription)\",URI=\"audio_de_ad.m3u8\"
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aud\",LANGUAGE=\"de\",NAME=\"Deutsch\",URI=\"audio_de.m3u8\"
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aud\",LANGUAGE=\"de\",NAME=\"Deutsch (Klare Sprache)\",URI=\"audio_de_ks.m3u8\"
#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360,AUDIO=\"aud\"
v360.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080,AUDIO=\"aud\"
v1080.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=2500000,RESOLUTION=1280x720,AUDIO=\"aud\"
https://cdn.example/abs/v720.m3u8
";

    #[test]
    fn selects_best_variant_and_german_audio() {
        let s = select(
            MASTER,
            "https://host/path/master.m3u8",
            None,
            VariantKind::Normal,
        )
        .unwrap();
        assert_eq!(s.video, "https://host/path/v1080.m3u8");
        assert_eq!(s.audio.as_deref(), Some("https://host/path/audio_de.m3u8"));
        assert_eq!(s.height, Some(1080));
    }

    #[test]
    fn prefers_h264_at_same_height() {
        let master = "#EXTM3U
#EXT-X-STREAM-INF:BANDWIDTH=2700000,RESOLUTION=1280x720,CODECS=\"avc1.64001F,mp4a.40.2\"
h264.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=2900000,RESOLUTION=1280x720,CODECS=\"hev1.1.6.L93.B0,mp4a.40.2\"
h265.m3u8
";
        let s = select(master, "https://host/m.m3u8", None, VariantKind::Normal).unwrap();
        assert_eq!(s.video, "https://host/h264.m3u8");
    }

    #[test]
    fn audio_follows_kind() {
        let audio = |kind| {
            let s = select(MASTER, "https://host/path/master.m3u8", None, kind).unwrap();
            s.audio.unwrap().rsplit('/').next().unwrap().to_string()
        };
        assert_eq!(audio(VariantKind::Normal), "audio_de.m3u8");
        assert_eq!(audio(VariantKind::AudioDescription), "audio_de_ad.m3u8");
        assert_eq!(audio(VariantKind::ClearSpeech), "audio_de_ks.m3u8");
        assert_eq!(audio(VariantKind::OriginalVersion), "audio_fr.m3u8");
    }

    #[test]
    fn lists_heights() {
        assert_eq!(heights(MASTER).unwrap(), [1080, 720, 360]);
        let media = "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6.0,\nseg1.ts\n#EXT-X-ENDLIST\n";
        assert!(heights(media).unwrap().is_empty());
    }

    #[test]
    fn respects_max_height() {
        let s = select(
            MASTER,
            "https://host/path/master.m3u8",
            Some(720),
            VariantKind::Normal,
        )
        .unwrap();
        assert_eq!(s.video, "https://cdn.example/abs/v720.m3u8");
        let s = select(
            MASTER,
            "https://host/path/master.m3u8",
            Some(100),
            VariantKind::Normal,
        )
        .unwrap();
        assert_eq!(s.height, Some(360), "nichts passt → kleinste");
    }

    #[test]
    fn media_playlist_is_used_directly() {
        let media = "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6.0,\nseg1.ts\n#EXT-X-ENDLIST\n";
        let s = select(media, "https://host/v.m3u8", None, VariantKind::Normal).unwrap();
        assert_eq!(s.video, "https://host/v.m3u8");
        assert_eq!(s.audio, None);
    }

    #[test]
    fn ffmpeg_arguments() {
        let sel = HlsSelection {
            video: "https://v".into(),
            audio: Some("https://a".into()),
            height: None,
            bandwidth: Some(8_000_000),
        };
        let args = ffmpeg_args(&sel, Path::new("/out/x.mp4.part"), None);
        let joined = args.join(" ");
        assert!(joined.contains("-seg_max_retry 3 -i https://v -rw_timeout"));
        assert!(joined.contains("-i https://a -map 0:v:0 -map 1:a:0 -c copy"));
        assert!(joined.ends_with("-f mp4 /out/x.mp4.part"));
        let args = ffmpeg_args(&sel, Path::new("/out/x"), Some(500_000)).join(" ");
        assert_eq!(args.matches("-readrate 0.500 -i").count(), 2);
    }

    #[test]
    fn ffmpeg_error_classification() {
        assert_eq!(
            classify_ffmpeg_error("Server returned 404 Not Found | HTTP error 404"),
            DownloadError::Http(404)
        );
        assert!(matches!(
            classify_ffmpeg_error("Invalid data"),
            DownloadError::Ffmpeg(_)
        ));
    }
}

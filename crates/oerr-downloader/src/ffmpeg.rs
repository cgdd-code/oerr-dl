//! Auffinden der ffmpeg-Binärdatei (Einstellung → Sidecar neben der App → PATH → übliche Orte) und
//! Ausführen mit Fortschritt und Abbruch.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::error::{DownloadError, Result};
use crate::progress::{Progress, Reporter};

/// So lange darf ffmpeg ohne Fortschritt laufen. Großzügig, weil es am Ende die ganze Datei
/// umschreibt (`+faststart`) und dabei nichts meldet.
const STALL: Duration = Duration::from_secs(15 * 60);

fn exe_name() -> &'static str {
    if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    }
}

/// Sucht ffmpeg. `configured` hat Vorrang, wenn die Datei existiert.
pub fn locate(configured: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = configured.filter(|p| p.is_file()) {
        return Some(p.to_path_buf());
    }
    // Tauri-Sidecar liegt neben der ausführbaren Datei.
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        let candidate = dir.join(exe_name());
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(exe_name());
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    [
        "/opt/homebrew/bin/ffmpeg",
        "/usr/local/bin/ffmpeg",
        "/usr/bin/ffmpeg",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|p| p.is_file())
}

/// ffmpeg-Aufruf ohne Konsolenfenster und mit niedriger Priorität, damit der Rechner beim
/// Umcodieren bedienbar bleibt.
pub(crate) fn command(ffmpeg: &Path) -> Command {
    #[cfg(windows)]
    let cmd = {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        let mut cmd = Command::new(ffmpeg);
        cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
        cmd
    };
    #[cfg(not(windows))]
    let cmd = {
        // `nice` ersetzt sich selbst durch ffmpeg; Abbrechen trifft also den richtigen Prozess.
        let mut cmd = Command::new("/usr/bin/nice");
        cmd.args(["-n", "10"]).arg(ffmpeg);
        cmd
    };
    cmd
}

/// Startet ffmpeg (Argumente müssen `-progress pipe:1` enthalten) und meldet den Fortschritt.
/// Ein Fehler enthält die letzten Zeilen der Fehlerausgabe. Kommt ffmpeg [`STALL`] lang nicht
/// voran, wird es beendet. Liefert die Meldungen, auf die `keep` zutrifft.
pub(crate) async fn run<S: AsRef<OsStr>>(
    ffmpeg: &Path,
    args: &[S],
    duration_secs: Option<f64>,
    cancel: &CancellationToken,
    reporter: &mut Reporter,
    keep: fn(&str) -> bool,
) -> Result<Vec<String>> {
    let mut child = command(ffmpeg)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| DownloadError::Ffmpeg(format!("Start fehlgeschlagen: {e}")))?;
    let stdout = child.stdout.take().expect("stdout gepiped");
    let stderr = child.stderr.take().expect("stderr gepiped");
    let stderr_task = tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).split(b'\n');
        let (mut tail, mut kept) = (VecDeque::new(), Vec::new());
        while let Ok(Some(raw)) = lines.next_segment().await {
            let line = String::from_utf8_lossy(&raw).trim().to_string();
            if keep(&line) && kept.len() < 20 {
                kept.push(line.clone());
            }
            tail.push_front(line);
            tail.truncate(3);
        }
        (Vec::from(tail), kept)
    });
    let mut lines = BufReader::new(stdout).lines();
    let mut size = 0u64;
    let mut out_us = 0u64;
    let mut last = (0, 0);
    let mut deadline = Instant::now() + STALL;
    loop {
        tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(l)) => {
                    if let Some(v) = l.strip_prefix("total_size=") {
                        size = v.trim().parse().unwrap_or(size);
                    } else if let Some(v) = l.strip_prefix("out_time_us=").or_else(|| l.strip_prefix("out_time_ms=")) {
                        out_us = v.trim().parse().unwrap_or(out_us);
                    } else if l.starts_with("progress=") {
                        if last != (size, out_us) {
                            last = (size, out_us);
                            deadline = Instant::now() + STALL;
                        }
                        let fraction = duration_secs
                            .filter(|d| *d > 0.0)
                            .map(|d| (out_us as f64 / 1e6 / d).clamp(0.0, 1.0));
                        reporter.report(Progress { downloaded: size, total: None, fraction, bytes_per_sec: 0.0 }, false);
                    }
                }
                Ok(None) | Err(_) => break,
            },
            _ = cancel.cancelled() => {
                let _ = child.kill().await;
                return Err(DownloadError::Cancelled);
            }
            _ = tokio::time::sleep_until(deadline) => {
                let _ = child.kill().await;
                return Err(DownloadError::Ffmpeg("keine Fortschritte mehr, abgebrochen".into()));
            }
        }
    }
    let status = child
        .wait()
        .await
        .map_err(|e| DownloadError::Ffmpeg(e.to_string()))?;
    let (tail, kept) = stderr_task.await.unwrap_or_default();
    if status.success() {
        return Ok(kept);
    }
    Err(DownloadError::Ffmpeg(tail.join(" | ")))
}

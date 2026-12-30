//! yt-dlp als Zusatz für Adressen, die kein eigener Provider kennt: Programm besorgen und aktuell
//! halten, Seiten auflösen, laden.
//!
//! Aufgerufen wird es ohne Shell, ohne Cookies und ohne die Einstellungen des Nutzers; Sperren
//! werden nicht umgangen (`--xff never`, geschützte Versionen fallen weg).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use oerr_core::episode::{self, EpisodeHints};
use oerr_core::{
    ItemMeta, MediaItem, Provider, Quality, StreamFormat, Subtitle, Variant, VariantKind,
};
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Child;
use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::error::{DownloadError, Result};
use crate::ffmpeg;
use crate::http::part_path;
use crate::progress::{Progress, ProgressFn, Reporter};

const RELEASES: &str = "https://github.com/yt-dlp/yt-dlp/releases";
/// So viele Videos einer Seite oder Liste werden höchstens aufgelöst.
const MAX_ENTRIES: u32 = 50;
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(180);
/// So lange darf ein Download ohne Lebenszeichen dauern (auch das Zusammenfügen meldet nichts).
const STALL: Duration = Duration::from_secs(15 * 60);
const PROGRESS: &str = "[oerr]";
/// Kennzeichnet in [`Variant::url`] die gewählte Auflösung.
const HEIGHT_MARK: &str = "#oerr-height=";

/// Titel wie „Reihe (1/6): Folge“.
static NUMBERED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.+?) \((\d+)/\d+\)(?:\s*[:–-]\s*(.+))?$").unwrap());

/// Datei im Release für dieses System.
fn asset() -> Option<&'static str> {
    if cfg!(target_os = "macos") {
        Some("yt-dlp_macos")
    } else if cfg!(all(windows, target_arch = "aarch64")) {
        Some("yt-dlp_arm64.exe")
    } else if cfg!(windows) {
        Some("yt-dlp.exe")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("yt-dlp_linux")
    } else {
        None
    }
}

/// Das von der App verwaltete yt-dlp in ihrem Datenordner.
pub struct Ytdlp {
    dir: PathBuf,
    client: reqwest::Client,
    releases: String,
    /// Während eines Aufrufs gelesen, beim Austausch des Programms geschrieben.
    in_use: Arc<RwLock<()>>,
}

impl Ytdlp {
    pub fn new(dir: PathBuf, client: reqwest::Client) -> Self {
        Self::with_source(dir, client, RELEASES.into())
    }

    fn with_source(dir: PathBuf, client: reqwest::Client, releases: String) -> Self {
        Ytdlp {
            dir,
            client,
            releases,
            in_use: Arc::default(),
        }
    }

    fn program(&self) -> PathBuf {
        self.dir.join(if cfg!(windows) {
            "yt-dlp.exe"
        } else {
            "yt-dlp"
        })
    }

    fn version_file(&self) -> PathBuf {
        self.dir.join("version.txt")
    }

    /// Eingerichtete Version.
    pub fn installed(&self) -> Option<String> {
        let version = std::fs::read_to_string(self.version_file()).ok()?;
        self.program()
            .is_file()
            .then(|| version.trim().to_string())
            .filter(|v| !v.is_empty())
    }

    /// Neueste veröffentlichte Version.
    pub async fn latest(&self) -> Result<String> {
        let url = format!("{}/latest", self.releases);
        let resp = self.client.get(url).send().await?.error_for_status()?;
        // Weiterleitung auf „…/releases/tag/<Version>“; die GitHub-API wäre stark begrenzt.
        resp.url()
            .path()
            .rsplit_once("/tag/")
            .map(|(_, v)| v.to_string())
            .filter(|v| !version_key(v).is_empty())
            .ok_or_else(|| DownloadError::Content("Version von yt-dlp nicht erkannt".into()))
    }

    /// Neuere Version als die eingerichtete, falls es eine gibt.
    pub async fn update(&self) -> Result<Option<String>> {
        let Some(installed) = self.installed() else {
            return Ok(None);
        };
        let latest = self.latest().await?;
        Ok((version_key(&latest) > version_key(&installed)).then_some(latest))
    }

    /// Lädt die neueste Version, prüft sie und richtet sie ein. Bis zum erfolgreichen Ende bleibt
    /// die bisherige unverändert.
    pub async fn install(&self) -> Result<String> {
        let busy = || DownloadError::Content("yt-dlp lädt gerade, bitte danach erneut".into());
        drop(self.in_use.try_write().map_err(|_| busy())?);
        let asset = asset().ok_or_else(|| {
            DownloadError::Content("yt-dlp gibt es für dieses System nicht fertig".into())
        })?;
        let version = self.latest().await?;
        let base = format!("{}/download/{version}", self.releases);
        let sums = crate::http::fetch_text(&self.client, &format!("{base}/SHA2-256SUMS")).await?;
        let expected = sums
            .lines()
            .filter_map(|l| l.split_once(char::is_whitespace))
            .find(|(_, name)| name.trim().trim_start_matches('*') == asset)
            .map(|(sum, _)| sum.to_ascii_lowercase())
            .ok_or_else(|| DownloadError::Content("Prüfsumme von yt-dlp fehlt".into()))?;

        tokio::fs::create_dir_all(&self.dir).await?;
        let fresh = self.dir.join(if cfg!(windows) {
            "yt-dlp-neu.exe"
        } else {
            "yt-dlp-neu"
        });
        let result = async {
            let actual = self.fetch(&format!("{base}/{asset}"), &fresh).await?;
            if actual != expected {
                return Err(DownloadError::Content(
                    "yt-dlp passt nicht zur Prüfsumme und wurde verworfen".into(),
                ));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&fresh, std::fs::Permissions::from_mode(0o755))?;
            }
            // Läuft es hier überhaupt?
            let args = ["--ignore-config", "--version"].map(OsString::from);
            run(&fresh, &args, Duration::from_secs(60)).await?;
            let _swap = self.in_use.try_write().map_err(|_| busy())?;
            std::fs::rename(&fresh, self.program())?;
            std::fs::write(self.version_file(), &version)?;
            Ok(version)
        }
        .await;
        if result.is_err() {
            let _ = std::fs::remove_file(&fresh);
        }
        result
    }

    /// Lädt eine Datei und liefert ihre SHA-256-Prüfsumme.
    async fn fetch(&self, url: &str, to: &Path) -> Result<String> {
        let mut resp = self.client.get(url).send().await?.error_for_status()?;
        let mut file = tokio::fs::File::create(to).await?;
        let mut hash = Sha256::new();
        while let Some(chunk) = resp.chunk().await? {
            hash.update(&chunk);
            file.write_all(&chunk).await?;
        }
        file.sync_all().await?;
        Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
    }

    /// Titel der Seite und ihre Videos.
    pub async fn resolve(&self, url: &str) -> Result<(String, Vec<MediaItem>)> {
        let _guard = self.in_use.read().await;
        self.installed().ok_or(DownloadError::YtdlpMissing)?;
        let mut args = base_args();
        args.extend(["-J", "--playlist-items"].map(OsString::from));
        args.push(format!("1:{MAX_ENTRIES}").into());
        args.extend(address(url)?);
        let out = run(&self.program(), &args, RESOLVE_TIMEOUT).await?;
        let root: Value = serde_json::from_str(&out)
            .map_err(|e| DownloadError::Content(format!("Antwort von yt-dlp: {e}")))?;
        let list = root.get("entries").and_then(Value::as_array);
        let playlist = list.and(text(&root, "title"));
        let single = std::slice::from_ref(&root);
        let items: Vec<MediaItem> = list
            .map_or(single, Vec::as_slice)
            .iter()
            .filter_map(|v| build_item(v, playlist))
            .collect();
        if items.is_empty() {
            return Err(DownloadError::Content(
                "kein abrufbares Video gefunden (geschützt, Livestream oder nur Ton)".into(),
            ));
        }
        let title = playlist.map_or_else(|| items[0].title.clone(), str::to_string);
        Ok((title, items))
    }

    /// Lädt ein Video in die Teildatei zu `target`. Unterbrochenes setzt yt-dlp fort.
    pub async fn download(
        &self,
        ffmpeg: &Path,
        variant: &Variant,
        target: &Path,
        rate: Option<u64>,
        cancel: &CancellationToken,
        on_progress: ProgressFn,
    ) -> Result<u64> {
        let _guard = self.in_use.read().await;
        self.installed().ok_or(DownloadError::YtdlpMissing)?;
        let work = work_dir(target);
        tokio::fs::create_dir_all(&work).await?;
        let (url, height) = split_url(&variant.url);
        let sort = height.map_or(String::new(), |h| format!("res:{h},"));
        let mut args = base_args();
        args.extend(
            [
                "--no-playlist",
                "--quiet",
                "--progress",
                "--newline",
                "--progress-template",
                &format!(
                    "download:{PROGRESS} %(progress.downloaded_bytes)s %(progress.total_bytes)s \
                     %(progress.total_bytes_estimate)s"
                ),
                "--format",
                "bv*+ba/b",
                // Bild und Ton, die überall laufen und die unser ffmpeg zusammenfügen kann.
                "--format-sort",
                &format!("{sort}vcodec:h264,acodec:aac"),
                "--remux-video",
                "mp4",
                "--no-mtime",
                "--output",
                "video.%(ext)s",
                "--ffmpeg-location",
            ]
            .map(OsString::from),
        );
        args.push(std::path::absolute(ffmpeg)?.into());
        if let Some(rate) = rate {
            args.extend(["--limit-rate".into(), rate.to_string().into()]);
        }
        args.extend(address(url)?);

        let mut command = ffmpeg::command(&self.program());
        // Als Ordner statt per `--paths`, das `~` und `$` in Namen auswerten würde.
        command.args(&args).current_dir(&work);
        let mut child = Group::spawn(command)?;
        let stdout = child.0.stdout.take().expect("stdout gepiped");
        let errors = collect_errors(&mut child.0);
        let mut lines = BufReader::new(stdout).lines();
        let mut reporter = Reporter::new(on_progress);
        let mut stages = Stages::default();
        loop {
            tokio::select! {
                line = tokio::time::timeout(STALL, lines.next_line()) => match line {
                    Ok(Ok(Some(l))) => if let Some(p) = stages.read(&l) {
                        reporter.report(p, false);
                    },
                    Ok(_) => break,
                    Err(_) => return Err(DownloadError::Network("yt-dlp antwortet nicht".into())),
                },
                _ = cancel.cancelled() => return Err(DownloadError::Cancelled),
            }
        }
        let status = child.0.wait().await?;
        let errors = errors.await.unwrap_or_default();
        if !status.success() {
            return Err(classify(&errors));
        }
        let video = work.join("video.mp4");
        let len = std::fs::metadata(&video)
            .map_err(|_| DownloadError::Content(format!("yt-dlp lieferte kein MP4 {errors}")))?
            .len();
        std::fs::rename(&video, part_path(target))?;
        remove_work_dir(target);
        Ok(len)
    }
}

/// `2026.12.12` → `[2026, 12, 12]`; leer, wenn es keine Version ist.
fn version_key(v: &str) -> Vec<u32> {
    let parts: Option<Vec<u32>> = v.split('.').map(|p| p.parse().ok()).collect();
    parts.unwrap_or_default()
}

fn base_args() -> Vec<OsString> {
    [
        "--ignore-config",
        "--no-plugin-dirs",
        "--no-cache-dir",
        "--no-warnings",
        "--xff",
        "never",
    ]
    .map(OsString::from)
    .to_vec()
}

/// Nur Webadressen, und nie als Option deutbar.
fn address(url: &str) -> Result<[OsString; 2]> {
    match Url::parse(url) {
        Ok(u) if matches!(u.scheme(), "http" | "https") => Ok(["--".into(), u.as_str().into()]),
        _ => Err(DownloadError::Content("keine Webadresse".into())),
    }
}

fn split_url(url: &str) -> (&str, Option<u32>) {
    match url.rsplit_once(HEIGHT_MARK) {
        Some((url, h)) => (url, h.parse().ok()),
        None => (url, None),
    }
}

/// Arbeitsordner eines Downloads neben dem Ziel.
pub(crate) fn work_dir(target: &Path) -> PathBuf {
    let mut name = part_path(target).into_os_string();
    name.push("s");
    name.into()
}

/// Bisher geladene Bytes im Arbeitsordner.
pub(crate) fn loaded(target: &Path) -> u64 {
    let entries = std::fs::read_dir(work_dir(target)).into_iter().flatten();
    entries
        .flatten()
        .filter_map(|e| Some(e.metadata().ok()?.len()))
        .sum()
}

/// Löscht den Arbeitsordner, aber nur, was yt-dlp dort angelegt hat.
pub(crate) fn remove_work_dir(target: &Path) {
    let dir = work_dir(target);
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with("video.") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let _ = std::fs::remove_dir(dir);
}

/// Prozess samt Kindern. Das fertige yt-dlp startet sich selbst als Kind und ruft ffmpeg auf; nur
/// den ersten Prozess zu beenden ließe die anderen weiterladen.
struct Group(Child);

impl Group {
    fn spawn(mut command: tokio::process::Command) -> Result<Self> {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(unix)]
        command.process_group(0);
        let child = command
            .spawn()
            .map_err(|e| DownloadError::Content(format!("yt-dlp startet nicht: {e}")))?;
        Ok(Group(child))
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        // `id()` ist leer, sobald der Prozess beendet und abgeholt ist.
        let Some(pid) = self.0.id() else { return };
        #[cfg(unix)]
        let mut kill = {
            let mut c = std::process::Command::new("/bin/kill");
            c.args(["-KILL", "--", &format!("-{pid}")]);
            c
        };
        #[cfg(windows)]
        let mut kill = {
            use std::os::windows::process::CommandExt;
            let mut c = std::process::Command::new("taskkill");
            c.args(["/T", "/F", "/PID", &pid.to_string()]);
            c.creation_flags(0x0800_0000);
            c
        };
        let _ = kill.stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
}

/// Sammelt die letzten Fehlermeldungen.
fn collect_errors(child: &mut Child) -> tokio::task::JoinHandle<String> {
    let stderr = child.stderr.take().expect("stderr gepiped");
    tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).split(b'\n');
        let mut last = String::new();
        while let Ok(Some(raw)) = lines.next_segment().await {
            let line = String::from_utf8_lossy(&raw).trim().to_string();
            if line.starts_with("ERROR") || (last.is_empty() && !line.is_empty()) {
                last = line;
            }
        }
        last
    })
}

/// Führt yt-dlp aus und liefert seine Ausgabe.
async fn run(program: &Path, args: &[OsString], timeout: Duration) -> Result<String> {
    use tokio::io::AsyncReadExt;
    let mut command = ffmpeg::command(program);
    command.args(args);
    let mut child = Group::spawn(command)?;
    let mut stdout = child.0.stdout.take().expect("stdout gepiped");
    let errors = collect_errors(&mut child.0);
    let work = async {
        let mut out = Vec::new();
        stdout.read_to_end(&mut out).await?;
        let status = child.0.wait().await?;
        Ok::<_, DownloadError>((out, status))
    };
    let (out, status) = tokio::time::timeout(timeout, work)
        .await
        .map_err(|_| DownloadError::Network("yt-dlp antwortet nicht".into()))??;
    let errors = errors.await.unwrap_or_default();
    // Bei Listen meldet es auch dann einen Fehler, wenn nur einzelne Videos fehlen.
    if !status.success() && out.trim_ascii().is_empty() {
        return Err(classify(&errors));
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// Ordnet eine Fehlermeldung von yt-dlp ein.
fn classify(message: &str) -> DownloadError {
    let text = message.trim_start_matches("ERROR:").trim();
    let lower = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if has(&["drm"]) {
        return DownloadError::Content("mit Kopierschutz (DRM), nicht ladbar".into());
    }
    if has(&[
        "geo restrict",
        "geo-restrict",
        "your country",
        "your location",
    ]) {
        return DownloadError::Region;
    }
    for code in [403, 404, 410, 429, 500, 502, 503, 504] {
        if lower.contains(&format!("http error {code}")) {
            return DownloadError::Http(code);
        }
    }
    if has(&[
        "timed out",
        "resolve",
        "connection",
        "network is",
        "temporary failure",
    ]) {
        return DownloadError::Network(text.into());
    }
    if has(&["no space left"]) {
        return DownloadError::Io(text.into());
    }
    if has(&["postprocessing", "conversion failed"]) {
        return DownloadError::Content(
            "dieses Format kann das mitgelieferte ffmpeg nicht in MP4 umwandeln".into(),
        );
    }
    if has(&["unsupported url"]) {
        return DownloadError::Content("auch yt-dlp kennt diese Seite nicht".into());
    }
    DownloadError::Content(if text.is_empty() {
        "yt-dlp ist abgebrochen".into()
    } else {
        text.into()
    })
}

/// Bild und Ton lädt yt-dlp nacheinander als eigene Dateien.
#[derive(Default)]
struct Stages {
    finished: u64,
    current: u64,
    second: bool,
}

impl Stages {
    fn read(&mut self, line: &str) -> Option<Progress> {
        let mut numbers = line.trim().strip_prefix(PROGRESS)?.split_whitespace();
        let mut number = || Some(numbers.next()?.parse::<f64>().ok()? as u64);
        let (now, exact, estimate) = (number()?, number(), number());
        if now < self.current {
            self.finished += self.current;
            self.second = true;
        }
        self.current = now;
        let share = exact
            .or(estimate)
            .filter(|t| *t > 0)
            .map(|t| (now as f64 / t as f64).min(1.0));
        Some(Progress {
            downloaded: self.finished + now,
            total: None,
            // Der Ton ist klein; davor zählt das Bild als neun Zehntel.
            fraction: share.map(|s| if self.second { 0.9 + s * 0.09 } else { s * 0.9 }),
            bytes_per_sec: 0.0,
        })
    }
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn number(v: &Value, key: &str) -> Option<u32> {
    Some(v.get(key)?.as_f64()? as u32).filter(|n| *n > 0)
}

/// Wählbare Auflösungen, größte zuerst. `None` als einziger Eintrag: unbekannt.
fn heights(info: &Value) -> Vec<Option<u32>> {
    let single = std::slice::from_ref(info);
    let formats = info.get("formats").and_then(Value::as_array);
    let videos: Vec<&Value> = formats
        .map_or(single, Vec::as_slice)
        .iter()
        .filter(|f| text(f, "vcodec") != Some("none") && text(f, "ext") != Some("mhtml"))
        .filter(|f| f.get("has_drm").and_then(Value::as_bool) != Some(true))
        .collect();
    let of = |list: &[&Value]| -> std::collections::BTreeSet<u32> {
        let size = |f: &&Value| {
            let height = number(f, "height")?;
            // Hochformat zählt wie Querformat.
            Some(number(f, "width").map_or(height, |w| w.min(height)))
        };
        list.iter().filter_map(size).collect()
    };
    // Andere Formate lassen sich nicht immer zusammenfügen und laufen nicht überall.
    let common: Vec<&Value> = videos
        .iter()
        .filter(|f| text(f, "vcodec").is_none_or(|c| c.starts_with("avc") || c.starts_with("h264")))
        .copied()
        .collect();
    let mut found = of(&common);
    if found.is_empty() {
        found = of(&videos);
    }
    if found.is_empty() && !videos.is_empty() {
        return vec![None];
    }
    found.into_iter().rev().map(Some).collect()
}

fn build_item(info: &Value, playlist: Option<&str>) -> Option<MediaItem> {
    let live = info.get("is_live").and_then(Value::as_bool) == Some(true)
        || text(info, "live_status") == Some("is_upcoming");
    if live {
        return None;
    }
    let page_url = text(info, "webpage_url")?;
    let variants: Vec<Variant> = heights(info)
        .into_iter()
        .map(|height| Variant {
            language: "und".into(),
            kind: VariantKind::Normal,
            quality: height.map_or(Quality::Hd, Quality::from_height),
            height,
            url: height.map_or(page_url.to_string(), |h| {
                format!("{page_url}{HEIGHT_MARK}{h}")
            }),
            format: StreamFormat::Ytdlp,
        })
        .collect();
    if variants.is_empty() {
        return None;
    }
    let title = text(info, "title")?;
    let site = text(info, "webpage_url_domain").unwrap_or("yt-dlp");
    let numbered = NUMBERED.captures(title);
    let topic = text(info, "series")
        .or_else(|| Some(numbered.as_ref()?.get(1)?.as_str()))
        .or(playlist)
        .or(text(info, "channel"))
        .or(text(info, "uploader"))
        .unwrap_or(site);
    let episode = episode::resolve(
        EpisodeHints {
            api_season: number(info, "season_number"),
            api_episode: number(info, "episode_number"),
            context_season: None,
        },
        &episode::parse(title),
    );
    let broadcast = info
        .get("timestamp")
        .and_then(Value::as_i64)
        .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
        .map(|t| t.with_timezone(&chrono::Local).naive_local());
    let mut subtitles = Vec::new();
    let languages = info.get("subtitles").and_then(Value::as_object);
    for (language, files) in languages.into_iter().flatten() {
        for file in files.as_array().into_iter().flatten() {
            if let (Some("vtt" | "ttml"), Some(url)) = (text(file, "ext"), text(file, "url")) {
                subtitles.push(Subtitle {
                    language: language.clone(),
                    url: url.to_string(),
                });
            }
        }
    }
    // Deutsch zuerst; daraus wählt `subtitles::best_source`.
    subtitles.sort_by_key(|s| (!s.language.starts_with("de"), !s.url.contains("vtt")));
    if let Some(first) = subtitles.first().map(|s| s.language.clone()) {
        subtitles.retain(|s| s.language == first);
    }
    Some(MediaItem {
        id: format!(
            "ytdlp:{}:{}",
            text(info, "extractor_key").unwrap_or_default(),
            text(info, "id")?
        ),
        provider: Provider::Ytdlp,
        sender: site.to_string(),
        topic: topic.to_string(),
        title: title.to_string(),
        episode_title: text(info, "episode")
            .or_else(|| Some(numbered.as_ref()?.get(3)?.as_str()))
            .map(str::to_string),
        is_series: !episode.is_empty(),
        episode,
        description: text(info, "description").unwrap_or_default().to_string(),
        page_url: page_url.to_string(),
        broadcast,
        duration_secs: info
            .get("duration")
            .and_then(Value::as_f64)
            .map(|d| d as u64),
        available_until: None,
        variants,
        subtitles,
        is_trailer: false,
        meta: ItemMeta {
            image_url: text(info, "thumbnail").map(str::to_string),
            ..Default::default()
        },
        restriction: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn versions() {
        assert!(version_key("2027.1.2") > version_key("2026.12.12"));
        assert!(version_key("2026.12.12.1") > version_key("2026.12.12"));
        assert!(version_key("latest").is_empty());
    }

    #[test]
    fn only_web_addresses() {
        assert!(address("--exec=rm").is_err());
        assert!(address("file:///etc/passwd").is_err());
        assert_eq!(address("https://x.org/-a").unwrap()[0], "--");
    }

    #[test]
    fn errors() {
        let c = |m: &str| classify(m);
        assert_eq!(
            c("ERROR: [x] 1: HTTP Error 404: Not Found"),
            DownloadError::Http(404)
        );
        assert_eq!(
            c("ERROR: The uploader has not made this video available in your country"),
            DownloadError::Region
        );
        assert!(matches!(
            c("ERROR: This video is DRM protected"),
            DownloadError::Content(_)
        ));
        assert!(matches!(
            c("ERROR: Connection reset by peer"),
            DownloadError::Network(_)
        ));
        assert!(matches!(c(""), DownloadError::Content(_)));
    }

    #[test]
    fn maps_items() {
        let info = json!({
            "id": "1", "extractor_key": "ORFON", "webpage_url": "https://on.orf.at/video/1/x",
            "webpage_url_domain": "on.orf.at", "title": "Kommissar Rex (1/6): Wien sehen",
            "duration": 5317.52, "timestamp": 1778339700,
            "formats": [
                {"vcodec": "none", "acodec": "mp4a.40.2", "ext": "m4a"},
                {"vcodec": "avc1.64001f", "height": 540, "width": 960},
                {"vcodec": "avc1.64001f", "height": 1280, "width": 720},
                {"vcodec": "vp9", "height": 2160, "width": 3840},
                {"vcodec": "avc1.64001f", "height": 1080, "width": 1920, "has_drm": true},
            ],
            "subtitles": {
                "en": [{"ext": "vtt", "url": "https://x/en.vtt"}],
                "de": [{"ext": "ttml", "url": "https://x/de.ttml"}, {"ext": "vtt", "url": "https://x/de.vtt"}],
            },
        });
        let it = build_item(&info, None).unwrap();
        assert_eq!(
            (it.topic.as_str(), it.sender.as_str()),
            ("Kommissar Rex", "on.orf.at")
        );
        assert_eq!(it.episode_title.as_deref(), Some("Wien sehen"));
        assert_eq!((it.is_series, it.episode.episode), (true, Some(1)));
        let heights: Vec<_> = it.variants.iter().map(|v| v.height).collect();
        assert_eq!(
            heights,
            [Some(720), Some(540)],
            "nur H.264 und ohne Kopierschutz"
        );
        assert_eq!(
            split_url(&it.variants[0].url),
            ("https://on.orf.at/video/1/x", Some(720))
        );
        assert_eq!(it.subtitles[0].url, "https://x/de.vtt");

        let mut live = info.clone();
        live["is_live"] = json!(true);
        assert!(build_item(&live, None).is_none());
        let mut audio = info;
        audio["formats"] = json!([{"vcodec": "none"}]);
        assert!(build_item(&audio, None).is_none());
    }

    #[test]
    fn progress_over_two_files() {
        let mut s = Stages::default();
        assert!(s.read("irgendwas").is_none());
        let p = s.read("[oerr] 500 1000 NA").unwrap();
        assert_eq!((p.downloaded, p.fraction), (500, Some(0.45)));
        s.read("[oerr] 1000 1000 NA").unwrap();
        let p = s.read("[oerr] 10 NA 20").unwrap();
        assert_eq!(p.downloaded, 1010);
        assert!(p.fraction.unwrap() > 0.9);
    }

    /// Ersatzprogramm statt yt-dlp, eingerichtet als Version 1.0.
    #[cfg(unix)]
    pub(crate) fn fake(dir: &Path, script: &str) -> Ytdlp {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(dir).unwrap();
        let t = Ytdlp::new(dir.to_path_buf(), reqwest::Client::new());
        std::fs::write(t.program(), format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(t.program(), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(t.version_file(), "1.0").unwrap();
        t
    }

    #[cfg(unix)]
    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("oerr-ytdlp-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// Ahmt die GitHub-Seite nach: Weiterleitung, Prüfsummen und Datei.
    #[cfg(unix)]
    async fn releases(version: &'static str, body: &'static str, sum: String) -> String {
        use tokio::io::AsyncReadExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = vec![0; 4096];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                let path = req.split(' ').nth(1).unwrap_or_default().to_string();
                let (head, text) = if path == "/latest" {
                    (format!("302 X\r\nlocation: /tag/{version}"), String::new())
                } else if path.ends_with("SUMS") {
                    let sums = format!("00ff  anderes\n{sum}  {}\n", asset().unwrap());
                    ("200 OK".into(), sums)
                } else {
                    ("200 OK".into(), body.to_string())
                };
                let len = text.len();
                let answer = format!(
                    "HTTP/1.1 {head}\r\ncontent-length: {len}\r\nconnection: close\r\n\r\n{text}"
                );
                let _ = sock.write_all(answer.as_bytes()).await;
            }
        });
        base
    }

    #[cfg(unix)]
    fn sha(body: &str) -> String {
        let digest = Sha256::digest(body.as_bytes());
        digest.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Eine fehlerhafte oder nicht lauffähige Fassung ersetzt nie die vorhandene.
    #[cfg(unix)]
    #[tokio::test]
    async fn installs_only_verified_programs() {
        const GOOD: &str = "#!/bin/sh\necho neu\n";
        const BROKEN: &str = "#!/bin/sh\nexit 1\n";
        let dir = temp("install");
        let client = reqwest::Client::new;
        let at = |base| Ytdlp::with_source(dir.clone(), client(), base);

        let t = at(releases("2.0", GOOD, sha(GOOD)).await);
        assert_eq!((t.installed(), t.update().await.unwrap()), (None, None));
        assert_eq!(t.install().await.unwrap(), "2.0");
        assert_eq!(t.installed().as_deref(), Some("2.0"));
        assert_eq!(t.update().await.unwrap(), None);

        for (body, sum) in [(GOOD, sha("anders")), (BROKEN, sha(BROKEN))] {
            let t = at(releases("3.0", body, sum).await);
            assert_eq!(t.update().await.unwrap().as_deref(), Some("3.0"));
            assert!(t.install().await.is_err());
            assert_eq!(t.installed().as_deref(), Some("2.0"));
            assert_eq!(std::fs::read_to_string(t.program()).unwrap(), GOOD);
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "nichts übrig");
        }

        let t = at(releases("3.0", GOOD, sha(GOOD)).await);
        let busy = t.in_use.clone().read_owned().await;
        assert!(t.install().await.is_err(), "nie während eines Downloads");
        drop(busy);
        assert_eq!(t.install().await.unwrap(), "3.0");
        let offline = at("http://127.0.0.1:1".into());
        assert!(offline.update().await.is_err());
        assert_eq!(offline.installed().as_deref(), Some("3.0"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn abort_ends_all_processes() {
        let dir = temp("abort");
        // Wie das echte Programm: Ein Kind lädt, der erste Prozess wartet nur.
        let t = fake(
            &dir,
            "(while true; do echo x >> video.f1.mp4; sleep 0.02; done) &\necho '[oerr] 5 10 NA'\nwait",
        );
        let target = dir.join("Ziel ~ $HOME %(id)s.mp4");
        let cancel = CancellationToken::new();
        let variant = Variant {
            language: "und".into(),
            kind: VariantKind::Normal,
            quality: Quality::Hd,
            height: None,
            url: "https://example.org/".into(),
            format: StreamFormat::Ytdlp,
        };
        let stop = cancel.clone();
        let result = t.download(
            Path::new("/usr/bin/true"),
            &variant,
            &target,
            Some(1_000_000),
            &cancel,
            Arc::new(move |_| {
                let stop = stop.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    stop.cancel();
                });
            }),
        );
        assert_eq!(result.await, Err(DownloadError::Cancelled));
        tokio::time::sleep(Duration::from_millis(100)).await;
        let size = loaded(&target);
        assert!(size > 0, "Teile bleiben zum Fortsetzen");
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(loaded(&target), size, "lädt im Hintergrund weiter");
        crate::http::remove_part(&target).unwrap();
        assert!(!work_dir(&target).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Live: einrichten, auflösen und ein kurzes Stück ORF laden, dann abbrechen.
    /// `OERR_YTDLP=<Adresse>` lädt stattdessen dieses Video vollständig.
    #[tokio::test]
    #[ignore = "Netzwerk"]
    async fn live_ytdlp() {
        let dir = std::env::temp_dir().join("oerr-ytdlp-live");
        let t = Ytdlp::new(dir.join("tool"), crate::default_client());
        if t.installed().is_none() || t.update().await.unwrap().is_some() {
            eprintln!("eingerichtet: {}", t.install().await.unwrap());
        }
        let own = std::env::var("OERR_YTDLP").ok();
        let url = own
            .as_deref()
            .unwrap_or("https://on.orf.at/video/14325269/vorstadtweiber-110");
        let (title, items) = t.resolve(url).await.unwrap();
        let it = &items[0];
        let name = oerr_core::filename::file_name(it, &Default::default(), "mp4");
        let heights: Vec<_> = it.variants.iter().map(|v| v.height).collect();
        eprintln!(
            "{title}: {} Videos, {name}, {heights:?}, {:?}",
            items.len(),
            it.subtitles
        );
        let ffmpeg = std::env::var_os("OERR_FFMPEG").map(PathBuf::from);
        let ffmpeg = ffmpeg::locate(ffmpeg.as_deref()).expect("OERR_FFMPEG");
        let cancel = CancellationToken::new();
        let target = dir.join("v.mp4");
        let stop = (own.is_none()).then(|| cancel.clone());
        let on_progress: ProgressFn = Arc::new(move |p: Progress| {
            if let Some(stop) = stop.as_ref().filter(|_| p.downloaded > 3_000_000) {
                stop.cancel();
            }
        });
        let result = t
            .download(
                &ffmpeg,
                it.variants.last().unwrap(),
                &target,
                None,
                &cancel,
                on_progress,
            )
            .await;
        eprintln!("{result:?}, Teile: {}", loaded(&target));
        if own.is_none() {
            assert_eq!(result, Err(DownloadError::Cancelled));
            assert!(loaded(&target) > 1_000_000);
            crate::http::remove_part(&target).unwrap();
        } else {
            assert!(result.unwrap() > 0);
            eprintln!("{}", part_path(&target).display());
        }
    }
}

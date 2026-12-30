//! Umcodieren nach dem Laden: Bild nach AV1 oder H.265 (10 Bit), Ton nach Opus, dazu die Metadaten
//! aus der Mediathek. Einstellungen und Messwerte: `docs/av1-messung.md`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use oerr_core::{MediaItem, Variant, VariantKind};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

use crate::error::{DownloadError, Result};
use crate::ffmpeg;
use crate::place::{TakenFn, place};
use crate::progress::{ProgressFn, Reporter};
use crate::queue::{JobSpec, subtitle_path};

/// Qualitätsstufe für SVT-AV1 (höher = kleiner und schlechter).
const AV1_CRF: &str = "32";
const AV1_PRESET: &str = "6";
/// Obergrenze für AV1 in Prozent der Bitrate des Originals. Ohne sie würden stark komprimierte
/// Sendungen (Sport) größer als vorher.
const AV1_MAX_PERCENT: u64 = 90;
/// Zielbitrate für H.265 in Prozent des Originals. Mit fester Qualitätsstufe würden manche
/// Sendungen doppelt so groß, und eine Obergrenze hält VideoToolbox nur mit großem Verlust ein.
const HEVC_PERCENT: u64 = 80;
/// „Platzsparer extrem“: höchstens 360p und 40 % der Bitrate, die das Original in dieser Auflösung
/// etwa hätte, mit deutlich sichtbarem Verlust.
const SMALL_PERCENT: u64 = 40;
const SMALL_SIZE: (u32, u32) = (640, 360);
const SMALL_KBPS: (u64, u64) = (120, 450);
const SMALL_UNKNOWN_KBPS: u64 = 220;
/// Platzsparer auf dem Prozessor: diese Stufe, begrenzt auf dieselbe Bitrate.
const AV1_SMALL_CRF: &str = "40";
/// Qualitätsstufen für H.265, falls die Bitrate des Originals unbekannt ist.
const HEVC_QUALITY: &str = "55";
const HEVC_SMALL_QUALITY: &str = "40";
/// Zielbitrate für AV1 auf der GPU in Prozent des Originals (noch nicht gemessen, wie H.265 gewählt).
const AV1_GPU_PERCENT: u64 = 80;
/// Radeon-GPUs der Reihe RX 7000/700M codieren AV1 nur in Blöcken dieser Größe.
const AMF_BLOCK: (u32, u32) = (64, 16);
const MAX_COVER_BYTES: usize = 10 * 1024 * 1024;

/// Verfahren zum Umcodieren, wie es der Nutzer wählt. Welches Gerät rechnet, entscheidet
/// [`Method::profile`] erst beim Start. Bis 0.8 stand hier der Encoder; diese Namen gelten weiter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Method {
    /// AV1 auf dem Prozessor.
    #[default]
    #[serde(alias = "av1Svt")]
    Av1,
    /// AV1 auf der Grafikkarte, notfalls auf dem Prozessor.
    #[serde(alias = "av1Amf", alias = "av1Nvenc", alias = "av1Mf")]
    Av1Gpu,
    /// „Platzsparer extrem“ in AV1, wenn möglich auf der Grafikkarte.
    Av1Small,
    /// H.265 mit 10 Bit (nur macOS).
    #[serde(alias = "hevcVideotoolbox")]
    H265,
    /// „Platzsparer extrem“ in H.265 (nur macOS).
    #[serde(alias = "hevcVideotoolboxSmall")]
    H265Small,
}

impl Method {
    /// Was auf diesem Betriebssystem zur Wahl steht.
    pub const OFFERED: &[Method] = if cfg!(target_os = "macos") {
        Method::MAC
    } else {
        Method::WINDOWS
    };
    const WINDOWS: &[Method] = &[Method::Av1, Method::Av1Gpu, Method::Av1Small];
    const MAC: &[Method] = &[
        Method::Av1,
        Method::H265,
        Method::H265Small,
        Method::Av1Small,
    ];

    /// Hängt das Gerät davon ab, was die Grafikkarte kann?
    pub fn wants_gpu(self) -> bool {
        matches!(self, Method::Av1Gpu | Method::Av1Small)
    }

    /// Legt das Gerät fest; `gpu` ist der nutzbare AV1-Encoder der Grafikkarte.
    pub fn profile(self, gpu: Option<Encoder>) -> Profile {
        let encoder = match self {
            Method::Av1 => Encoder::Av1Svt,
            Method::Av1Gpu | Method::Av1Small => gpu.unwrap_or(Encoder::Av1Svt),
            Method::H265 | Method::H265Small => Encoder::HevcVideotoolbox,
        };
        Profile {
            encoder,
            small: matches!(self, Method::Av1Small | Method::H265Small),
        }
    }
}

/// Programmteil von ffmpeg, der das Bild codiert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoder {
    /// AV1 auf der CPU (SVT-AV1).
    Av1Svt,
    /// H.265 mit 10 Bit auf der GPU (nur macOS).
    HevcVideotoolbox,
    /// AV1 auf AMD-GPUs (nur Windows).
    Av1Amf,
    /// AV1 auf NVIDIA-GPUs (nur Windows, ungetestet).
    Av1Nvenc,
    /// AV1 über den Hardware-Encoder von Windows, z. B. für Intel (ungetestet).
    Av1Mf,
}

impl Encoder {
    /// AV1 auf der Grafikkarte, bester Weg zuerst.
    const AV1_GPU: [Encoder; 3] = [Encoder::Av1Amf, Encoder::Av1Nvenc, Encoder::Av1Mf];

    /// H.265 läuft immer über VideoToolbox, nie über einen Software-Encoder.
    fn is_hevc(self) -> bool {
        self == Encoder::HevcVideotoolbox
    }

    /// Läuft das Verfahren auf der Grafikkarte?
    pub fn uses_gpu(self) -> bool {
        self != Encoder::Av1Svt
    }

    fn is_av1_gpu(self) -> bool {
        Encoder::AV1_GPU.contains(&self)
    }

    fn device(self) -> &'static str {
        match self {
            Encoder::Av1Svt => "Prozessor",
            Encoder::HevcVideotoolbox => "Grafikkarte",
            Encoder::Av1Amf => "Grafikkarte (AMD)",
            Encoder::Av1Nvenc => "Grafikkarte (NVIDIA)",
            Encoder::Av1Mf => "Grafikkarte",
        }
    }
}

/// Encoder samt Einstellung, mit der eine Datei wirklich umcodiert wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Profile {
    pub encoder: Encoder,
    /// „Platzsparer extrem“: höchstens 360p, sehr kleine Bitrate.
    pub small: bool,
}

impl Profile {
    /// Bitrate für Opus; für Mehrkanalton reichen die Stereowerte nicht.
    fn opus_bitrate(self, surround: bool) -> &'static str {
        match (self.small, surround) {
            (true, false) => "42k",
            (true, true) => "128k",
            (false, false) => "64k",
            (false, true) => "192k",
        }
    }

    /// Zielbitrate in kbit/s; `ratio` ist der Anteil der verbleibenden Bildpunkte.
    fn goal_kbps(self, source: u64, percent: u64, ratio: f64) -> u64 {
        if !self.small {
            return (source * percent / 100).max(50);
        }
        let goal = source as f64 * ratio.min(1.0).powf(0.75) * SMALL_PERCENT as f64 / 100.0;
        // Nie mehr als das Original, auch wenn dieses unter der Untergrenze liegt.
        (goal as u64)
            .clamp(SMALL_KBPS.0, SMALL_KBPS.1)
            .min(source.max(50))
    }

    /// Neue Bildmaße, falls das Verfahren die Auflösung begrenzt oder nur bestimmte Maße kann.
    fn target_size(self, from: (u32, u32)) -> Option<(u32, u32)> {
        let (mut w, mut h) = from;
        let limit = |max: u32, n: u32| f64::from(max) / f64::from(n);
        let factor = limit(SMALL_SIZE.0, w).min(limit(SMALL_SIZE.1, h));
        if self.small && factor < 1.0 {
            let even = |n: u32| ((f64::from(n) * factor / 2.0).round() as u32 * 2).max(2);
            (w, h) = (even(w), even(h));
        }
        if self.encoder == Encoder::Av1Amf {
            w = w.next_multiple_of(AMF_BLOCK.0);
            h = h.next_multiple_of(AMF_BLOCK.1);
        }
        ((w, h) != from).then_some((w, h))
    }

    /// Argumente für die erste Bildspur; Bitrate und Bildmaße sind die des Originals.
    fn args(self, source_kbps: Option<u64>, size: Option<(u32, u32)>) -> Vec<String> {
        let mut a: Vec<String> = Vec::new();
        let mut push = |list: &[&str]| a.extend(list.iter().map(|s| s.to_string()));
        let scaled = size.and_then(|s| Some((s, self.target_size(s)?)));
        if let Some((_, (w, h))) = scaled {
            // Ändert sich das Verhältnis der Maße, gleicht `scale` das über die Pixelform aus.
            push(&["-filter:v:0", &format!("scale={w}:{h}:flags=lanczos")]);
        }
        let pixels = |(w, h): (u32, u32)| f64::from(w) * f64::from(h);
        let ratio = scaled.map_or(1.0, |(from, to)| pixels(to) / pixels(from));
        match self.encoder {
            Encoder::Av1Svt => {
                let crf = if self.small { AV1_SMALL_CRF } else { AV1_CRF };
                push(&["-c:v:0", "libsvtav1", "-preset", AV1_PRESET, "-crf", crf]);
                push(&["-pix_fmt:v:0", "yuv420p10le"]);
                if let Some(max) = source_kbps.map(|k| self.goal_kbps(k, AV1_MAX_PERCENT, ratio)) {
                    push(&["-maxrate:v:0", &format!("{max}k")]);
                    push(&["-bufsize:v:0", &format!("{}k", max * 2)]);
                }
            }
            Encoder::HevcVideotoolbox => {
                push(&["-c:v:0", "hevc_videotoolbox", "-allow_sw", "0"]);
                push(&["-profile:v:0", "main10", "-pix_fmt:v:0", "p010le"]);
                match source_kbps.map(|k| self.goal_kbps(k, HEVC_PERCENT, ratio)) {
                    Some(k) => push(&["-b:v:0", &format!("{k}k")]),
                    None if self.small => push(&["-q:v:0", HEVC_SMALL_QUALITY]),
                    None => push(&["-q:v:0", HEVC_QUALITY]),
                }
            }
            Encoder::Av1Amf | Encoder::Av1Nvenc | Encoder::Av1Mf => {
                push(match self.encoder {
                    Encoder::Av1Amf => &[
                        "-c:v:0",
                        "av1_amf",
                        "-usage",
                        "transcoding",
                        "-quality",
                        "quality",
                        "-rc",
                        "vbr_peak",
                        "-pix_fmt:v:0",
                        "p010le",
                    ],
                    Encoder::Av1Nvenc => &[
                        "-c:v:0",
                        "av1_nvenc",
                        "-preset",
                        "p6",
                        "-tune",
                        "hq",
                        "-rc",
                        "vbr",
                        "-pix_fmt:v:0",
                        "p010le",
                    ],
                    // Media Foundation nimmt in ffmpeg nur 8 Bit an.
                    _ => &[
                        "-c:v:0",
                        "av1_mf",
                        "-hw_encoding",
                        "1",
                        "-rate_control",
                        "pc_vbr",
                        "-pix_fmt:v:0",
                        "nv12",
                    ],
                });
                // Unbekannte Bitrate: nach Bildgröße schätzen (1080p rund 3100, 540p rund 780 kbit/s).
                let kbps = match (source_kbps, size) {
                    (Some(k), _) => self.goal_kbps(k, AV1_GPU_PERCENT, ratio),
                    (None, _) if self.small => SMALL_UNKNOWN_KBPS,
                    (None, Some((w, h))) => (u64::from(w) * u64::from(h) * 3 / 2000).max(50),
                    (None, None) => 1500,
                };
                push(&["-b:v:0", &format!("{kbps}k")]);
                push(&["-maxrate:v:0", &format!("{}k", kbps * 2)]);
                push(&["-bufsize:v:0", &format!("{}k", kbps * 4)]);
            }
        }
        push(&["-g", "250"]);
        a
    }
}

/// Dateiformat umcodierter Dateien.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Container {
    #[default]
    Mkv,
    Mp4,
}

impl Container {
    pub fn extension(self) -> &'static str {
        match self {
            Container::Mkv => "mkv",
            Container::Mp4 => "mp4",
        }
    }
}

/// Auftrag zum Umcodieren (beim Einreihen festgelegt).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ConvertSpec {
    #[serde(alias = "encoder")]
    pub method: Method,
    pub container: Container,
}

/// Vorgaben aus den Einstellungen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ConvertDefaults {
    /// `None`: nichts gewählt, die Oberfläche nimmt das beste verfügbare Verfahren.
    #[serde(alias = "encoder", deserialize_with = "chosen_method")]
    pub method: Option<Method>,
    pub container: Container,
}

/// Bis 0.8 stand „av1Svt“ auch ohne eigene Wahl in den Einstellungen.
fn chosen_method<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Method>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(d)?;
    match value {
        None => Ok(None),
        Some(v) if v == "av1Svt" => Ok(None),
        Some(v) => serde_json::from_value(v)
            .map(Some)
            .map_err(serde::de::Error::custom),
    }
}

/// Prüfergebnis eines Verfahrens für die Oberfläche.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MethodInfo {
    pub id: Method,
    /// Gerät, auf dem es laufen würde.
    pub device: &'static str,
    pub available: bool,
    /// Grund, falls nicht verfügbar.
    pub reason: Option<String>,
}

/// Prüft die Verfahren dieses Betriebssystems mit einem kurzen Testbild.
pub async fn check_methods(ffmpeg: Option<&Path>) -> Vec<MethodInfo> {
    let test = async |encoder| match ffmpeg {
        Some(f) => try_encoder(f, encoder).await,
        None => Err("ffmpeg nicht gefunden".to_string()),
    };
    let offers = |m: fn(Method) -> bool| Method::OFFERED.iter().copied().any(m);
    let cpu = test(Encoder::Av1Svt).await;
    let hevc = if offers(|m| m == Method::H265) {
        test(Encoder::HevcVideotoolbox).await
    } else {
        Err(String::new())
    };
    let gpu = match ffmpeg {
        Some(f) if offers(Method::wants_gpu) => find_gpu(f).await,
        _ => None,
    };
    describe_methods(Method::OFFERED, &cpu, &hevc, gpu, ffmpeg.is_some())
}

type Checked = std::result::Result<(), String>;

fn describe_methods(
    methods: &[Method],
    cpu: &Checked,
    hevc: &Checked,
    gpu: Option<Encoder>,
    has_ffmpeg: bool,
) -> Vec<MethodInfo> {
    let info = |&id: &Method| {
        let encoder = id.profile(gpu).encoder;
        let result = match encoder {
            // Wer ausdrücklich die Grafikkarte will, soll nicht unbemerkt den Prozessor bekommen.
            Encoder::Av1Svt if id == Method::Av1Gpu && has_ffmpeg => {
                Err("Diese Grafikkarte kann kein AV1, oder ihr Treiber ist veraltet".to_string())
            }
            Encoder::Av1Svt => cpu.clone(),
            Encoder::HevcVideotoolbox => hevc.clone(),
            _ => Ok(()),
        };
        MethodInfo {
            id,
            device: if id == Method::Av1Gpu && gpu.is_none() {
                "Grafikkarte"
            } else {
                encoder.device()
            },
            available: result.is_ok(),
            reason: result.err(),
        }
    };
    methods.iter().map(info).collect()
}

/// Sucht einen AV1-Encoder der Grafikkarte, der ein Testbild schafft.
pub(crate) async fn find_gpu(ffmpeg: &Path) -> Option<Encoder> {
    if !cfg!(windows) {
        return None;
    }
    for encoder in Encoder::AV1_GPU {
        match try_encoder(ffmpeg, encoder).await {
            Ok(()) => return Some(encoder),
            Err(e) => tracing::info!("{encoder:?} nicht nutzbar: {e}"),
        }
    }
    None
}

async fn try_encoder(ffmpeg: &Path, encoder: Encoder) -> std::result::Result<(), String> {
    const FRAMES: usize = 10;
    const FRAME_BYTES: usize = 640 * 360 * 3 / 2;
    let mut child = ffmpeg::command(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-f", "rawvideo"])
        .args([
            "-pix_fmt", "yuv420p", "-s", "640x360", "-r", "25", "-i", "pipe:0",
        ])
        .args(
            Profile {
                encoder,
                small: false,
            }
            .args(Some(1000), Some((640, 360))),
        )
        .args(["-f", "null", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("ffmpeg startet nicht: {e}"))?;
    let mut stdin = child.stdin.take().expect("stdin gepiped");
    let run = async {
        let feed = async move {
            // Bricht ffmpeg vorher ab, ist der Schreibfehler unwichtig; es zählt der Exit-Code.
            let _ = stdin.write_all(&vec![128u8; FRAMES * FRAME_BYTES]).await;
        };
        tokio::join!(feed, child.wait_with_output()).1
    };
    let out = tokio::time::timeout(Duration::from_secs(20), run)
        .await
        .map_err(|_| "keine Antwort beim Testbild".to_string())?
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stderr);
    Err(if text.contains("Unknown encoder") {
        "im verwendeten ffmpeg nicht enthalten".into()
    } else {
        "auf diesem Gerät nicht nutzbar (Testbild fehlgeschlagen)".into()
    })
}

/// Dauer und Codecs einer Datei laut ffmpeg.
#[derive(Debug, Default, PartialEq)]
struct Inspection {
    duration: Option<f64>,
    video: Option<String>,
    video_kbps: Option<u64>,
    /// Breite und Höhe in Pixeln.
    size: Option<(u32, u32)>,
    /// Seitenverhältnis eines Pixels (nicht überall 1:1).
    pixel_aspect: Option<f64>,
    audio: Vec<String>,
    surround: bool,
}

impl Inspection {
    /// Von [`convert`] erzeugt: Opus-Ton, bei stummen Videos zählt der Bildcodec.
    fn is_converted(&self) -> bool {
        match self.audio.first() {
            Some(codec) => codec == "opus",
            None => matches!(self.video.as_deref(), Some("av1" | "hevc")),
        }
    }

    /// Seitenverhältnis, in dem Player das Bild zeigen.
    fn display_aspect(&self) -> Option<f64> {
        let (w, h) = self.size?;
        Some(f64::from(w) / f64::from(h) * self.pixel_aspect.unwrap_or(1.0))
    }
}

/// „640x360“ → Bildmaße.
fn parse_size(token: &str) -> Option<(u32, u32)> {
    let (w, h) = token.split_once('x')?;
    let size = (w.parse().ok()?, h.parse().ok()?);
    (size.0 > 0 && size.1 > 0).then_some(size)
}

/// Letzte Angabe „SAR a:b“; sie stammt vom Container und gilt vor der des Codecs.
fn parse_pixel_aspect(line: &str) -> Option<f64> {
    let rest = &line[line.rfind("SAR ")? + 4..];
    let (a, b) = rest.split([' ', ']', ',']).next()?.split_once(':')?;
    let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
    (a > 0.0 && b > 0.0).then_some(a / b)
}

fn parse_inspection(text: &str) -> Inspection {
    let mut out = Inspection::default();
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("Duration: ") {
            let clock = rest.split(',').next().unwrap_or_default();
            let parts: Vec<f64> = clock.split(':').filter_map(|p| p.parse().ok()).collect();
            if let [h, m, s] = parts[..] {
                out.duration = Some(h * 3600.0 + m * 60.0 + s);
            }
        } else if line.starts_with("Stream #") {
            let codec = |key: &str| {
                let rest = &line[line.find(key)? + key.len()..];
                rest.split([' ', ',']).next().map(str::to_string)
            };
            if let Some(c) = codec("Video: ") {
                if out.video.is_none() {
                    out.video = Some(c);
                    out.size = line.split([' ', ',']).find_map(parse_size);
                    out.pixel_aspect = parse_pixel_aspect(line);
                    out.video_kbps = line
                        .split(',')
                        .find_map(|p| p.trim().split(" kb/s").next()?.parse().ok());
                }
            } else if let Some(c) = codec("Audio: ") {
                out.surround |= ["5.1", "7.1", "quad"].iter().any(|l| line.contains(l));
                out.audio.push(c);
            }
        }
    }
    out
}

async fn inspect(ffmpeg: &Path, file: &Path) -> Result<Inspection> {
    let out = ffmpeg::command(ffmpeg)
        .args(["-hide_banner", "-i"])
        .arg(file)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| DownloadError::Ffmpeg(format!("Start fehlgeschlagen: {e}")))?;
    Ok(parse_inspection(&String::from_utf8_lossy(&out.stderr)))
}

/// Prüft die fertige Datei gegen das Original, bevor dieses gelöscht wird.
fn verify(source: &Inspection, result: &Inspection) -> Result<()> {
    let fail = |m: &str| Err(DownloadError::Convert(m.to_string()));
    if result.video.is_none() {
        return fail("umcodierte Datei enthält kein Bild");
    }
    if result.audio.len() != source.audio.len() {
        return fail("in der umcodierten Datei fehlt eine Tonspur");
    }
    if let (Some(a), Some(b)) = (source.display_aspect(), result.display_aspect())
        && (a / b - 1.0).abs() > 0.01
    {
        return fail("umcodierte Datei hat ein anderes Bildverhältnis als das Original");
    }
    match (source.duration, result.duration) {
        (Some(a), Some(b)) if (a - b).abs() > (a * 0.01).max(2.0) => {
            fail("umcodierte Datei ist nicht so lang wie das Original")
        }
        (_, None) => fail("umcodierte Datei ist unvollständig"),
        _ => Ok(()),
    }
}

fn kind_name(kind: VariantKind) -> Option<&'static str> {
    match kind {
        VariantKind::Normal => None,
        VariantKind::AudioDescription => Some("Audiodeskription"),
        VariantKind::SignLanguage => Some("Gebärdensprache"),
        VariantKind::OriginalVersion => Some("Originalfassung"),
        VariantKind::ClearSpeech => Some("Klare Sprache"),
    }
}

/// Metadaten als Schlüssel/Wert. Bis `comment` kennt sie auch MP4, der Rest geht nur in MKV.
fn tags(item: &MediaItem, variant: &Variant, container: Container) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let mut add = |k, v: Option<String>| {
        if let Some(v) = v.map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) {
            out.push((k, v));
        }
    };
    let ep = &item.episode;
    let kind = kind_name(variant.kind);
    let title = item.episode_title.as_ref().unwrap_or(&item.title);
    add("title", Some(title.clone()));
    if item.is_series {
        add("show", Some(item.topic.clone()));
        add("season_number", ep.season.map(|n| n.to_string()));
        add("episode_sort", ep.episode.map(|n| n.to_string()));
        add(
            "episode_id",
            ep.episode.map(|e| {
                let season = ep.season.map(|s| format!("S{s:02}")).unwrap_or_default();
                let end = ep.episode_end.filter(|x| *x > e);
                let end = end.map(|x| format!("-E{x:02}")).unwrap_or_default();
                format!("{season}E{e:02}{end}")
            }),
        );
    }
    add("network", Some(item.sender.clone()));
    add(
        "date",
        item.broadcast.map(|d| d.format("%Y-%m-%d").to_string()),
    );
    add("genre", item.meta.genre.clone());
    add("description", Some(item.description.clone()));
    let age = item.meta.age_rating.map(|a| format!("FSK {a}"));
    match container {
        Container::Mp4 => {
            add("synopsis", Some(item.description.clone()));
            let lines = [
                Some(item.page_url.clone()).filter(|u| !u.is_empty()),
                kind.map(|k| format!("Fassung: {k}")),
                age,
            ];
            let text: Vec<String> = lines.into_iter().flatten().collect();
            add("comment", Some(text.join("\n")));
        }
        Container::Mkv => {
            add("topic", (!item.is_series).then(|| item.topic.clone()));
            add(
                "original_title",
                Some(item.title.clone()).filter(|t| t != title),
            );
            add("series_description", item.meta.series_description.clone());
            add("law_rating", age);
            add("url", Some(item.page_url.clone()));
            add("media_id", Some(item.id.clone()));
            add("version", kind.map(str::to_string));
            add(
                "available_until",
                item.available_until
                    .map(|d| d.format("%Y-%m-%d %H:%M").to_string()),
            );
        }
    }
    out
}

/// Schreibt Metadaten im ffmetadata-Format (vermeidet Probleme mit Sonderzeichen und Länge).
fn ffmetadata(tags: &[(&str, String)]) -> String {
    let mut out = String::from(";FFMETADATA1\n");
    for (key, value) in tags {
        out.push_str(key);
        out.push('=');
        for c in value.replace("\r\n", "\n").chars() {
            if matches!(c, '=' | ';' | '#' | '\\' | '\n') {
                out.push('\\');
            }
            out.push(c);
        }
        out.push('\n');
    }
    out
}

struct Cover {
    file: PathBuf,
    jpeg: bool,
}

/// Lädt das Vorschaubild; ohne Bild wird trotzdem umcodiert.
async fn load_cover(client: &reqwest::Client, url: &str, dir: &Path) -> Option<Cover> {
    let get = async {
        let res = client.get(url).send().await.ok()?.error_for_status().ok()?;
        if res
            .content_length()
            .is_some_and(|n| n > MAX_COVER_BYTES as u64)
        {
            return None;
        }
        res.bytes().await.ok()
    };
    let data = tokio::time::timeout(Duration::from_secs(20), get)
        .await
        .ok()??;
    let jpeg = data.starts_with(&[0xFF, 0xD8, 0xFF]);
    if data.len() > MAX_COVER_BYTES || !(jpeg || data.starts_with(b"\x89PNG")) {
        return None;
    }
    let file = dir.join(if jpeg { "cover.jpg" } else { "cover.png" });
    tokio::fs::write(&file, &data).await.ok()?;
    Some(Cover { file, jpeg })
}

struct Inputs<'a> {
    source: &'a Path,
    metadata: &'a Path,
    subtitle: Option<(PathBuf, &'a str)>,
    cover: Option<Cover>,
    /// Stumme Videos haben keine Tonspur.
    audio: bool,
    surround: bool,
    video_kbps: Option<u64>,
    size: Option<(u32, u32)>,
    pixel_aspect: Option<f64>,
}

/// Ohne Angabe zur Pixelform kann `scale` neue Bildmaße nicht ausgleichen; dann gelten die Pixel
/// des Originals als quadratisch.
fn aspect_args(
    profile: Profile,
    size: Option<(u32, u32)>,
    pixel_aspect: Option<f64>,
) -> Vec<String> {
    match size {
        Some((w, h)) if pixel_aspect.is_none() && profile.target_size((w, h)).is_some() => {
            vec!["-aspect:v:0".into(), format!("{w}:{h}")]
        }
        _ => Vec::new(),
    }
}

fn convert_args(
    inp: &Inputs,
    variant: &Variant,
    profile: Profile,
    container: Container,
    out: &Path,
) -> Vec<OsString> {
    let mut a: Vec<OsString> = Vec::new();
    let mut push = |list: &[&str]| a.extend(list.iter().map(OsString::from));
    let mkv = container == Container::Mkv;
    push(&["-hide_banner", "-loglevel", "error", "-y"]);
    push(&["-progress", "pipe:1", "-i"]);
    a.push(inp.source.into());
    a.extend(["-f", "ffmetadata", "-i"].map(OsString::from));
    a.push(inp.metadata.into());
    let mut maps = vec!["0:v:0".to_string()];
    if inp.audio {
        maps.push("0:a".to_string());
    }
    let mut next = 2;
    if let Some((file, _)) = &inp.subtitle {
        a.push("-i".into());
        a.push(file.into());
        maps.push(format!("{next}:s:0"));
        next += 1;
    }
    match &inp.cover {
        Some(c) if mkv => {
            a.push("-attach".into());
            a.push(c.file.clone().into());
        }
        Some(c) => {
            let demuxer = if c.jpeg { "jpeg_pipe" } else { "png_pipe" };
            a.extend(["-f", demuxer, "-i"].map(OsString::from));
            a.push(c.file.clone().into());
            maps.push(format!("{next}:v:0"));
        }
        None => {}
    }
    for m in maps {
        a.extend([OsString::from("-map"), m.into()]);
    }
    let mut push = |list: &[&str]| a.extend(list.iter().map(OsString::from));
    push(&["-map_metadata", "1", "-map_chapters", "0"]);
    a.extend(
        profile
            .args(inp.video_kbps, inp.size)
            .into_iter()
            .chain(aspect_args(profile, inp.size, inp.pixel_aspect))
            .map(OsString::from),
    );
    let mut push = |list: &[&str]| a.extend(list.iter().map(OsString::from));
    if !mkv && profile.encoder.is_hevc() {
        // Nur mit dieser Kennung spielen Apple-Programme H.265 ab.
        push(&["-tag:v:0", "hvc1"]);
    }
    if inp.audio {
        let bitrate = profile.opus_bitrate(inp.surround);
        push(&["-c:a", "libopus", "-vbr", "on", "-b:a", bitrate]);
        push(&["-af", "aformat=channel_layouts=7.1|5.1|stereo|mono"]);
        push(&["-metadata:s:a:0", &format!("language={}", variant.language)]);
        if let Some(name) = kind_name(variant.kind) {
            push(&["-metadata:s:a:0", &format!("title={name}")]);
        }
    }
    if let Some((_, language)) = &inp.subtitle {
        push(&["-c:s", if mkv { "subrip" } else { "mov_text" }]);
        push(&["-metadata:s:s:0", &format!("language={language}")]);
        push(&["-disposition:s:0", "0"]);
    }
    if let Some(c) = &inp.cover {
        if mkv {
            let (mime, name) = if c.jpeg {
                ("mimetype=image/jpeg", "filename=cover.jpg")
            } else {
                ("mimetype=image/png", "filename=cover.png")
            };
            push(&["-metadata:s:t:0", mime, "-metadata:s:t:0", name]);
        } else {
            push(&["-c:v:1", "copy", "-disposition:v:1", "attached_pic"]);
        }
    }
    if mkv {
        push(&["-f", "matroska"]);
    } else {
        push(&["-movflags", "+faststart", "-f", "mp4"]);
    }
    a.push(out.into());
    a
}

/// Zieldatei nach dem Umcodieren.
pub fn converted_path(target: &Path, container: Container) -> PathBuf {
    target.with_extension(container.extension())
}

fn part_path(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".convert.part");
    target.with_file_name(name)
}

/// Ordner für Hilfsdateien, wird beim Verlassen gelöscht.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> std::io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("oerr-dl-convert-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        Ok(TempDir(dir))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Codiert die geladene Datei um und ersetzt sie. Liefert den neuen Pfad und die neue Größe.
/// Bei Fehler oder Abbruch bleibt das Original unverändert.
#[allow(clippy::too_many_arguments)]
pub async fn convert(
    client: &reqwest::Client,
    ffmpeg: &Path,
    spec: &JobSpec,
    profile: Profile,
    container: Container,
    cancel: &CancellationToken,
    on_progress: ProgressFn,
    taken: &TakenFn,
) -> Result<(PathBuf, u64)> {
    let mut target = converted_path(&spec.target, container);
    if !spec.target.is_file() {
        // Beim letzten Mal fertig geworden, aber vor dem Speichern des Zustands beendet.
        if target.is_file() && inspect(ffmpeg, &target).await?.is_converted() {
            let size = tokio::fs::metadata(&target).await?.len();
            return Ok((target, size));
        }
        return Err(DownloadError::Io(format!(
            "{} nicht gefunden",
            spec.target.display()
        )));
    }
    let source = inspect(ffmpeg, &spec.target).await?;
    // Beim letzten Mal fertig geworden, aber vor dem Speichern des Zustands beendet.
    let done = source.is_converted();
    if !done {
        let part = part_path(&spec.target);
        let attempt = async |profile: Profile| {
            encode(
                client,
                ffmpeg,
                spec,
                profile,
                container,
                &source,
                &part,
                cancel,
                on_progress.clone(),
            )
            .await?;
            verify(&source, &inspect(ffmpeg, &part).await?)
        };
        let result = async {
            match attempt(profile).await {
                Err(DownloadError::Convert(e)) if profile.encoder.is_av1_gpu() => {
                    tracing::warn!("AV1 auf der GPU fehlgeschlagen, weiter auf der CPU: {e}");
                    let encoder = Encoder::Av1Svt;
                    attempt(Profile { encoder, ..profile }).await?;
                }
                r => r?,
            }
            // Als Umcodier-Fehler melden: Jeder weitere Versuch kostet die ganze Rechenzeit.
            let moved = if target == spec.target {
                std::fs::rename(&part, &target).map(|()| target.clone())
            } else {
                place(&part, &target, taken)
            };
            moved.map_err(|e| DownloadError::Convert(e.to_string()))
        }
        .await;
        target = match result {
            Ok(path) => path,
            Err(e) => {
                let _ = tokio::fs::remove_file(&part).await;
                return Err(e);
            }
        };
        if target != spec.target
            && let Err(e) = tokio::fs::remove_file(&spec.target).await
        {
            // Etwa in einem Player geöffnet (Windows). Umcodiert ist trotzdem.
            tracing::warn!("Original {:?} nicht gelöscht: {e}", spec.target);
        }
    }
    let path = if done { spec.target.clone() } else { target };
    let size = tokio::fs::metadata(&path).await?.len();
    Ok((path, size))
}

#[allow(clippy::too_many_arguments)]
async fn encode(
    client: &reqwest::Client,
    ffmpeg: &Path,
    spec: &JobSpec,
    profile: Profile,
    container: Container,
    source: &Inspection,
    part: &Path,
    cancel: &CancellationToken,
    on_progress: ProgressFn,
) -> Result<()> {
    let tmp = TempDir::new()?;
    let metadata = tmp.0.join("metadata.txt");
    let tags = tags(&spec.item, &spec.variant, container);
    tokio::fs::write(&metadata, ffmetadata(&tags)).await?;
    let cover = match &spec.item.meta.image_url {
        Some(url) => load_cover(client, url, &tmp.0).await,
        None => None,
    };
    let subtitle = spec.subtitle.as_ref().and_then(|s| {
        ["srt", "vtt"]
            .iter()
            .map(|ext| subtitle_path(&spec.target, ext))
            .find(|p| p.metadata().is_ok_and(|m| m.len() > 0))
            .map(|p| (p, s.language.as_str()))
    });
    let mut inputs = Inputs {
        source: &spec.target,
        metadata: &metadata,
        subtitle,
        cover,
        audio: !source.audio.is_empty(),
        surround: source.surround,
        video_kbps: source.video_kbps,
        size: source.size,
        pixel_aspect: source.pixel_aspect,
    };
    let mut reporter = Reporter::new(on_progress);
    let mut run = async |inputs: &Inputs| {
        let args = convert_args(inputs, &spec.variant, profile, container, part);
        let keep = |_: &str| false;
        ffmpeg::run(ffmpeg, &args, source.duration, cancel, &mut reporter, keep).await
    };
    let result = run(&inputs).await;
    let extras = inputs.subtitle.is_some() || inputs.cover.is_some();
    let result = match result {
        // Defekte Untertitel oder Bilder sollen das Umcodieren nicht verhindern.
        Err(DownloadError::Ffmpeg(e)) if extras => {
            tracing::warn!("Umcodieren ohne Untertitel und Bild wiederholt: {e}");
            inputs.subtitle = None;
            inputs.cover = None;
            run(&inputs).await
        }
        r => r,
    };
    result.map(drop).map_err(|e| match e {
        DownloadError::Ffmpeg(tail) => DownloadError::Convert(tail),
        e => e,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::{DownloadManager, JobState, QueueConfig};
    use oerr_core::{EpisodeInfo, ItemMeta, Provider, Quality, StreamFormat, Subtitle};
    use std::sync::Arc;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/media")
            .join(name)
    }

    /// Mitgeliefertes ffmpeg; ohne vorherigen Build werden die Umcodier-Tests übersprungen.
    fn bundled_ffmpeg() -> Option<PathBuf> {
        let name = if cfg!(windows) {
            "ffmpeg-x86_64-pc-windows-msvc.exe"
        } else {
            "ffmpeg-aarch64-apple-darwin"
        };
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../src-tauri/binaries")
            .join(name);
        p.is_file().then_some(p)
    }

    fn spec(target: PathBuf, container: Container, image: Option<String>) -> JobSpec {
        let date = |d, h| {
            chrono::NaiveDate::from_ymd_opt(2026, 11, d)
                .and_then(|x| x.and_hms_opt(h, 15, 0))
                .unwrap()
        };
        JobSpec {
            item: MediaItem {
                id: "zdf:folge-1".into(),
                provider: Provider::Zdf,
                sender: "ZDF".into(),
                topic: "Das Traumschiff".into(),
                title: "Das Traumschiff - Bangkok".into(),
                episode_title: Some("Bangkok = \"heiß\"; #1".into()),
                is_series: true,
                episode: EpisodeInfo {
                    season: Some(3),
                    episode: Some(7),
                    ..Default::default()
                },
                description: "Erste Zeile\nZweite Zeile mit \\ und ä".into(),
                page_url: "https://www.zdf.de/x?a=1".into(),
                broadcast: Some(date(2, 20)),
                duration_secs: Some(4),
                available_until: Some(date(30, 23)),
                variants: vec![],
                subtitles: vec![],
                is_trailer: false,
                restriction: None,
                meta: ItemMeta {
                    image_url: image,
                    genre: Some("Serie".into()),
                    age_rating: Some(12),
                    series_description: Some("Über die Reihe".into()),
                },
            },
            variant: Variant {
                language: "deu".into(),
                kind: VariantKind::AudioDescription,
                quality: Quality::Normal,
                height: Some(180),
                url: "http://127.0.0.1:9/clip.mp4".into(),
                format: StreamFormat::Mp4,
            },
            target,
            subtitle: Some(Subtitle {
                language: "deu".into(),
                url: String::new(),
            }),
            max_height: None,
            convert: Some(ConvertSpec {
                method: Method::Av1,
                container,
            }),
            want_subtitle: false,
            new_dirs: vec![],
        }
    }

    fn setup(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oerr-dl-conv-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(fixture("clip.mp4"), dir.join("a.mp4")).unwrap();
        std::fs::write(
            dir.join("a.de.srt"),
            "1\n00:00:01,000 --> 00:00:02,000\nGrüße\n",
        )
        .unwrap();
        dir
    }

    fn describe(ffmpeg: &Path, file: &Path) -> String {
        let out = std::process::Command::new(ffmpeg)
            .args(["-hide_banner", "-i"])
            .arg(file)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stderr).into_owned()
    }

    const AV1: Profile = normal(Encoder::Av1Svt);
    const HEVC: Profile = normal(Encoder::HevcVideotoolbox);
    const HEVC_SMALL: Profile = small(Encoder::HevcVideotoolbox);

    const fn normal(encoder: Encoder) -> Profile {
        let small = false;
        Profile { encoder, small }
    }

    const fn small(encoder: Encoder) -> Profile {
        let small = true;
        Profile { encoder, small }
    }

    async fn run(ffmpeg: &Path, spec: &JobSpec) -> Result<(PathBuf, u64)> {
        let profile = spec.convert.unwrap().method.profile(None);
        run_with(ffmpeg, spec, profile).await
    }

    async fn run_with(ffmpeg: &Path, spec: &JobSpec, profile: Profile) -> Result<(PathBuf, u64)> {
        convert(
            &reqwest::Client::new(),
            ffmpeg,
            spec,
            profile,
            spec.convert.unwrap().container,
            &CancellationToken::new(),
            Arc::new(|_| {}),
            &(Arc::new(Default::default) as TakenFn),
        )
        .await
    }

    #[test]
    fn metadata_is_escaped() {
        let text = ffmetadata(&[("title", "a=b; #c\\d\ne".into())]);
        assert_eq!(text, ";FFMETADATA1\ntitle=a\\=b\\; \\#c\\\\d\\\ne\n");
    }

    #[test]
    fn inspection_reads_streams_and_duration() {
        let i = parse_inspection(
            "  Duration: 01:00:26.50, start: 0.0\n  Stream #0:0[0x1](und): Video: h264 (High), yuv420p, 640x360, 536 kb/s, 25 fps\n  Stream #0:1: Audio: aac (LC), 48000 Hz, 5.1, fltp, 128 kb/s",
        );
        assert_eq!(i.duration, Some(3626.5));
        assert_eq!(i.video.as_deref(), Some("h264"));
        assert_eq!(i.audio, ["aac"]);
        assert_eq!(i.video_kbps, Some(536));
        assert_eq!((i.size, i.pixel_aspect), (Some((640, 360)), None));
        let pal = parse_inspection(
            "Stream #0:0[0x1](und): Video: h264 (Main) (avc1 / 0x31637661), yuv420p(tv, bt709), 720x576 [SAR 64:45 DAR 16:9], 900 kb/s",
        );
        assert_eq!(pal.size, Some((720, 576)));
        assert!((pal.display_aspect().unwrap() - 16.0 / 9.0).abs() < 0.001);
        assert!(i.surround);
        let short = Inspection {
            duration: Some(1800.0),
            ..parse_inspection("Stream #0:0: Video: av1\nStream #0:1: Audio: opus")
        };
        assert!(verify(&i, &short).is_err(), "halbe Länge");
    }

    #[test]
    fn bitrate_follows_the_original() {
        let av1 = AV1.args(Some(1000), Some((960, 540))).join(" ");
        assert!(av1.contains("-crf 32") && av1.contains("-maxrate:v:0 900k"));
        let hevc = HEVC.args(Some(1000), Some((960, 540))).join(" ");
        assert!(hevc.contains("-b:v:0 800k") && !hevc.contains("-q:v"));
        let unknown = HEVC.args(None, None).join(" ");
        assert!(unknown.contains("-q:v:0 55") && !unknown.contains("-b:v"));
        let small = HEVC_SMALL.args(Some(1000), Some((960, 540))).join(" ");
        assert!(small.contains("scale=640:360") && small.contains("-b:v:0 217k"));
        assert!(!hevc.contains("scale") && !av1.contains("scale"));
        assert_eq!(HEVC_SMALL.opus_bitrate(false), "42k");
        assert_eq!(HEVC.opus_bitrate(false), "64k");
    }

    #[test]
    fn gpu_av1_follows_the_original_and_fits_amd_blocks() {
        let args = |e: Encoder, kbps, size| normal(e).args(kbps, Some(size)).join(" ");
        let amf = args(Encoder::Av1Amf, Some(1000), (960, 540));
        assert!(amf.contains("-c:v:0 av1_amf") && amf.contains("-b:v:0 800k"));
        assert!(amf.contains("scale=960:544") && amf.contains("p010le"));
        for (from, to) in [
            ((640, 360), Some((640, 368))),
            ((1920, 1080), Some((1920, 1088))),
            ((1280, 720), None),
            ((720, 576), Some((768, 576))),
        ] {
            assert_eq!(normal(Encoder::Av1Amf).target_size(from), to, "{from:?}");
            assert_eq!(normal(Encoder::Av1Nvenc).target_size(from), None);
            assert_eq!(normal(Encoder::Av1Mf).target_size(from), None);
        }
        assert!(args(Encoder::Av1Nvenc, None, (1920, 1080)).contains("-b:v:0 3110k"));
        assert!(args(Encoder::Av1Mf, Some(500), (640, 360)).contains("-hw_encoding 1"));
    }

    /// Dieselbe Skalierung wie für AMF, hier mit SVT-AV1 codiert.
    #[tokio::test]
    async fn amd_block_size_keeps_the_aspect_ratio() {
        let Some(ffmpeg) = bundled_ffmpeg() else {
            return;
        };
        let dir = setup("amf-size");
        for (w, h) in [(640, 360), (960, 540), (720, 540)] {
            let (tw, th) = normal(Encoder::Av1Amf).target_size((w, h)).unwrap();
            for ext in ["mkv", "mp4"] {
                let raw = dir.join("bild.yuv");
                std::fs::write(&raw, vec![90u8; (w * h * 3 / 2) as usize * 10]).unwrap();
                let out = dir.join(format!("{w}.{ext}"));
                let status = std::process::Command::new(&ffmpeg)
                    .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "yuv420p"])
                    .args(["-s", &format!("{w}x{h}"), "-r", "25", "-i"])
                    .arg(&raw)
                    .args(["-vf", &format!("scale={tw}:{th}:flags=lanczos")])
                    .args(["-c:v", "libsvtav1", "-preset", "10"])
                    .args(aspect_args(normal(Encoder::Av1Amf), Some((w, h)), None))
                    .arg(&out)
                    .status()
                    .unwrap();
                assert!(status.success());
                let after = inspect(&ffmpeg, &out).await.unwrap();
                assert_eq!(after.size, Some((tw, th)));
                let got = after.display_aspect().unwrap();
                let want = f64::from(w) / f64::from(h);
                assert!((got / want - 1.0).abs() < 0.001, "{w}x{h} {ext}: {after:?}");
            }
        }
    }

    #[tokio::test]
    async fn silent_video_is_converted() {
        let Some(ffmpeg) = bundled_ffmpeg() else {
            return;
        };
        let dir = setup("silent");
        for container in [Container::Mp4, Container::Mkv] {
            std::fs::copy(fixture("stumm.mp4"), dir.join("a.mp4")).unwrap();
            let s = spec(dir.join("a.mp4"), container, None);
            let (path, size) = run_with(&ffmpeg, &s, small(Encoder::Av1Svt)).await.unwrap();
            let text = describe(&ffmpeg, &path);
            assert!(text.contains("Video: av1") && !text.contains("Audio:"));
            // Ein zweiter Lauf erkennt die fertige Datei.
            let before = std::fs::read(&path).unwrap();
            let again = run_with(&ffmpeg, &s, small(Encoder::Av1Svt)).await.unwrap();
            assert_eq!(again, (path.clone(), size));
            assert_eq!(std::fs::read(&path).unwrap(), before);
        }
    }

    /// Ohne passende GPU (hier: Mac) muss das Umcodieren auf der CPU zu Ende laufen.
    #[tokio::test]
    async fn failing_gpu_falls_back_to_the_cpu() {
        let Some(ffmpeg) = bundled_ffmpeg() else {
            return;
        };
        let dir = setup("gpu-fallback");
        for profile in [normal(Encoder::Av1Amf), small(Encoder::Av1Amf)] {
            std::fs::copy(fixture("aspect-1280x720.mp4"), dir.join("a.mp4")).unwrap();
            let _ = std::fs::remove_file(dir.join("a.mkv"));
            let s = spec(dir.join("a.mp4"), Container::Mkv, None);
            let (path, _) = run_with(&ffmpeg, &s, profile).await.unwrap();
            let text = describe(&ffmpeg, &path);
            assert!(text.contains("Video: av1"));
            assert_eq!(text.contains("640x360"), profile.small, "{text}");
            assert!(!s.target.exists());
        }
    }

    #[test]
    fn hevc_always_uses_videotoolbox_hardware_in_10_bit() {
        for e in [HEVC, HEVC_SMALL] {
            let args = e.args(Some(1000), Some((960, 540))).join(" ");
            for want in [
                "-c:v:0 hevc_videotoolbox",
                "-allow_sw 0",
                "main10",
                "p010le",
            ] {
                assert!(args.contains(want), "{e:?}: {want} fehlt");
            }
        }
    }

    #[test]
    fn small_mode_limits_size_and_bitrate() {
        for (from, to) in [
            ((3840, 2160), Some((640, 360))),
            ((1920, 1080), Some((640, 360))),
            ((768, 432), Some((640, 360))),
            ((640, 360), None),
            ((480, 270), None),
            ((1440, 1080), Some((480, 360))),
            ((1920, 804), Some((640, 268))),
            ((608, 1080), Some((202, 360))),
        ] {
            assert_eq!(HEVC_SMALL.target_size(from), to, "{from:?}");
            assert_eq!(small(Encoder::Av1Svt).target_size(from), to, "{from:?}");
            assert_eq!(AV1.target_size(from), None);
            assert_eq!(HEVC.target_size(from), None);
        }
        let kbps = |k, size| {
            let args = HEVC_SMALL.args(Some(k), Some(size));
            let at = args.iter().position(|a| a == "-b:v:0").unwrap();
            args[at + 1].clone()
        };
        assert_eq!(kbps(500, (640, 360)), "200k");
        assert_eq!(kbps(2847, (1920, 1080)), "219k");
        assert_eq!(kbps(200, (640, 360)), "120k", "Untergrenze");
        assert_eq!(kbps(40_000, (3840, 2160)), "450k", "Obergrenze");
        assert_eq!(kbps(90, (640, 360)), "90k", "nie größer als vorher");
        // AV1 bekommt dieselben Grenzen; auf AMD zusätzlich passende Blöcke.
        let args = |e, k| small(e).args(k, Some((1920, 1080))).join(" ");
        let cpu = args(Encoder::Av1Svt, Some(2847));
        assert!(cpu.contains("-maxrate:v:0 219k") && cpu.contains("scale=640:360"));
        let amd = args(Encoder::Av1Amf, Some(2847));
        assert!(
            amd.contains("scale=640:368") && amd.contains("-b:v:0 222k"),
            "{amd}"
        );
        assert!(args(Encoder::Av1Mf, None).contains("-b:v:0 220k"));
    }

    #[test]
    fn device_is_chosen_by_what_the_gpu_can() {
        let amd = Some(Encoder::Av1Amf);
        assert_eq!(Method::Av1.profile(amd), AV1);
        assert_eq!(Method::Av1Gpu.profile(amd), normal(Encoder::Av1Amf));
        assert_eq!(Method::Av1Small.profile(amd), small(Encoder::Av1Amf));
        assert_eq!(Method::Av1Gpu.profile(None), AV1);
        assert_eq!(Method::Av1Small.profile(None), small(Encoder::Av1Svt));
        assert_eq!(Method::H265Small.profile(None), HEVC_SMALL);

        let list = |gpu| describe_methods(Method::WINDOWS, &Ok(()), &Err("".into()), gpu, true);
        let short = |gpu| {
            list(gpu)
                .iter()
                .map(|m| (m.device, m.available))
                .collect::<Vec<_>>()
        };
        let card = ("Grafikkarte (AMD)", true);
        assert_eq!(short(amd), [("Prozessor", true), card, card]);
        let cpu = ("Prozessor", true);
        assert_eq!(short(None), [cpu, ("Grafikkarte", false), cpu]);
        assert!(list(None)[1].reason.as_ref().unwrap().contains("kein AV1"));

        // Mac: AV1 läuft dort immer auf dem Prozessor, auch wenn H.265 gerade nicht geht.
        let mac = describe_methods(Method::MAC, &Ok(()), &Err("hängt".into()), None, true);
        let mac: Vec<_> = mac.iter().map(|m| (m.id, m.device, m.available)).collect();
        assert_eq!(
            mac,
            [
                (Method::Av1, "Prozessor", true),
                (Method::H265, "Grafikkarte", false),
                (Method::H265Small, "Grafikkarte", false),
                (Method::Av1Small, "Prozessor", true),
            ]
        );
    }

    #[test]
    fn stored_values_of_older_versions_still_work() {
        let spec = |e: &str| {
            let json = serde_json::json!({ "encoder": e, "container": "mp4" });
            let spec: ConvertSpec = serde_json::from_value(json.clone()).unwrap();
            let chosen: ConvertDefaults = serde_json::from_value(json).unwrap();
            assert_eq!(chosen.container, Container::Mp4);
            (spec.method, chosen.method)
        };
        assert_eq!(spec("av1Svt"), (Method::Av1, None), "war die Vorgabe");
        for (old, new) in [
            ("av1Amf", Method::Av1Gpu),
            ("av1Nvenc", Method::Av1Gpu),
            ("av1Mf", Method::Av1Gpu),
            ("hevcVideotoolbox", Method::H265),
            ("hevcVideotoolboxSmall", Method::H265Small),
        ] {
            assert_eq!(spec(old), (new, Some(new)));
        }
        let own = ConvertDefaults {
            method: Some(Method::Av1),
            container: Container::Mkv,
        };
        let text = serde_json::to_string(&own).unwrap();
        assert_eq!(serde_json::from_str::<ConvertDefaults>(&text).unwrap(), own);
    }

    #[test]
    fn changed_aspect_ratio_is_rejected() {
        let with = |size, pixel_aspect| Inspection {
            duration: Some(10.0),
            video: Some("hevc".into()),
            size: Some(size),
            pixel_aspect,
            ..Default::default()
        };
        let pal = with((720, 576), Some(64.0 / 45.0));
        assert!(verify(&pal, &with((640, 360), None)).is_ok());
        assert!(verify(&pal, &with((720, 576), None)).is_err(), "gestaucht");
        assert!(verify(&with((1920, 804), None), &with((640, 268), None)).is_ok());
    }

    /// Codiert Testbilder in verschiedenen Formaten um und vergleicht das Anzeigeverhältnis.
    #[tokio::test]
    async fn aspect_ratio_survives_conversion() {
        let Some(ffmpeg) = bundled_ffmpeg() else {
            return;
        };
        let mut usable = vec![AV1, small(Encoder::Av1Svt)];
        if cfg!(target_os = "macos") && try_encoder(&ffmpeg, HEVC.encoder).await.is_ok() {
            usable.extend([HEVC, HEVC_SMALL]);
        }
        if let Some(gpu) = find_gpu(&ffmpeg).await {
            usable.extend([normal(gpu), small(gpu)]);
        }
        // Feste Quelldateien: Sie erst hier zu codieren, scheiterte, wenn der Hardware-Encoder von
        // macOS hängt. `720x576` hat breite Pixel (16:9).
        let shapes = [
            ("1280x720", 16.0 / 9.0),
            ("720x576", 16.0 / 9.0),
            ("960x720", 4.0 / 3.0),
            ("1280x536", 1280.0 / 536.0),
        ];
        for (shape, want) in shapes {
            let dir = setup(&format!("aspect-{shape}"));
            let source = fixture(&format!("aspect-{shape}.mp4"));
            let before = inspect(&ffmpeg, &source).await.unwrap();
            let aspect = before.display_aspect().unwrap();
            assert!(
                (aspect / want - 1.0).abs() < 0.01,
                "Quelle {shape}: {before:?}"
            );
            for &profile in &usable {
                for container in [Container::Mkv, Container::Mp4] {
                    let name = format!("{:?}-{}-{container:?}.mp4", profile.encoder, profile.small);
                    std::fs::copy(&source, dir.join(&name)).unwrap();
                    let s = spec(dir.join(&name), container, None);
                    let (path, _) = run_with(&ffmpeg, &s, profile).await.unwrap();
                    let after = inspect(&ffmpeg, &path).await.unwrap();
                    let got = after.display_aspect().unwrap();
                    let info = format!("{shape} {name}: {after:?}");
                    assert!((got / want - 1.0).abs() < 0.01, "{info}");
                    let (w, h) = after.size.unwrap();
                    if profile.small {
                        assert!(w <= 640 && h <= 368, "{info}");
                    } else if profile.encoder != Encoder::Av1Amf {
                        assert_eq!(format!("{w}x{h}"), shape, "{info}");
                    }
                }
            }
        }
    }

    #[tokio::test]
    async fn mkv_carries_all_metadata() {
        let Some(ffmpeg) = bundled_ffmpeg() else {
            return;
        };
        let srv =
            crate::http::test_server::serve(std::fs::read(fixture("cover.jpg")).unwrap(), false)
                .await;
        let dir = setup("mkv");
        let spec = spec(
            dir.join("a.mp4"),
            Container::Mkv,
            Some(format!("{}/bild.jpg", srv.base)),
        );
        let (path, size) = run(&ffmpeg, &spec).await.unwrap();
        assert_eq!(path, dir.join("a.mkv"));
        assert!(size > 0 && !spec.target.exists(), "Original ersetzt");
        let text = describe(&ffmpeg, &path);
        for want in [
            "Video: av1",
            "Audio: opus",
            "Subtitle: subrip",
            "Bangkok = \"heiß\"; #1",
            "Das Traumschiff - Bangkok",
            "S03E07",
            "Zweite Zeile mit \\ und ä",
            "2026-11-02",
            "2026-11-30 23:15",
            "https://www.zdf.de/x?a=1",
            "zdf:folge-1",
            "FSK 12",
            "Über die Reihe",
            "Audiodeskription",
            "cover.jpg",
        ] {
            assert!(text.contains(want), "{want} fehlt in:\n{text}");
        }
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(left.len(), 2, "nur MKV und Untertitel: {left:?}");
    }

    #[tokio::test]
    async fn mp4_carries_standard_metadata() {
        let Some(ffmpeg) = bundled_ffmpeg() else {
            return;
        };
        let srv =
            crate::http::test_server::serve(std::fs::read(fixture("cover.jpg")).unwrap(), false)
                .await;
        let dir = setup("mp4");
        let spec = spec(
            dir.join("a.mp4"),
            Container::Mp4,
            Some(format!("{}/bild.jpg", srv.base)),
        );
        let (path, _) = run(&ffmpeg, &spec).await.unwrap();
        assert_eq!(path, spec.target);
        let text = describe(&ffmpeg, &path);
        for want in [
            "Video: av1",
            "Audio: opus",
            "Subtitle: mov_text",
            "Das Traumschiff",
            "S03E07",
            "Serie",
            "https://www.zdf.de/x?a=1",
            "Fassung: Audiodeskription",
            "attached pic",
        ] {
            assert!(text.contains(want), "{want} fehlt in:\n{text}");
        }
        // Ein zweiter Lauf erkennt die fertige Datei.
        let before = std::fs::read(&path).unwrap();
        run(&ffmpeg, &spec).await.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[tokio::test]
    async fn failures_keep_the_original() {
        let Some(ffmpeg) = bundled_ffmpeg() else {
            return;
        };
        // Zieldatei gibt es schon: nicht überschreiben, sondern ausweichen.
        let dir = setup("exists");
        std::fs::write(dir.join("a.mkv"), "fremd").unwrap();
        let s = spec(dir.join("a.mp4"), Container::Mkv, None);
        assert_eq!(run(&ffmpeg, &s).await.unwrap().0, dir.join("a (2).mkv"));
        assert_eq!(std::fs::read(dir.join("a.mkv")).unwrap(), b"fremd");
        // Kaputte Quelle.
        let dir = setup("broken");
        std::fs::write(dir.join("a.mp4"), "kein Video").unwrap();
        let s = spec(dir.join("a.mp4"), Container::Mkv, None);
        assert!(run(&ffmpeg, &s).await.is_err());
        assert!(s.target.exists() && !dir.join("a.mkv").exists());
        // Defekter Untertitel: trotzdem umcodieren.
        let dir = setup("subs");
        std::fs::write(dir.join("a.de.srt"), "<html>").unwrap();
        let s = spec(dir.join("a.mp4"), Container::Mkv, None);
        assert!(run(&ffmpeg, &s).await.is_ok());
    }

    #[tokio::test]
    async fn encoders_are_tested() {
        let none = check_methods(None).await;
        assert!(none.iter().all(|e| !e.available && e.reason.is_some()));
        let Some(ffmpeg) = bundled_ffmpeg() else {
            return;
        };
        let list = check_methods(Some(&ffmpeg)).await;
        assert!(list[0].available, "{:?}", list[0]);
    }

    fn manager(ffmpeg: &Path, parallel_convert: bool) -> DownloadManager {
        let config = QueueConfig {
            ffmpeg: Some(ffmpeg.to_path_buf()),
            parallel_convert,
            ..Default::default()
        };
        let m = DownloadManager::new(config, reqwest::Client::new(), None);
        tokio::spawn(m.clone().run());
        m
    }

    /// Einträge, deren Datei schon geladen ist.
    fn add_loaded(m: &DownloadManager, specs: impl IntoIterator<Item = JobSpec>) {
        let jobs = specs.into_iter().zip(1..).map(|(spec, id)| crate::Job {
            state: JobState::WaitingConvert,
            ..crate::Job::new(id, spec)
        });
        m.restore(jobs.collect());
    }

    async fn wait_for(m: &DownloadManager, f: impl Fn(&[crate::Job]) -> bool) {
        for _ in 0..12_000 {
            if f(&m.snapshot()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let states: Vec<_> = m.snapshot().into_iter().map(|j| j.state).collect();
        panic!("Zeitüberschreitung: {states:?}");
    }

    /// Höchstzahl gleichzeitiger Umcodierungen laut Ereignissen.
    async fn most_at_once(parallel: bool) -> Option<usize> {
        let ffmpeg = bundled_ffmpeg()?;
        // Die Dateien liegen schon am Ziel, der Download entfällt daher.
        let dirs = [1, 2, 3].map(|n| setup(&format!("q{n}-{parallel}")));
        let m = manager(&ffmpeg, parallel);
        let mut events = m.subscribe();
        add_loaded(
            &m,
            dirs.iter()
                .map(|d| spec(d.join("a.mp4"), Container::Mkv, None)),
        );
        m.start();
        wait_for(&m, |j| j.iter().all(|j| j.state == JobState::Completed)).await;
        for (job, dir) in m.snapshot().iter().zip(&dirs) {
            assert_eq!(job.spec.target, dir.join("a.mkv"));
            assert!(job.original_size.is_some() && job.progress.downloaded > 0);
        }
        let mut active = std::collections::HashSet::new();
        let mut most = 0;
        while let Ok(e) = events.try_recv() {
            if let crate::QueueEvent::Changed { job } = e {
                if job.state == JobState::Converting {
                    active.insert(job.id);
                } else {
                    active.remove(&job.id);
                }
                most = most.max(active.len());
            }
        }
        Some(most)
    }

    #[tokio::test]
    async fn parallel_convert_can_be_switched_off() {
        if let Some(most) = most_at_once(false).await {
            assert_eq!(most, 1);
        }
    }

    #[tokio::test]
    async fn small_files_convert_in_pairs() {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        if let Some(most) = most_at_once(true).await {
            assert_eq!(most, if cores >= 6 { 2 } else { 1 });
        }
    }

    /// Die Warteschlange prüft erst die Grafikkarte und nimmt sonst den Prozessor.
    #[tokio::test]
    async fn queue_picks_the_device_for_the_small_mode() {
        let Some(ffmpeg) = bundled_ffmpeg() else {
            return;
        };
        let dir = setup("queue-small");
        std::fs::copy(fixture("aspect-1280x720.mp4"), dir.join("a.mp4")).unwrap();
        let mut s = spec(dir.join("a.mp4"), Container::Mkv, None);
        s.convert.as_mut().unwrap().method = Method::Av1Small;
        let m = manager(&ffmpeg, true);
        add_loaded(&m, [s]);
        m.start();
        wait_for(&m, |j| j[0].state == JobState::Completed).await;
        let text = describe(&ffmpeg, &m.snapshot()[0].spec.target);
        assert!(text.contains("Video: av1") && text.contains("Audio: opus"));
        assert!(text.contains("640x36"), "{text}");
    }

    /// Ein GPU-Auftrag läuft neben einem großen auf der CPU. Ohne passende GPU (Mac) übernimmt der
    /// Rückfall, der Platz auf der Grafikkarte bleibt aber belegt.
    #[tokio::test]
    async fn gpu_and_cpu_convert_side_by_side() {
        let Some(ffmpeg) = bundled_ffmpeg() else {
            return;
        };
        let m = manager(&ffmpeg, true);
        m.assume_gpu(Some(Encoder::Av1Amf));
        let mut events = m.subscribe();
        let specs = [Method::Av1, Method::Av1Gpu].map(|method| {
            let mut s = spec(
                setup(&format!("side-{method:?}")).join("a.mp4"),
                Container::Mkv,
                None,
            );
            s.variant.height = Some(1080);
            s.convert.as_mut().unwrap().method = method;
            s
        });
        add_loaded(&m, specs);
        m.start();
        wait_for(&m, |j| j.iter().all(|j| j.state == JobState::Completed)).await;
        let mut started = 0;
        while let Ok(e) = events.try_recv() {
            if let crate::QueueEvent::Changed { job } = e {
                match job.state {
                    JobState::Converting => started += 1,
                    JobState::Completed => break,
                    _ => {}
                }
            }
        }
        assert!(started >= 2, "beide laufen, bevor der erste fertig ist");
        for job in m.snapshot() {
            assert!(job.spec.target.extension().is_some_and(|e| e == "mkv"));
        }
    }

    /// Misst die Warteschlange mit eigenen Clips:
    /// `OERR_CLIPS=/ordner cargo test --release … queue_speed -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "Messung"]
    async fn queue_speed() {
        let (Some(ffmpeg), Ok(clips)) = (bundled_ffmpeg(), std::env::var("OERR_CLIPS")) else {
            return;
        };
        let cases: [(&str, &[(u32, Method)]); 3] = [
            ("2 x AV1 360p", &[(360, Method::Av1); 2]),
            ("2 x AV1 540p", &[(540, Method::Av1); 2]),
            (
                "AV1 540p + H.265 540p",
                &[(540, Method::Av1), (540, Method::H265)],
            ),
        ];
        for (name, jobs) in cases {
            let mut secs = [0.0; 2];
            for parallel in [false, true] {
                let m = manager(&ffmpeg, parallel);
                let specs = jobs.iter().enumerate().map(|(i, (height, method))| {
                    let dir = setup(&format!("speed-{i}"));
                    let clip = Path::new(&clips).join(format!("c{height}.mp4"));
                    std::fs::copy(clip, dir.join("a.mp4")).unwrap();
                    let mut s = spec(dir.join("a.mp4"), Container::Mkv, None);
                    s.variant.height = Some(*height);
                    s.convert.as_mut().unwrap().method = *method;
                    s
                });
                add_loaded(&m, specs);
                let start = std::time::Instant::now();
                m.start();
                wait_for(&m, |jobs| {
                    jobs.iter().all(|j| match &j.state {
                        JobState::Failed { error } => panic!("{name}: {error}"),
                        state => *state == JobState::Completed,
                    })
                })
                .await;
                secs[usize::from(parallel)] = start.elapsed().as_secs_f64();
            }
            println!(
                "{name}: nacheinander {:.1} s, parallel {:.1} s",
                secs[0], secs[1]
            );
        }
    }

    #[tokio::test]
    async fn cancel_keeps_the_download_and_pause_requeues() {
        let Some(ffmpeg) = bundled_ffmpeg() else {
            return;
        };
        let dir = setup("cancel");
        let m = manager(&ffmpeg, true);
        add_loaded(&m, [spec(dir.join("a.mp4"), Container::Mkv, None)]);
        let id = m.snapshot()[0].id;
        m.start();
        wait_for(&m, |j| j[0].state == JobState::Converting).await;
        m.pause_all();
        wait_for(&m, |j| j[0].state == JobState::WaitingConvert).await;
        assert_eq!(m.cancel(&[id]), 1);
        let job = &m.snapshot()[0];
        assert_eq!(job.state, JobState::Completed);
        assert_eq!(job.spec.target, dir.join("a.mp4"));
        assert!(job.spec.target.exists() && job.spec.convert.is_none());
        assert!(!dir.join("a.mkv").exists());
    }
}

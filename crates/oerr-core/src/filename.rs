//! Erzeugung sauberer, plattformsicherer Dateinamen aus Treffer-Metadaten.
//!
//! Serienfolgen beginnen einheitlich mit `S01E03` (mindestens zweistellig, bei Bedarf breiter,
//! z. B. `S2023E104`). Platzhalter in Vorlagen:
//! `{sxxeyy} {series} {topic} {title} {date} {sender} {season} {episode}`.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::episode::{self, tidy};
use crate::model::{EpisodeInfo, MediaItem};

/// Verhalten, wenn eine Folgennummer, aber keine Staffel bekannt ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "mode", content = "season")]
pub enum SeasonFallback {
    /// Feste Staffel annehmen (Standard: 1 → `S01E12`).
    Default(u32),
    /// Nur die Folge ausgeben (`E12`).
    EpisodeOnly,
}

/// Einstellungen für die Namensgebung.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamingOptions {
    /// Vorlage für Serienfolgen mit Folgennummer.
    pub series_template: String,
    /// Vorlage für alle anderen Sendungen.
    pub default_template: String,
    /// Optionaler Unterordner, `/` trennt Ebenen (z. B. `{series}/Staffel {season}`).
    pub folder_template: Option<String>,
    pub season_fallback: SeasonFallback,
    /// Maximale Länge eines Namensbestandteils in UTF-8-Bytes (APFS/NTFS: 255).
    pub max_component_bytes: usize,
}

impl Default for NamingOptions {
    fn default() -> Self {
        NamingOptions {
            series_template: "{sxxeyy} - {series} - {title}".into(),
            default_template: "{topic} - {title} ({date})".into(),
            folder_template: None,
            season_fallback: SeasonFallback::Default(1),
            max_component_bytes: 255,
        }
    }
}

const RESERVED_WINDOWS: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Reserve für einen Kollisionszusatz wie ` (12)`.
const COLLISION_RESERVE: usize = 5;

static COLON: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*:\s*").unwrap());
static WS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static DASH_RUN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*-\s*(?:-\s*)+").unwrap());
static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{([a-z]+)\}").unwrap());

/// Formatiert die Folgenkennung, z. B. `S01E03`, `S01E01-E02`, `E12`.
pub fn episode_tag(info: &EpisodeInfo, fallback: SeasonFallback) -> Option<String> {
    let episode = info.episode?;
    let width = |n: u32| n.to_string().len().max(2);
    let mut tag = match (info.season, fallback) {
        (Some(s), _) | (None, SeasonFallback::Default(s)) => {
            format!("S{s:0w$}E{episode:0e$}", w = width(s), e = width(episode))
        }
        (None, SeasonFallback::EpisodeOnly) => format!("E{episode:0e$}", e = width(episode)),
    };
    if let Some(end) = info.episode_end.filter(|e| *e > episode) {
        tag.push_str(&format!("-E{end:0e$}", e = width(end)));
    }
    Some(tag)
}

/// Serienname des Treffers.
pub fn series_name(item: &MediaItem) -> String {
    let topic = item.topic.trim();
    if topic.is_empty() {
        episode::parse(&item.title).cleaned
    } else {
        topic.to_string()
    }
}

/// Folgentitel ohne Folgen-Notation und ohne redundantes Serienpräfix.
pub fn episode_title(item: &MediaItem) -> String {
    let base = match &item.episode_title {
        Some(t) => t.clone(),
        None => episode::parse(&item.title).cleaned,
    };
    strip_prefix_ci(&base, &series_name(item))
}

/// Entfernt `prefix` (ohne Groß-/Kleinschreibung) samt folgendem Trennzeichen.
fn strip_prefix_ci(text: &str, prefix: &str) -> String {
    if prefix.is_empty() {
        return text.to_string();
    }
    let lower = text.to_lowercase();
    let plower = prefix.to_lowercase();
    if lower == plower {
        return String::new();
    }
    if lower.starts_with(&plower) {
        // Byte-Index im Original bestimmen (to_lowercase kann Längen ändern → zeichenweise).
        let n = prefix.chars().count();
        let rest: String = text.chars().skip(n).collect();
        if rest.starts_with(|c: char| c.is_whitespace() || ":-–|,".contains(c)) {
            return tidy(&rest);
        }
    }
    text.to_string()
}

/// Ersetzt Platzhalter in einer Vorlage.
fn render(template: &str, item: &MediaItem, opts: &NamingOptions) -> String {
    let series = series_name(item);
    let title = episode_title(item);
    let full_title = episode::parse(&item.title).cleaned;
    PLACEHOLDER
        .replace_all(template, |c: &regex::Captures<'_>| match &c[1] {
            "sxxeyy" => episode_tag(&item.episode, opts.season_fallback).unwrap_or_default(),
            "series" => series.clone(),
            "topic" => {
                // Thema weglassen, wenn der Titel es schon enthält.
                let topic = item.topic.trim();
                if topic.is_empty() || full_title.to_lowercase().starts_with(&topic.to_lowercase())
                {
                    String::new()
                } else {
                    topic.to_string()
                }
            }
            "title" => {
                if item.is_series && item.episode.episode.is_some() {
                    title.clone()
                } else if full_title.is_empty() {
                    item.title.clone()
                } else {
                    full_title.clone()
                }
            }
            "date" => item
                .broadcast
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_default(),
            "sender" => item.sender.clone(),
            "season" => item
                .episode
                .season
                .map(|s| format!("{s:02}"))
                .unwrap_or_default(),
            "episode" => item
                .episode
                .episode
                .map(|e| format!("{e:02}"))
                .unwrap_or_default(),
            other => format!("{{{other}}}"),
        })
        .into_owned()
}

/// Dateiname ohne Endung.
pub fn file_stem(item: &MediaItem, opts: &NamingOptions) -> String {
    let use_series = episode_tag(&item.episode, opts.season_fallback).is_some() && !item.is_trailer;
    let template = if use_series {
        &opts.series_template
    } else {
        &opts.default_template
    };
    let rendered = tidy(&render(template, item, opts));
    let limit = opts
        .max_component_bytes
        .saturating_sub(COLLISION_RESERVE + 8); // Platz für „.mp4“, „.de.srt“
    sanitize_component(&rendered, limit)
}

/// Vollständiger Dateiname mit Endung (`ext` ohne Punkt, z. B. `mp4`).
pub fn file_name(item: &MediaItem, opts: &NamingOptions, ext: &str) -> String {
    format!("{}.{}", file_stem(item, opts), ext.trim_start_matches('.'))
}

/// Relativer Unterordner gemäß `folder_template` (bereits bereinigte Komponenten).
pub fn folder_components(item: &MediaItem, opts: &NamingOptions) -> Vec<String> {
    let Some(template) = &opts.folder_template else {
        return vec![];
    };
    template
        .split('/')
        .map(|part| sanitize_component(&tidy(&render(part, item, opts)), opts.max_component_bytes))
        .filter(|c| c != UNNAMED)
        .collect()
}

/// Unterordner, die im Fenster „Zur Downloadliste“ gewählt wurden.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderChoice {
    /// Ordner nach Serie und Staffel bzw. Thema.
    pub subfolders: bool,
    /// Darin für jede Datei ein eigener Ordner; wirkt nur mit `subfolders`.
    pub per_file: bool,
}

/// Unterordner für eine Sendung. Eine eigene Vorlage hat Vorrang, sonst gilt `Serie/Staffel 01`
/// für Serien und das Thema für alles andere.
pub fn auto_folders(item: &MediaItem, opts: &NamingOptions) -> Vec<String> {
    if opts.folder_template.is_some() {
        return folder_components(item, opts);
    }
    let topic = tidy(item.topic.trim());
    let is_series = item.is_series || !item.episode.is_empty();
    let title = episode::parse(&item.title).cleaned;
    // Ein Film, dessen Thema nur sein Titel ist, braucht keinen eigenen Ordner.
    if topic.is_empty() || (!is_series && topic.to_lowercase() == title.to_lowercase()) {
        return vec![];
    }
    // Gleiche Staffel wie im Dateinamen, auch wenn sie dort nur angenommen ist.
    let season = item.episode.season.or(match opts.season_fallback {
        SeasonFallback::Default(s) if item.episode.episode.is_some() && !item.is_trailer => Some(s),
        _ => None,
    });
    [Some(topic), season.map(|s| format!("Staffel {s:02}"))]
        .into_iter()
        .flatten()
        .map(|part| sanitize_component(&part, opts.max_component_bytes))
        .filter(|c| c != UNNAMED)
        .collect()
}

const UNNAMED: &str = "Unbenannt";

/// Macht einen Namensbestandteil sicher für macOS und Windows.
///
/// - Unicode NFC, Steuerzeichen entfernt
/// - `:` → ` - `, `/ \ |` → `-`, `"` → `'`, `< > ? *` entfernt
/// - Leerraum und doppelte Bindestriche zusammengefasst, keine führenden Punkte,
///   keine abschließenden Punkte/Leerzeichen
/// - Windows-reservierte Namen erhalten ein `_`
/// - auf `max_bytes` UTF-8-Bytes gekürzt (an Zeichengrenze)
pub fn sanitize_component(input: &str, max_bytes: usize) -> String {
    let nfc: String = input.nfc().collect();
    let s = COLON.replace_all(&nfc, " - ");
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '/' | '\\' | '|' => out.push('-'),
            '"' | '“' | '”' | '„' => out.push('\''),
            '<' | '>' | '?' | '*' => {}
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    let s = WS.replace_all(&out, " ");
    let s = DASH_RUN.replace_all(&s, " - ");
    let mut s = trim_edges(&s);

    if s.len() > max_bytes {
        let mut cut = max_bytes;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s = trim_edges(&s[..cut]);
    }

    let base = s
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    if RESERVED_WINDOWS.contains(&base.as_str()) {
        let idx = s.find('.').unwrap_or(s.len());
        s.insert(idx, '_');
    }
    if s.is_empty() { UNNAMED.to_string() } else { s }
}

fn trim_edges(s: &str) -> String {
    s.trim_start_matches(|c: char| c.is_whitespace() || c == '.' || c == '-')
        .trim_end_matches(|c: char| c.is_whitespace() || c == '.' || c == '-')
        .to_string()
}

/// Hängt ` (2)`, ` (3)`, … an, bis `exists` den Namen nicht mehr kennt.
pub fn unique_name(stem: &str, ext: &str, exists: impl Fn(&str) -> bool) -> String {
    let ext = ext.trim_start_matches('.');
    let candidate = format!("{stem}.{ext}");
    if !exists(&candidate) {
        return candidate;
    }
    (2u32..)
        .map(|n| format!("{stem} ({n}).{ext}"))
        .find(|c| !exists(c))
        .expect("unendlicher Iterator")
}

/// Kürzt `stem`, damit `dir` + Trenner + `stem.ext` höchstens `max_chars` Zeichen lang ist
/// (Windows-MAX_PATH-Schutz; Standard für Aufrufer: 240).
pub fn fit_to_path(dir: &str, stem: &str, ext: &str, max_chars: usize) -> String {
    let fixed = dir.chars().count() + 1 + 1 + ext.trim_start_matches('.').chars().count();
    let budget = max_chars.saturating_sub(fixed + COLLISION_RESERVE).max(8);
    if stem.chars().count() <= budget {
        return stem.to_string();
    }
    trim_edges(&stem.chars().take(budget).collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::episode::{EpisodeHints, parse, resolve};
    use crate::model::test_support::item;
    use chrono::NaiveDate;

    fn series_item(topic: &str, title: &str, hints: EpisodeHints) -> MediaItem {
        let mut it = item(title);
        it.topic = topic.into();
        it.is_series = true;
        it.episode = resolve(hints, &parse(title));
        it
    }

    fn opts() -> NamingOptions {
        NamingOptions::default()
    }

    #[test]
    fn tags() {
        let info = |s, e, end| EpisodeInfo {
            season: s,
            episode: e,
            episode_end: end,
            ..Default::default()
        };
        let d = SeasonFallback::Default(1);
        assert_eq!(
            episode_tag(&info(Some(1), Some(3), None), d).unwrap(),
            "S01E03"
        );
        assert_eq!(
            episode_tag(&info(None, Some(12), None), d).unwrap(),
            "S01E12"
        );
        assert_eq!(
            episode_tag(&info(None, Some(12), None), SeasonFallback::EpisodeOnly).unwrap(),
            "E12"
        );
        assert_eq!(
            episode_tag(&info(Some(2), Some(104), None), d).unwrap(),
            "S02E104"
        );
        assert_eq!(
            episode_tag(&info(Some(2023), Some(4), None), d).unwrap(),
            "S2023E04"
        );
        assert_eq!(
            episode_tag(&info(Some(1), Some(1), Some(2)), d).unwrap(),
            "S01E01-E02"
        );
        assert_eq!(episode_tag(&info(Some(1), None, None), d), None);
    }

    #[test]
    fn series_examples() {
        let cases = [
            (
                series_item(
                    "Das Traumschiff",
                    "Das Traumschiff: Bangkok",
                    EpisodeHints {
                        context_season: Some(1),
                        api_episode: Some(3),
                        ..Default::default()
                    },
                ),
                "S01E03 - Das Traumschiff - Bangkok.mp4",
            ),
            (
                series_item(
                    "Tatort",
                    "Folge 3: Der Fall (S01/E03)",
                    EpisodeHints::default(),
                ),
                "S01E03 - Tatort - Der Fall.mp4",
            ),
            (
                series_item(
                    "Die Bergretter",
                    "Staffel 2, Folge 7: Lawine",
                    EpisodeHints::default(),
                ),
                "S02E07 - Die Bergretter - Lawine.mp4",
            ),
            (
                series_item(
                    "Der Bergdoktor",
                    "Der Bergdoktor - Folge 112",
                    EpisodeHints::default(),
                ),
                "S01E112 - Der Bergdoktor.mp4",
            ),
            (
                series_item(
                    "Sketch",
                    "S01E01-E02 Doppel: Teil A/B?",
                    EpisodeHints::default(),
                ),
                "S01E01-E02 - Sketch - Doppel - Teil A-B.mp4",
            ),
        ];
        for (it, expected) in cases {
            assert_eq!(file_name(&it, &opts(), "mp4"), expected);
        }
    }

    #[test]
    fn non_series_examples() {
        let mut it = item("Die Alpen");
        it.topic = "Terra X".into();
        it.broadcast = NaiveDate::from_ymd_opt(2025, 11, 2)
            .unwrap()
            .and_hms_opt(19, 30, 0);
        assert_eq!(
            file_name(&it, &opts(), "mp4"),
            "Terra X - Die Alpen (2025-11-02).mp4"
        );

        // Thema bereits im Titel → nicht doppeln; ohne Datum keine leeren Klammern.
        let mut it = item("heute journal vom 3. Januar");
        it.topic = "heute journal".into();
        assert_eq!(
            file_name(&it, &opts(), "mp4"),
            "heute journal vom 3. Januar.mp4"
        );
    }

    #[test]
    fn trailer_never_numbered() {
        let mut it = series_item("Serie", "S01E02 Trailer", EpisodeHints::default());
        it.is_trailer = true;
        assert!(!file_name(&it, &opts(), "mp4").starts_with("S01E02"));
    }

    #[test]
    fn folder_template() {
        let it = series_item(
            "Das Traumschiff",
            "S03E01 Kapstadt",
            EpisodeHints::default(),
        );
        let o = NamingOptions {
            folder_template: Some("{series}/Staffel {season}".into()),
            ..opts()
        };
        assert_eq!(
            folder_components(&it, &o),
            vec!["Das Traumschiff", "Staffel 03"]
        );
    }

    #[test]
    fn automatic_folders() {
        let with = |topic: &str, title: &str| series_item(topic, title, EpisodeHints::default());
        let folders = |it: &MediaItem| auto_folders(it, &opts()).join("/");
        let it = with("Das Traumschiff", "S03E01 Kapstadt");
        assert_eq!(folders(&it), "Das Traumschiff/Staffel 03");
        let own = NamingOptions {
            folder_template: Some("{sender}".into()),
            ..opts()
        };
        assert_eq!(auto_folders(&it, &own), [it.sender.as_str()]);

        let mut it = with("Der Bergdoktor", "Der Bergdoktor - Folge 112");
        assert_eq!(folders(&it), "Der Bergdoktor/Staffel 01", "wie S01E112");
        let episode_only = NamingOptions {
            season_fallback: SeasonFallback::EpisodeOnly,
            ..opts()
        };
        assert_eq!(auto_folders(&it, &episode_only), ["Der Bergdoktor"]);
        it.is_trailer = true;
        assert_eq!(folders(&it), "Der Bergdoktor");

        assert_eq!(folders(&with("Tatort", "Der Fall")), "Tatort");
        assert_eq!(folders(&with("../A: B/C", "Der Fall")), "A - B-C");
        assert_eq!(folders(&with("", "S01E02 Ohne Thema")), "");
        let mut film = item("Die Alpen");
        film.topic = "Terra X".into();
        assert_eq!(folders(&film), "Terra X");
        film.topic = "Die Alpen".into();
        assert_eq!(folders(&film), "");
    }

    #[test]
    fn sanitize_rules() {
        let s = |x: &str| sanitize_component(x, 255);
        assert_eq!(s("Wer wird Millionär?"), "Wer wird Millionär");
        assert_eq!(s("A: B"), "A - B");
        assert_eq!(s("AC/DC \\ Live | 2024"), "AC-DC - Live - 2024");
        assert_eq!(s("Sag \"Hallo\" <bitte>*"), "Sag 'Hallo' bitte");
        assert_eq!(s("Ende...  "), "Ende");
        assert_eq!(s("..versteckt"), "versteckt");
        assert_eq!(s("Zeile\nUmbruch\t!"), "Zeile Umbruch !");
        assert_eq!(s("CON"), "CON_");
        assert_eq!(s("aux.mp4"), "aux_.mp4");
        assert_eq!(s("Console"), "Console");
        assert_eq!(s("???"), "Unbenannt");
        // NFD (macOS) → NFC
        assert_eq!(s("Mu\u{0308}nchen"), "München");
        assert_eq!(s("Mu\u{0308}nchen").len(), "München".len());
    }

    #[test]
    fn truncation_respects_bytes_and_char_boundaries() {
        let long = "Ä".repeat(200); // 400 Bytes
        let out = sanitize_component(&long, 255);
        assert!(out.len() <= 255);
        assert!(out.chars().all(|c| c == 'Ä'));

        let mut it = item(&"Sehr langer Titel ".repeat(30));
        it.topic = "Thema".into();
        let name = file_name(&it, &opts(), "mp4");
        assert!(name.len() <= 255, "{}", name.len());
        assert!(name.ends_with(".mp4"));
    }

    #[test]
    fn unique_names() {
        let existing = ["a.mp4", "a (2).mp4"];
        let name = unique_name("a", "mp4", |n| existing.contains(&n));
        assert_eq!(name, "a (3).mp4");
        assert_eq!(unique_name("b", ".mp4", |_| false), "b.mp4");
    }

    #[test]
    fn windows_path_budget() {
        let dir = "C:\\Users\\nutzer\\Videos\\Mediathek";
        let stem = "x".repeat(300);
        let fitted = fit_to_path(dir, &stem, "mp4", 240);
        assert!(dir.len() + 1 + fitted.len() + 4 + 5 <= 240);
    }
}

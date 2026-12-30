//! Erkennung von Staffel-/Folgen-Notationen in Titeln und Ableitung der `EpisodeInfo`.
//!
//! Unterstützte Notationen (Groß-/Kleinschreibung egal, wo sinnvoll):
//! - `S01E03`, `S1E3`, `S01.E03`, `s01 e03`, `(S01/E03)` (ARD-Stil), Doppelfolgen `S01E01-E02`
//! - `Staffel 2, Folge 7`, `Staffel 2 - Episode 7`, `Season 1 Episode 4`
//! - `1x03` (Folge mindestens zweistellig, nicht vor Maßeinheiten wie `2x20 m`)
//! - nur Folge: `Folge 12`, `Episode 12`, `Teil 2`, `Teil 2 von 3`, `Teil II`, `(3/6)`, `E05`
//! - nur Staffel: `Staffel 3`, `Season 3`, `3. Staffel`
//!
//! Bewusst **nicht** als Folge erkannt: `Folge vom 12.03.2024` (Datum), Zahlen ohne Schlüsselwort
//! (`Tatort 1234`), `Das 1x1 des Kochens` (Folge nicht zweistellig).

use std::sync::LazyLock;

use chrono::NaiveDate;
use regex::Regex;

use crate::model::{EpisodeInfo, EpisodeSource, MediaItem};

/// Ergebnis des Titel-Parsers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedEpisode {
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub episode_end: Option<u32>,
    /// Gesamtzahl der Folgen, z. B. aus `(3/6)` oder `Teil 2 von 3`.
    pub total: Option<u32>,
    /// Datum aus `Folge vom 12.03.2024` o. Ä.
    pub date: Option<NaiveDate>,
    /// Titel ohne die erkannten Notationen.
    pub cleaned: String,
}

impl ParsedEpisode {
    pub fn has_numbers(&self) -> bool {
        self.season.is_some() || self.episode.is_some()
    }
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("gültiger Regex")
}

static SXXEYY: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\bS(\d{1,4})\s*[._/\- ]?\s*E(\d{1,4})(?:[-–]E?(\d{1,4})|\s+[-–]\s+E(\d{1,4}))?\b")
});
static STAFFEL_FOLGE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\bStaffel\s*(\d{1,4})\s*[,:;/\-–|]?\s*(?:Folge|Episode|Teil|Ep\.?)\s*(\d{1,4})\b")
});
static SEASON_EPISODE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\bSeason\s*(\d{1,4})\s*[,:;/\-–]?\s*(?:Episode|Ep\.?)\s*(\d{1,4})\b")
});
static NXM: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(\d{1,2})x(\d{2,3})\b"));
static UNIT_AFTER: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)^\s*(?:m|cm|mm|km|meter|kg|g|l|min|sek|s|h)\b"));
static EPISODE_KEYWORD: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\b(?:Folge|Episode|Ep\.|Teil)\s*(\d{1,4})(?:\s*(?:/|von|of)\s*(\d{1,4}))?\b")
});
static ROMAN_TEIL: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:Teil|TEIL)\s+([IVX]{1,6})\b"));
static PART_OF_TOTAL: LazyLock<Regex> = LazyLock::new(|| re(r"\((\d{1,3})\s*/\s*(\d{1,3})\)"));
static BARE_E: LazyLock<Regex> = LazyLock::new(|| re(r"\bE(\d{2,4})\b"));
static SEASON_ONLY: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)\b(?:Staffel|Season)\s*(\d{1,4})\b|\b(\d{1,2})\.\s*Staffel\b"));
static DATE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d{1,2})\.(\d{1,2})\.(\d{4})\b"));

static EMPTY_BRACKETS: LazyLock<Regex> = LazyLock::new(|| re(r"\(\s*\)|\[\s*\]"));
static SEPARATOR_RUN: LazyLock<Regex> =
    LazyLock::new(|| re(r"\s*[-–:|,;/·•]\s*(?:[-–:|,;/·•]\s*)+"));
static WHITESPACE: LazyLock<Regex> = LazyLock::new(|| re(r"\s+"));

fn num(m: Option<regex::Match<'_>>) -> Option<u32> {
    m.and_then(|m| m.as_str().parse().ok())
}

fn roman_to_u32(s: &str) -> Option<u32> {
    let value = |c| match c {
        'I' => Some(1),
        'V' => Some(5),
        'X' => Some(10),
        _ => None,
    };
    let digits: Vec<u32> = s.chars().map(value).collect::<Option<_>>()?;
    let mut total = 0i64;
    for (i, d) in digits.iter().enumerate() {
        let d = i64::from(*d);
        if digits.get(i + 1).is_some_and(|n| i64::from(*n) > d) {
            total -= d;
        } else {
            total += d;
        }
    }
    u32::try_from(total).ok().filter(|v| *v > 0)
}

/// Parst Staffel-/Folgen-Notationen aus einem Titel.
pub fn parse(text: &str) -> ParsedEpisode {
    let mut out = ParsedEpisode::default();
    let mut spans: Vec<(usize, usize)> = Vec::new();

    let set = |out: &mut ParsedEpisode, s: Option<u32>, e: Option<u32>, end: Option<u32>| {
        if out.season.is_none() && out.episode.is_none() {
            out.season = s;
            out.episode = e;
            out.episode_end = end;
        } else {
            if out.season.is_none() {
                out.season = s;
            }
            if out.episode.is_none() {
                out.episode = e;
                out.episode_end = end;
            }
        }
    };

    // Reihenfolge = Priorität: spezifische Notationen zuerst.
    for c in SXXEYY.captures_iter(text) {
        let m = c.get(0).unwrap();
        spans.push((m.start(), m.end()));
        let end = num(c.get(3)).or(num(c.get(4)));
        set(&mut out, num(c.get(1)), num(c.get(2)), end);
    }
    for c in STAFFEL_FOLGE
        .captures_iter(text)
        .chain(SEASON_EPISODE.captures_iter(text))
    {
        let m = c.get(0).unwrap();
        spans.push((m.start(), m.end()));
        set(&mut out, num(c.get(1)), num(c.get(2)), None);
    }
    for c in NXM.captures_iter(text) {
        let m = c.get(0).unwrap();
        if UNIT_AFTER.is_match(&text[m.end()..]) {
            continue;
        }
        spans.push((m.start(), m.end()));
        set(&mut out, num(c.get(1)), num(c.get(2)), None);
    }
    for c in SEASON_ONLY.captures_iter(text) {
        let m = c.get(0).unwrap();
        // Nicht doppelt erfassen, wenn bereits Teil von „Staffel 1, Folge 2“.
        if !overlaps(&spans, m.start(), m.end()) {
            spans.push((m.start(), m.end()));
        }
        if out.season.is_none() {
            out.season = num(c.get(1)).or(num(c.get(2)));
        }
    }
    for c in EPISODE_KEYWORD.captures_iter(text) {
        let m = c.get(0).unwrap();
        if overlaps(&spans, m.start(), m.end()) {
            continue;
        }
        spans.push((m.start(), m.end()));
        set(&mut out, None, num(c.get(1)), None);
        if out.total.is_none() {
            out.total = num(c.get(2));
        }
    }
    for c in ROMAN_TEIL.captures_iter(text) {
        let m = c.get(0).unwrap();
        if let Some(n) = roman_to_u32(&c[1]) {
            spans.push((m.start(), m.end()));
            set(&mut out, None, Some(n), None);
        }
    }
    for c in PART_OF_TOTAL.captures_iter(text) {
        let (Some(a), Some(b)) = (num(c.get(1)), num(c.get(2))) else {
            continue;
        };
        if a == 0 || a > b || b < 2 {
            continue;
        }
        let m = c.get(0).unwrap();
        spans.push((m.start(), m.end()));
        set(&mut out, None, Some(a), None);
        if out.total.is_none() {
            out.total = Some(b);
        }
    }
    for c in BARE_E.captures_iter(text) {
        let m = c.get(0).unwrap();
        // Nur am Titelanfang oder -ende (sonst z. B. Europastraße „E45“).
        let edge = |s: &str| s.chars().all(|ch| !ch.is_alphanumeric());
        let at_edge = edge(&text[..m.start()]) || edge(&text[m.end()..]);
        if !at_edge || overlaps(&spans, m.start(), m.end()) {
            continue;
        }
        spans.push((m.start(), m.end()));
        set(&mut out, None, num(c.get(1)), None);
    }
    if let Some(c) = DATE.captures(text) {
        out.date = match (num(c.get(3)), num(c.get(2)), num(c.get(1))) {
            (Some(y), Some(mo), Some(d)) => NaiveDate::from_ymd_opt(y as i32, mo, d),
            _ => None,
        };
    }

    out.cleaned = clean_title(text, &mut spans);
    out
}

fn overlaps(spans: &[(usize, usize)], start: usize, end: usize) -> bool {
    spans.iter().any(|&(s, e)| start < e && s < end)
}

/// Entfernt die erkannten Notationen und räumt Trennzeichen auf.
fn clean_title(text: &str, spans: &mut [(usize, usize)]) -> String {
    spans.sort_unstable();
    let mut result = String::with_capacity(text.len());
    let mut pos = 0;
    for &(s, e) in spans.iter() {
        if s < pos {
            pos = pos.max(e);
            continue;
        }
        result.push_str(&text[pos..s]);
        result.push(' ');
        pos = e;
    }
    result.push_str(&text[pos.min(text.len())..]);
    tidy(&result)
}

/// Bereinigt leere Klammern, doppelte Trennzeichen und Ränder.
pub fn tidy(s: &str) -> String {
    let s = EMPTY_BRACKETS.replace_all(s, " ");
    let s = WHITESPACE.replace_all(&s, " ");
    let s = SEPARATOR_RUN.replace_all(&s, " - ");
    let s = WHITESPACE.replace_all(&s, " ");
    s.trim_matches(|c: char| c.is_whitespace() || "-–:|,;/.·•".contains(c))
        .trim()
        .to_string()
}

/// Kontext aus strukturierten Daten, mit dem die Titel-Analyse ergänzt wird.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EpisodeHints {
    /// Staffel aus Sender-Metadaten.
    pub api_season: Option<u32>,
    /// Folge aus Sender-Metadaten.
    pub api_episode: Option<u32>,
    /// Staffel aus dem Seitenkontext (URL `?staffel=N`, Staffelknoten).
    pub context_season: Option<u32>,
}

/// Kombiniert Metadaten, Kontext und Titel-Analyse nach Priorität API > Kontext > Titel.
pub fn resolve(hints: EpisodeHints, parsed: &ParsedEpisode) -> EpisodeInfo {
    let (season, season_source) = if let Some(s) = hints.api_season {
        (Some(s), Some(EpisodeSource::Api))
    } else if let Some(s) = hints.context_season {
        (Some(s), Some(EpisodeSource::Context))
    } else if let Some(s) = parsed.season {
        (Some(s), Some(EpisodeSource::Parsed))
    } else {
        (None, None)
    };
    let (episode, episode_end, episode_source) = if let Some(e) = hints.api_episode {
        (Some(e), None, Some(EpisodeSource::Api))
    } else if let Some(e) = parsed.episode {
        (Some(e), parsed.episode_end, Some(EpisodeSource::Parsed))
    } else {
        (None, None, None)
    };
    EpisodeInfo {
        season,
        episode,
        episode_end,
        season_source,
        episode_source,
    }
}

/// Vergibt Ordnungsnummern für Serienfolgen ohne Folgennummer.
///
/// Gruppiert nach (Thema, Staffel). Nur Gruppen, in denen **keine** Folge eine Nummer hat, werden
/// nummeriert – gemischte Gruppen bleiben unangetastet, um Kollisionen zu vermeiden. Sortiert wird
/// nach Sendedatum, bei Gleichstand nach ursprünglicher Reihenfolge. Trailer werden übersprungen.
pub fn fill_ordinals(items: &mut [MediaItem]) {
    use std::collections::BTreeMap;
    let mut groups: BTreeMap<(String, Option<u32>), Vec<usize>> = BTreeMap::new();
    for (i, it) in items.iter().enumerate() {
        if it.is_series && !it.is_trailer {
            groups
                .entry((it.topic.to_lowercase(), it.episode.season))
                .or_default()
                .push(i);
        }
    }
    for idx in groups.into_values() {
        if idx.iter().any(|&i| items[i].episode.episode.is_some()) {
            continue;
        }
        let mut sorted = idx;
        sorted.sort_by_key(|&i| (items[i].broadcast, i));
        for (n, i) in sorted.into_iter().enumerate() {
            let ep = &mut items[i].episode;
            ep.episode = Some(n as u32 + 1);
            ep.episode_source = Some(EpisodeSource::Ordinal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::test_support::item;

    /// (Titel, Staffel, Folge, Folge-Ende, bereinigter Titel)
    type Case = (
        &'static str,
        Option<u32>,
        Option<u32>,
        Option<u32>,
        &'static str,
    );
    const CORPUS: &[Case] = &[
        ("S01E03 Bangkok", Some(1), Some(3), None, "Bangkok"),
        ("s1e3 - Bangkok", Some(1), Some(3), None, "Bangkok"),
        ("Bangkok S01.E03", Some(1), Some(3), None, "Bangkok"),
        ("Bangkok (S01 E03)", Some(1), Some(3), None, "Bangkok"),
        (
            "Folge 3: Bangkok (S01/E03)",
            Some(1),
            Some(3),
            None,
            "Bangkok",
        ),
        (
            "Die Ausreißer S02E01-E02",
            Some(2),
            Some(1),
            Some(2),
            "Die Ausreißer",
        ),
        (
            "Die Ausreißer S02E01-02",
            Some(2),
            Some(1),
            Some(2),
            "Die Ausreißer",
        ),
        ("S03E04 - 2 Welten", Some(3), Some(4), None, "2 Welten"),
        ("1x03 Pilot", Some(1), Some(3), None, "Pilot"),
        ("Pilot 2X10", Some(2), Some(10), None, "Pilot"),
        (
            "Staffel 2, Folge 7: Der Fall",
            Some(2),
            Some(7),
            None,
            "Der Fall",
        ),
        ("Staffel 2 - Episode 7", Some(2), Some(7), None, ""),
        (
            "Season 1 Episode 4 - The Call",
            Some(1),
            Some(4),
            None,
            "The Call",
        ),
        ("Folge 12", None, Some(12), None, ""),
        ("Episode 5: Der Anfang", None, Some(5), None, "Der Anfang"),
        (
            "Der Bergdoktor - Folge 112",
            None,
            Some(112),
            None,
            "Der Bergdoktor",
        ),
        ("Teil 2 von 3", None, Some(2), None, ""),
        ("Die Akte - Teil II", None, Some(2), None, "Die Akte"),
        ("Die Akte (3/6)", None, Some(3), None, "Die Akte"),
        ("Mord im Watt E05", None, Some(5), None, "Mord im Watt"),
        ("Staffel 3", Some(3), None, None, ""),
        (
            "Die Bergretter, 3. Staffel",
            Some(3),
            None,
            None,
            "Die Bergretter",
        ),
        ("Staffel 2023 Folge 4", Some(2023), Some(4), None, ""),
        // Negativfälle
        (
            "Folge vom 12.03.2024",
            None,
            None,
            None,
            "Folge vom 12.03.2024",
        ),
        ("Tatort 1234", None, None, None, "Tatort 1234"),
        (
            "Das 1x1 des Kochens",
            None,
            None,
            None,
            "Das 1x1 des Kochens",
        ),
        ("Pool 2x25 m", None, None, None, "Pool 2x25 m"),
        (
            "Route E45 durch Schweden",
            None,
            None,
            None,
            "Route E45 durch Schweden",
        ),
        ("E07 - Der Sturm", None, Some(7), None, "Der Sturm"),
        ("Bangkok", None, None, None, "Bangkok"),
        // ARD-Teaser
        (
            "Folge 8 · Staffel 5 | Babylon Berlin (S05/E08)",
            Some(5),
            Some(8),
            None,
            "Babylon Berlin",
        ),
        (
            "Tatort: Baum fällt (S01/E03) (Audiodeskription)",
            Some(1),
            Some(3),
            None,
            "Tatort: Baum fällt (Audiodeskription)",
        ),
    ];

    #[test]
    fn corpus() {
        let mut failures = Vec::new();
        for &(title, s, e, end, cleaned) in CORPUS {
            let p = parse(title);
            if (p.season, p.episode, p.episode_end, p.cleaned.as_str()) != (s, e, end, cleaned) {
                failures.push(format!(
                    "{title:?}: erwartet ({s:?},{e:?},{end:?},{cleaned:?}), \
                     erhalten ({:?},{:?},{:?},{:?})",
                    p.season, p.episode, p.episode_end, p.cleaned
                ));
            }
        }
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }

    #[test]
    fn total_and_date() {
        assert_eq!(parse("Teil 2 von 3").total, Some(3));
        assert_eq!(parse("Die Akte (3/6)").total, Some(6));
        assert_eq!(
            parse("Folge vom 12.03.2024").date,
            NaiveDate::from_ymd_opt(2024, 3, 12)
        );
    }

    #[test]
    fn roman() {
        assert_eq!(roman_to_u32("IV"), Some(4));
        assert_eq!(roman_to_u32("XII"), Some(12));
        assert_eq!(roman_to_u32("ABC"), None);
    }

    #[test]
    fn resolve_priority() {
        let parsed = parse("S02E05 Titel");
        let info = resolve(
            EpisodeHints {
                api_season: None,
                api_episode: Some(9),
                context_season: Some(3),
            },
            &parsed,
        );
        assert_eq!(info.season, Some(3));
        assert_eq!(info.season_source, Some(EpisodeSource::Context));
        assert_eq!(info.episode, Some(9));
        assert_eq!(info.episode_source, Some(EpisodeSource::Api));

        let info = resolve(EpisodeHints::default(), &parsed);
        assert_eq!((info.season, info.episode), (Some(2), Some(5)));
        assert_eq!(info.episode_source, Some(EpisodeSource::Parsed));
    }

    #[test]
    fn ordinals_only_for_groups_without_numbers() {
        use chrono::NaiveDate;
        let day = |d| {
            NaiveDate::from_ymd_opt(2024, 1, d)
                .unwrap()
                .and_hms_opt(20, 15, 0)
        };
        let mk = |title: &str, topic: &str, season, ep, d| {
            let mut it = item(title);
            it.is_series = true;
            it.topic = topic.into();
            it.episode.season = season;
            it.episode.episode = ep;
            it.broadcast = day(d);
            it
        };
        let mut items = vec![
            mk("b", "Traumschiff", Some(1), None, 9),
            mk("a", "Traumschiff", Some(1), None, 2),
            mk("trailer", "Traumschiff", Some(1), None, 1),
            mk("x", "Andere", Some(1), Some(4), 1),
            mk("y", "Andere", Some(1), None, 2),
        ];
        items[2].is_trailer = true;
        fill_ordinals(&mut items);
        assert_eq!(items[1].episode.episode, Some(1));
        assert_eq!(items[0].episode.episode, Some(2));
        assert_eq!(
            items[0].episode.episode_source,
            Some(EpisodeSource::Ordinal)
        );
        assert_eq!(items[2].episode.episode, None, "Trailer bleibt ohne Nummer");
        assert_eq!(items[4].episode.episode, None, "gemischte Gruppe bleibt");
    }
}

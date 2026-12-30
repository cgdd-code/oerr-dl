//! Kleine Helfer für JSON-Zugriff, Zeitstempel und nebenläufige Abrufe.

use std::future::Future;
use std::sync::LazyLock;

use chrono::{DateTime, NaiveDateTime};
use chrono_tz::Europe::Berlin;
use futures::StreamExt;
use oerr_core::{Restriction, youth};
use regex::Regex;
use serde_json::Value;

use crate::{ProviderError, Result};

/// Maximale Anzahl paralleler Detailabrufe je Provider.
pub const CONCURRENCY: usize = 6;

pub trait JsonExt {
    fn str_at(&self, key: &str) -> Option<&str>;
    fn u64_at(&self, key: &str) -> Option<u64>;
    fn bool_at(&self, key: &str) -> Option<bool>;
    fn arr_at(&self, key: &str) -> &[Value];
}

impl JsonExt for Value {
    fn str_at(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str().filter(|s| !s.is_empty())
    }
    fn u64_at(&self, key: &str) -> Option<u64> {
        let v = self.get(key)?;
        v.as_u64().or_else(|| v.as_str()?.parse().ok())
    }
    fn bool_at(&self, key: &str) -> Option<bool> {
        self.get(key)?.as_bool()
    }
    fn arr_at(&self, key: &str) -> &[Value] {
        self.get(key)
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
}

/// Parst einen RFC-3339-Zeitstempel und rechnet ihn in deutsche Ortszeit um.
pub fn berlin_time(s: Option<&str>) -> Option<NaiveDateTime> {
    let dt = DateTime::parse_from_rfc3339(s?).ok()?;
    Some(dt.with_timezone(&Berlin).naive_local())
}

/// Führt `f` für alle Elemente mit begrenzter Parallelität aus; Reihenfolge bleibt erhalten.
pub async fn map_concurrent<T, R, F, Fut>(items: Vec<T>, f: F) -> Vec<R>
where
    F: Fn(T) -> Fut,
    Fut: Future<Output = R>,
{
    futures::stream::iter(items.into_iter().map(f))
        .buffered(CONCURRENCY)
        .collect()
        .await
}

/// Bricht ab, wenn der Sender Anfragen abgelehnt hat; sonst fehlten Folgen ohne jeden Hinweis.
/// Was schon geladen ist, bleibt gemerkt und kostet beim nächsten Versuch nichts.
pub fn reject_busy<T>(loaded: &[Result<T>]) -> Result<()> {
    let busy = |r: &Result<T>| matches!(r, Err(ProviderError::Busy));
    if loaded.iter().any(busy) {
        return Err(ProviderError::Busy);
    }
    Ok(())
}

static TRAILER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(trailer|vorschau|teaser|sneak peek|clip:)\b").unwrap());

/// Altersfreigabe aus Angaben wie „FSK12“, „6“ oder „none“.
pub fn age_rating(s: &str) -> Option<u32> {
    s.trim_start_matches(|c: char| !c.is_ascii_digit())
        .parse()
        .ok()
        .filter(|a| *a <= 18)
}

/// Sperre aus den Angaben des Senders. Nennt er nur die Altersgrenze, entscheidet die Uhrzeit.
pub fn youth_restriction(blocked: Option<bool>, rating: Option<u32>) -> Option<Restriction> {
    let rating = rating.filter(|a| *a >= youth::MIN_AGE);
    match (blocked, rating) {
        (Some(true), age) => Some(Restriction::Age {
            age: age.unwrap_or(youth::MIN_AGE),
            blocked: true,
        }),
        (blocked, Some(age)) => Some(Restriction::Age {
            age,
            blocked: blocked.unwrap_or_else(|| !youth::is_open(age, chrono::Utc::now())),
        }),
        _ => None,
    }
}

/// Heuristik für Trailer/Vorschauen.
pub fn looks_like_trailer(title: &str) -> bool {
    TRAILER.is_match(title)
}

static NON_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{Nd}]+").unwrap());

/// Kleinbuchstaben ohne Satzzeichen, für den Vergleich mit Suchbegriffen.
pub fn search_terms(s: &str) -> String {
    let s = NON_WORD.replace_all(&s.to_lowercase(), " ").into_owned();
    s.trim().to_string()
}

/// Relevanzfilter aus MediathekView (`ZdfOnlineSearchService.filterRelevantTo`): Bei mehreren
/// Suchbegriffen nur Treffer behalten, die alle Begriffe enthalten – sonst alles.
pub fn filter_relevant<T>(items: Vec<T>, query: &str, text: impl Fn(&T) -> String) -> Vec<T> {
    let q = search_terms(query);
    let terms: Vec<&str> = q
        .split(' ')
        .filter(|t| t.chars().count() > 1 || t.chars().any(|c| c.is_ascii_digit()))
        .collect();
    if terms.len() < 2 {
        return items;
    }
    let keep: Vec<bool> = items
        .iter()
        .map(|it| {
            let hay = search_terms(&text(it));
            terms.iter().all(|t| hay.contains(t))
        })
        .collect();
    if !keep.iter().any(|k| *k) {
        return items;
    }
    items
        .into_iter()
        .zip(keep)
        .filter_map(|(it, k)| k.then_some(it))
        .collect()
}

/// Rang von Titeln, die nicht alle Suchbegriffe enthalten.
pub const UNRELATED: u8 = 3;

/// Wie gut ein Serientitel zum Suchbegriff passt: 0 gleich, 1 enthält ihn am Stück,
/// 2 enthält alle Wörter, sonst [`UNRELATED`].
pub fn title_rank(query: &str, title: &str) -> u8 {
    let (query, title) = (search_terms(query), search_terms(title));
    if query.is_empty() {
        UNRELATED
    } else if title == query {
        0
    } else if format!(" {title} ").contains(&format!(" {query} ")) {
        1
    } else if query.split(' ').all(|word| title.contains(word)) {
        2
    } else {
        UNRELATED
    }
}

/// Auflösung aus dem Dateinamen, wie ihn die ARD-Anstalten vergeben; bei HLS die höchste der
/// Liste. Das ZDF nennt sie bei übernommenen Sendungen nicht.
pub fn height_from_url(url: &str) -> Option<u32> {
    let path = url.split(['?', '#']).next()?;
    if path.ends_with(".m3u8") {
        // `…/name_,HD,X,C,.mp4.csmil/master.m3u8`
        return path.split(',').skip(1).filter_map(height_from_name).max();
    }
    height_from_name(path.rsplit('/').next()?)
}

fn height_from_name(name: &str) -> Option<u32> {
    static FRAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d{3,4}x(\d{3,4})").unwrap());
    static LINES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:^|[._-])(?:avc-?)?(270|360|480|540|720|1080|2160)p?$").unwrap()
    });
    static KBITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|_)hd-(\d{3,4})k$").unwrap());
    let name = name.trim_end_matches(".mp4").trim_end_matches(".hevc");
    let number = |re: &Regex| re.captures(name)?[1].parse::<u32>().ok();
    if let Some(height) = number(&FRAME).or_else(|| number(&LINES)) {
        return Some(height);
    }
    // Ältere Dateien des rbb nennen nur die Datenrate (nachgemessen).
    if let Some(kbits) = number(&KBITS) {
        return match kbits {
            900..=1100 => Some(360),
            1700..=1900 => Some(540),
            3400..=3700 => Some(720),
            _ => None,
        };
    }
    match name.rsplit(['.', '_', '-']).next()? {
        "HD" | "H" | "xxl" => Some(1080),     // BR, SR, SWR
        "X" | "P" | "hd" | "xl" => Some(720), // BR, SR, NDR, SWR
        "C" | "L" | "hq" | "l" => Some(540),
        "E" | "N" | "ln" | "ml" => Some(360),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_titles() {
        let rank = |title| title_rank("Expedition Heimat", title);
        assert_eq!(rank("expedition: heimat!"), 0);
        assert_eq!(rank("Die Expedition Heimat"), 1);
        assert_eq!(rank("Expedition in die Heimat"), 2);
        assert_eq!(rank("Skandinaviens versteckte Paradiese"), UNRELATED);
        assert_eq!(title_rank("?", "Tatort"), UNRELATED);
    }

    #[test]
    fn heights_from_file_names() {
        for (url, height) in [
            ("https://cdn-storage.br.de/a/c6085acd-9f4f_HD.mp4", 1080),
            ("https://cdn-storage.br.de/a/c6085acd-9f4f_C.mp4", 540),
            ("https://ndr/2026/TV-20261104-2118-3800.1080.hevc.mp4", 1080),
            ("https://ndr/2026/TV-20261104-2118-3800.hq.mp4", 540),
            ("https://ndr/2026/TV-20261104-2118-3800.ln.mp4", 360),
            ("https://mdr/45-b524-e2781589f99b.avc1080.mp4", 1080),
            ("https://swr/68964.sign_language.avc-540.mp4", 540),
            ("https://wdr/81488e_AVC-360.mp4", 360),
            ("https://hr/sendeton_1920x1080-50p-5000kbit.mp4", 1080),
            ("https://rb/2026120420561920x1080-50p.mp4", 1080),
            ("https://rb/083642_00343901_video_720p.mp4", 720),
            ("https://rbb/bbcfd9ce_hd1080-avc540.mp4", 540),
            ("https://rbb/bbcfd9ce_hd-3584k.mp4", 720),
            ("https://sr/ku-wims_20261021_163201_P.mp4", 720),
            (
                "https://br/x/9f_,HD,E,A,X,C,.mp4.csmil/master.m3u8?__b__=200",
                1080,
            ),
            (
                "https://rbb/x/9_,hd720-avc360,hd720-avc720,.mp4.csmil/master.m3u8",
                720,
            ),
            (
                "https://hr/n_,480x270-50p-700,1280x720-50p-3200,kbit.mp4/master.m3u8",
                720,
            ),
            (
                "https://ndr/TV-20261031-1512-3300.,ln,1080,hd,hq,mn,.mp4.csmil/master.m3u8",
                1080,
            ),
        ] {
            assert_eq!(height_from_url(url), Some(height), "{url}");
        }
        let rates = "https://rbb/9_,hd-256k,hd-1024k,hd-1800k,hd-3584k,.mp4.csmil/master.m3u8";
        assert_eq!(height_from_url(rates), Some(720));
        assert_eq!(height_from_url("https://wdr/3184587_59312275.mp4"), None);
        assert_eq!(
            height_from_url("https://ndr/TV-20261031-1512-3300.mp4"),
            None
        );
        assert_eq!(height_from_url("https://x/master.m3u8"), None);
    }

    #[test]
    fn time_conversion() {
        let t = berlin_time(Some("2026-09-16T08:11:00.000Z")).unwrap();
        assert_eq!(t.to_string(), "2026-09-16 10:11:00");
        assert!(berlin_time(Some("kaputt")).is_none());
    }

    #[test]
    fn relevance() {
        let items = vec![
            "Das Traumschiff Bangkok",
            "Notruf Hafenkante",
            "Traumschiff Nil",
        ];
        let out = filter_relevant(items.clone(), "traumschiff bangkok", |s| s.to_string());
        assert_eq!(out, ["Das Traumschiff Bangkok"]);
        let out = filter_relevant(items.clone(), "traumschiff", |s| s.to_string());
        assert_eq!(out.len(), 3, "ein Begriff → ungefiltert");
        let out = filter_relevant(items, "xyz abc", |s| s.to_string());
        assert_eq!(out.len(), 3, "nichts passt → ungefiltert");
    }

    #[test]
    fn trailer() {
        assert_eq!(age_rating("FSK12"), Some(12));
        assert_eq!(age_rating("6"), Some(6));
        assert_eq!(age_rating("none"), None);
        assert!(looks_like_trailer("Bangkok - Trailer"));
        assert!(looks_like_trailer("Vorschau: Staffel 2"));
        assert!(!looks_like_trailer("Der Trailerpark"));
    }
}

//! Untertitel: Auswahl der besten Quelle und Umwandlung WebVTT bzw. TTML (EBU-TT) → SRT.

use std::sync::LazyLock;

use oerr_core::Subtitle;
use regex::Regex;

/// Ein Absatz; Namensraum-Präfixe (`tt:`) sind je Sender verschieden.
static PARAGRAPH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<(?:\w+:)?p\s([^>]*)>(.*?)</(?:\w+:)?p>").unwrap());
static TIME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\b(begin|end)\s*=\s*["']([^"']+)["']"#).unwrap());
/// ORF maskiert die Umbrüche als Text.
static BREAK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:<|&lt;)(?:\w+:)?br\s*/?\s*(?:>|&gt;)").unwrap());

/// Bevorzugt WebVTT (einfach in SRT umwandelbar), sonst die erste Quelle.
pub fn best_source(subtitles: &[Subtitle]) -> Option<&Subtitle> {
    subtitles
        .iter()
        .find(|s| {
            let u = s.url.to_ascii_lowercase();
            u.ends_with(".vtt") || u.contains(".vtt?") || u.contains("webvtt")
        })
        .or_else(|| subtitles.first())
}

/// Erkennt WebVTT am Dateikopf.
pub fn is_vtt(text: &str) -> bool {
    text.trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with("WEBVTT")
}

/// Wandelt WebVTT in SRT um (Zeitstempel, Nummerierung; Styles/Notizen/Tags entfernt).
pub fn vtt_to_srt(vtt: &str) -> String {
    let normalized = vtt.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::new();
    let mut n = 0;
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block.lines().filter(|l| !l.trim().is_empty()).collect();
        let Some(pos) = lines.iter().position(|l| l.contains("-->")) else {
            continue; // WEBVTT-Kopf, NOTE, STYLE, REGION
        };
        let mut parts = lines[pos].split("-->");
        let (Some(start), Some(rest)) = (parts.next(), parts.next()) else {
            continue;
        };
        let end = rest.split_whitespace().next().unwrap_or_default();
        let (Some(start), Some(end)) = (srt_time(start.trim()), srt_time(end.trim())) else {
            continue;
        };
        let text: Vec<String> = lines[pos + 1..].iter().map(|l| strip_tags(l)).collect();
        if text.iter().all(|t| t.trim().is_empty()) {
            continue;
        }
        n += 1;
        out.push_str(&format!("{n}\n{start} --> {end}\n{}\n\n", text.join("\n")));
    }
    out
}

/// Wandelt TTML in SRT um; leer, wenn nichts Lesbares darin steht. Farben und Positionen entfallen.
pub fn ttml_to_srt(ttml: &str) -> String {
    let mut cues: Vec<(u64, u64, String)> = Vec::new();
    for p in PARAGRAPH.captures_iter(ttml) {
        let (mut begin, mut end) = (None, None);
        for t in TIME.captures_iter(&p[1]) {
            let ms = ttml_time(&t[2]);
            if &t[1] == "begin" {
                begin = ms
            } else {
                end = ms
            }
        }
        let (Some(begin), Some(end)) = (begin, end) else {
            continue;
        };
        // Zeilenumbrüche der Datei sind nur Einrückung.
        let flat = p[2].split_whitespace().collect::<Vec<_>>().join(" ");
        let lines: Vec<String> = BREAK
            .split(&flat)
            .map(|l| {
                strip_tags(l)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .filter(|l| !l.is_empty())
            .collect();
        if !lines.is_empty() {
            cues.push((begin, end, lines.join("\n")));
        }
    }
    // Manche Sendungen beginnen im Studio-Zeitcode bei 10 Stunden.
    const TEN_HOURS: u64 = 36_000_000;
    let start = cues.iter().map(|c| c.0).min().unwrap_or(0);
    let offset = if start >= TEN_HOURS { TEN_HOURS } else { 0 };
    let time = |ms: u64| {
        let ms = ms.saturating_sub(offset);
        let (s, ms) = (ms / 1000, ms % 1000);
        format!("{:02}:{:02}:{:02},{ms:03}", s / 3600, s / 60 % 60, s % 60)
    };
    let cue = |(i, (begin, end, text)): (usize, &(u64, u64, String))| {
        format!("{}\n{} --> {}\n{text}\n\n", i + 1, time(*begin), time(*end))
    };
    cues.iter().enumerate().map(cue).collect()
}

/// `00:01:02.345`, `00:01:02:12` (Bilder, 25 je Sekunde), `62.3s` oder `500ms` in Millisekunden.
fn ttml_time(t: &str) -> Option<u64> {
    let t = t.trim();
    let ms = |secs: f64| (secs * 1000.0).round() as u64;
    let number = |s: &str| s.parse::<f64>().ok().filter(|n| *n >= 0.0);
    if let Some(v) = t.strip_suffix("ms") {
        return number(v).map(|n| n as u64);
    }
    if let Some(v) = t.strip_suffix('s') {
        return number(v).map(ms);
    }
    let parts: Vec<f64> = t.split(':').map(number).collect::<Option<_>>()?;
    let (h, m, s, frames) = match parts.as_slice() {
        [h, m, s] => (h, m, s, 0.0),
        [h, m, s, frames] => (h, m, s, *frames),
        _ => return None,
    };
    Some(ms(h * 3600.0 + m * 60.0 + s + frames / 25.0))
}

/// `00:01:02.345` bzw. `01:02.345` → `00:01:02,345`.
fn srt_time(t: &str) -> Option<String> {
    let (hms, ms) = t.split_once('.').unwrap_or((t, "000"));
    let parts: Vec<&str> = hms.split(':').collect();
    let (h, m, s) = match parts.as_slice() {
        [h, m, s] => (
            h.parse::<u32>().ok()?,
            m.parse::<u32>().ok()?,
            s.parse::<u32>().ok()?,
        ),
        [m, s] => (0, m.parse().ok()?, s.parse().ok()?),
        _ => return None,
    };
    let ms: u32 = format!("{ms:0<3}")[..3].parse().ok()?;
    Some(format!("{h:02}:{m:02}:{s:02},{ms:03}"))
}

fn strip_tags(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_tag = false;
    for c in line.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_vtt() {
        let vtt = "WEBVTT\n\nSTYLE\n::cue { color: white }\n\n1\n00:00:01.000 --> 00:00:03.500 align:center\n<c.yellow>Hallo</c> Welt\n\n02:04.25 --> 02:06.000\nZweite &amp; Zeile\nnoch eine\n";
        let srt = vtt_to_srt(vtt);
        assert_eq!(
            srt,
            "1\n00:00:01,000 --> 00:00:03,500\nHallo Welt\n\n2\n00:02:04,250 --> 00:02:06,000\nZweite & Zeile\nnoch eine\n\n"
        );
        assert!(is_vtt("\u{feff}WEBVTT\n"));
    }

    /// Ausschnitte echter Antworten von ZDF, ORF und ARD.
    #[test]
    fn converts_ttml() {
        let zdf = r#"<tt:tt><tt:head><tt:style tts:color="red"/></tt:head><tt:body><tt:div style="defaultStyle">
      <tt:p xml:id="sub1" region="top" style="textCenter" begin="00:00:05.000" end="00:00:08.480">
        <tt:span style="textWhite">[Diese Untertitel wurden automatisch</tt:span>
        <tt:br />
        <tt:span style="textWhite">mit Hilfe von KI erstellt.]</tt:span>
      </tt:p>
      <tt:p begin="00:00:08.480" end="00:00:10.000"><tt:span> </tt:span></tt:p>
      </tt:div></tt:body></tt:tt>"#;
        assert_eq!(
            ttml_to_srt(zdf),
            "1\n00:00:05,000 --> 00:00:08,480\n[Diese Untertitel wurden automatisch\nmit Hilfe von KI erstellt.]\n\n"
        );
        let orf = r#"<tt><head>TTML</head><body><div><p begin="64.60s" end="68.00s">Halt &amp; aus  &lt;br/&gt;im Ernst</p></div></body></tt>"#;
        assert_eq!(
            ttml_to_srt(orf),
            "1\n00:01:04,600 --> 00:01:08,000\nHalt & aus\nim Ernst\n\n"
        );
        let studio = r#"<tt:p begin="10:00:01.000" end="10:00:02:05">A</tt:p>"#;
        assert_eq!(
            ttml_to_srt(studio),
            "1\n00:00:01,000 --> 00:00:02,200\nA\n\n"
        );
        assert_eq!(ttml_to_srt("<html><p>Fehler</p></html>"), "");
    }

    #[test]
    fn prefers_vtt_source() {
        let subs = vec![
            Subtitle {
                language: "deu".into(),
                url: "https://x/a.xml".into(),
            },
            Subtitle {
                language: "deu".into(),
                url: "https://x/a.vtt".into(),
            },
        ];
        assert_eq!(best_source(&subs).unwrap().url, "https://x/a.vtt");
    }
}

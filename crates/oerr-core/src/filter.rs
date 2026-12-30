//! Filter-Engine, Facetten und Gruppierung (Serie → Staffel → Folge) für Suchtreffer.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use chrono::NaiveDate;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::model::{MediaItem, Quality, StreamFormat, Variant, VariantKind};

/// Filterkriterien. Leere Mengen bzw. `None` bedeuten „keine Einschränkung“.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Filter {
    /// Suchtext: alle Begriffe müssen vorkommen; `-wort` schließt aus; `"genaue phrase"`;
    /// `/ausdruck/` ist ein regulärer Ausdruck.
    pub text: String,
    pub senders: BTreeSet<String>,
    /// Serien/Themen (Vergleich ohne Groß-/Kleinschreibung).
    pub series: BTreeSet<String>,
    pub seasons: BTreeSet<u32>,
    pub episode_from: Option<u32>,
    pub episode_to: Option<u32>,
    pub date_from: Option<NaiveDate>,
    pub date_to: Option<NaiveDate>,
    pub min_duration_secs: Option<u64>,
    pub max_duration_secs: Option<u64>,
    pub min_quality: Option<Quality>,
    pub max_quality: Option<Quality>,
    pub subtitles_only: bool,
    pub series_only: bool,
    pub include_trailers: bool,
    /// Dieselbe Folge aus mehreren Mediatheken einzeln zeigen (siehe [`crate::dedupe`]).
    pub show_duplicates: bool,
    /// Fassungen (leer = egal). Qualität und Fassung müssen auf dieselbe Version zutreffen.
    pub variant_kinds: BTreeSet<VariantKind>,
    /// IDs, die ausgeblendet werden (z. B. bereits heruntergeladen).
    pub exclude_ids: BTreeSet<String>,
}

static NON_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{Nd}]+").unwrap());
static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(-?)"([^"]*)"|(\S+)"#).unwrap());

/// Normalisiert Text für die Suche (klein, Trennzeichen → Leerzeichen).
fn normalize(s: &str) -> String {
    let lower = s.to_lowercase();
    format!(" {} ", NON_WORD.replace_all(&lower, " ").trim())
}

#[derive(Debug, Default)]
struct TextQuery {
    include: Vec<String>,
    exclude: Vec<String>,
    pattern: Option<Regex>,
}

/// Inhalt von `/ausdruck/`.
fn pattern(text: &str) -> Option<std::result::Result<Regex, regex::Error>> {
    let inner = text.trim().strip_prefix('/')?.strip_suffix('/')?;
    if inner.is_empty() {
        return None;
    }
    Some(
        regex::RegexBuilder::new(inner)
            .case_insensitive(true)
            .build(),
    )
}

fn parse_text(text: &str) -> TextQuery {
    let mut q = TextQuery::default();
    if let Some(p) = pattern(text) {
        // Ungültig: nichts ausblenden, die Oberfläche zeigt den Fehler ([`Filter::invalid_text`]).
        q.pattern = p.ok();
        return q;
    }
    for c in TOKEN.captures_iter(text) {
        let (negated, raw) = match (c.get(2), c.get(3)) {
            (Some(phrase), _) => (!c[1].is_empty(), phrase.as_str()),
            (None, Some(word)) => match word.as_str().strip_prefix('-') {
                Some(rest) if !rest.is_empty() => (true, rest),
                _ => (false, word.as_str()),
            },
            _ => continue,
        };
        let norm = normalize(raw).trim().to_string();
        if norm.is_empty() {
            continue;
        }
        if negated {
            q.exclude.push(norm);
        } else {
            q.include.push(norm);
        }
    }
    q
}

impl Filter {
    /// Prüft einen einzelnen Treffer (für viele Treffer besser [`Filter::apply`]).
    pub fn matches(&self, item: &MediaItem) -> bool {
        self.matcher().matches(item)
    }

    /// Ist der Suchtext ein fehlerhafter regulärer Ausdruck?
    pub fn invalid_text(&self) -> bool {
        matches!(pattern(&self.text), Some(Err(_)))
    }

    /// Filtert eine Trefferliste.
    pub fn apply<'a>(&self, items: &'a [MediaItem]) -> Vec<&'a MediaItem> {
        let m = self.matcher();
        items.iter().filter(|it| m.matches(it)).collect()
    }

    /// Schränkt der Filter ein, welche Versionen einer Sendung infrage kommen?
    pub fn limits_variants(&self) -> bool {
        self.min_quality.is_some() || self.max_quality.is_some() || !self.variant_kinds.is_empty()
    }

    pub fn accepts_kind(&self, kind: VariantKind) -> bool {
        self.variant_kinds.is_empty() || self.variant_kinds.contains(&kind)
    }

    /// Erfüllt diese eine Version alle Vorgaben zu Qualität und Fassung zugleich?
    pub fn accepts_variant(&self, v: &Variant) -> bool {
        self.accepts_kind(v.kind)
            && self.min_quality.is_none_or(|min| v.quality >= min)
            && self.max_quality.is_none_or(|max| v.quality <= max)
    }

    /// Wie [`Filter::accepts_variant`], aber für noch nicht geprüfte Versionen: Ein HLS-Stream
    /// enthält in der Regel auch kleinere Auflösungen und scheitert daher nicht an `max_quality`.
    pub fn may_accept_variant(&self, v: &Variant) -> bool {
        self.accepts_variant(v)
            || (v.format == StreamFormat::Hls
                && self.accepts_kind(v.kind)
                && self.min_quality.is_none_or(|min| {
                    v.quality >= min && self.max_quality.is_none_or(|max| max >= min)
                }))
    }

    fn matcher(&self) -> Matcher<'_> {
        Matcher {
            filter: self,
            text: parse_text(&self.text),
            series: self.series.iter().map(|s| s.to_lowercase()).collect(),
        }
    }
}

struct Matcher<'a> {
    filter: &'a Filter,
    text: TextQuery,
    series: BTreeSet<String>,
}

impl Matcher<'_> {
    fn matches(&self, it: &MediaItem) -> bool {
        let f = self.filter;
        if f.exclude_ids.contains(&it.id) {
            return false;
        }
        if it.is_trailer && !f.include_trailers {
            return false;
        }
        if f.series_only && !it.is_series {
            return false;
        }
        if !f.senders.is_empty() && !f.senders.contains(&it.sender) {
            return false;
        }
        if !self.series.is_empty() && !self.series.contains(&it.topic.to_lowercase()) {
            return false;
        }
        if !f.seasons.is_empty() && !it.episode.season.is_some_and(|s| f.seasons.contains(&s)) {
            return false;
        }
        if f.episode_from.is_some() || f.episode_to.is_some() {
            let Some(e) = it.episode.episode else {
                return false;
            };
            if f.episode_from.is_some_and(|from| e < from) || f.episode_to.is_some_and(|to| e > to)
            {
                return false;
            }
        }
        if f.date_from.is_some() || f.date_to.is_some() {
            let Some(d) = it.broadcast.map(|b| b.date()) else {
                return false;
            };
            if f.date_from.is_some_and(|from| d < from) || f.date_to.is_some_and(|to| d > to) {
                return false;
            }
        }
        if f.min_duration_secs.is_some() || f.max_duration_secs.is_some() {
            let Some(d) = it.duration_secs else {
                return false;
            };
            if f.min_duration_secs.is_some_and(|min| d < min)
                || f.max_duration_secs.is_some_and(|max| d > max)
            {
                return false;
            }
        }
        // Ohne Versionen ist noch unbekannt, was es gibt (tagsüber gesperrt).
        if f.limits_variants()
            && !it.variants.is_empty()
            && !it.variants.iter().any(|v| f.may_accept_variant(v))
        {
            return false;
        }
        if f.subtitles_only && !it.has_subtitles() {
            return false;
        }
        if let Some(p) = &self.text.pattern
            && ![&it.topic, &it.title, &it.description]
                .iter()
                .any(|t| p.is_match(t))
        {
            return false;
        }
        if !self.text.include.is_empty() || !self.text.exclude.is_empty() {
            let hay = normalize(&format!("{} {} {}", it.topic, it.title, it.description));
            let contains =
                |term: &String| hay.contains(&format!(" {term} ")) || hay.contains(term.as_str());
            if !self.text.include.iter().all(contains) {
                return false;
            }
            if self
                .text
                .exclude
                .iter()
                .any(|t| hay.contains(&format!(" {t} ")))
            {
                return false;
            }
        }
        true
    }
}

/// Anzahl der Treffer je Facettenwert.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Facets {
    pub senders: Vec<(String, usize)>,
    pub series: Vec<(String, usize)>,
    pub seasons: Vec<(u32, usize)>,
    pub qualities: Vec<(Quality, usize)>,
}

/// Zählt Facettenwerte; Serien absteigend nach Häufigkeit, sonst sortiert.
pub fn facets<'a>(items: impl IntoIterator<Item = &'a MediaItem>) -> Facets {
    let mut senders = BTreeMap::<String, usize>::new();
    let mut series = BTreeMap::<String, usize>::new();
    let mut seasons = BTreeMap::<u32, usize>::new();
    let mut qualities = BTreeMap::<Quality, usize>::new();
    for it in items {
        *senders.entry(it.sender.clone()).or_default() += 1;
        if !it.topic.is_empty() {
            *series.entry(it.topic.clone()).or_default() += 1;
        }
        if let Some(s) = it.episode.season {
            *seasons.entry(s).or_default() += 1;
        }
        if let Some(q) = it.best_quality() {
            *qualities.entry(q).or_default() += 1;
        }
    }
    let mut series: Vec<_> = series.into_iter().collect();
    series.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Facets {
        senders: senders.into_iter().collect(),
        series,
        seasons: seasons.into_iter().collect(),
        qualities: qualities.into_iter().collect(),
    }
}

/// Eine Staffel innerhalb einer Serie (für die Baumansicht).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonGroup {
    /// `None` = Folgen ohne Staffelangabe bzw. Einzelsendungen.
    pub season: Option<u32>,
    /// Treffer-IDs, sortiert nach Folge, dann Sendedatum.
    pub item_ids: Vec<String>,
}

/// Eine Serie bzw. ein Thema mit seinen Staffeln.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesGroup {
    pub name: String,
    pub sender: String,
    pub seasons: Vec<SeasonGroup>,
}

/// Gruppiert Treffer nach (Sender, Thema) → Staffel; Reihenfolge stabil und sortiert.
pub fn group_by_series<'a>(items: impl IntoIterator<Item = &'a MediaItem>) -> Vec<SeriesGroup> {
    type Key = (String, String);
    type Seasons<'a> = BTreeMap<Option<u32>, Vec<&'a MediaItem>>;
    let mut map: BTreeMap<Key, (String, Seasons<'_>)> = BTreeMap::new();
    for it in items {
        let name = if it.topic.is_empty() {
            it.title.clone()
        } else {
            it.topic.clone()
        };
        let key = (name.to_lowercase(), it.sender.clone());
        map.entry(key)
            .or_insert_with(|| (name, BTreeMap::new()))
            .1
            .entry(it.episode.season)
            .or_default()
            .push(it);
    }
    map.into_iter()
        .map(|((_, sender), (name, seasons))| SeriesGroup {
            name,
            sender,
            seasons: seasons
                .into_iter()
                .map(|(season, mut its)| {
                    its.sort_by_key(|it| {
                        (
                            it.episode.episode.is_none(),
                            it.episode.episode,
                            it.broadcast,
                        )
                    });
                    SeasonGroup {
                        season,
                        item_ids: its.into_iter().map(|it| it.id.clone()).collect(),
                    }
                })
                .collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::test_support::{item, variant};

    fn sample() -> Vec<MediaItem> {
        let mk = |id: &str,
                  sender: &str,
                  topic: &str,
                  title: &str,
                  s: Option<u32>,
                  e: Option<u32>,
                  mins: u64,
                  q: Quality| {
            let mut it = item(title);
            it.id = id.into();
            it.sender = sender.into();
            it.topic = topic.into();
            it.is_series = s.is_some() || e.is_some();
            it.episode.season = s;
            it.episode.episode = e;
            it.duration_secs = Some(mins * 60);
            it.variants = vec![variant(VariantKind::Normal, "deu", q, "x.mp4")];
            it.broadcast = NaiveDate::from_ymd_opt(2024, 1, 1 + e.unwrap_or(0))
                .unwrap()
                .and_hms_opt(20, 15, 0);
            it
        };
        let mut v = vec![
            mk(
                "1",
                "ZDF",
                "Das Traumschiff",
                "Bangkok",
                Some(1),
                Some(1),
                90,
                Quality::Fhd,
            ),
            mk(
                "2",
                "ZDF",
                "Das Traumschiff",
                "Kapstadt",
                Some(1),
                Some(2),
                88,
                Quality::Hd,
            ),
            mk(
                "3",
                "ZDF",
                "Das Traumschiff",
                "Malediven",
                Some(2),
                Some(1),
                89,
                Quality::Hd,
            ),
            mk(
                "4",
                "ZDF",
                "Das Traumschiff",
                "Trailer Bangkok",
                Some(1),
                None,
                1,
                Quality::Hd,
            ),
            mk(
                "5",
                "ARD",
                "Tatort",
                "Der Fall",
                None,
                None,
                89,
                Quality::Normal,
            ),
            mk(
                "6",
                "ARTE",
                "Doku",
                "Die Alpen – Gipfel",
                None,
                None,
                52,
                Quality::Fhd,
            ),
        ];
        v[3].is_trailer = true;
        v[5].description = "Eine Reise durch die Berge".into();
        v
    }

    fn ids(f: &Filter, items: &[MediaItem]) -> Vec<String> {
        f.apply(items).into_iter().map(|i| i.id.clone()).collect()
    }

    #[test]
    fn default_hides_trailers_only() {
        assert_eq!(
            ids(&Filter::default(), &sample()),
            ["1", "2", "3", "5", "6"]
        );
    }

    #[test]
    fn series_and_season() {
        let f = Filter {
            series: ["das traumschiff".to_string()].into(),
            seasons: [1].into(),
            ..Default::default()
        };
        assert_eq!(ids(&f, &sample()), ["1", "2"]);
    }

    #[test]
    fn episode_range_sender_quality_duration() {
        let items = sample();
        let f = Filter {
            episode_from: Some(2),
            episode_to: Some(5),
            ..Default::default()
        };
        assert_eq!(ids(&f, &items), ["2"]);
        let f = Filter {
            senders: ["ARD".to_string()].into(),
            ..Default::default()
        };
        assert_eq!(ids(&f, &items), ["5"]);
        let f = Filter {
            min_quality: Some(Quality::Fhd),
            ..Default::default()
        };
        assert_eq!(ids(&f, &items), ["1", "6"]);
        let f = Filter {
            max_duration_secs: Some(60 * 60),
            ..Default::default()
        };
        assert_eq!(ids(&f, &items), ["6"]);
    }

    #[test]
    fn quality_and_kind_apply_to_same_variant() {
        let mut it = item("x");
        it.variants = vec![
            variant(VariantKind::Normal, "deu", Quality::Fhd, "n.mp4"),
            variant(
                VariantKind::AudioDescription,
                "deu",
                Quality::Normal,
                "ad.mp4",
            ),
        ];
        let ad = Filter {
            variant_kinds: [VariantKind::AudioDescription].into(),
            ..Default::default()
        };
        assert!(ad.matches(&it));
        let ad_hd = Filter {
            min_quality: Some(Quality::Hd),
            ..ad.clone()
        };
        assert!(!ad_hd.matches(&it), "AD gibt es nur in SD");
        let max = |q| Filter {
            max_quality: Some(q),
            ..Default::default()
        };
        assert!(max(Quality::Hd).matches(&it));
        assert!(!max(Quality::Low).matches(&it));
    }

    #[test]
    fn unchecked_hls_passes_max_quality() {
        let mut it = item("x");
        it.variants = vec![variant(VariantKind::Normal, "deu", Quality::Hd, "x.m3u8")];
        let f = Filter {
            max_quality: Some(Quality::Low),
            ..Default::default()
        };
        assert!(f.matches(&it));
        assert!(
            !f.accepts_variant(&it.variants[0]),
            "geprüft gilt die exakte Stufe"
        );
        let contradictory = Filter {
            min_quality: Some(Quality::Hd),
            ..f
        };
        assert!(!contradictory.matches(&it));
    }

    #[test]
    fn date_range_and_exclusions() {
        let items = sample();
        let f = Filter {
            date_from: NaiveDate::from_ymd_opt(2024, 1, 3),
            ..Default::default()
        };
        assert_eq!(ids(&f, &items), ["2"]);
        let f = Filter {
            exclude_ids: ["1".to_string()].into(),
            series_only: true,
            ..Default::default()
        };
        assert_eq!(ids(&f, &items), ["2", "3"]);
    }

    #[test]
    fn text_query() {
        let items = sample();
        let q = |t: &str| {
            ids(
                &Filter {
                    text: t.into(),
                    ..Default::default()
                },
                &items,
            )
        };
        assert_eq!(q("traumschiff"), ["1", "2", "3"]);
        assert_eq!(q("traumschiff -kapstadt"), ["1", "3"]);
        assert_eq!(q("\"die alpen\""), ["6"]);
        assert_eq!(q("berge"), ["6"], "Beschreibung wird durchsucht");
        assert_eq!(q("ALPEN gipfel"), ["6"]);
        assert_eq!(q("/^die alpen/"), ["6"]);
        assert_eq!(q("/traum(schiff|insel)/"), ["1", "2", "3"]);
        assert_eq!(q("/(/").len(), q("").len(), "fehlerhaft: nichts ausblenden");
        let invalid = |t: &str| {
            let text = t.into();
            Filter {
                text,
                ..Default::default()
            }
            .invalid_text()
        };
        assert!(invalid("/(/") && !invalid("/a/") && !invalid("24/7") && !invalid("("));
    }

    #[test]
    fn facet_counts() {
        let items = sample();
        let f = facets(Filter::default().apply(&items));
        assert_eq!(f.series[0], ("Das Traumschiff".to_string(), 3));
        assert_eq!(f.seasons, vec![(1, 2), (2, 1)]);
        assert!(f.senders.contains(&("ARTE".to_string(), 1)));
    }

    #[test]
    fn grouping_tree() {
        let items = sample();
        let groups = group_by_series(&items);
        let ts = groups.iter().find(|g| g.name == "Das Traumschiff").unwrap();
        assert_eq!(ts.seasons.len(), 2);
        assert_eq!(ts.seasons[0].season, Some(1));
        assert_eq!(ts.seasons[0].item_ids, ["1", "2", "4"]);
        assert_eq!(ts.seasons[1].item_ids, ["3"]);
    }
}

//! Fasst dieselbe Folge zusammen, wenn sie über mehrere Mediatheken gefunden wurde
//! (z. B. listet die ARD viele ZDF-Sendungen als „ARD – ZDF“).

use std::collections::HashMap;

use crate::model::{EpisodeSource, MediaItem, Provider, VariantKind};

/// Größter Längenunterschied zweier Einträge derselben Folge.
const MAX_DURATION_DIFF_SECS: u64 = 120;

/// Ein Treffer samt der mit ihm zusammengefassten Doppelten.
#[derive(Debug)]
pub struct Merged<'a> {
    pub item: &'a MediaItem,
    pub duplicates: Vec<&'a MediaItem>,
}

impl<'a> Merged<'a> {
    pub fn single(item: &'a MediaItem) -> Self {
        Merged {
            item,
            duplicates: vec![],
        }
    }

    /// Alle zusammengefassten Einträge, der angezeigte zuerst.
    pub fn all(&self) -> impl Iterator<Item = &'a MediaItem> + '_ {
        std::iter::once(self.item).chain(self.duplicates.iter().copied())
    }
}

/// Fasst Doppelte zusammen; angezeigt wird der Originalsender an der Stelle des ersten Eintrags.
pub fn merge<'a>(items: impl IntoIterator<Item = &'a MediaItem>) -> Vec<Merged<'a>> {
    let mut out: Vec<Merged<'a>> = Vec::new();
    // Nur Einträge derselben Serie vergleichen; sonst dauert es bei langen Listen Sekunden.
    let mut by_topic: HashMap<String, Vec<usize>> = HashMap::new();
    for item in items {
        let same_topic = by_topic.entry(key(&item.topic)).or_default();
        let found = same_topic
            .iter()
            .copied()
            .find(|i| out[*i].all().all(|other| same_broadcast(other, item)));
        let Some(group) = found.map(|i| &mut out[i]) else {
            same_topic.push(out.len());
            out.push(Merged::single(item));
            continue;
        };
        if is_syndicated(group.item) && !is_syndicated(item) {
            group.duplicates.insert(0, group.item);
            group.item = item;
        } else {
            group.duplicates.push(item);
        }
    }
    out
}

/// Kleinbuchstaben und Ziffern, damit Schreibweisen mit anderen Trennzeichen gleich sind.
fn key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Setzt dieselbe Serie voraus.
fn same_broadcast(a: &MediaItem, b: &MediaItem) -> bool {
    if a.provider == b.provider || a.is_trailer != b.is_trailer || !same_kinds(a, b) {
        return false;
    }
    let similar_length = matches!((a.duration_secs, b.duration_secs),
        (Some(x), Some(y)) if x.abs_diff(y) <= MAX_DURATION_DIFF_SECS);
    if !similar_length {
        return false;
    }
    if let (Some(x), Some(y)) = (reliable_number(a), reliable_number(b)) {
        return x == y;
    }
    let day = |i: &MediaItem| i.broadcast.map(|b| b.date());
    key(&a.title) == key(&b.title) && day(a).is_some() && day(a) == day(b)
}

/// Eine reine Hörfassung ist kein Doppel der normalen Fassung.
fn same_kinds(a: &MediaItem, b: &MediaItem) -> bool {
    // Tagsüber gesperrte Sendungen der ARD kommen ganz ohne Versionen.
    if a.variants.is_empty() || b.variants.is_empty() {
        return true;
    }
    let normal = |i: &MediaItem| i.variants.iter().any(|v| v.kind == VariantKind::Normal);
    normal(a) == normal(b)
}

/// Staffel und Folge, sofern nicht bloß aus der Reihenfolge abgeleitet.
fn reliable_number(i: &MediaItem) -> Option<(u32, u32)> {
    let ordinal = i.episode.episode_source == Some(EpisodeSource::Ordinal);
    i.episode.season.zip(i.episode.episode).filter(|_| !ordinal)
}

/// Übernahme aus einer anderen Mediathek, z. B. „ARD – ZDF“.
fn is_syndicated(i: &MediaItem) -> bool {
    let Some((_, origin)) = i.sender.split_once(" – ") else {
        return false;
    };
    [
        Provider::Ard,
        Provider::Zdf,
        Provider::Arte,
        Provider::Dreisat,
    ]
    .iter()
    .any(|p| *p != i.provider && p.display_name().eq_ignore_ascii_case(origin))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Quality;
    use crate::model::test_support::{item, variant};

    fn episode(provider: Provider, sender: &str, number: u32, mins: u64) -> MediaItem {
        let mut it = item(&format!("{sender} Titel {number}"));
        it.id = format!("{provider:?}:{number}");
        it.provider = provider;
        it.sender = sender.into();
        it.topic = "Das Traumschiff".into();
        it.episode.season = Some(1);
        it.episode.episode = Some(number);
        it.duration_secs = Some(mins * 60);
        it.variants = vec![variant(VariantKind::Normal, "deu", Quality::Hd, "x.mp4")];
        it
    }

    fn shown(items: &[MediaItem]) -> Vec<(&str, usize)> {
        merge(items)
            .iter()
            .map(|m| (m.item.id.as_str(), m.duplicates.len()))
            .collect()
    }

    #[test]
    fn original_sender_wins() {
        let items = [
            episode(Provider::Ard, "ARD – ZDF", 1, 60),
            episode(Provider::Zdf, "ZDF", 1, 61),
            episode(Provider::Zdf, "ZDF", 2, 60),
        ];
        assert_eq!(shown(&items), [("Zdf:1", 1), ("Zdf:2", 0)]);
    }

    #[test]
    fn ard_original_wins_over_zdf_copy() {
        let items = [
            episode(Provider::Zdf, "ZDF – ARD", 1, 60),
            episode(Provider::Ard, "ARD – BR", 1, 60),
        ];
        assert_eq!(shown(&items), [("Ard:1", 1)]);
    }

    #[test]
    fn different_length_or_same_provider_stays() {
        let items = [
            episode(Provider::Zdf, "ZDF", 1, 60),
            episode(Provider::Zdf, "ZDF", 1, 60),
            episode(Provider::Ard, "ARD – ZDF", 1, 90),
        ];
        assert_eq!(shown(&items).len(), 3);
    }

    #[test]
    fn audio_description_only_is_not_a_duplicate() {
        let mut ad = episode(Provider::Ard, "ARD – ZDF", 1, 60);
        ad.variants[0].kind = VariantKind::AudioDescription;
        assert_eq!(shown(&[episode(Provider::Zdf, "ZDF", 1, 60), ad]).len(), 2);
    }

    #[test]
    fn unreliable_numbers_need_title_and_date() {
        let mut a = episode(Provider::Zdf, "ZDF", 1, 60);
        let mut b = episode(Provider::Ard, "ARD – ZDF", 1, 60);
        b.episode.episode_source = Some(EpisodeSource::Ordinal);
        assert_eq!(shown(&[a.clone(), b.clone()]).len(), 2);
        a.title = "Bali!".into();
        b.title = "bali".into();
        let day = chrono::NaiveDate::from_ymd_opt(2024, 1, 1).unwrap();
        a.broadcast = day.and_hms_opt(20, 15, 0);
        b.broadcast = day.and_hms_opt(18, 0, 0);
        assert_eq!(shown(&[a, b]).len(), 1);
    }
}

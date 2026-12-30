//! Sortierung der Trefferliste.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::MediaItem;
use crate::filename::{episode_title, series_name};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SortKey {
    Date,
    Duration,
    /// Serie, Staffel, Folge.
    Episode,
    Title,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sort {
    pub key: SortKey,
    pub descending: bool,
}

/// Sortiert stabil. Sendungen ohne die Angabe stehen in beiden Richtungen am Ende.
pub fn sort_by_item<T>(list: &mut [T], sort: Sort, item: impl Fn(&T) -> &MediaItem) {
    match sort.key {
        SortKey::Date => by_key(list, sort.descending, |t| item(t).broadcast),
        SortKey::Duration => by_key(list, sort.descending, |t| item(t).duration_secs),
        SortKey::Title => by_key(list, sort.descending, |t| Some(title_key(item(t)))),
        SortKey::Episode => by_key(list, sort.descending, |t| {
            let it = item(t);
            let episode = &it.episode;
            (!episode.is_empty()).then(|| {
                (
                    fold(&series_name(it)),
                    episode.season,
                    episode.episode,
                    title_key(it),
                )
            })
        }),
    }
}

fn by_key<T, K: Ord>(list: &mut [T], descending: bool, key: impl Fn(&T) -> Option<K>) {
    list.sort_by_cached_key(|t| Directed {
        key: key(t),
        descending,
    });
}

struct Directed<K> {
    key: Option<K>,
    descending: bool,
}

impl<K: Ord> Ord for Directed<K> {
    fn cmp(&self, other: &Self) -> Ordering {
        match (&self.key, &other.key) {
            (Some(a), Some(b)) if self.descending => b.cmp(a),
            (Some(a), Some(b)) => a.cmp(b),
            (a, b) => a.is_none().cmp(&b.is_none()),
        }
    }
}

impl<K: Ord> PartialOrd for Directed<K> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<K: Ord> PartialEq for Directed<K> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl<K: Ord> Eq for Directed<K> {}

/// Angezeigter Titel ohne Folgen-Notation, sonst der ganze.
fn title_key(it: &MediaItem) -> String {
    let title = episode_title(it);
    fold(if title.is_empty() { &it.title } else { &title })
}

/// Umlaute ordnen sich wie im Wörterbuch bei ihrem Grundbuchstaben ein.
fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'ä' => out.push('a'),
            'ö' => out.push('o'),
            'ü' => out.push('u'),
            'ß' => out.push_str("ss"),
            c if c.is_alphanumeric() => out.push(c),
            _ if out.is_empty() => {} // Anführungszeichen am Anfang
            _ => out.push(' '),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::test_support::item;

    fn sorted(items: &[MediaItem], key: SortKey, descending: bool) -> Vec<&str> {
        let mut list: Vec<&MediaItem> = items.iter().collect();
        sort_by_item(&mut list, Sort { key, descending }, |i| i);
        list.iter().map(|i| i.title.as_str()).collect()
    }

    #[test]
    fn missing_values_always_come_last() {
        let mut items = ["a", "b", "c"].map(item);
        items[0].duration_secs = None;
        items[1].duration_secs = Some(10);
        items[2].duration_secs = Some(20);
        assert_eq!(sorted(&items, SortKey::Duration, false), ["b", "c", "a"]);
        assert_eq!(sorted(&items, SortKey::Duration, true), ["c", "b", "a"]);
    }

    #[test]
    fn titles_like_in_a_dictionary() {
        let items = ["Zebra", "Ölberg", "„Oma“", "apfel", "Ärger"].map(item);
        assert_eq!(
            sorted(&items, SortKey::Title, false),
            ["apfel", "Ärger", "Ölberg", "„Oma“", "Zebra"]
        );
    }

    #[test]
    fn episodes_by_number_within_their_series() {
        let mut items = ["S1E10", "S1E9", "S2E1", "Film"].map(item);
        for (it, (s, e)) in items.iter_mut().zip([(1, 10), (1, 9), (2, 1)]) {
            it.topic = "Serie".into();
            it.episode.season = Some(s);
            it.episode.episode = Some(e);
        }
        assert_eq!(
            sorted(&items, SortKey::Episode, false),
            ["S1E9", "S1E10", "S2E1", "Film"]
        );
    }
}

//! Auswertung geprüfter Versionen mehrerer Sendungen: Welche gibt es für alle, welche je Datei?

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::model::{Quality, StreamFormat, Variant, VariantKind, VariantPreferences};

/// Ergebnis der Verfügbarkeitsprüfung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum VariantStatus {
    /// Server meldet die Datei als nicht vorhanden oder gesperrt.
    Unavailable,
    /// Nicht prüfbar (Netzfehler, Überlastung); Download kann trotzdem gelingen.
    Unknown,
    Available,
}

/// Eine geprüfte Version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedVariant {
    pub variant: Variant,
    pub status: VariantStatus,
    /// Dateigröße in Bytes, falls bekannt.
    pub size: Option<u64>,
}

impl CheckedVariant {
    /// Kennung aus den sichtbaren Merkmalen; über Sendungen hinweg vergleichbar.
    pub fn id(&self) -> String {
        let v = &self.variant;
        format!(
            "{:?}|{:?}|{}|{:?}|{}",
            v.format,
            v.kind,
            v.language,
            v.quality,
            v.height.unwrap_or(0)
        )
    }
}

/// Entfernt nicht verfügbare Versionen und Duplikate (gleiche Merkmale: verfügbar vor ungeprüft,
/// dann die größere Datei).
pub fn selectable(variants: Vec<CheckedVariant>) -> Vec<CheckedVariant> {
    let mut best = BTreeMap::<String, CheckedVariant>::new();
    for v in variants {
        if v.status == VariantStatus::Unavailable {
            continue;
        }
        let id = v.id();
        if best
            .get(&id)
            .is_none_or(|b| (v.status, v.size) > (b.status, b.size))
        {
            best.insert(id, v);
        }
    }
    best.into_values().collect()
}

/// Eine Spalte der Matrix: Version mit exakter Auflösung.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub id: String,
    pub format: StreamFormat,
    pub kind: VariantKind,
    pub language: String,
    pub quality: Quality,
    pub height: Option<u32>,
    /// Anzahl der Sendungen mit dieser Version.
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cell {
    pub variant_id: String,
    pub size: Option<u64>,
    pub status: VariantStatus,
}

/// Eine Zeile der Matrix: wählbare Versionen einer Sendung.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub item_id: String,
    pub cells: Vec<Cell>,
    /// Vorauswahl gemäß Einstellungen.
    pub preferred: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub item_id: String,
    pub variant_id: String,
}

/// Eine für alle Sendungen verfügbare Version (Auflösung je Qualitätsstufe zusammengefasst).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommonOption {
    pub format: StreamFormat,
    pub kind: VariantKind,
    pub language: String,
    pub quality: Quality,
    pub min_height: Option<u32>,
    pub max_height: Option<u32>,
    /// Gesamtgröße, falls für alle Dateien bekannt.
    pub total_size: Option<u64>,
    /// Mindestens eine Datei konnte nicht sicher geprüft werden.
    pub uncertain: bool,
    pub choices: Vec<Choice>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub common: Vec<CommonOption>,
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
}

type SortKey<'a> = (
    StreamFormat,
    VariantKind,
    &'a str,
    std::cmp::Reverse<Quality>,
);

/// MP4 zuerst, dann Fassung, Sprache und absteigende Qualität.
fn sort_key(v: &Variant) -> SortKey<'_> {
    (
        v.format,
        v.kind,
        v.language.as_str(),
        std::cmp::Reverse(v.quality),
    )
}

/// Stellt gemeinsame Versionen und Matrix zusammen. Erwartet je Sendung das Ergebnis von
/// [`selectable`].
pub fn overview(items: &[(String, Vec<CheckedVariant>)], prefs: &VariantPreferences) -> Overview {
    let all = || items.iter().flat_map(|(_, vs)| vs);

    let mut columns: Vec<(&Variant, Column)> = Vec::new();
    for v in all() {
        let id = v.id();
        match columns.iter_mut().find(|(_, c)| c.id == id) {
            Some((_, c)) => c.count += 1,
            None => columns.push((
                &v.variant,
                Column {
                    id,
                    format: v.variant.format,
                    kind: v.variant.kind,
                    language: v.variant.language.clone(),
                    quality: v.variant.quality,
                    height: v.variant.height,
                    count: 1,
                },
            )),
        }
    }
    columns.sort_by_key(|(v, _)| (sort_key(v), std::cmp::Reverse(v.height)));

    let keys: BTreeSet<SortKey<'_>> = all().map(|v| sort_key(&v.variant)).collect();
    let common = keys
        .into_iter()
        .filter_map(|key| {
            // Je Sendung die höchste Auflösung innerhalb der Stufe; fehlt eine, entfällt die Option.
            let picks: Vec<(&String, &CheckedVariant)> = items
                .iter()
                .map(|(id, vs)| {
                    vs.iter()
                        .filter(|v| sort_key(&v.variant) == key)
                        .max_by_key(|v| (v.status, v.variant.height))
                        .map(|v| (id, v))
                })
                .collect::<Option<_>>()?;
            let heights = || picks.iter().filter_map(|(_, v)| v.variant.height);
            Some(CommonOption {
                format: key.0,
                kind: key.1,
                language: key.2.to_string(),
                quality: key.3.0,
                min_height: heights().min(),
                max_height: heights().max(),
                total_size: picks.iter().map(|(_, v)| v.size).sum(),
                uncertain: picks
                    .iter()
                    .any(|(_, v)| v.status != VariantStatus::Available),
                choices: picks
                    .iter()
                    .map(|(id, v)| Choice {
                        item_id: id.to_string(),
                        variant_id: v.id(),
                    })
                    .collect(),
            })
        })
        .collect();

    let rows = items
        .iter()
        .map(|(id, vs)| Row {
            item_id: id.clone(),
            cells: vs
                .iter()
                .map(|v| Cell {
                    variant_id: v.id(),
                    size: v.size,
                    status: v.status,
                })
                .collect(),
            preferred: prefs.best(vs, |v| &v.variant).map(CheckedVariant::id),
        })
        .collect();

    Overview {
        common,
        columns: columns.into_iter().map(|(_, c)| c).collect(),
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::test_support::variant;

    fn checked(kind: VariantKind, height: u32, url: &str, size: Option<u64>) -> CheckedVariant {
        let mut v = variant(kind, "deu", Quality::from_height(height), url);
        v.height = Some(height);
        CheckedVariant {
            variant: v,
            status: VariantStatus::Available,
            size,
        }
    }

    use VariantKind::{AudioDescription as Ad, Normal};

    #[test]
    fn common_options_need_every_item() {
        let items = vec![
            (
                "a".to_string(),
                vec![
                    checked(Normal, 1080, "a.mp4", Some(10)),
                    checked(Normal, 720, "b.mp4", Some(5)),
                    checked(Ad, 360, "c.mp4", None),
                ],
            ),
            (
                "b".to_string(),
                vec![
                    checked(Normal, 1072, "d.mp4", Some(20)),
                    checked(Ad, 360, "e.mp4", Some(1)),
                ],
            ),
        ];
        let o = overview(&items, &VariantPreferences::default());
        let c: Vec<_> = o.common.iter().map(|c| (c.kind, c.quality)).collect();
        assert_eq!(c, [(Normal, Quality::Fhd), (Ad, Quality::Low)]);
        assert_eq!(o.common[0].min_height, Some(1072));
        assert_eq!(o.common[0].max_height, Some(1080));
        assert_eq!(o.common[0].total_size, Some(30));
        assert_eq!(o.common[1].total_size, None, "Größe unvollständig");
        assert_eq!(o.common[0].choices.len(), 2);

        let counts: Vec<_> = o.columns.iter().map(|c| (c.height, c.count)).collect();
        assert_eq!(
            counts,
            [
                (Some(1080), 1),
                (Some(1072), 1),
                (Some(720), 1),
                (Some(360), 2)
            ]
        );
        assert_eq!(
            o.rows[0].preferred.as_deref(),
            Some(items[0].1[0].id().as_str())
        );
    }

    #[test]
    fn item_without_variants_prevents_common_options() {
        let items = vec![
            ("a".to_string(), vec![checked(Normal, 720, "a.mp4", None)]),
            ("b".to_string(), vec![]),
        ];
        let o = overview(&items, &VariantPreferences::default());
        assert!(o.common.is_empty());
        assert_eq!(o.columns.len(), 1);
        assert_eq!(o.rows[1].preferred, None);
        assert_eq!(
            overview(&[], &VariantPreferences::default()),
            Overview::default()
        );
    }

    #[test]
    fn selectable_drops_unavailable_and_duplicates() {
        let with = |url: &str, status, size| CheckedVariant {
            status,
            ..checked(Normal, 720, url, size)
        };
        let v = selectable(vec![
            with("gone.mp4", VariantStatus::Unavailable, Some(99)),
            with("unknown.mp4", VariantStatus::Unknown, None),
            with("small.mp4", VariantStatus::Available, Some(1)),
            with("big.mp4", VariantStatus::Available, Some(2)),
        ]);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].variant.url, "big.mp4");
    }
}

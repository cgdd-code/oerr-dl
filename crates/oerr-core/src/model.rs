//! Domainmodell: ein Treffer (`MediaItem`) mit seinen Stream-Varianten und Serieninformationen.
//!
//! Erweitert das Trefferschema der MediathekView-Onlinesuche
//! (`OnlineSearchModels.kt`, GPL-3.0) um Staffel-/Folgenfelder und Varianten.

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

/// Datenquelle eines Treffers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Ard,
    Zdf,
    Arte,
    Dreisat,
    Dw,
    Srf,
    /// Beliebige Seite über das Zusatzprogramm yt-dlp.
    Ytdlp,
    Filmliste,
}

impl Provider {
    pub fn display_name(self) -> &'static str {
        match self {
            Provider::Ard => "ARD",
            Provider::Zdf => "ZDF",
            Provider::Arte => "ARTE",
            Provider::Dreisat => "3sat",
            Provider::Dw => "DW",
            Provider::Srf => "SRF",
            Provider::Ytdlp => "yt-dlp",
            Provider::Filmliste => "Filmliste",
        }
    }
}

/// Qualitätsstufe einer Variante (aufsteigend sortierbar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Low,
    Normal,
    Hd,
    Fhd,
    Uhd,
}

impl Quality {
    /// Grobe Einordnung anhand der vertikalen Auflösung (mit Toleranz für leicht
    /// beschnittene Bilder, z. B. 1072p = Full HD).
    pub fn from_height(height: u32) -> Quality {
        [Quality::Low, Quality::Normal, Quality::Hd, Quality::Fhd]
            .into_iter()
            .find(|q| q.max_height().is_some_and(|max| height <= max))
            .unwrap_or(Quality::Uhd)
    }

    /// Größte vertikale Auflösung dieser Stufe (`None` = unbegrenzt).
    pub fn max_height(self) -> Option<u32> {
        match self {
            Quality::Low => Some(399),
            Quality::Normal => Some(689),
            Quality::Hd => Some(1039),
            Quality::Fhd => Some(2099),
            Quality::Uhd => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Quality::Low => "niedrig",
            Quality::Normal => "normal",
            Quality::Hd => "HD",
            Quality::Fhd => "Full HD",
            Quality::Uhd => "UHD",
        }
    }
}

/// Art einer Fassung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VariantKind {
    /// Normale Fassung.
    Normal,
    /// Audiodeskription / Hörfassung.
    AudioDescription,
    /// Deutsche Gebärdensprache.
    SignLanguage,
    /// Originalfassung / Fremdsprache.
    OriginalVersion,
    /// Klare Sprache (sprachoptimierter Ton, ARD).
    ClearSpeech,
}

/// Technisches Format der Stream-URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StreamFormat {
    /// Progressive MP4-Datei (direkter HTTP-Download).
    Mp4,
    /// HLS-Playlist (`.m3u8`).
    Hls,
    /// Von yt-dlp geladen; die Adresse ist die Seite des Videos.
    Ytdlp,
}

impl StreamFormat {
    /// Leitet das Format aus der URL ab.
    pub fn from_url(url: &str) -> StreamFormat {
        let path = url
            .split(['?', '#'])
            .next()
            .unwrap_or(url)
            .to_ascii_lowercase();
        if path.ends_with(".m3u8") || path.contains("/master.m3u8") {
            StreamFormat::Hls
        } else {
            StreamFormat::Mp4
        }
    }
}

/// Umgang mit HLS-Versionen (Einstellung).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HlsMode {
    /// HLS nie anzeigen; Sendungen, die es nur als HLS gibt, entfallen.
    Never,
    /// HLS nur, wenn es Fassung und Sprache nicht als MP4 gibt.
    #[default]
    Fallback,
    Always,
}

/// Eine konkrete, herunterladbare Stream-Variante.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Variant {
    /// ISO-639-Sprachcode, z. B. `deu`, `eng`, `fra`.
    pub language: String,
    pub kind: VariantKind,
    pub quality: Quality,
    /// Vertikale Auflösung, falls bekannt.
    pub height: Option<u32>,
    pub url: String,
    pub format: StreamFormat,
}

/// Untertitel-Datei.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subtitle {
    pub language: String,
    pub url: String,
}

/// Herkunft der Staffel-/Folgennummer (für Anzeige und Vertrauensbewertung).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EpisodeSource {
    /// Strukturierte Metadaten des Senders.
    Api,
    /// Aus dem Seitenkontext (z. B. `?staffel=2`).
    Context,
    /// Aus Titel/Untertitel geparst.
    Parsed,
    /// Aus der Reihenfolge innerhalb der Staffel abgeleitet.
    Ordinal,
}

/// Staffel-/Folgeninformation eines Treffers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeInfo {
    pub season: Option<u32>,
    pub episode: Option<u32>,
    /// Letzte Folge bei Doppel-/Mehrfachfolgen (`S01E01-E02`).
    pub episode_end: Option<u32>,
    pub season_source: Option<EpisodeSource>,
    pub episode_source: Option<EpisodeSource>,
}

impl EpisodeInfo {
    pub fn is_empty(&self) -> bool {
        self.season.is_none() && self.episode.is_none()
    }
}

/// Zusatzangaben des Senders, die nur in umcodierte Dateien übernommen werden.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ItemMeta {
    /// Vorschaubild (JPEG oder PNG).
    pub image_url: Option<String>,
    pub genre: Option<String>,
    /// Altersfreigabe in Jahren.
    pub age_rating: Option<u32>,
    /// Ausführliche Beschreibung der Serie bzw. Sendereihe.
    pub series_description: Option<String>,
}

/// Grund, aus dem ein Sender eine Sendung nicht jederzeit oder nicht überall herausgibt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Restriction {
    /// Jugendschutz; `blocked`: beim Abruf gerade gesperrt (siehe [`crate::youth`]).
    Age { age: u32, blocked: bool },
    /// Am Standort des Nutzers nicht abrufbar.
    Region,
}

/// Ein Suchtreffer bzw. eine aufgelöste Sendung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    /// Stabile ID (Provider-spezifisch, z. B. ZDF-Canonical oder ARD-ID).
    pub id: String,
    pub provider: Provider,
    /// Anzeigename des Senders (z. B. „ZDF“, „ARD – NDR“).
    pub sender: String,
    /// Thema bzw. Serienname.
    pub topic: String,
    /// Vollständiger Titel, wie vom Sender geliefert.
    pub title: String,
    /// Bereinigter Folgentitel (ohne Serienpräfix und Folgen-Notation), falls ermittelt.
    pub episode_title: Option<String>,
    /// `true`, wenn der Treffer zu einer Serie gehört.
    pub is_series: bool,
    pub episode: EpisodeInfo,
    pub description: String,
    pub page_url: String,
    pub broadcast: Option<NaiveDateTime>,
    /// Dauer in Sekunden.
    pub duration_secs: Option<u64>,
    pub available_until: Option<NaiveDateTime>,
    pub variants: Vec<Variant>,
    pub subtitles: Vec<Subtitle>,
    /// Trailer, Clip, Vorschau – wird nicht nummeriert und standardmäßig ausgefiltert.
    pub is_trailer: bool,
    #[serde(default)]
    pub meta: ItemMeta,
    #[serde(default)]
    pub restriction: Option<Restriction>,
}

impl MediaItem {
    /// Altersgrenze, wegen der die Sendung nur nachts abrufbar ist.
    pub fn youth_age(&self) -> Option<u32> {
        match self.restriction {
            Some(Restriction::Age { age, .. }) => Some(age),
            _ => self.meta.age_rating.filter(|a| *a >= crate::youth::MIN_AGE),
        }
    }

    /// Gerade wegen Jugendschutz gesperrt: Altersgrenze.
    pub fn blocked_age(&self) -> Option<u32> {
        match self.restriction {
            Some(Restriction::Age { age, blocked: true }) => Some(age),
            _ => None,
        }
    }

    /// Höchste verfügbare Qualität über alle Varianten.
    pub fn best_quality(&self) -> Option<Quality> {
        self.variants.iter().map(|v| v.quality).max()
    }

    /// Entfernt HLS-Versionen, die laut Einstellung nicht erscheinen sollen; `true`, wenn welche
    /// entfallen sind.
    pub fn apply_hls_mode(&mut self, mode: HlsMode) -> bool {
        let is_mp4 = |v: &Variant| v.format == StreamFormat::Mp4;
        let mp4: Vec<(VariantKind, String)> = self
            .variants
            .iter()
            .filter(|v| is_mp4(v))
            .map(|v| (v.kind, v.language.clone()))
            .collect();
        let before = self.variants.len();
        self.variants.retain(|v| {
            v.format != StreamFormat::Hls
                || match mode {
                    HlsMode::Never => false,
                    HlsMode::Fallback => !mp4.iter().any(|(k, l)| *k == v.kind && *l == v.language),
                    HlsMode::Always => true,
                }
        });
        self.variants.len() < before
    }

    pub fn has_subtitles(&self) -> bool {
        !self.subtitles.is_empty()
    }

    /// Wählt die bevorzugte Variante: gewünschte Art und Sprache, höchste Qualität bis `max_quality`,
    /// MP4 vor HLS bei gleicher Qualität.
    pub fn preferred_variant(&self, prefs: &VariantPreferences) -> Option<&Variant> {
        prefs.best(&self.variants, |v| v)
    }
}

/// Präferenzen für die Variantenauswahl.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantPreferences {
    pub kind: VariantKind,
    /// Bevorzugte Sprachen in Reihenfolge.
    pub languages: Vec<String>,
    /// Obergrenze der Qualität (`None` = höchste verfügbare).
    pub max_quality: Option<Quality>,
}

impl VariantPreferences {
    /// Bester Eintrag einer beliebigen Liste, deren Elemente je eine Variante enthalten.
    pub fn best<T>(
        &self,
        candidates: impl IntoIterator<Item = T>,
        variant: impl Fn(&T) -> &Variant,
    ) -> Option<T> {
        candidates.into_iter().max_by_key(|c| {
            let v = variant(c);
            let language = self.languages.iter().position(|l| l == &v.language);
            (
                v.kind == self.kind,
                self.max_quality.is_none_or(|max| v.quality <= max),
                language.map(|p| usize::MAX - p).unwrap_or(0),
                v.quality,
                v.height.unwrap_or(0),
                v.format == StreamFormat::Mp4,
            )
        })
    }
}

/// Findet eine früher gewählte Version unter frisch geholten wieder: gleiche Fassung und Sprache,
/// gleiches Format und möglichst dieselbe Qualität. Ohne Adresse ist `old` nur ein Wunsch; dann
/// zählen Fassung und Höchstqualität.
pub fn find_again<'a>(old: &Variant, fresh: &'a [Variant]) -> Option<&'a Variant> {
    let wish = old.url.is_empty();
    fresh
        .iter()
        .filter(|v| v.kind == old.kind && (wish || v.language == old.language))
        .max_by_key(|v| {
            let within = v.quality <= old.quality;
            let (q, h) = (v.quality as i32, v.height.unwrap_or(0) as i32);
            (
                v.language == old.language,
                !wish && v.format == old.format,
                within,
                if within { q } else { -q },
                old.height.map_or(h, |o| -(o as i32 - h).abs()),
                v.format == StreamFormat::Mp4,
            )
        })
}

impl Default for VariantPreferences {
    fn default() -> Self {
        VariantPreferences {
            kind: VariantKind::Normal,
            languages: vec!["deu".into(), "de".into()],
            max_quality: None,
        }
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// Minimaler Treffer für Tests.
    pub fn item(title: &str) -> MediaItem {
        MediaItem {
            id: title.to_string(),
            provider: Provider::Zdf,
            sender: "ZDF".into(),
            topic: String::new(),
            title: title.into(),
            episode_title: None,
            is_series: false,
            episode: EpisodeInfo::default(),
            description: String::new(),
            page_url: String::new(),
            broadcast: None,
            duration_secs: None,
            available_until: None,
            variants: vec![],
            subtitles: vec![],
            is_trailer: false,
            meta: ItemMeta::default(),
            restriction: None,
        }
    }

    pub fn variant(kind: VariantKind, lang: &str, quality: Quality, url: &str) -> Variant {
        Variant {
            language: lang.into(),
            kind,
            quality,
            height: None,
            url: url.into(),
            format: StreamFormat::from_url(url),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    #[test]
    fn stream_format_from_url() {
        assert_eq!(
            StreamFormat::from_url("https://x/master.m3u8?x=1"),
            StreamFormat::Hls
        );
        assert_eq!(
            StreamFormat::from_url("https://x/video_3360k_p36v17.mp4"),
            StreamFormat::Mp4
        );
    }

    #[test]
    fn preferred_variant_picks_normal_german_highest_mp4() {
        let mut it = item("x");
        it.variants = vec![
            variant(VariantKind::AudioDescription, "deu", Quality::Fhd, "ad.mp4"),
            variant(VariantKind::Normal, "eng", Quality::Fhd, "en.mp4"),
            variant(VariantKind::Normal, "deu", Quality::Hd, "hd.m3u8"),
            variant(VariantKind::Normal, "deu", Quality::Hd, "hd.mp4"),
            variant(VariantKind::Normal, "deu", Quality::Normal, "sd.mp4"),
        ];
        let v = it
            .preferred_variant(&VariantPreferences::default())
            .unwrap();
        assert_eq!(v.url, "hd.mp4");
    }

    #[test]
    fn preferred_variant_respects_max_quality() {
        let mut it = item("x");
        it.variants = vec![
            variant(VariantKind::Normal, "deu", Quality::Fhd, "fhd.mp4"),
            variant(VariantKind::Normal, "deu", Quality::Normal, "sd.mp4"),
        ];
        let prefs = VariantPreferences {
            max_quality: Some(Quality::Hd),
            ..Default::default()
        };
        assert_eq!(it.preferred_variant(&prefs).unwrap().url, "sd.mp4");
    }

    #[test]
    fn hls_mode() {
        use VariantKind::*;
        let mut it = item("x");
        it.variants = vec![
            variant(Normal, "deu", Quality::Hd, "n.mp4"),
            variant(Normal, "deu", Quality::Fhd, "n.m3u8"),
            variant(Normal, "fra", Quality::Fhd, "fr.m3u8"),
            variant(AudioDescription, "deu", Quality::Hd, "ad.m3u8"),
        ];
        let left = |mode| {
            let mut it = it.clone();
            let removed = it.apply_hls_mode(mode);
            let urls: Vec<_> = it.variants.into_iter().map(|v| v.url).collect();
            (removed, urls.join(" "))
        };
        assert!(!left(HlsMode::Always).0);
        assert_eq!(
            left(HlsMode::Fallback),
            (true, "n.mp4 fr.m3u8 ad.m3u8".into())
        );
        assert_eq!(left(HlsMode::Never), (true, "n.mp4".into()));
    }

    #[test]
    fn quality_from_height() {
        assert_eq!(Quality::from_height(360), Quality::Low);
        assert_eq!(Quality::from_height(540), Quality::Normal);
        assert_eq!(Quality::from_height(720), Quality::Hd);
        assert_eq!(Quality::from_height(1080), Quality::Fhd);
        assert_eq!(
            Quality::from_height(1072),
            Quality::Fhd,
            "leicht beschnitten"
        );
        assert_eq!(Quality::from_height(2160), Quality::Uhd);
    }
}

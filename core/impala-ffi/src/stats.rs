//! Rohdaten und Kennzahlen für Statistik und Lernanalyse (anki-stats.js, lernmuster.js, lernanalyse.js):
//! Karten mit Lernstand, alle Bewertungen, Lern-Telemetrie und berechnete Kennzahlen.

use impala_model::stats::{
    Bestand, DeckRow, ForecastDay, HardCard, HeatmapCell, PeakDay, RetentionBucket, RetentionStats, SeriesDay,
    StatsData as ModelStats, StatsOptions,
};
use impala_model::stats_text::{self, stats_texts};
use impala_srs::Timestamp;
use serde_json::{Value, json};

use std::sync::Arc;

use crate::ImpalaCore;
use crate::zone::{DeviceZone, local_zone};

/// Erzeugt `impl From<$from> for $to` für Spiegel-Records mit gleichnamigen Feldern:
/// `f` (direkt), `f as T` (Cast), `f: into` (`.into()`), `f: vec`/`opt`/`opt_vec`, `f: opt_as T`.
macro_rules! map_from {
    ($from:ty => $to:ident { $($f:ident $(as $ty:ty)? $(: $k:ident $($kty:ty)?)?),+ $(,)? }) => {
        impl From<$from> for $to {
            fn from(src: $from) -> Self {
                $to { $($f: $crate::stats::map_from!(@f src, $f $(as $ty)? $(: $k $($kty)?)?)),+ }
            }
        }
    };
    (@f $s:ident, $f:ident as $ty:ty) => { $s.$f as $ty };
    (@f $s:ident, $f:ident : into) => { $s.$f.into() };
    (@f $s:ident, $f:ident : vec) => { $s.$f.into_iter().map(Into::into).collect() };
    (@f $s:ident, $f:ident : opt) => { $s.$f.map(Into::into) };
    (@f $s:ident, $f:ident : opt_vec) => { $s.$f.map(|v| v.into_iter().map(Into::into).collect()) };
    (@f $s:ident, $f:ident : opt_as $ty:ty) => { $s.$f.map(|v| v as $ty) };
    (@f $s:ident, $f:ident) => { $s.$f };
}
pub(crate) use map_from;

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BestandRecord {
    pub neu: u32,
    pub lernen: u32,
    pub wiederholen: u32,
    pub ausgesetzt: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeckRowRecord {
    pub name: String,
    pub n: u32,
    pub due: u32,
    pub reif: u32,
    pub rate: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SeriesDayRecord {
    pub date: String,
    pub n: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PeakDayRecord {
    pub date: String,
    pub n: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ForecastDayRecord {
    pub day_offset: u32,
    pub n: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HardCardRecord {
    pub id: String,
    pub front: String,
    pub deck: String,
    pub lapses: i64,
    pub stability: f64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RetentionBucketRecord {
    pub n: u32,
    pub rate: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RetentionRecord {
    pub day1: RetentionBucketRecord,
    pub day3: RetentionBucketRecord,
    pub day7: RetentionBucketRecord,
    pub day14: RetentionBucketRecord,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HeatmapCellRecord {
    pub date: String,
    pub n: u32,
    pub level: u32,
}

/// Kennzahl-Kachel.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StatsTile {
    pub label: String,
    pub value: String,
    pub note: String,
}

/// Überschrift eines Abschnitts; `note` kann leer sein.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StatsHeading {
    pub title: String,
    pub note: String,
}

/// Zeile der Stapel-Tabelle (gleiche Reihenfolge wie `decks`).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StatsDeckTexts {
    pub name: String,
    pub mature: String,
    pub rate: String,
}

/// Zeile zu einer oft vergessenen Karte (gleiche Reihenfolge wie `hard`).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StatsHardTexts {
    pub title: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StatsRetentionTexts {
    pub label: String,
    pub reviews: String,
    pub correct: String,
}

/// Fertige Texte der Statistik-Seite.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StatsTexts {
    pub lead: String,
    pub tiles: Vec<StatsTile>,
    pub year: StatsHeading,
    pub activity: StatsHeading,
    pub forecast: StatsHeading,
    /// Beschriftung je Tag (gleiche Reihenfolge wie `forecast`).
    pub forecast_days: Vec<String>,
    pub stock: StatsHeading,
    pub hard: StatsHeading,
    pub hard_cards: Vec<StatsHardTexts>,
    pub decks: StatsHeading,
    pub deck_rows: Vec<StatsDeckTexts>,
    pub retention: StatsHeading,
    pub retention_rows: Vec<StatsRetentionTexts>,
}

map_from!(Bestand => BestandRecord { neu as u32, lernen as u32, wiederholen as u32, ausgesetzt as u32 });
map_from!(DeckRow => DeckRowRecord { name, n as u32, due as u32, reif as u32, rate });
map_from!(SeriesDay => SeriesDayRecord { date, n as u32 });
map_from!(PeakDay => PeakDayRecord { date, n as u32 });
map_from!(ForecastDay => ForecastDayRecord { day_offset as u32, n as u32 });
map_from!(HardCard => HardCardRecord { id, front, deck, lapses, stability });
map_from!(RetentionBucket => RetentionBucketRecord { n as u32, rate });
map_from!(RetentionStats => RetentionRecord { day1: into, day3: into, day7: into, day14: into });
map_from!(HeatmapCell => HeatmapCellRecord { date, n as u32, level as u32 });
map_from!(stats_text::Tile => StatsTile { label, value, note });
map_from!(stats_text::Heading => StatsHeading { title, note });
map_from!(stats_text::DeckTexts => StatsDeckTexts { name, mature, rate });
map_from!(stats_text::HardTexts => StatsHardTexts { title, note });
map_from!(stats_text::RetentionTexts => StatsRetentionTexts { label, reviews, correct });
map_from!(stats_text::StatsTexts => StatsTexts {
    lead, tiles: vec, year: into, activity: into, forecast: into, forecast_days,
    stock: into, hard: into, hard_cards: vec, decks: into, deck_rows: vec, retention: into, retention_rows: vec,
});

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LearningStats {
    pub reviews_all: u32,
    pub last: u32,
    pub rate: Option<f64>,
    pub trend: Option<i32>,
    pub avg: f64,
    pub bestand: BestandRecord,
    pub n: u32,
    pub faellig: u32,
    pub reif: u32,
    pub gelernt: u32,
    pub decks: Vec<DeckRowRecord>,
    pub series: Vec<SeriesDayRecord>,
    pub peak: PeakDayRecord,
    pub forecast: Vec<ForecastDayRecord>,
    pub streak_current: u32,
    pub streak_longest: u32,
    pub hard: Vec<HardCardRecord>,
    pub think_ms: i64,
    pub retention: RetentionRecord,
    pub heatmap: Vec<HeatmapCellRecord>,
    pub texts: StatsTexts,
}

impl LearningStats {
    fn new(s: ModelStats, texts: StatsTexts) -> Self {
        LearningStats {
            reviews_all: s.reviews_all as u32,
            last: s.last as u32,
            rate: s.rate,
            trend: s.trend,
            avg: s.avg,
            bestand: s.bestand.into(),
            n: s.n as u32,
            faellig: s.faellig as u32,
            reif: s.reif as u32,
            gelernt: s.gelernt as u32,
            decks: s.decks.into_iter().map(Into::into).collect(),
            series: s.series.into_iter().map(Into::into).collect(),
            peak: s.peak.into(),
            forecast: s.forecast.into_iter().map(Into::into).collect(),
            streak_current: s.streak_current as u32,
            streak_longest: s.streak_longest as u32,
            hard: s.hard.into_iter().map(Into::into).collect(),
            think_ms: s.think_ms,
            retention: s.retention.into(),
            heatmap: s.heatmap.into_iter().map(Into::into).collect(),
            texts,
        }
    }
}

/// Aktive Karten mit Lernstand (Felder siehe `learning_stats_json`).
fn card_stats(state: &impala_model::State) -> Vec<Value> {
    state
        .active_cards()
        .into_iter()
        .map(|c| {
            let srs = c.srs().cloned().unwrap_or(Value::Null);
            json!({
                "id": c.id(),
                "front": c.get("front").unwrap_or(Value::Null),
                "deck": c.deck_name(),
                "pageId": c.get("pageId").unwrap_or(Value::Null),
                "state": srs.get("state").cloned().unwrap_or(Value::from("new")),
                "stability": srs.get("stability").cloned().unwrap_or(Value::from(0)),
                "lapses": srs.get("lapses").cloned().unwrap_or(Value::from(0)),
                "due": srs.get("due").cloned().unwrap_or(Value::Null),
                "suspended": c.is_suspended(),
            })
        })
        .collect()
}

#[uniffi::export]
impl ImpalaCore {
    /// Berechnete Statistik-Kennzahlen (`StatsData` / `anki-stats.js`).
    pub fn learning_stats(
        &self,
        deck: Option<String>,
        now_ms: Option<i64>,
        zone: Arc<dyn DeviceZone>,
    ) -> LearningStats {
        let now = now_ms
            .map(Timestamp::from_millis)
            .unwrap_or_else(|| Timestamp::parse_iso(&self.lock().clock.now()).unwrap_or(Timestamp(0)));
        // Rechnen nur mit der Lesesicht: Unter der Schreibsperre warteten Bewertungen und Striche darauf.
        let inner = self.read();
        let zone = local_zone(zone);
        let options = StatsOptions {
            deck: deck.as_deref().filter(|d| !d.is_empty()),
            now,
            zone: &zone,
            think_ms: None,
        };
        let stats = inner.model.state().learning_stats(&options);
        let texts = stats_texts(&stats, now, &zone);
        LearningStats::new(stats, texts.into())
    }

    /// Wie `learning_stats_json`, aber nur `{ cards: [...] }`: Kartenliste und Diagramm lesen nach jeder
    /// Bewertung neu und brauchen den ganzen Verlauf aller Bewertungen nicht.
    pub fn card_stats_json(&self) -> String {
        json!({ "cards": card_stats(self.read().model.state()) }).to_string()
    }

    /// `{ cards: [{ id, front, deck, pageId, state, stability, lapses, due, suspended }], reviews: [...],
    /// telemetry: [...] }` als JSON; Bewertungen und Telemetrie wie in `S.reviews` / `S.telemetry`.
    pub fn learning_stats_json(&self) -> String {
        let inner = self.read();
        let state = inner.model.state();
        json!({
            "cards": card_stats(state),
            "reviews": serde_json::to_value(&state.reviews).unwrap_or(Value::Null),
            "telemetry": serde_json::to_value(&state.telemetry).unwrap_or(Value::Null),
        })
        .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_berechnung_und_json() {
        let core = ImpalaCore::open_in_memory().unwrap();
        // Leere Statistik
        let empty = core.learning_stats(None, None, Arc::new(crate::zone::Fixed(60)));
        assert_eq!(empty.n, 0);
        assert_eq!(empty.reviews_all, 0);
        assert_eq!(empty.bestand.neu, 0);
        assert_eq!(empty.series.len(), 30);
        assert_eq!(empty.forecast.len(), 7);
        assert!(empty.heatmap.len() >= 365 && empty.heatmap.len() <= 371);
        assert_eq!(empty.heatmap.last().unwrap().date, empty.series.last().unwrap().date);

        // Karte anlegen
        let card_id = core.create_card("Vorderseite".into(), "Rückseite".into(), Some("Mathe".into()), None).unwrap();
        let stats = core.learning_stats(None, None, Arc::new(crate::zone::Fixed(60)));
        assert_eq!(stats.n, 1);
        assert_eq!(stats.bestand.neu, 1);
        assert_eq!(stats.decks.len(), 1);
        assert_eq!(stats.decks[0].name, "Mathe");

        // Deck-Filter
        let bio_stats = core.learning_stats(Some("Bio".into()), None, Arc::new(crate::zone::Fixed(60)));
        assert_eq!(bio_stats.n, 0);

        // Karte bewerten
        core.review_card(card_id, 3, Default::default(), false, 0).unwrap();
        let after_review = core.learning_stats(None, None, Arc::new(crate::zone::Fixed(60)));
        assert_eq!(after_review.reviews_all, 1);
        assert_eq!(after_review.bestand.neu, 0);
        assert_eq!(after_review.bestand.lernen, 1);

        // JSON-Export testen
        let json_str = core.learning_stats_json();
        let v: serde_json::Value = serde_json::from_str(&json_str).unwrap();
        assert_eq!(v["cards"].as_array().unwrap().len(), 1);
        assert_eq!(v["reviews"].as_array().unwrap().len(), 1);
        let cards: serde_json::Value = serde_json::from_str(&core.card_stats_json()).unwrap();
        assert_eq!(cards, json!({ "cards": v["cards"] }));
    }
}

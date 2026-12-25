//! Texte der Statistik-Seite zu den Kennzahlen aus [`crate::stats`], gleich in allen Versionen.

use impala_srs::{Timestamp, cloze::cloze_plain};
use serde::Serialize;

use crate::relative_time::{MONTHS, WEEKDAYS};
use crate::stats::{HardCard, MIN_N, RetentionBucket, StatsData};

/// Kennzahl-Kachel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tile {
    pub label: String,
    pub value: String,
    pub note: String,
}

/// Überschrift eines Abschnitts; `note` kann leer sein.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Heading {
    pub title: String,
    pub note: String,
}

/// Zeile der Stapel-Tabelle zu `StatsData::decks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeckTexts {
    pub name: String,
    pub mature: String,
    pub rate: String,
}

/// Zeile zu `StatsData::hard`: Vorderseite (Lücken aufgelöst, gekürzt) und Stapel mit Zahlen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HardTexts {
    pub title: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RetentionTexts {
    pub label: String,
    pub reviews: String,
    pub correct: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsTexts {
    pub lead: String,
    pub tiles: Vec<Tile>,
    pub year: Heading,
    pub activity: Heading,
    pub forecast: Heading,
    /// Beschriftung je Tag aus `StatsData::forecast`.
    pub forecast_days: Vec<String>,
    pub stock: Heading,
    pub hard: Heading,
    pub hard_cards: Vec<HardTexts>,
    pub decks: Heading,
    pub deck_rows: Vec<DeckTexts>,
    pub retention: Heading,
    pub retention_rows: Vec<RetentionTexts>,
}

const NONE: &str = "—";

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn percent(rate: Option<f64>) -> String {
    rate.map_or_else(|| NONE.into(), |r| format!("{} %", (r * 100.0).round()))
}

/// Eine Nachkommastelle mit deutschem Komma.
fn decimal(n: f64) -> String {
    format!("{n:.1}").replace('.', ",")
}

fn heading(title: impl Into<String>, note: impl Into<String>) -> Heading {
    Heading { title: title.into(), note: note.into() }
}

fn lead(d: &StatsData) -> String {
    if d.reviews_all == 0 {
        return "Noch keine Wiederholungen. Sobald du lernst, füllt sich diese Seite.".into();
    }
    if d.last == 0 {
        return "In den letzten 30 Tagen hast du nichts wiederholt.".into();
    }
    let mut text = plural(d.last, "Wiederholung", "Wiederholungen") + " in den letzten 30 Tagen";
    if d.rate.is_some() {
        text += &format!(", {} davon richtig", percent(d.rate));
    }
    text.push('.');
    if let Some(t) = d.trend.filter(|t| t.abs() >= 3) {
        let more = if t > 0 { "mehr" } else { "weniger" };
        text += &format!(" Das sind {} Punkte {more} als in den 30 Tagen davor.", t.abs());
    }
    text
}

fn trend_note(d: &StatsData) -> String {
    match (d.rate, d.trend) {
        (None, _) => format!("ab {MIN_N} Abfragen"),
        (_, None) => "vorher zu wenig Daten".into(),
        (_, Some(0)) => "wie in den 30 Tagen davor".into(),
        (_, Some(t)) => format!("{} {} Punkte ggü. davor", if t > 0 { "↑" } else { "↓" }, t.abs()),
    }
}

fn tiles(d: &StatsData) -> Vec<Tile> {
    let tile = |label: &str, value: String, note: String| Tile { label: label.into(), value, note };
    let think = if d.think_ms > 0 { decimal(d.think_ms as f64 / 1000.0) + " s" } else { NONE.into() };
    vec![
        tile("Trefferquote", percent(d.rate), trend_note(d)),
        tile("Wiederholungen", d.last.to_string(), format!("Ø {} pro Tag", decimal(d.avg))),
        tile("Sicher", d.reif.to_string(), format!("von {} gelernten, Abstand ab 3 Wochen", d.gelernt)),
        tile("Denkzeit", think, "Median pro Karte".into()),
    ]
}

/// „2026-12-08“ → „8. Dez.“
fn short_day(key: &str) -> Option<String> {
    let (month, day) = key.get(5..)?.split_once('-')?;
    let name = MONTHS.get(month.parse::<usize>().ok()?.checked_sub(1)?)?;
    Some(format!("{}. {name}", day.parse::<u8>().ok()?))
}

fn deck_path(name: &str) -> String {
    name.replace("::", " / ")
}

const TITLE_CHARS: usize = 110;

fn hard_texts(c: &HardCard) -> HardTexts {
    let front = cloze_plain(&c.front);
    let title = match front.trim() {
        "" => "Ohne Vorderseite".into(),
        t if t.chars().count() > TITLE_CHARS => t.chars().take(TITLE_CHARS - 1).chain(['…']).collect(),
        t => t.to_owned(),
    };
    let days = plural(c.stability.round().max(1.0) as usize, "Tag", "Tage");
    let deck = if c.deck.is_empty() { "Standard" } else { &c.deck };
    HardTexts { title, note: format!("{}, {}-mal vergessen, Abstand {days}", deck_path(deck), c.lapses) }
}

fn retention_row(label: &str, b: &RetentionBucket) -> RetentionTexts {
    RetentionTexts { label: label.into(), reviews: b.n.to_string(), correct: percent(b.rate) }
}

/// `today`: lokaler Kalendertag als Tage seit 1970 ([`Timestamp::local_days`]).
fn weekday(today: i64, offset: usize) -> String {
    if offset == 0 {
        return "Heute".into();
    }
    // 1970-01-01 war ein Donnerstag; kurz: „Mo“ bis „So“.
    WEEKDAYS[(today + offset as i64 + 3).rem_euclid(7) as usize].chars().take(2).collect()
}

pub fn stats_texts(d: &StatsData, now: Timestamp, zone: &dyn impala_srs::LocalZone) -> StatsTexts {
    let today = now.local_days(zone);
    let peak = short_day(&d.peak.date).filter(|_| d.peak.n > 0);
    let streak = |n| plural(n, "Tag", "Tage");
    StatsTexts {
        lead: lead(d),
        tiles: tiles(d),
        year: heading(
            "Das letzte Jahr",
            format!("{} in Folge, Rekord: {}.", streak(d.streak_current), streak(d.streak_longest)),
        ),
        activity: heading(
            "Letzte 30 Tage",
            peak.map_or_else(String::new, |day| format!("Spitze: {} am {day}", d.peak.n)),
        ),
        forecast: heading("Nächste 7 Tage", "Heute zählt auch Überfälliges mit."),
        forecast_days: d.forecast.iter().map(|f| weekday(today, f.day_offset)).collect(),
        stock: heading(if d.n == 1 { "Eine Karte".into() } else { format!("Alle {} Karten", d.n) }, ""),
        hard: heading(
            "Am häufigsten vergessen",
            "Oft hilft es, die Frage einfacher zu stellen oder die Karte zu teilen.",
        ),
        hard_cards: d.hard.iter().map(hard_texts).collect(),
        decks: heading("Stapel", format!("Trefferquote der letzten 30 Tage, ab {MIN_N} Abfragen pro Stapel.")),
        deck_rows: (d.decks.iter())
            .map(|r| DeckTexts {
                name: deck_path(&r.name),
                mature: percent((r.n > 0).then(|| r.reif as f64 / r.n as f64)),
                rate: percent(r.rate),
            })
            .collect(),
        retention: heading(
            "Behalten nach Wiederholungsabstand",
            "Wie oft eine Karte richtig war, wenn sie nach etwa so vielen Tagen wieder auftauchte.",
        ),
        retention_rows: vec![
            retention_row("ca. 1 Tag", &d.retention.day1),
            retention_row("ca. 3 Tage", &d.retention.day3),
            retention_row("ca. 7 Tage", &d.retention.day7),
            retention_row("ca. 14 Tage", &d.retention.day14),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::State;
    use crate::stats::StatsOptions;

    fn empty() -> (StatsData, Timestamp) {
        let now = Timestamp::parse_iso("2026-12-25T10:00:00Z").unwrap();
        (State::default().learning_stats(&StatsOptions { deck: None, now, zone: &0, think_ms: None }), now)
    }

    #[test]
    fn ohne_daten() {
        let (d, now) = empty();
        let t = stats_texts(&d, now, &0);
        assert_eq!(t.lead, "Noch keine Wiederholungen. Sobald du lernst, füllt sich diese Seite.");
        assert_eq!(t.tiles.iter().map(|k| k.value.as_str()).collect::<Vec<_>>(), ["—", "0", "0", "—"]);
        assert_eq!((t.tiles[0].note.as_str(), t.activity.note.as_str()), ("ab 10 Abfragen", ""));
        // Der 25.12.2026 ist ein Freitag.
        assert_eq!(t.forecast_days, ["Heute", "Sa", "So", "Mo", "Di", "Mi", "Do"]);
        assert_eq!(t.year.note, "0 Tage in Folge, Rekord: 0 Tage.");
    }

    #[test]
    fn mit_daten() {
        let (mut d, now) = empty();
        (d.reviews_all, d.last, d.rate, d.trend) = (300, 42, Some(0.876), Some(-4));
        (d.avg, d.think_ms, d.peak.n) = (1.4, 6_250, 9);
        d.peak.date = "2026-12-08".into();
        d.hard = vec![HardCard {
            id: "c".into(),
            front: "Die {{c1::Ableitung}} von x²".into(),
            deck: "Mathe::Ana".into(),
            lapses: 5,
            stability: 1.6,
        }];
        let t = stats_texts(&d, now, &0);
        assert_eq!(
            t.lead,
            "42 Wiederholungen in den letzten 30 Tagen, 88 % davon richtig. \
             Das sind 4 Punkte weniger als in den 30 Tagen davor."
        );
        assert_eq!((t.tiles[0].note.as_str(), t.tiles[1].note.as_str()), ("↓ 4 Punkte ggü. davor", "Ø 1,4 pro Tag"));
        assert_eq!((t.tiles[3].value.as_str(), t.activity.note.as_str()), ("6,2 s", "Spitze: 9 am 8. Dez."));
        assert_eq!(t.hard_cards[0].title, "Die Ableitung von x²");
        assert_eq!(t.hard_cards[0].note, "Mathe / Ana, 5-mal vergessen, Abstand 2 Tage");
    }
}

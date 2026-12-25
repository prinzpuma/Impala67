//! Messwerte einer Bewertung (`teleEvent` der Art `review`) und die Hinweise, die sich beim Lernen
//! daraus ergeben: ehrlich bewerten, Pause machen. Die Plattform misst nur Zeiten und Ablenkung.

use std::collections::VecDeque;

use impala_srs::{LocalZone, Timestamp};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::types::State;

/// Längere Zeiten sind keine Lernzeit mehr (App lag offen herum).
const MAX_MS: f64 = 300_000.0;

/// Was die Oberfläche zu einer Bewertung misst.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReviewMeasure {
    /// Frage bis „Antwort zeigen“.
    pub think_ms: f64,
    /// „Antwort zeigen“ bis zur Note.
    pub grade_ms: f64,
    /// Wievielte Karte der Sitzung, ab 0.
    pub pos: u32,
    /// Erklärung getippt oder diktiert: Die Zeit misst dann Schreiben, kein Zögern.
    pub typed: bool,
    /// App während der Karte verlassen.
    pub distracted: bool,
    /// Lern-Timer lief.
    pub timer: bool,
    /// Auf der Karte benutzte Lernhilfen (`feynman`, …).
    pub exp: Vec<String>,
}

impl ReviewMeasure {
    fn think(&self) -> i64 {
        clamp(self.think_ms)
    }

    /// Wie sicher die Antwort saß, aus der Denkzeit im Vergleich zum eigenen Median (0 = zu wenig Daten).
    fn confidence(&self, median: i64) -> Option<&'static str> {
        let think = self.think();
        if median <= 0 || think <= 0 || self.typed || self.distracted {
            return None;
        }
        match think as f64 / median as f64 {
            r if r <= 0.6 => Some("sure"),
            r if r >= 2.5 => Some("guess"),
            r if r >= 1.4 => Some("unsure"),
            _ => None,
        }
    }
}

fn clamp(ms: f64) -> i64 {
    if ms.is_finite() { ms.clamp(0.0, MAX_MS).round() as i64 } else { 0 }
}

impl State {
    /// Inhalt des `review`-Eintrags; gelesen wird der Stand **vor** der Bewertung. `None`: Karte fehlt.
    pub fn review_log(
        &self,
        card_id: &str,
        grade: u8,
        review_id: &str,
        measure: &ReviewMeasure,
        now: Timestamp,
        zone: &dyn LocalZone,
    ) -> Option<Map<String, Value>> {
        let card = self.cards.get(card_id)?;
        let subject = self.card_subject(card);
        let (previous, interval_days) = self.last_review(card_id, now);
        let srs = |key: &str| card.srs().and_then(|s| s.get(key)).cloned();
        let stage = card.srs_state();
        let log = json!({
            "reviewId": review_id,
            "cardId": card_id,
            "subject": subject.name,
            "subjectSource": subject.source.as_str(),
            "deck": card.deck_name(),
            "grade": grade,
            "state": stage,
            "reps": srs("reps").unwrap_or(json!(0)),
            "lapses": srs("lapses").unwrap_or(json!(0)),
            "first": !matches!(stage, Some("learning" | "review" | "relearning")),
            "learning": matches!(stage, Some("learning" | "relearning")),
            "dueAt": card.srs_due(),
            "previousReviewAt": previous,
            "intervalDays": interval_days,
            "thinkMs": measure.think(),
            "gradeMs": clamp(measure.grade_ms),
            "pos": measure.pos,
            "hour": now.local_millis(zone).div_euclid(3_600_000).rem_euclid(24),
            "dow": (now.local_days(zone) + 4).rem_euclid(7),
            "confidence": null,
            "confidenceAuto": measure.confidence(self.think_median()),
            "typed": measure.typed,
            "distracted": measure.distracted,
            "timer": measure.timer,
            "exp": if measure.exp.is_empty() { Value::Null } else { json!(measure.exp) },
        });
        match log {
            Value::Object(o) => Some(o),
            _ => None,
        }
    }
}

const MINUTE: i64 = 60_000;
/// So viele der letzten Karten zählen für den Pausen-Hinweis, ab [`PAUSE_FROM`] greift er.
const RECENT: usize = 12;
const PAUSE_FROM: usize = 10;

/// Hinweise während des Lernens, höchstens einer je Bewertung.
/// - Ehrlichkeit: lange gezögert und dann „Gut“ oder „Einfach“; einmal je Sitzung, alle 10 Minuten.
/// - Pause: Fehlerquote und Denkzeit steigen gemeinsam; alle 20 Minuten.
#[derive(Debug, Default)]
pub struct StudyHints {
    /// Note und Denkzeit (`None`: getippt).
    recent: VecDeque<(u8, Option<i64>)>,
    honesty_shown: bool,
    last_honesty: Option<i64>,
    last_pause: Option<i64>,
}

impl StudyHints {
    /// Nach jeder Bewertung; `median` ist [`State::think_median`] davor.
    pub fn on_review(&mut self, grade: u8, m: &ReviewMeasure, median: i64, now: Timestamp) -> Option<String> {
        let now = now.millis();
        if m.pos == 0 {
            self.recent.clear();
            self.honesty_shown = false;
        }
        self.recent.push_back((grade, (!m.typed).then(|| m.think())));
        if self.recent.len() > RECENT {
            self.recent.pop_front();
        }
        self.honesty(grade, m, median, now).or_else(|| self.pause(now))
    }

    fn honesty(&mut self, grade: u8, m: &ReviewMeasure, median: i64, now: i64) -> Option<String> {
        let slow = m.think() > if median > 0 { (median * 4).max(25_000) } else { 45_000 };
        let hesitated = slow && !m.typed && !m.distracted && m.exp.is_empty();
        if !hesitated || grade < 3 || self.honesty_shown || !due(self.last_honesty, now, 10 * MINUTE) {
            return None;
        }
        self.honesty_shown = true;
        self.last_honesty = Some(now);
        let secs = (m.think() as f64 / 1000.0).round();
        let name = if grade >= 4 { "Einfach" } else { "Gut" };
        Some(format!("{secs} s bis zum Aufdecken und dann „{name}“? Ehrlich bewerten hilft dem Planer."))
    }

    fn pause(&mut self, now: i64) -> Option<String> {
        if self.recent.len() < PAUSE_FROM || !due(self.last_pause, now, 20 * MINUTE) {
            return None;
        }
        let half = self.recent.len() / 2;
        let part = |skip: usize, take: usize| {
            let rows = || self.recent.iter().skip(skip).take(take);
            let wrong = rows().filter(|r| r.0 == 1).count() as f64 / take as f64;
            let times: Vec<i64> = rows().filter_map(|r| r.1).collect();
            let think = (times.len() >= 3).then(|| times.iter().sum::<i64>() as f64 / times.len() as f64);
            (wrong, think)
        };
        let (wrong_before, think_before) = part(0, half);
        let (wrong, think) = part(half, self.recent.len() - half);
        let slower = think? > think_before.filter(|t| *t > 0.0)? * 1.3;
        if wrong < 0.4 || wrong <= wrong_before + 0.15 || !slower {
            return None;
        }
        self.last_pause = Some(now);
        Some("Fehler und Denkzeit steigen — 5 Minuten Pause bringen hier mehr als Weitermachen.".into())
    }
}

fn due(last: Option<i64>, now: i64, gap: i64) -> bool {
    last.is_none_or(|t| now - t > gap)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn think(ms: i64, pos: u32) -> ReviewMeasure {
        ReviewMeasure { think_ms: ms as f64, pos, ..Default::default() }
    }

    #[test]
    fn ehrlichkeit_einmal_je_sitzung() {
        let mut h = StudyHints::default();
        let at = |min: i64| Timestamp(min * MINUTE);
        assert_eq!(h.on_review(3, &think(30_000, 0), 0, at(0)), None);
        let text = h.on_review(3, &think(46_400, 1), 0, at(1)).unwrap();
        assert_eq!(text, "46 s bis zum Aufdecken und dann „Gut“? Ehrlich bewerten hilft dem Planer.");
        assert_eq!(h.on_review(4, &think(90_000, 2), 0, at(30)), None);
        // Neue Sitzung; eigener Median senkt die Schwelle, nie unter 25 s.
        assert_eq!(h.on_review(4, &think(25_000, 0), 5_000, at(31)), None);
        assert!(h.on_review(4, &think(25_001, 1), 5_000, at(32)).unwrap().contains("„Einfach“"));
        // Getippt, abgelenkt, mit Lernhilfe oder „Schwer“: kein Zögern.
        let mut h = StudyHints::default();
        let slow = think(90_000, 0);
        assert_eq!(h.on_review(3, &ReviewMeasure { typed: true, ..slow.clone() }, 0, at(0)), None);
        assert_eq!(h.on_review(3, &ReviewMeasure { distracted: true, ..slow.clone() }, 0, at(0)), None);
        assert_eq!(h.on_review(3, &ReviewMeasure { exp: vec!["feynman".into()], ..slow.clone() }, 0, at(0)), None);
        assert_eq!(h.on_review(2, &slow, 0, at(0)), None);
    }

    #[test]
    fn pause_bei_mehr_fehlern_und_mehr_denkzeit() {
        let mut h = StudyHints::default();
        let mut hints = Vec::new();
        for pos in 0..12u32 {
            let (grade, ms) = if pos < 5 { (3, 4_000) } else { (1, 9_000) };
            hints.extend(h.on_review(grade, &think(ms, pos), 0, Timestamp(i64::from(pos) * MINUTE)));
        }
        assert_eq!(hints.len(), 1);
        assert!(hints[0].contains("5 Minuten Pause"));
    }

    #[test]
    fn selbsteinschaetzung_aus_der_denkzeit() {
        let c = |ms, median| think(ms, 0).confidence(median);
        assert_eq!([c(6_000, 10_000), c(10_000, 10_000)], [Some("sure"), None]);
        assert_eq!([c(14_000, 10_000), c(25_000, 10_000), c(9_000, 0)], [Some("unsure"), Some("guess"), None]);
        assert_eq!(ReviewMeasure { typed: true, ..think(1_000, 0) }.confidence(10_000), None);
    }
}

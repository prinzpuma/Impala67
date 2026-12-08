//! Hinweise während des Lernens (web/lernmuster.js, Teil 4 und 5):
//! - Ehrlichkeit: lange gezögert (nicht getippt, nicht abgelenkt, ohne Hilfen, nicht als unsicher
//!   markiert, deutlich über der eigenen Median-Denkzeit) und dann „Gut“/„Einfach“ → höchstens einmal
//!   je Sitzung und alle 10 Minuten.
//! - Pause: in den letzten Karten steigen Fehlerquote und Denkzeit gemeinsam → höchstens alle 20 Minuten.

use std::collections::VecDeque;

const RECENT: usize = 12;
const HINT_GAP_MS: i64 = 10 * 60_000;
const PAUSE_GAP_MS: i64 = 20 * 60_000;

/// Eine Bewertung, wie sie für die Hinweise zählt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReviewSignal {
    /// 1 = Nochmal … 4 = Einfach.
    pub grade: u8,
    /// Denkzeit bis zum Aufdecken.
    pub think_ms: i64,
    /// Wievielte Karte der Sitzung (0 = neue Sitzung).
    pub pos: u32,
    /// Erklärung getippt/diktiert: Die Uhr maß Schreibarbeit, keine Denkpause.
    pub typed: bool,
    /// App während der Karte verlassen.
    pub distracted: bool,
    /// Lernhilfen (Experimente) auf dieser Karte benutzt.
    pub helpers: bool,
    /// Selbst als „unsicher“ oder „geraten“ markiert.
    pub unsure: bool,
}

/// Zustand über eine Lernsitzung hinweg (je Lernansicht eine Instanz).
#[derive(Debug, Default)]
pub struct StudyHints {
    /// Note und (nicht getippte) Denkzeit der letzten Karten.
    recent: VecDeque<(u8, Option<i64>)>,
    last_hint: Option<i64>,
    last_pause: Option<i64>,
    hint_shown: bool,
}

impl StudyHints {
    pub fn new() -> Self {
        Self::default()
    }

    /// Nach jeder Bewertung; liefert höchstens einen Hinweistext. `median_think_ms` ist die eigene
    /// Median-Denkzeit (`Model::think_median`, 0 = noch unbekannt).
    pub fn on_review(&mut self, r: &ReviewSignal, median_think_ms: i64, now_ms: i64) -> Option<String> {
        if r.pos == 0 {
            self.recent.clear();
            self.hint_shown = false;
        }
        self.recent.push_back((r.grade, (!r.typed).then_some(r.think_ms)));
        if self.recent.len() > RECENT {
            self.recent.pop_front();
        }
        let hesitated = !r.typed && !r.distracted && !r.helpers && !r.unsure;
        let slow = if median_think_ms > 0 { r.think_ms > 25_000.max(median_think_ms * 4) } else { r.think_ms > 45_000 };
        let since = |t: Option<i64>, gap: i64| t.is_none_or(|t| now_ms - t > gap);
        if hesitated && slow && r.grade >= 3 && !self.hint_shown && since(self.last_hint, HINT_GAP_MS) {
            self.hint_shown = true;
            self.last_hint = Some(now_ms);
            let secs = (r.think_ms as f64 / 1000.0).round() as i64;
            let name = if r.grade >= 4 { "Einfach" } else { "Gut" };
            return Some(format!("{secs} s bis zum Aufdecken und dann „{name}“? Ehrlich bewerten hilft dem Planer."));
        }
        if self.recent.len() >= 10 && since(self.last_pause, PAUSE_GAP_MS) {
            let (a, b) = self.recent.as_slices();
            let all: Vec<_> = a.iter().chain(b).copied().collect();
            let (first, second) = all.split_at(all.len() / 2);
            let (ta, tb) = (think(first), think(second));
            if err_rate(second) >= 0.4
                && err_rate(second) > err_rate(first) + 0.15
                && ta > 0.0
                && tb > 0.0
                && tb > ta * 1.3
            {
                self.last_pause = Some(now_ms);
                return Some(
                    "Fehler und Denkzeit steigen — 5 Minuten Pause bringen hier mehr als Weitermachen.".into(),
                );
            }
        }
        None
    }
}

fn err_rate(l: &[(u8, Option<i64>)]) -> f64 {
    l.iter().filter(|(g, _)| *g == 1).count() as f64 / l.len().max(1) as f64
}

/// Mittlere Denkzeit, wenn mindestens drei Karten eine haben; sonst 0.
fn think(l: &[(u8, Option<i64>)]) -> f64 {
    let v: Vec<i64> = l.iter().filter_map(|(_, t)| *t).collect();
    if v.len() >= 3 { v.iter().sum::<i64>() as f64 / v.len() as f64 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sig(grade: u8, think_ms: i64, pos: u32) -> ReviewSignal {
        ReviewSignal { grade, think_ms, pos, ..Default::default() }
    }

    #[test]
    fn ehrlichkeit_einmal_je_sitzung() {
        let mut h = StudyHints::new();
        assert_eq!(
            h.on_review(&sig(3, 50_000, 0), 0, 1_000_000).as_deref(),
            Some("50 s bis zum Aufdecken und dann „Gut“? Ehrlich bewerten hilft dem Planer.")
        );
        // Gleiche Sitzung: nicht noch einmal.
        assert_eq!(h.on_review(&sig(4, 90_000, 1), 0, 2_000_000), None);
        // Neue Sitzung, aber noch keine 10 Minuten vergangen.
        assert_eq!(h.on_review(&sig(4, 90_000, 0), 0, 1_300_000), None);
        assert!(h.on_review(&sig(4, 90_000, 0), 0, 1_700_000).unwrap().contains("„Einfach“"));
        // Eigener Median hebt die Schwelle; getippt, unsicher oder „Nochmal“ zählen nicht.
        let mut h = StudyHints::new();
        assert_eq!(h.on_review(&sig(3, 50_000, 0), 20_000, 0), None);
        assert_eq!(h.on_review(&ReviewSignal { typed: true, ..sig(3, 90_000, 0) }, 0, 0), None);
        assert_eq!(h.on_review(&ReviewSignal { unsure: true, ..sig(3, 90_000, 0) }, 0, 0), None);
        assert_eq!(h.on_review(&sig(1, 90_000, 0), 0, 0), None);
    }

    #[test]
    fn pause_wenn_fehler_und_denkzeit_steigen() {
        let mut h = StudyHints::new();
        let mut out = None;
        for i in 0..10u32 {
            let (g, t) = if i < 5 { (3, 5_000) } else { (1, 9_000) };
            out = h.on_review(&sig(g, t, i), 0, 0);
        }
        assert_eq!(
            out.as_deref(),
            Some("Fehler und Denkzeit steigen — 5 Minuten Pause bringen hier mehr als Weitermachen.")
        );
        assert_eq!(h.on_review(&sig(1, 9_000, 10), 0, 60_000), None);
    }
}

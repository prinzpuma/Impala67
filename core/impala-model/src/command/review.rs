//! Karte bewerten und Bewertung zurücknehmen wie `rateAndReviewCard` (`web/app-dialogs.js`) und
//! `undoStack` (`web/extras.js`): ein `cardReview` mit dem neuen Lernstand bzw. ein `cardReviewUndo`.

use impala_sort::SortExt;
use impala_srs::{Answer, Fuzz, Plan, Rating, SETTINGS_KEY, Srs, Timestamp, Weights};
use serde_json::{Value, json};

use super::{Command, Out, Rule};
use crate::types::{Card, Review, State};

/// Lernstand einer Karte; fehlt `due` oder ist er unlesbar (Altdaten), gilt sie ab `now` als fällig.
pub fn card_srs(card: &Card, now: Timestamp) -> Result<Srs, Rule> {
    let mut v = card.srs().cloned().unwrap_or(Value::Null);
    let Value::Object(o) = &mut v else { return Ok(Srs::new(now)) };
    if !o.get("due").and_then(Value::as_str).is_some_and(|d| Timestamp::parse_iso(d).is_some()) {
        o.insert("due".into(), Value::String(now.to_iso()));
    }
    serde_json::from_value(v).map_err(|e| Rule::Invalid(format!("Lernstand unlesbar: {e}")))
}

/// Lernstand vor einer Bewertung, wie gespeichert (für „Rückgängig“); ohne gespeicherten der
/// berechnete aus [`card_srs`].
pub fn stored_srs(card: &Card, now: Timestamp) -> Result<Value, Rule> {
    match card.srs().filter(|v| !v.is_null()) {
        Some(v) => Ok(v.clone()),
        None => serde_json::to_value(card_srs(card, now)?).map_err(|e| Rule::Invalid(e.to_string())),
    }
}

impl State {
    /// Zeitpunkt der letzten Bewertung einer Karte und wie viele Tage sie bis `now` her ist.
    pub(crate) fn last_review(&self, card_id: &str, now: Timestamp) -> (Option<&str>, Option<f64>) {
        let of_card = |r: &&Review| r.card_id.as_deref() == Some(card_id) && r.grade.is_some_and(|g| g > 0.0);
        let last = self.reviews.iter().filter(of_card).map(Review::t).max();
        (last, last.and_then(Timestamp::parse_iso).map(|t| now.days_since(t).max(0.0)))
    }

    /// Lernplan mit den synchronisierten persönlichen Gewichten (sonst Standard).
    pub fn plan(&self) -> Plan {
        Plan::from_settings(self.settings.extra.get(SETTINGS_KEY))
    }

    /// Intervall-Texte der vier Antwort-Knöpfe (Nochmal, Schwer, Gut, Einfach).
    pub fn review_preview(&self, card_id: &str, now: Timestamp) -> Result<[String; 4], Rule> {
        let card = self.cards.get(card_id).ok_or_else(|| Rule::not_found("card", card_id))?;
        let srs = card_srs(card, now)?;
        Ok(srs.preview(&self.plan(), || self.history(card_id, srs.reps), now))
    }

    /// Antworten einer Karte ab ihrer ersten Bewertung. Leer, wenn das Protokoll weniger als die
    /// `reps` gezählten Bewertungen kennt (importierte oder sehr alte Karten).
    fn history(&self, card_id: &str, reps: u32) -> Vec<Answer> {
        let of_card = self.reviews.iter().filter(|r| r.card_id.as_deref() == Some(card_id));
        let mut all: Vec<(Answer, bool)> = of_card.filter_map(answer).collect();
        all.sort_small_by_key(|(a, _)| a.at);
        // Rückwärts, weil „Zurücksetzen“ neu beginnt. Zwei Geräte ohne Netz können dieselbe neue
        // Karte beide zum ersten Mal bewertet haben, dann zählt der frühere Anfang.
        let complete = |&i: &usize| all[i].1 && all.len() - i >= reps as usize;
        match (0..all.len()).rev().find(complete) {
            Some(start) => all[start..].iter().map(|(a, _)| *a).collect(),
            None => Vec::new(),
        }
    }

    /// Persönliche Gewichte neu rechnen, wenn seit dem letzten Mal genug Bewertungen dazukamen:
    /// `settingsSet` für alle Geräte. Etwa 0,1 s bei 10.000 Bewertungen, also nicht beim Tippen
    /// oder Bewerten aufrufen; nicht fällig kostet nichts.
    pub fn adapt_plan(&self) -> Option<Out> {
        let old = self.settings.extra.get(SETTINGS_KEY).and_then(Weights::from_value);
        let reviews = self.reviews.len();
        if old.is_some_and(|o| reviews < o.reviews + (o.reviews / 5).max(100)) {
            return None;
        }
        let mut cards: std::collections::BTreeMap<&str, Vec<(Answer, bool)>> = Default::default();
        for r in self.reviews.iter() {
            if let (Some(id), Some(a)) = (r.card_id.as_deref(), answer(r)) {
                cards.entry(id).or_default().push(a);
            }
        }
        let mut histories: Vec<Vec<Answer>> = Vec::with_capacity(cards.len());
        for mut all in cards.into_values() {
            all.sort_small_by_key(|(a, _)| a.at);
            // Verlauf ohne bekannten Anfang sagt nichts über die ersten Abstände.
            let known = all.iter().position(|(_, first)| *first).unwrap_or(all.len());
            for (i, (a, first)) in all[known..].iter().enumerate() {
                match histories.last_mut() {
                    Some(h) if i > 0 && !first => h.push(*a),
                    _ => histories.push(vec![*a]),
                }
            }
        }
        let weights = Weights { w: impala_srs::fit(&histories)?, reviews };
        Some(("settingsSet", json!({ SETTINGS_KEY: weights.to_value() })))
    }
}

/// Antwort aus einem Protokoll-Eintrag und ob sie die erste der Karte war.
fn answer(r: &Review) -> Option<(Answer, bool)> {
    let grade = r.grade.filter(|g| *g > 0.0)?;
    let at = Timestamp::parse_iso(r.t())?;
    Some((Answer { at, rating: Rating::from_grade(grade) }, r.first == Some(true)))
}

#[derive(Debug, Clone, PartialEq)]
pub enum ReviewCommand {
    /// Bewerten: `grade` 1 = Nochmal … 4 = Einfach, `fuzz` gleichverteilt in [0, 1) für die
    /// Intervall-Streuung, `review_id` kennzeichnet den Eintrag im Protokoll.
    Rate { id: String, grade: u8, now: Timestamp, fuzz: f64, review_id: String },
    /// Bewertung `review_id` zurücknehmen: alter Lernstand `srs`; war die Karte vorher nicht
    /// ausgesetzt, hebt das ein Aussetzen durch Leech wieder auf.
    Undo { id: String, review_id: String, srs: Value, was_suspended: bool },
}

impl Command for ReviewCommand {
    fn event(&self, state: &State) -> Result<Option<Out>, Rule> {
        match self {
            ReviewCommand::Rate { id, grade, now, fuzz, review_id } => {
                if !(1..=4).contains(grade) {
                    return Err(Rule::Invalid(format!("Bewertung {grade} ist nicht 1…4")));
                }
                let card = state.cards.get(id).ok_or_else(|| Rule::not_found("card", id))?;
                let before = card_srs(card, *now)?;
                let history = || state.history(id, before.reps);
                let rating = Rating::from_grade(f64::from(*grade));
                let srs = before.rate(&state.plan(), history, rating, *now, Fuzz::Sample(*fuzz));
                let stage = card.srs_state();
                let subject = state.card_subject(card);
                let (previous, interval_days) = state.last_review(id, *now);
                let payload = json!({
                    "id": id,
                    "srs": serde_json::to_value(&srs).map_err(|e| Rule::Invalid(e.to_string()))?,
                    "grade": grade,
                    "reviewId": review_id,
                    "deck": card.deck_name(),
                    "first": !matches!(stage, Some("learning" | "review" | "relearning")),
                    "learning": matches!(stage, Some("learning" | "relearning")),
                    "subject": subject.name,
                    "subjectSource": subject.source.as_str(),
                    "dueAt": card.srs_due(),
                    "previousReviewAt": previous,
                    "intervalDays": interval_days,
                });
                Ok(Some(("cardReview", payload)))
            }
            ReviewCommand::Undo { id, review_id, srs, was_suspended } => {
                if !state.cards.contains_key(id) {
                    return Err(Rule::not_found("card", id));
                }
                let payload = json!({ "id": id, "reviewId": review_id, "srs": srs, "unsuspend": !was_suspended });
                Ok(Some(("cardReviewUndo", payload)))
            }
        }
    }
}

/// Eintrag des Rückgängig-Stapels (gerätelokal gespeichert, wie `undoStack` in `web/extras.js`):
/// Stand einer Karte vor einer Bewertung.
#[derive(Debug, Clone, PartialEq)]
pub struct ReviewUndo {
    pub id: String,
    pub review_id: String,
    /// Lernstand vor der Bewertung, wie gespeichert ([`stored_srs`]).
    pub srs: Value,
    pub was_suspended: bool,
}

impl ReviewUndo {
    pub fn to_value(&self) -> Value {
        json!({ "id": self.id, "reviewId": self.review_id, "srs": self.srs, "wasSuspended": self.was_suspended })
    }

    /// `None` für einen unvollständigen Eintrag.
    pub fn from_value(v: &Value) -> Option<ReviewUndo> {
        Some(ReviewUndo {
            id: v.get("id")?.as_str()?.to_owned(),
            review_id: v.get("reviewId")?.as_str()?.to_owned(),
            srs: v.get("srs")?.clone(),
            was_suspended: v.get("wasSuspended").and_then(Value::as_bool).unwrap_or(false),
        })
    }

    /// Der Befehl, der diese Bewertung zurücknimmt.
    pub fn command(self) -> ReviewCommand {
        ReviewCommand::Undo { id: self.id, review_id: self.review_id, srs: self.srs, was_suspended: self.was_suspended }
    }
}

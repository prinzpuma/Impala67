//! Karte bewerten und Bewertung zurücknehmen wie `rateAndReviewCard` (`web/app-dialogs.js`) und
//! `undoStack` (`web/extras.js`): ein `cardReview` mit dem neuen Lernstand bzw. ein `cardReviewUndo`.

use impala_srs::{Fuzz, Rating, Srs, Timestamp};
use serde_json::{Value, json};

use super::{Command, Out, Rule};
use crate::types::{Card, State};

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
                let srs = card_srs(card, *now)?.rate(Rating::from_grade(f64::from(*grade)), *now, Fuzz::Sample(*fuzz));
                let stage = card.srs_state();
                let previous = state
                    .reviews
                    .iter()
                    .filter(|r| r.card_id.as_deref() == Some(id.as_str()) && r.grade.is_some_and(|g| g > 0.0))
                    .max_by(|a, b| a.t().cmp(b.t()))
                    .map(|r| r.t().to_owned());
                let interval_days =
                    previous.as_deref().and_then(Timestamp::parse_iso).map(|t| now.days_since(t).max(0.0));
                let payload = json!({
                    "id": id,
                    "srs": serde_json::to_value(&srs).map_err(|e| Rule::Invalid(e.to_string()))?,
                    "grade": grade,
                    "reviewId": review_id,
                    "deck": card.deck_name(),
                    "first": !matches!(stage, Some("learning" | "review" | "relearning")),
                    "learning": matches!(stage, Some("learning" | "relearning")),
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

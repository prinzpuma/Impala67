//! Eine Bewertung protokollieren: Payload für `cardReview` und die Telemetrie `review`
//! (`rateAndReviewCard` in web/app-dialogs.js, `onGrade` in web/telemetrie.js) – gleich für alle
//! Versionen. Beides liest den Stand der Karte VOR der Bewertung.

use impala_srs::Timestamp;
use serde_json::{Value, json};

use crate::State;

/// Stand einer Karte vor der Bewertung.
#[derive(Debug, Clone, PartialEq)]
pub struct ReviewContext {
    pub card_id: String,
    pub deck: String,
    pub subject: String,
    pub subject_source: String,
    /// `srs.state` (`new`, `learning`, `review`, `relearning`), falls vorhanden.
    pub state: Option<String>,
    pub reps: u64,
    pub lapses: u64,
    pub first: bool,
    pub learning: bool,
    pub due_at: Option<String>,
    pub previous_review_at: Option<String>,
    pub interval_days: Option<f64>,
}

/// Was nur die Oberfläche weiß: Zeiten und Umstände der Bewertung (Telemetrie).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReviewTiming {
    /// Denkzeit: Frage → „Antwort zeigen“.
    pub think_ms: i64,
    /// Bewertungszeit: „Antwort zeigen“ → Note.
    pub grade_ms: i64,
    /// Wievielte Karte der Sitzung.
    pub pos: u32,
    /// Ortszeit: Stunde (0–23) und Wochentag (0 = Sonntag).
    pub hour: u8,
    pub dow: u8,
    /// Selbsteinschätzung (`sure`, `unsure`, `guess`).
    pub confidence: Option<String>,
    /// Erklärung getippt/diktiert: Die Uhr maß Schreibarbeit.
    pub typed: bool,
    /// App während der Karte verlassen.
    pub distracted: bool,
    /// Lern-Timer lief.
    pub timer: bool,
    /// Auf der Karte benutzte Experimente (`TELE.mark`).
    pub exp: Vec<String>,
}

/// AFK-Schutz: mehr als 5 Minuten sind keine Lernzeit.
fn clamp(ms: i64) -> i64 {
    ms.clamp(0, 300_000)
}

/// Selbsteinschätzung aus der Denkzeit gegen den eigenen Median (`autoConfidence`); keine bei zu
/// wenig Daten oder wenn Tippen bzw. ein App-Wechsel die Zeit verfälscht.
pub fn auto_confidence(think_ms: i64, median: i64, typed: bool, distracted: bool) -> Option<&'static str> {
    if median <= 0 || think_ms <= 0 || typed || distracted {
        return None;
    }
    let (t, m) = (think_ms as f64, median as f64);
    if t <= m * 0.6 {
        Some("sure")
    } else if t >= m * 2.5 {
        Some("guess")
    } else if t >= m * 1.4 {
        Some("unsure")
    } else {
        None
    }
}

impl State {
    /// Stand der Karte vor der Bewertung; `None` = unbekannte Karte.
    pub fn review_context(&self, card_id: &str, now: Timestamp) -> Option<ReviewContext> {
        let card = self.cards.get(card_id)?;
        let srs = card.srs().filter(|v| v.is_object());
        let state = srs.and_then(|s| s.get("state")).and_then(Value::as_str).map(str::to_owned);
        let count = |k: &str| srs.and_then(|s| s.get(k)).and_then(Value::as_f64).map_or(0, |n| n.max(0.0) as u64);
        let page_id = card.extra.get("pageId").and_then(Value::as_str);
        let subject = self.card_subject(card.deck.as_deref().unwrap_or(""), page_id);
        let previous = self
            .reviews
            .iter()
            .filter(|r| r.card_id.as_deref() == Some(card_id) && r.grade.is_some_and(|g| g > 0.0))
            .max_by(|a, b| a.t().cmp(b.t()))
            .map(|r| r.t().to_owned());
        let interval_days = previous.as_deref().and_then(Timestamp::parse_iso).map(|t| now.days_since(t).max(0.0));
        Some(ReviewContext {
            card_id: card_id.to_owned(),
            deck: card.deck_name().to_owned(),
            subject: subject.name.to_owned(),
            subject_source: subject.source.as_str().to_owned(),
            first: state.as_deref().is_none_or(|s| s == "new"),
            learning: matches!(state.as_deref(), Some("learning" | "relearning")),
            state,
            reps: count("reps"),
            lapses: count("lapses"),
            due_at: card.srs_due().map(str::to_owned),
            previous_review_at: previous,
            interval_days,
        })
    }
}

impl ReviewContext {
    /// Payload des `cardReview`-Events mit dem neuen Lernstand `srs`.
    pub fn card_review(&self, srs: Value, grade: u8, review_id: &str) -> Value {
        json!({
            "id": self.card_id,
            "srs": srs,
            "grade": grade,
            "reviewId": review_id,
            "deck": self.deck,
            "first": self.first,
            "learning": self.learning,
            "subject": self.subject,
            "subjectSource": self.subject_source,
            "dueAt": self.due_at,
            "previousReviewAt": self.previous_review_at,
            "intervalDays": self.interval_days,
        })
    }

    /// Daten der Telemetrie `review`; `median` = eigener Denkzeit-Median (`State::think_median`).
    pub fn tele_data(&self, grade: u8, review_id: &str, t: &ReviewTiming, median: i64) -> Value {
        let think_ms = clamp(t.think_ms);
        let auto = match t.confidence {
            Some(_) => None,
            None => auto_confidence(think_ms, median, t.typed, t.distracted),
        };
        json!({
            "reviewId": review_id,
            "cardId": self.card_id,
            "subject": self.subject,
            "subjectSource": self.subject_source,
            "deck": self.deck,
            "grade": grade,
            "state": self.state,
            "reps": self.reps,
            "lapses": self.lapses,
            "first": self.first,
            "learning": self.learning,
            "dueAt": self.due_at,
            "previousReviewAt": self.previous_review_at,
            "intervalDays": self.interval_days,
            "thinkMs": think_ms,
            "gradeMs": clamp(t.grade_ms),
            "pos": t.pos,
            "hour": t.hour,
            "dow": t.dow,
            "confidence": t.confidence,
            "confidenceAuto": auto,
            "typed": t.typed,
            "distracted": t.distracted,
            "timer": t.timer,
            "exp": if t.exp.is_empty() { Value::Null } else { json!(t.exp) },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;

    fn state_with(card: Value, reviews: Value) -> Model {
        let mut m = Model::new();
        let mut events = vec![("cardCreate", card)];
        events.extend(reviews.as_array().into_iter().flatten().map(|r| ("cardReview", r.clone())));
        for (i, (kind, payload)) in events.into_iter().enumerate() {
            let t = format!("2026-01-0{}T00:00:00.000Z", i + 1);
            m.apply_local(Model::local_event(kind, payload, &format!("e{i}"), &t));
        }
        m
    }

    #[test]
    fn auto_confidence_follows_median() {
        assert_eq!(auto_confidence(500, 0, false, false), None);
        assert_eq!(auto_confidence(500, 1000, false, false), Some("sure"));
        assert_eq!(auto_confidence(1000, 1000, false, false), None);
        assert_eq!(auto_confidence(1500, 1000, false, false), Some("unsure"));
        assert_eq!(auto_confidence(2500, 1000, false, false), Some("guess"));
        assert_eq!(auto_confidence(2500, 1000, true, false), None);
        assert_eq!(auto_confidence(2500, 1000, false, true), None);
    }

    #[test]
    fn context_reads_state_before_review() {
        let m = state_with(
            json!({"id": "c1", "deck": "Mathe::Analysis", "front": "a", "back": "b",
                   "srs": {"state": "review", "reps": 3, "lapses": 1, "due": "2026-01-02T00:00:00.000Z"}}),
            json!([{"id": "c1", "grade": 3, "reviewId": "r1",
                    "srs": {"state": "review", "reps": 3, "lapses": 1, "due": "2026-01-02T00:00:00.000Z"}}]),
        );
        let now = Timestamp::parse_iso("2026-01-03T00:00:00.000Z").unwrap();
        let ctx = m.state().review_context("c1", now).unwrap();
        assert_eq!(ctx.deck, "Mathe::Analysis");
        assert_eq!(ctx.state.as_deref(), Some("review"));
        assert_eq!((ctx.reps, ctx.lapses, ctx.first, ctx.learning), (3, 1, false, false));
        assert_eq!(ctx.due_at.as_deref(), Some("2026-01-02T00:00:00.000Z"));
        assert_eq!(ctx.previous_review_at.as_deref(), Some("2026-01-02T00:00:00.000Z"));
        assert_eq!(ctx.interval_days, Some(1.0));
        assert!(m.state().review_context("fehlt", now).is_none());

        let t = ReviewTiming { think_ms: 900_000, grade_ms: -5, pos: 2, hour: 9, dow: 1, ..Default::default() };
        let d = ctx.tele_data(4, "r2", &t, 0);
        assert_eq!(d["thinkMs"], 300_000);
        assert_eq!(d["gradeMs"], 0);
        assert_eq!(d["exp"], Value::Null);
        assert_eq!(d["confidenceAuto"], Value::Null);
        let p = ctx.card_review(json!({}), 4, "r2");
        assert_eq!(p["reviewId"], "r2");
        assert_eq!(p["subject"], ctx.subject.as_str());
    }

    #[test]
    fn new_card_without_srs_is_first() {
        let m = state_with(json!({"id": "c2", "front": "x", "back": "y"}), json!([]));
        let ctx = m.state().review_context("c2", Timestamp::from_millis(0)).unwrap();
        assert!(ctx.first && !ctx.learning);
        assert_eq!(ctx.deck, "Standard");
        assert_eq!(ctx.previous_review_at, None);
    }
}

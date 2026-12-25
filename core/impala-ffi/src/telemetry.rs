//! Bewerten samt Messwerten und Lern-Telemetrie (`teleEvent`, wie `TELE.log` der PWA): nur lokal
//! ausgewertet, z. B. für die Lernstatistik. Der Inhalt (`data`) ist je Art frei; die ID vergibt der Kern.

use std::sync::PoisonError;

use impala_model::command::Telemetry;
use impala_model::study_log::ReviewMeasure;
use serde_json::Value;

use crate::cards::wall_now;
use crate::{CoreError, ImpalaCore, invalid};

/// Was die App zu einer Bewertung misst.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct CardMeasure {
    /// Frage bis „Antwort zeigen“ in Millisekunden.
    pub think_ms: i64,
    /// „Antwort zeigen“ bis zur Note in Millisekunden.
    pub grade_ms: i64,
    /// Wievielte Karte der Sitzung, ab 0 (Rückgängig zählt zurück).
    pub pos: u32,
    /// Erklärung getippt oder diktiert.
    pub typed: bool,
    /// App während der Karte verlassen.
    pub distracted: bool,
    /// Auf der Karte benutzte Lernhilfen, z. B. `feynman`.
    pub exp: Vec<String>,
}

impl From<CardMeasure> for ReviewMeasure {
    fn from(m: CardMeasure) -> Self {
        ReviewMeasure {
            think_ms: m.think_ms as f64,
            grade_ms: m.grade_ms as f64,
            pos: m.pos,
            typed: m.typed,
            distracted: m.distracted,
            timer: false,
            exp: m.exp,
        }
    }
}

#[uniffi::export]
impl ImpalaCore {
    /// Karte bewerten (`grade` 1 = Nochmal … 4 = Einfach): neuer Lernstand als `cardReview`, dazu mit
    /// `record` (Einstellung „Lernanalyse aufzeichnen“) die Messwerte. Liefert höchstens einen Hinweis
    /// zum Anzeigen (ehrlich bewerten, Pause machen).
    pub fn review_card(
        &self,
        card_id: String,
        grade: u8,
        measure: CardMeasure,
        record: bool,
        utc_offset_minutes: i32,
    ) -> Result<Option<String>, CoreError> {
        let (now, measure) = (wall_now(), ReviewMeasure::from(measure));
        let review_id = uuid::Uuid::new_v4().to_string();
        let mut inner = self.lock();
        let state = inner.model.state();
        let median = state.think_median();
        let zone = i64::from(utc_offset_minutes);
        let data = record.then(|| state.review_log(&card_id, grade, &review_id, &measure, now, &zone)).flatten();
        inner.rate_card(&card_id, grade, now, &review_id)?;
        if let Some(data) = data {
            // Nur Auswertung: Ein Fehler hier darf die Bewertung nicht als gescheitert melden.
            let _ = inner.run_command(Telemetry { id: uuid::Uuid::new_v4().to_string(), kind: "review".into(), data });
        }
        let mut hints = self.study_hints.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(hints.on_review(grade, &measure, median, now))
    }

    /// Telemetrie-Eintrag der Art `kind` (z. B. `expEvent`); `data_json` ist ein JSON-Objekt.
    pub fn log_telemetry(&self, kind: String, data_json: String) -> Result<(), CoreError> {
        let data: Value = serde_json::from_str(&data_json).map_err(|e| invalid(format!("Telemetrie: {e}")))?;
        let Value::Object(data) = data else {
            return Err(invalid("Telemetrie: data muss ein Objekt sein"));
        };
        self.lock().run_command(Telemetry { id: uuid::Uuid::new_v4().to_string(), kind, data })
    }
}

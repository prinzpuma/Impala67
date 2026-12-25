//! KI-Aufgaben rund ums Kartenlernen (`impala_ai::lernen`): Feynman-Prüfung, Karte aus einer Notiz und
//! JSON aus KI-Antworten; dazu Bewerten, Messwerte und Hinweise (`impala_model::study_log`).

use impala_ai::lernen::{self, Prompt};
use impala_model::command::{Command, ReviewCommand};
use impala_model::study_log::{self, ReviewMeasure};
use impala_srs::Timestamp;
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

use crate::js::{from_js, to_js};
use crate::model::ModelCore;

fn prompt_js(p: &Prompt) -> JsValue {
    to_js(&json!({ "system": p.system, "prompt": p.prompt }))
}

/// Erstes JSON-Objekt einer KI-Antwort, `null`, wenn keins lesbar ist.
#[wasm_bindgen(js_name = aiJson)]
pub fn ai_json(raw: &str) -> JsValue {
    impala_shared::json_object(raw).map_or(JsValue::NULL, |v| to_js(&v))
}

/// Rolle für kurze Lern-Aufgaben (Systemprompt).
#[wasm_bindgen(js_name = aiCoach)]
pub fn ai_coach() -> String {
    lernen::COACH.into()
}

/// Anfrage der Feynman-Prüfung: `{ system, prompt }`.
#[wasm_bindgen(js_name = feynmanPrompt)]
pub fn feynman_prompt(front: &str, back: &str, explanation: &str) -> JsValue {
    prompt_js(&lernen::feynman_prompt(front, back, explanation))
}

/// Rubrik `{ hit, missing, wrong, comment, grade, suggestion }`, `null` bei unbrauchbarer Antwort.
#[wasm_bindgen(js_name = feynmanVerdict)]
pub fn feynman_verdict(raw: &str) -> JsValue {
    lernen::feynman_verdict(raw).map_or(JsValue::NULL, |v| {
        to_js(&json!({
            "hit": v.hit, "missing": v.missing, "wrong": v.wrong,
            "comment": v.comment, "grade": v.grade, "suggestion": v.suggestion(),
        }))
    })
}

/// Anfrage für eine Karte aus einer Notiz: `{ system, prompt }`.
#[wasm_bindgen(js_name = noteCardPrompt)]
pub fn note_card_prompt(title: &str, content: &str) -> JsValue {
    prompt_js(&lernen::note_card_prompt(title, content))
}

/// Karte aus der KI-Antwort (ohne Antwort: Abruf-Karte zur Seite): `{ front, back, deck }`.
#[wasm_bindgen(js_name = noteCard)]
pub fn note_card(title: &str, raw: Option<String>) -> JsValue {
    let c = lernen::note_card(title, raw.as_deref());
    to_js(&json!({ "front": c.front, "back": c.back, "deck": lernen::PROBLEM_DECK }))
}

fn invalid(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

#[wasm_bindgen]
impl ModelCore {
    /// Inhalt des `cardReview`-Events zu einer Bewertung 1…4; `fuzz` gleichverteilt in [0, 1).
    #[wasm_bindgen(js_name = rateCard)]
    pub fn rate_card(&self, id: &str, grade: u8, review_id: &str, now_ms: f64, fuzz: f64) -> Result<JsValue, JsError> {
        let now = Timestamp::from_millis(now_ms as i64);
        let rate = ReviewCommand::Rate { id: id.into(), grade, now, fuzz, review_id: review_id.into() };
        let event = rate.event(self.m.state()).map_err(|e| invalid(format!("{e:?}")))?;
        Ok(event.map_or(JsValue::NULL, |(_, payload)| to_js(&payload)))
    }

    /// Intervall-Texte der vier Antwort-Knöpfe (Nochmal, Schwer, Gut, Einfach).
    #[wasm_bindgen(js_name = reviewPreview)]
    pub fn review_preview(&self, id: &str, now_ms: f64) -> Result<Vec<String>, JsError> {
        let texts = self.m.state().review_preview(id, Timestamp::from_millis(now_ms as i64));
        Ok(texts.map_err(|e| invalid(format!("{e:?}")))?.to_vec())
    }

    /// Lernplan an neue Bewertungen anpassen: Payload für `settingsSet`, `null` wenn nicht fällig.
    #[wasm_bindgen(js_name = adaptPlan)]
    pub fn adapt_plan(&self) -> JsValue {
        self.m.state().adapt_plan().map_or(JsValue::NULL, |(_, payload)| to_js(&payload))
    }

    /// Messwerte einer Bewertung für die Telemetrie, gelesen **vor** dem `cardReview`; `null` ohne Karte.
    #[wasm_bindgen(js_name = reviewLog)]
    pub fn review_log(
        &self,
        id: &str,
        grade: u8,
        review_id: &str,
        measure: &JsValue,
        now_ms: f64,
    ) -> Result<JsValue, JsError> {
        let (m, now) = (measure_of(measure)?, Timestamp::from_millis(now_ms as i64));
        let log = self.m.state().review_log(id, grade, review_id, &m, now, &crate::js::browser_zone());
        Ok(log.map_or(JsValue::NULL, |o| to_js(&Value::Object(o))))
    }
}

fn measure_of(v: &JsValue) -> Result<ReviewMeasure, JsError> {
    serde_json::from_value(from_js(v).map_err(invalid)?).map_err(invalid)
}

/// Hinweise während des Lernens (ehrlich bewerten, Pause machen).
#[wasm_bindgen(js_name = StudyHints)]
#[derive(Default)]
pub struct WasmStudyHints(study_log::StudyHints);

#[wasm_bindgen(js_class = StudyHints)]
impl WasmStudyHints {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    /// Nach jeder Bewertung; `median` ist die eigene Denkzeit (`thinkMedian`). Text oder `undefined`.
    #[wasm_bindgen(js_name = onReview)]
    pub fn on_review(
        &mut self,
        grade: u8,
        measure: &JsValue,
        median: f64,
        now_ms: f64,
    ) -> Result<Option<String>, JsError> {
        let now = Timestamp::from_millis(now_ms as i64);
        Ok(self.0.on_review(grade, &measure_of(measure)?, median as i64, now))
    }
}

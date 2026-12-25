//! KI-Aufgaben rund ums Kartenlernen (`impala_ai::lernen`): Feynman-Prüfung, Karte aus einer Notiz und
//! JSON aus KI-Antworten.

use impala_ai::lernen::{self, Prompt};
use serde_json::json;
use wasm_bindgen::prelude::*;

use crate::js::to_js;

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

//! Lückentexte der Karteikarten (`impala-srs`) für die PWA.

use serde_json::Value;
use wasm_bindgen::prelude::*;

use crate::js::to_js;

/// Gefundene Lücken-Nummern aufsteigend ohne Doppelte.
#[wasm_bindgen(js_name = clozeIndexes)]
pub fn cloze_indexes(text: &str) -> Vec<u32> {
    impala_srs::cloze::indexes(text)
}

/// Text mit aufgelösten Lücken (nur Antworten), Leerraum zusammengefasst.
#[wasm_bindgen(js_name = clozePlain)]
pub fn cloze_plain(text: &str) -> String {
    impala_srs::cloze::cloze_plain(text)
}

/// Lernmarken einer Seite: `==Markierungen==` plus Lücken.
#[wasm_bindgen(js_name = clozeMarkCount)]
pub fn cloze_mark_count(content: &str) -> u32 {
    impala_srs::cloze::mark_count(content)
}

/// Vorderseite einer Karte: Lücke `idx` wird verdeckt, andere bleiben unmaskiert.
#[wasm_bindgen(js_name = clozeFront)]
pub fn cloze_front(text: &str, idx: u32) -> String {
    impala_srs::cloze::front(text, idx)
}

/// Rückseite einer Karte: Lücke `idx` wird markiert, andere bleiben unmaskiert.
#[wasm_bindgen(js_name = clozeBack)]
pub fn cloze_back(text: &str, idx: u32) -> String {
    impala_srs::cloze::back(text, idx)
}

/// Markierten Text in `{{cN::…}}` setzen; liefert `{ text, cursor }`.
#[wasm_bindgen(js_name = clozeWrap)]
pub fn cloze_wrap(text: &str, u16_start: u32, u16_end: u32) -> JsValue {
    let wrap = impala_srs::cloze::wrap_cloze(text, u16_start, u16_end);
    to_js(&serde_json::to_value(&wrap).unwrap_or(Value::Null))
}

/// Maskiert alle Lücken mit `＿＿＿` und liefert `{ question, answers }` oder `null`.
#[wasm_bindgen(js_name = clozeRecall)]
pub fn cloze_recall(front: &str) -> JsValue {
    match impala_srs::cloze::cloze_recall(front) {
        Some(recall) => to_js(&serde_json::to_value(&recall).unwrap_or(Value::Null)),
        None => JsValue::NULL,
    }
}

/// Findet alle Zeilen eines Seiteninhalts, die als Lückentext taugen.
#[wasm_bindgen(js_name = clozeSourcesFromContent)]
pub fn cloze_sources_from_content(content: &str) -> Vec<String> {
    impala_srs::cloze::cloze_sources_from_content(content)
}

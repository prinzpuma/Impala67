//! Datenbank-Seiten (`impala_model::db_view`) für die PWA.

use impala_model::db_view::{self, LECTURE_COLUMNS};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

use crate::js::to_js;

/// Anzeige eines Werts: `{ width, readOnly, dateField, text, pills: [{ text, tone }] }`.
#[wasm_bindgen(js_name = dbCell)]
pub fn db_cell(kind: &str, raw: &str) -> JsValue {
    let c = db_view::cell(kind, raw);
    let pills: Vec<Value> = c.pills.iter().map(|(text, tone)| json!({ "text": text, "tone": tone })).collect();
    to_js(&json!({
        "width": c.width.as_str(), "readOnly": c.read_only, "dateField": c.date_field, "text": c.text, "pills": pills,
    }))
}

/// Spalten für „Als Vorlesungsübersicht“: `[{ name, type }]`.
#[wasm_bindgen(js_name = dbLectureSchema)]
pub fn db_lecture_schema() -> JsValue {
    let cols: Vec<Value> = LECTURE_COLUMNS.iter().map(|(n, t)| json!({ "name": n, "type": t })).collect();
    to_js(&Value::Array(cols))
}

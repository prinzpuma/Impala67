//! Startseite der PWA (`web/home-view.js`, `web/home-lernzeit.js`): Lernzeit-Karte, Wendekarte und
//! zuletzt bearbeitete Seiten (`impala-home`).

use impala_home::{recall, study};
use impala_model::learning_time::StudyDay;
use serde::Serialize;
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

use crate::js::{browser_zone, from_js, to_js};
use crate::learning_time::live_session;
use crate::model::ModelCore;

fn out(value: &impl Serialize) -> JsValue {
    to_js(&serde_json::to_value(value).unwrap_or(Value::Null))
}

fn days_of(days: &JsValue) -> Result<Vec<StudyDay>, JsError> {
    let val = from_js(days).map_err(|e| JsError::new(&e))?;
    serde_json::from_value(val).map_err(|e| JsError::new(&e.to_string()))
}

#[wasm_bindgen]
impl ModelCore {
    /// Lernphasen der letzten `count` Tage: `[{ day, minutes, phases: [{ start, end, minutes, subject }] }]`.
    #[wasm_bindgen(js_name = studyDays)]
    pub fn study_days(&self, live: &JsValue, now_ms: f64, count: u32) -> JsValue {
        out(&study::study_days(self.m.state(), live_session(live).as_ref(), now_ms as i64, count, &browser_zone()))
    }

    /// „Weißt du's noch?“: `{ id, question, answer }` oder `null`.
    #[wasm_bindgen(js_name = homeRecall)]
    pub fn home_recall(&self, now_ms: f64) -> JsValue {
        out(&recall::recall(self.m.state(), now_ms as i64, &browser_zone()))
    }

    /// Zuletzt bearbeitete Seiten ohne Konfliktkopien: `[{ id, updated }]`; bei Heften zählen die Striche mit.
    #[wasm_bindgen(js_name = recentPages)]
    pub fn recent_pages(&self, limit: usize) -> JsValue {
        let pages = self.m.recent_pages(limit, |_| true);
        let list: Vec<Value> =
            pages.into_iter().map(|p| json!({ "id": p.id(), "updated": self.m.page_updated(p) })).collect();
        out(&list)
    }
}

/// Auswertung der Tage `from..=to`: `{ total, hours, subjects, headline, facts, hint }`.
#[wasm_bindgen(js_name = studySummary)]
pub fn study_summary(days: &JsValue, from: u32, to: u32, streak: u32) -> Result<JsValue, JsError> {
    Ok(out(&study::summary(&days_of(days)?, from, to, streak)))
}

/// Hügel und Beschriftungen je Tag: `[{ minutes, name, height, tick }]`.
#[wasm_bindgen(js_name = studyLandscape)]
pub fn study_landscape(days: &JsValue) -> Result<JsValue, JsError> {
    Ok(out(&study::landscape(&days_of(days)?)))
}

/// Minuten für `open` Karten; `think_ms`: eigene Denkzeit (Median) oder 0.
#[wasm_bindgen(js_name = cardsMinutes)]
pub fn cards_minutes(open: u32, think_ms: f64) -> u32 {
    impala_home::cards_minutes(open, think_ms as i64)
}

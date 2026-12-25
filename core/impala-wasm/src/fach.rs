//! WASM-Anbindung für `impala-fach`: Fach-Erkennung für Seiten, Stapel und Karten in der PWA.

use impala_home::subjects::{ModelPages, facts};
use serde_json::json;
use wasm_bindgen::prelude::*;

use crate::js::to_js;
use crate::model::ModelCore;

fn subject_js(s: impala_fach::Subject) -> JsValue {
    to_js(&json!({ "name": s.name, "source": s.source.as_str() }))
}

#[wasm_bindgen(js_name = fachKnownSubjects)]
pub fn fach_known_subjects() -> JsValue {
    to_js(&json!(impala_fach::known_subjects()))
}

#[wasm_bindgen(js_name = fachClean)]
pub fn fach_clean(value: &str) -> String {
    impala_fach::clean(value).to_owned()
}

#[wasm_bindgen(js_name = fachResolveSubject)]
pub fn fach_resolve_subject(value: &str) -> Option<String> {
    impala_fach::resolve_subject(value).map(str::to_owned)
}

/// Nummer der Fachfarbe `--fach-N`; 0 = ohne Fach.
#[wasm_bindgen(js_name = fachColor)]
pub fn fach_color(name: &str) -> u8 {
    impala_fach::subject_color(name)
}

#[wasm_bindgen(js_name = fachDeckSubject)]
pub fn fach_deck_subject(deck: &str) -> JsValue {
    subject_js(impala_fach::deck_subject(deck))
}

#[wasm_bindgen]
impl ModelCore {
    #[wasm_bindgen(js_name = pageSubject)]
    pub fn page_subject_js(&self, id: &str, ignore_manual: bool) -> JsValue {
        let state = self.m.state();
        let Some(page) = state.pages.get(id) else {
            return subject_js(impala_fach::Subject {
                name: impala_fach::DEFAULT_SUBJECT,
                source: impala_fach::Source::Fallback,
            });
        };
        let pages = ModelPages(state);
        let mut own = facts(page);
        if ignore_manual {
            own.subject = None;
        }
        subject_js(impala_fach::page_subject(&pages, &own))
    }

    #[wasm_bindgen(js_name = cardSubject)]
    pub fn card_subject_js(&self, deck: &str, page_id: Option<String>) -> JsValue {
        let state = self.m.state();
        let pages = ModelPages(state);
        subject_js(impala_fach::card_subject(&pages, deck, page_id.as_deref()))
    }
}

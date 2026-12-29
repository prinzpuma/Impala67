//! Offene Tabs und Zurück/Vor (`web/tabs.js`) für die PWA als WASM.

use impala_model::tab_nav::{Exists, exists_in};
use serde_json::json;
use wasm_bindgen::prelude::*;

use crate::model::ModelCore;

#[wasm_bindgen]
impl ModelCore {
    /// Eine Aktion auf den Tabs; Ergebnis (JSON) `{ tabs, active, current, back, forward, step }`. `step`: Es kam ein
    /// neuer Schritt in den Verlauf (für den Zurück-Knopf des Browsers). Unbekannte Aktionen lesen nur.
    #[wasm_bindgen(js_name = tabNav)]
    pub fn tab_nav(&mut self, action: &str, target: Option<String>) -> String {
        let state = self.m.state();
        let exists: Exists = &|entry| exists_in(state, entry);
        let nav = &mut self.nav;
        let target = target.unwrap_or_default();
        let mut step = false;
        match action {
            "open" => step = nav.open(&target),
            "openNew" => step = nav.open_new_tab(&target),
            "openTab" => nav.open_tab(&target),
            "home" => nav.go_home(),
            "close" => nav.close(&target),
            "back" => {
                nav.step(false, exists);
            }
            "forward" => {
                nav.step(true, exists);
            }
            // `target`: Startansicht statt des aktiven Tabs.
            "restore" => nav.restore(&state.tabs, state.active_tab_id.as_deref(), &[target], exists),
            "adopt" => nav.adopt(&state.tabs, exists),
            "closeMissing" => nav.close_missing(exists),
            _ => {}
        }
        json!({
            "tabs": nav.tabs(),
            "active": nav.active_tab(),
            "current": nav.current(),
            "back": !nav.steps(false, exists).is_empty(),
            "forward": !nav.steps(true, exists).is_empty(),
            "step": step,
        })
        .to_string()
    }
}

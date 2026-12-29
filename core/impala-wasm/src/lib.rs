//! WASM-Hülle des Kerns für die PWA. Gebaut mit `npm run build:core` nach `core/target/wasm/` nach `web/core/`.

#![allow(clippy::chunks_exact_to_as_chunks)]

mod ai;
mod ai_tools;
mod analysis;
mod card_transfer;
mod clock;
mod db_view;
mod drive;
mod edit_session;
mod fach;
mod graph;
mod heft;
mod home;
mod icon;
mod js;
mod learning_time;
mod lernen;
mod lehrer;
mod markdown;
mod model;
mod scan;
mod search;
mod srs;
mod status;
mod sync;
mod tab_nav;

use impala_sync::{Field, JsLike, Kind};
use js_sys::{Array, Object};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    /// `Reflect.get` ohne try/catch-Hülle: `decode` liest Felder nur von Objekten und Arrays.
    #[wasm_bindgen(js_namespace = Reflect, js_name = get)]
    fn reflect_get(target: &JsValue, key: &JsValue) -> JsValue;
}

/// Kompaktiert das Event-Log und liefert die Indizes der behaltenen Events in Log-Reihenfolge.
/// Die Events bleiben in JS; der Kern fragt nur die Felder ab, die die Regeln lesen.
/// Wirft, wenn ein Event eine Form hat, die nur die JS-Implementierung abdeckt.
/// `live` (Bilder, die ein Heft gerade zeigt) und `since` (Schonfrist, ISO-Zeit) zusammen: auch
/// Bilder ohne Heftseite fallen weg (`impala_sync::compact_with`); fehlt eins, gilt die alte Regel.
#[wasm_bindgen(js_name = compactOrder)]
pub fn compact_order(events: Array, live: Option<Vec<String>>, since: Option<String>) -> Result<Vec<u32>, JsError> {
    let events = events
        .iter()
        .map(|ev| impala_sync::decode(&Js(ev)))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| JsError::new(&e.0))?;
    let live: Option<std::collections::HashSet<String>> = live.map(|l| l.into_iter().collect());
    let keep = live.as_ref().zip(since.as_deref()).map(|(live, since)| impala_sync::BlobKeep { live, since });
    Ok(impala_sync::compact_with(&events, keep.as_ref()).into_iter().map(|i| i as u32).collect())
}

/// Zeile „Speicher-Kontrolle“ (Einstellungen → Lokaler Speicher) aus dem Ergebnis von
/// `DB.storageCheck()`; Wortlaut wie in den nativen Apps (`impala_storage::StorageCheck::text`).
#[wasm_bindgen(js_name = storageCheckText)]
pub fn storage_check_text(
    checkpoint_copies: f64,
    checkpoint_copies_bytes: f64,
    dead_pointers: f64,
    orphan_images: f64,
    orphan_images_bytes: f64,
    duplicate_cache: f64,
    duplicate_cache_bytes: f64,
) -> String {
    impala_storage::StorageCheck {
        checkpoint_copies: checkpoint_copies as u64,
        checkpoint_copies_bytes: checkpoint_copies_bytes as u64,
        dead_pointers: dead_pointers as u64,
        orphan_images: orphan_images as u64,
        orphan_images_bytes: orphan_images_bytes as u64,
        duplicate_cache: duplicate_cache as u64,
        duplicate_cache_bytes: duplicate_cache_bytes as u64,
        live_known: true,
    }
    .text()
}

/// Rückmeldung nach „Aufräumen“ (entfernte Änderungen, frei gewordene Bytes).
#[wasm_bindgen(js_name = compactText)]
pub fn compact_text(dropped: f64, freed_bytes: f64) -> String {
    impala_storage::compact_text(dropped as u64, freed_bytes.max(0.0) as u64)
}

/// Speichergröße wie in allen Einstellungen („< 1 MB“, „2,5 MB“, „1,2 GB“).
#[wasm_bindgen(js_name = formatMb)]
pub fn format_mb(bytes: f64) -> String {
    impala_storage::format_mb(bytes.max(0.0) as u64)
}

struct Js(JsValue);

thread_local! {
    /// Feldnamen einmal als JS-Strings, statt sie bei jedem Zugriff neu zu übergeben.
    static KEYS: Vec<JsValue> = Field::ALL.iter().map(|f| JsValue::from_str(f.name())).collect();
}

impl JsLike for Js {
    fn kind(&self) -> Kind {
        let v = &self.0;
        if v.is_object() {
            if Array::is_array(v) { Kind::Array } else { Kind::Object }
        } else if v.is_string() {
            Kind::Str
        } else if v.is_undefined() || v.is_null() {
            Kind::Nullish
        } else if v.is_falsy() {
            Kind::Falsy
        } else {
            Kind::Other
        }
    }

    fn get(&self, field: Field) -> Self {
        Js(KEYS.with(|keys| reflect_get(&self.0, &keys[field as usize])))
    }

    fn as_str(&self) -> Option<String> {
        self.0.as_string()
    }

    fn as_f64(&self) -> Option<f64> {
        self.0.as_f64()
    }

    fn keys(&self) -> Vec<String> {
        Object::keys(self.0.unchecked_ref::<Object>()).iter().filter_map(|k| k.as_string()).collect()
    }

    fn items(&self) -> Vec<Self> {
        self.0.unchecked_ref::<Array>().iter().map(Js).collect()
    }
}

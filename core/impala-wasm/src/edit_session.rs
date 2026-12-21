//! Offene Seite des Block-Editors (`impala_markdown::EditSession`) für die PWA: Stand, Befehle und
//! Verlauf. Blöcke kommen als JSON-Text herein, damit der Editor je Block nur einmal wandelt.

use impala_markdown::{Block, EditCommand, Patch};
use js_sys::Function;
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

use crate::js::to_js;

fn parse<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, JsError> {
    serde_json::from_str(text).map_err(|e| JsError::new(&format!("Editor-Daten unlesbar: {e}")))
}

fn patch_json(p: &Patch) -> Value {
    let blocks: Vec<&Block> = p.blocks.iter().map(AsRef::as_ref).collect();
    json!({ "from": p.from, "removed": p.removed, "blocks": blocks })
}

#[wasm_bindgen]
pub struct EditSession {
    inner: impala_markdown::EditSession,
}

#[wasm_bindgen]
impl EditSession {
    /// `blocks`: Blockliste als JSON-Text.
    #[wasm_bindgen(constructor)]
    pub fn new(blocks: &str) -> Result<EditSession, JsError> {
        Ok(EditSession { inner: impala_markdown::EditSession::new(parse(blocks)?) })
    }

    /// Stand von außen übernehmen (Laden, Sync); der Verlauf bleibt.
    pub fn replace(&mut self, blocks: &str) -> Result<(), JsError> {
        self.inner.replace(parse(blocks)?, true);
        Ok(())
    }

    /// Änderung melden: `removed` oberste Blöcke ab `from` durch `blocks` (JSON) ersetzt, `len` = Blockzahl
    /// davor. `false`: Stand passt nicht, dann `replace` aufrufen.
    #[allow(clippy::too_many_arguments)]
    pub fn splice(
        &mut self,
        len: usize,
        from: usize,
        removed: usize,
        blocks: &str,
        typing: bool,
        now: f64,
        meta: String,
    ) -> Result<bool, JsError> {
        Ok(self.inner.splice(len, from..from.saturating_add(removed), parse(blocks)?, typing, now, meta))
    }

    /// Befehl `{ op, id, … }` (JSON) ausführen: `{ patch: { from, removed, blocks } | null, focus: { id, at,
    /// offset } | null }`. `uid` liefert IDs für neue Blöcke.
    pub fn run(&mut self, command: &str, uid: &Function, now: f64, meta: String) -> Result<JsValue, JsError> {
        let command: EditCommand = parse(command)?;
        let mut next = || uid.call0(&JsValue::NULL).ok().and_then(|v| v.as_string()).unwrap_or_default();
        let edit = self.inner.run(&command, &mut next, now, meta);
        Ok(to_js(&json!({ "patch": edit.patch.as_ref().map(patch_json), "focus": edit.focus })))
    }

    /// Rückgängig bzw. Wiederholen: `{ patch, meta }` oder `null`.
    pub fn step(&mut self, redo: bool, meta: String) -> JsValue {
        match self.inner.step(redo, meta) {
            Some((patch, meta)) => to_js(&json!({ "patch": patch_json(&patch), "meta": meta })),
            None => JsValue::NULL,
        }
    }

    /// Tipp-Schritt abschließen (Feld verlassen).
    pub fn settle(&mut self) {
        self.inner.settle();
    }

    pub fn serialize(&self) -> String {
        self.inner.serialize()
    }

    /// `{ Block-ID: Nummer }` der nummerierten Listen.
    #[wasm_bindgen(js_name = listNumbers)]
    pub fn list_numbers(&self) -> JsValue {
        to_js(&Value::Object(self.inner.list_numbers().into_iter().map(|(id, n)| (id, n.into())).collect()))
    }
}

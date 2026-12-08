//! Seiten des Datenmodells für die Fach-Erkennung (`impala-fach`): eine Anbindung für FFI und WASM.

use impala_fach::{PageFacts, Pages, Subject};
use serde_json::Value;

use crate::State;
use crate::types::Page;

/// Wahrheitswerte wie `if (pageObj.subject)` als Text (`String(...)`).
fn truthy_text(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) if n.as_f64() != Some(0.0) => Some(n.to_string()),
        Value::Bool(true) => Some("true".into()),
        _ => None,
    }
}

fn js_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        Value::Array(_) | Value::Object(_) => "[object Object]".into(),
        other => other.to_string(),
    }
}

/// Was die Fach-Erkennung von einer Seite braucht.
pub fn page_facts(p: &Page) -> PageFacts {
    PageFacts {
        id: p.id().to_owned(),
        title: p.title().to_owned(),
        content: p.content().to_owned(),
        subject: truthy_text(p.extra.get("subject")),
        tags: p
            .extra
            .get("tags")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(js_text).collect())
            .unwrap_or_default(),
        parent: p.parent().map(str::to_owned),
        workspace: p.workspace().to_owned(),
        trashed: p.is_trashed(),
    }
}

/// Seiten des Zustands für `impala_fach::page_subject`/`card_subject`.
pub struct ModelPages<'a>(pub &'a State);

impl Pages for ModelPages<'_> {
    fn page(&self, id: &str) -> Option<PageFacts> {
        self.0.pages.get(id).map(page_facts)
    }
    fn children(&self, id: &str) -> Vec<PageFacts> {
        self.0.child_pages_of(Some(id)).into_iter().map(page_facts).collect()
    }
    fn workspace_name(&self, id: &str) -> Option<String> {
        self.0.workspaces.get(id).and_then(|w| w.name.clone())
    }
}

impl State {
    /// Fach einer Karte (`FACH.card`): Stapel, sonst die verknüpfte Seite.
    pub fn card_subject(&self, deck: &str, page_id: Option<&str>) -> Subject {
        impala_fach::card_subject(&ModelPages(self), deck, page_id)
    }
}

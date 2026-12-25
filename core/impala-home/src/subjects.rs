//! Fach-Erkennung (`impala-fach`) auf dem Datenmodell.

use impala_fach::{PageFacts, Pages, card_subject, page_subject};
use impala_model::command::truthy_text;
use impala_model::learning_time::LearningSessionData;
use impala_model::{Page, State};
use serde_json::Value;

fn js_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        Value::Array(_) | Value::Object(_) => "[object Object]".into(),
        other => other.to_string(),
    }
}

/// Was die Erkennung von einer Seite braucht.
pub fn facts(p: &Page) -> PageFacts {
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

/// Seiten des Datenmodells für die Erkennung.
pub struct ModelPages<'a>(pub &'a State);

impl Pages for ModelPages<'_> {
    fn page(&self, id: &str) -> Option<PageFacts> {
        self.0.pages.get(id).map(facts)
    }
    fn children(&self, id: &str) -> Vec<PageFacts> {
        self.0.child_pages_of(Some(id)).into_iter().map(facts).collect()
    }
    fn workspace_name(&self, id: &str) -> Option<String> {
        self.0.workspaces.get(id).and_then(|w| w.name.clone())
    }
}

/// Echtes Fach einer Seite; „Übersicht“ und „Sonstiges“ zählen nicht.
pub fn known_page_subject(state: &State, id: &str) -> Option<&'static str> {
    let page = state.pages.get(id)?;
    let name = page_subject(&ModelPages(state), &facts(page)).name;
    impala_fach::is_known(name).then_some(name)
}

/// Fach einer Lernsitzung aus dem, womit gelernt wurde (Seite oder Stapel). Die nativen Apps speichern
/// ihre Sitzungen ohne Fach; ohne diesen Weg stünde ihre ganze Lernzeit unter „Ohne Fach“.
pub fn session_subject(state: &State, s: &LearningSessionData) -> Option<&'static str> {
    let source = s.source_id.as_deref().filter(|id| !id.is_empty())?;
    match s.category.as_str() {
        "notes" | "notebook" => known_page_subject(state, source),
        "cards" => Some(card_subject(&ModelPages(state), source, None).name).filter(|n| impala_fach::is_known(n)),
        _ => None,
    }
}

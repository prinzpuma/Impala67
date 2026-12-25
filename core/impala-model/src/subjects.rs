//! Fach von Seiten und Karten aus dem Zustand (Regeln: `impala-fach`).

use impala_fach::{PageFacts, Pages, Source, Subject};
use serde_json::Value;

use crate::command::truthy_text;
use crate::types::{Card, Page, State};

fn js_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        Value::Array(_) | Value::Object(_) => "[object Object]".into(),
        other => other.to_string(),
    }
}

fn facts(p: &Page) -> PageFacts {
    let tags = p.extra.get("tags").and_then(Value::as_array);
    PageFacts {
        id: p.id().to_owned(),
        title: p.title().to_owned(),
        content: p.content().to_owned(),
        subject: truthy_text(p.extra.get("subject")),
        tags: tags.map(|a| a.iter().map(js_text).collect()).unwrap_or_default(),
        parent: p.parent().map(str::to_owned),
        workspace: p.workspace().to_owned(),
        trashed: p.is_trashed(),
    }
}

impl Pages for State {
    fn page(&self, id: &str) -> Option<PageFacts> {
        self.pages.get(id).map(facts)
    }
    fn children(&self, id: &str) -> Vec<PageFacts> {
        self.child_pages_of(Some(id)).into_iter().map(facts).collect()
    }
    fn workspace_name(&self, id: &str) -> Option<String> {
        self.workspaces.get(id).and_then(|w| w.name.clone())
    }
}

impl State {
    /// Fach einer Seite; `ignore_manual` übergeht den festgelegten Wert („Automatisch (erkannt: …)“).
    pub fn page_subject(&self, id: &str, ignore_manual: bool) -> Subject {
        let Some(mut own) = Pages::page(self, id) else {
            return Subject { name: impala_fach::DEFAULT_SUBJECT, source: Source::Fallback };
        };
        if ignore_manual {
            own.subject = None;
        }
        impala_fach::page_subject(self, &own)
    }

    /// Fach einer Karte: aus dem Stapel, sonst aus ihrer Quellseite.
    pub fn card_subject(&self, card: &Card) -> Subject {
        let page = card.extra.get("pageId").and_then(Value::as_str);
        impala_fach::card_subject(self, card.deck.as_deref().unwrap_or_default(), page)
    }
}

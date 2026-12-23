//! Hilfen des Assistenten: Nachrichten bauen, Lauf vorbereiten (Arbeitsunterlagen), Verlauf sichern.

use impala_model::command::chat_message::{self, Attachment};

use super::*;
use crate::view::StateReads;

pub(super) fn wall_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Chat-Eintrag zu einem Ereignis der Agent-Schleife (wie `onEvent` in `web/ai.js`).
pub(super) fn item_message(item: &AgentItem) -> Value {
    let mid = uuid::Uuid::new_v4().to_string();
    match item {
        AgentItem::Thought(r) => chat_message::thought(&mid, r),
        AgentItem::Assistant { content, model } => chat_message::assistant(&mid, content, model),
        AgentItem::Tool { name, detail, error } => chat_message::tool(&mid, name, detail, *error),
        AgentItem::Change { summary, undo } => chat_message::edit(&mid, summary, undo),
    }
}

/// Antwort eines gestoppten Laufs: bisheriger Entwurf mit Vermerk (wie `web/chat-fullscreen.js`).
pub(super) fn aborted_message(draft: &str) -> Value {
    let gap = if draft.trim().is_empty() { "" } else { "\n\n" };
    let content = format!("{}{gap}*(Abgebrochen.)*", draft.trim_end());
    chat_message::assistant(&uuid::Uuid::new_v4().to_string(), &content, "")
}

pub(super) fn user_message(req: &AiRunRequest, text: &str) -> Value {
    fn file(f: &Option<AiFile>) -> Option<Attachment<'_>> {
        f.as_ref().map(|f| Attachment { name: &f.name, content: &f.content })
    }
    let mid = uuid::Uuid::new_v4().to_string();
    chat_message::user(&mid, text, req.image.as_deref(), file(&req.text_file), file(&req.pdf_file))
}
/// Werkzeuge, die dieser Lauf anbieten kann: Rückfragen und Heftbilder brauchen die Plattform.
pub(super) fn tool_defs(platform: Option<&Arc<dyn AiPlatform>>) -> Vec<ToolDef> {
    let extra = platform.map(|p| p.supported_tools()).unwrap_or_default();
    flat_tools()
        .iter()
        .filter(|t| match t.name.as_str() {
            "ask_choice" | "view_heft_page" => platform.is_some(),
            "calculate" => extra.contains(&t.name),
            _ => true,
        })
        .cloned()
        .collect()
}

/// Was vor dem Lauf unter der Sperre eingesammelt wird.
pub(super) struct Prepared {
    pub(super) chat_id: String,
    pub(super) title: String,
    pub(super) created: String,
    pub(super) messages: Vec<Value>,
    pub(super) resolved: Resolved,
    pub(super) workspace: Workspace,
    /// Heft, dessen Seitenbild nachgereicht wird (ID, Seite ab 0).
    pub(super) heft: Option<(String, u32)>,
    pub(super) active: Option<(String, String)>,
}

/// Arbeitsunterlagen, Heft für das Seitenbild (ID, Seite ab 0), geöffnete Seite (ID, Titel).
pub(super) type WorkspaceParts = (Workspace, Option<(String, u32)>, Option<(String, String)>);

pub(super) fn workspace_of(inner: &Inner, req: &AiRunRequest) -> WorkspaceParts {
    if let Some(a) = &req.anki {
        let card = a.card_front.as_ref().map(|f| AnkiCard { front: f.clone(), back: a.card_back.clone() });
        let view =
            AnkiView { tab: a.tab.clone(), deck: a.deck.clone(), new: a.new, learn: a.learn, review: a.review, card };
        return (Workspace::Anki(view), None, None);
    }
    let state = inner.model.state();
    let Some(pg) = req.active_page_id.as_deref().and_then(|id| state.pages.get(id)) else {
        return (Workspace::Empty, None, None);
    };
    let active = Some((pg.id().to_owned(), pg.title().to_owned()));
    if !req.send_page_context {
        return (Workspace::Page { title: pg.title().to_owned(), context: None }, None, active);
    }
    if pg.is_heft() {
        let doc = state.hefte.get(pg.id());
        let index = req.heft_page_index.unwrap_or(0).min(doc.map_or(0, |d| d.pages.len().saturating_sub(1)) as u32);
        let page = doc.and_then(|d| d.pages.get(index as usize));
        let context = PageContext::Heft {
            title: pg.title().to_owned(),
            page_index: index,
            texts: page
                .map(|p| p.texts.iter().filter_map(|t| t.text.clone()).filter(|t| !t.is_empty()).collect())
                .unwrap_or_default(),
            ocr_text: page.map(|p| p.ocr_text.clone()).unwrap_or_default(),
            image_url: None,
        };
        let workspace = Workspace::Page { title: pg.title().to_owned(), context: Some(context) };
        return (workspace, Some((pg.id().to_owned(), index)), active);
    }
    let context = PageContext::Text { content: pg.content().to_owned() };
    (Workspace::Page { title: pg.title().to_owned(), context: Some(context) }, None, active)
}

/// Chat nach einem Lauf sichern. Die Nachrichten des Laufs (`transcript[stored..]`) kommen an den
/// *jetzt* gespeicherten Chat; was sich während des Laufs dort änderte (Rückgängig-Markierung,
/// Sync von einem anderen Gerät), bleibt so erhalten. Nachrichten gleicher `mid` ersetzt der Lauf.
pub(super) fn save_run(
    core: &Shared,
    prep: &Prepared,
    stored: usize,
    mut transcript: Vec<Value>,
) -> Result<(), CoreError> {
    let mut inner = guard(core);
    let Some((title, created, _, mut messages)) = inner.chat_raw(&prep.chat_id) else {
        // Neuer (oder inzwischen gelöschter) Chat: alles, was der Lauf kennt.
        return inner.save_chat_raw(&prep.chat_id, &prep.title, &prep.created, transcript);
    };
    for m in transcript.split_off(stored.min(transcript.len())) {
        let same = m.get("mid").and_then(Value::as_str).and_then(|mid| messages.iter().position(|o| o["mid"] == mid));
        match same {
            Some(i) => messages[i] = m,
            None => messages.push(m),
        }
    }
    inner.save_chat_raw(&prep.chat_id, &title, &created, messages)
}

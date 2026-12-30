//! Neue Einträge: Seiten, Karten (auch Lückentext) und Tagesseiten (Daily Notes) – mit den
//! Payloads der PWA (`pageCreate`, `cardCreate`).

use std::collections::HashSet;

use impala_srs::cloze;
use serde_json::{Value, json};

use super::{Command, Out, Rule};
use crate::types::{Page, State};

/// Arbeitsbereich ohne Angabe.
pub const DEFAULT_WORKSPACE: &str = "default";

/// Neue Seite. Ohne `workspace` gilt der der Elternseite, sonst `default`; die Elternseite muss es
/// geben. `kind`: `Some("heft")` für ein Heft.
#[derive(Debug, Clone, PartialEq)]
pub struct NewPage {
    pub id: String,
    pub title: String,
    pub content: String,
    pub parent: Option<String>,
    pub workspace: Option<String>,
    pub kind: Option<String>,
}

impl Command for NewPage {
    fn event(&self, state: &State) -> Result<Option<Out>, Rule> {
        let parent = self.parent.as_deref().filter(|p| !p.is_empty());
        let parent_page = match parent {
            Some(p) => Some(state.pages.get(p).ok_or_else(|| Rule::not_found("parent", p))?),
            None => None,
        };
        let workspace = self
            .workspace
            .as_deref()
            .filter(|w| !w.is_empty())
            .or_else(|| parent_page.map(Page::workspace))
            .unwrap_or(DEFAULT_WORKSPACE);
        let mut payload = json!({
            "id": self.id, "title": self.title, "content": self.content, "parentId": parent, "workspaceId": workspace,
        });
        if let Some(kind) = &self.kind {
            payload["kind"] = Value::from(kind.as_str());
        }
        Ok(Some(("pageCreate", payload)))
    }
}

/// Ein importiertes PDF als Notiz-Seite (`PDFS.ingest` der PWA ohne KI): Titel aus dem Dateinamen
/// ohne `.pdf`, als Wurzelseite im ersten Arbeitsbereich, Inhalt nur der Platzhalter für die
/// Zusammenfassung. `pdf_id`: die schon gespeicherte Datei.
#[derive(Debug, Clone, PartialEq)]
pub struct NewPdfPage {
    pub id: String,
    pub file_name: String,
    pub pdf_id: String,
}

/// Inhalt einer PDF-Seite, solange keine KI-Zusammenfassung da ist.
pub const PDF_PLACEHOLDER: &str =
    "## Zusammenfassung\n\n_KI war nicht erreichbar — Zusammenfassung später über den Chat erstellen._\n";

impl Command for NewPdfPage {
    fn event(&self, state: &State) -> Result<Option<Out>, Rule> {
        let name = self.file_name.as_str();
        let title = match name.len().checked_sub(4) {
            Some(cut) if name.is_char_boundary(cut) && name[cut..].eq_ignore_ascii_case(".pdf") => &name[..cut],
            _ => name,
        };
        let workspace = state.workspaces.keys().next().map_or(DEFAULT_WORKSPACE, String::as_str);
        Ok(Some((
            "pageCreate",
            json!({
                "id": self.id, "title": title, "parentId": null, "content": PDF_PLACEHOLDER,
                "pdfId": self.pdf_id, "tags": [], "workspaceId": workspace,
            }),
        )))
    }
}

/// Neue Karte; leerer Stapel zählt als keiner („Standard“). Einen neuen Stapel legt vorher
/// [`DeckCommand::Ensure`](super::DeckCommand::Ensure) an.
#[derive(Debug, Clone, PartialEq)]
pub struct NewCard {
    pub id: String,
    pub front: String,
    pub back: String,
    pub deck: Option<String>,
    pub page_id: Option<String>,
}

impl Command for NewCard {
    fn event(&self, _: &State) -> Result<Option<Out>, Rule> {
        let deck = super::card_deck(&self.deck);
        let payload =
            json!({ "id": self.id, "front": self.front, "back": self.back, "deck": deck, "pageId": self.page_id });
        Ok(Some(("cardCreate", payload)))
    }
}

/// Lückentext-Karte für Lücke `index` von `src` (`{{c1::…}}`); Vorder- und Rückseite rechnet der Kern.
#[derive(Debug, Clone, PartialEq)]
pub struct NewClozeCard {
    pub id: String,
    pub src: String,
    pub index: u32,
    pub deck: Option<String>,
    pub page_id: Option<String>,
}

impl Command for NewClozeCard {
    fn event(&self, _: &State) -> Result<Option<Out>, Rule> {
        let payload = json!({
            "id": self.id,
            "front": cloze::front(&self.src, self.index),
            "back": cloze::back(&self.src, self.index),
            "pageId": self.page_id,
            "deck": super::card_deck(&self.deck),
            "type": "cloze",
            "cloze": { "src": self.src, "index": self.index },
        });
        Ok(Some(("cardCreate", payload)))
    }
}

/// Zeilen einer Seite mit `==Markierungen==` oder Lücken, aus denen es noch keine Karte gibt, je einmal.
pub fn new_cloze_sources(state: &State, page_id: &str) -> Vec<String> {
    let Some(page) = state.pages.get(page_id) else { return Vec::new() };
    let mut sources = cloze::cloze_sources_from_content(page.content());
    if !sources.is_empty() {
        let src = |c: &Value| c.get("src")?.as_str().map(|s| cloze::source_key(s).to_owned());
        let mut known: HashSet<String> =
            state.cards.values().filter_map(|c| c.get("cloze").and_then(|z| src(&z))).collect();
        sources.retain(|s| known.insert(cloze::source_key(s).to_owned()));
    }
    sources
}

fn str_extra(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// Aktive Tagesseite zum Tag `key` (`JJJJ-MM-TT`).
pub fn daily_page<'a>(state: &'a State, key: &str) -> Option<&'a Page> {
    state.active_pages().into_iter().find(|p| str_extra(p.extra.get("daily")) == Some(key))
}

/// Aktiver Sammelordner „Daily Notes“.
pub fn daily_root(state: &State) -> Option<&Page> {
    state.active_pages().into_iter().find(|p| p.extra.get("dailyRoot").and_then(Value::as_bool).unwrap_or(false))
}

/// Daily Notes (`openDailyNote` in `web/app-dialogs.js`): je Tag eine Seite unter einem Sammelordner.
#[derive(Debug, Clone, PartialEq)]
pub enum DailyCommand {
    /// Sammelordner „Daily Notes“ anlegen; gibt es schon einen: kein Event.
    Root { id: String },
    /// Tagesseite unter dem Sammelordner (der muss es geben); `title` ist der lesbare Tag.
    /// Gibt es den Tag schon: kein Event.
    Day { id: String, key: String, title: String },
}

impl Command for DailyCommand {
    fn event(&self, state: &State) -> Result<Option<Out>, Rule> {
        Ok(match self {
            DailyCommand::Root { id } => daily_root(state).is_none().then(|| {
                let payload =
                    json!({ "id": id, "title": "Daily Notes", "icon": null, "workspaceId": DEFAULT_WORKSPACE, "dailyRoot": true });
                ("pageCreate", payload)
            }),
            DailyCommand::Day { id, key, title } => {
                if daily_page(state, key).is_some() {
                    return Ok(None);
                }
                let root = daily_root(state).ok_or_else(|| Rule::not_found("page", "Daily Notes"))?;
                let payload = json!({
                    "id": id, "title": title, "parentId": root.id(), "workspaceId": root.workspace(),
                    "icon": null, "daily": key, "content": "",
                });
                Some(("pageCreate", payload))
            }
        })
    }
}

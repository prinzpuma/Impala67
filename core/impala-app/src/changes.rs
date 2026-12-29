//! Was sich geändert hat: Jede angewandte Änderung (eigene wie fremde aus dem Sync) sammelt die
//! Sitzung als [`Changes`]; die Hülle meldet die Sammlung beim Freigeben ihrer Sperre an die App.

use impala_model::{Ids, LogEvent, Touched, touched};
use serde_json::{Map, Value};

use crate::Session;

/// Was sich seit der letzten Meldung geändert hat. `*_all`: die ganze Sammlung neu lesen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Changes {
    /// Zustand neu geladen (Import, sortiertes Neuladen): alles neu lesen.
    pub everything: bool,
    /// Mindestens eine Änderung kam von einem anderen Gerät.
    pub remote: bool,
    /// Mindestens eine Änderung kam von einem Werkzeug (App-KI, MCP) statt aus der Oberfläche.
    pub tools: bool,
    pub pages: Vec<String>,
    pub pages_all: bool,
    /// Mehr als der Inhalt einer Seite (Titel, Icon, Ort, Favorit, Archiv, neue oder gelöschte
    /// Seite). Bei reinen Inhaltsänderungen (Notiztext, Heft-Striche) `false`.
    pub pages_meta: bool,
    pub cards: Vec<String>,
    pub cards_all: bool,
    pub chats: Vec<String>,
    pub chats_all: bool,
    pub decks: bool,
    pub reviews: bool,
    pub grades: bool,
    pub learning_sessions: bool,
    pub home_articles: bool,
    pub settings: bool,
    pub workspaces: bool,
    pub heft_folders: bool,
    /// Offene Tabs oder Aufklapp-Zustand des Seitenbaums.
    pub ui: bool,
    /// Geänderte Hefte (Seiten-IDs).
    pub hefte: Vec<String>,
    /// Neu eingetroffene Heft-Bilder (Hash).
    pub heft_images: Vec<String>,
    /// Neu eingetroffene Dateien (`img:…`, `file:…`): Der Sync lädt sie erst nach den Seiten, die sie zeigen.
    pub files: Vec<String>,
    /// Seiten, deren offene Ansicht schließen (Papierkorb, Archiv, endgültig gelöscht).
    pub closed_pages: Vec<String>,
}

fn add_ids(list: &mut Vec<String>, all: &mut bool, ids: Ids) {
    match ids {
        Ids::None => {}
        Ids::All => *all = true,
        Ids::Some(ids) => {
            for id in ids {
                if !list.contains(&id) {
                    list.push(id);
                }
            }
        }
    }
}

fn add_one(list: &mut Vec<String>, id: Option<String>) {
    if let Some(id) = id
        && !list.contains(&id)
    {
        list.push(id);
    }
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        *self == Changes::default()
    }

    fn add(&mut self, t: Touched, remote: bool, content_only: bool) {
        self.remote |= remote;
        self.pages_meta |= t.pages != Ids::None && !content_only;
        add_ids(&mut self.pages, &mut self.pages_all, t.pages);
        add_ids(&mut self.cards, &mut self.cards_all, t.cards);
        add_ids(&mut self.chats, &mut self.chats_all, t.chat_sessions);
        self.decks |= t.decks;
        self.reviews |= t.reviews;
        self.grades |= t.grades;
        self.learning_sessions |= t.learning_sessions != Ids::None;
        self.home_articles |= t.home_articles;
        self.settings |= t.settings;
        self.workspaces |= t.workspaces;
        self.heft_folders |= t.gn_folders;
        self.ui |= t.tree_open || t.tabs;
        add_one(&mut self.hefte, t.heft);
        add_one(&mut self.heft_images, t.blob);
        for id in t.closed_pages {
            add_one(&mut self.closed_pages, Some(id));
        }
    }
}

impl Session {
    pub fn note_as(&mut self, ev: &LogEvent, remote: bool, content_only: bool) {
        let t = touched(ev, self.model.state());
        self.pending.add(t, remote, content_only);
    }

    /// Gespeicherte Fremd-Events in Zeitreihenfolge anwenden und vormerken.
    pub fn apply_remote(&mut self, mut events: Vec<LogEvent>) {
        impala_model::order::sort_events(&mut events);
        for ev in events {
            // `touched` liest nur diese Felder; so muss kein großes Heft-Bild kopiert werden.
            let probe = probe_event(&ev.kind, &ev.t, &ev.id, &ev.payload);
            let content = content_only(&ev.kind, &ev.payload);
            self.model.apply_remote_one(ev);
            self.note_as(&probe, true, content);
        }
    }

    /// Die gerade vorgemerkten Änderungen schrieb ein Werkzeug (App-KI, MCP): Offene Ansichten kennen sie nicht.
    pub fn note_tools(&mut self) {
        self.pending.tools = true;
    }

    /// Datei aus dem Sync gespeichert: Ansichten, die noch auf sie warten, laden sie jetzt.
    pub fn note_file(&mut self, id: &str) {
        self.pending.remote = true;
        add_one(&mut self.pending.files, Some(id.to_owned()));
    }

    /// Der ganze Zustand wurde neu geladen.
    pub fn note_everything(&mut self, remote: bool) {
        self.pending.everything = true;
        self.pending.remote |= remote;
    }

    /// Gesammelte Änderungen abholen (danach ist die Sammlung leer).
    pub fn take_changes(&mut self) -> Changes {
        std::mem::take(&mut self.pending)
    }
}

/// Probe-Event für [`touched`]: nur die Felder, die es liest (kein großes Heft-Bild).
pub fn probe_event(kind: &str, t: &str, id: &str, payload: &Value) -> LogEvent {
    let mut p = Map::new();
    for k in ["id", "pageId", "hash"] {
        if let Some(v) = payload.get(k) {
            p.insert(k.into(), v.clone());
        }
    }
    LogEvent::new(id, t, kind, Value::Object(p))
}

/// Ändert `ev` nur den Inhalt einer Seite (Heft-Striche, Notiztext), nichts, was Listen zeigen?
pub fn content_only(kind: &str, payload: &Value) -> bool {
    match kind {
        "heftOps" | "heftSnap" => true,
        "pageUpdate" => payload
            .get("patch")
            .and_then(Value::as_object)
            .is_some_and(|p| !p.is_empty() && p.keys().all(|k| k == "content")),
        _ => false,
    }
}

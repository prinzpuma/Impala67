//! Heft-Regal und Chats: Ordner (`gnFolder*`), Hefte einsortieren (`gnItemMove`) wie `web/library.js`,
//! Chats speichern und löschen wie `CHATS.persist`.

use serde_json::{Value, json};

use super::{Command, Out, Rule};
use crate::types::State;

#[derive(Debug, Clone, PartialEq)]
pub enum ShelfCommand {
    /// Neuer Ordner unter `parent` (`None`/leer: im Stamm); der Name wird getrimmt und darf nicht leer sein.
    FolderCreate { id: String, title: String, parent: Option<String>, order: f64 },
    /// Ordner unter einen anderen schieben (`None`/leer: in den Stamm); nicht in sich selbst oder
    /// einen Unterordner.
    FolderMove { id: String, parent: Option<String>, order: f64 },
    /// Ordner löschen; seine Hefte und Unterordner rücken eine Ebene höher.
    FolderDelete { id: String },
    /// Heft in einen Ordner legen (`None`/leer: in den Stamm).
    ItemMove { heft: String, folder: Option<String>, order: f64 },
}

fn non_empty(v: &Option<String>) -> Option<&str> {
    v.as_deref().filter(|s| !s.is_empty())
}

fn folder_known(state: &State, id: &str) -> Result<(), Rule> {
    if state.gn_folders.contains_key(id) { Ok(()) } else { Err(Rule::not_found("folder", id)) }
}

impl Command for ShelfCommand {
    fn event(&self, state: &State) -> Result<Option<Out>, Rule> {
        Ok(Some(match self {
            ShelfCommand::FolderCreate { id, title, parent, order } => {
                let title = title.trim();
                if title.is_empty() {
                    return Err(Rule::Invalid("Ordnername fehlt".into()));
                }
                let parent = non_empty(parent);
                if let Some(p) = parent {
                    folder_known(state, p)?;
                }
                ("gnFolderCreate", json!({ "id": id, "title": title, "parentId": parent, "order": order }))
            }
            ShelfCommand::FolderMove { id, parent, order } => {
                folder_known(state, id)?;
                let parent = non_empty(parent);
                let mut cur = parent.map(str::to_owned);
                let mut hops = 0;
                while let Some(c) = cur {
                    if c == *id || hops > 10_000 {
                        return Err(Rule::Invalid("Ein Ordner lässt sich nicht in sich selbst verschieben".into()));
                    }
                    let Some(f) = state.gn_folders.get(&c) else { return Err(Rule::not_found("folder", c)) };
                    hops += 1;
                    cur = f.parent().map(str::to_owned);
                }
                ("gnFolderMove", json!({ "id": id, "parentId": parent, "order": order }))
            }
            ShelfCommand::FolderDelete { id } => {
                folder_known(state, id)?;
                ("gnFolderDelete", json!({ "id": id }))
            }
            ShelfCommand::ItemMove { heft, folder, order } => {
                if !state.pages.get(heft).is_some_and(|p| p.is_heft()) {
                    return Err(Rule::Invalid(format!("Kein Heft {heft}")));
                }
                let folder = non_empty(folder);
                if let Some(f) = folder {
                    folder_known(state, f)?;
                }
                ("gnItemMove", json!({ "id": heft, "folderId": folder, "order": order }))
            }
        }))
    }
}

/// Titel wie `CHATS.persist`: die ersten 60 Zeichen der ersten Nutzernachricht.
pub fn derived_chat_title(messages: &[Value]) -> String {
    let first = messages.iter().find(|m| m.get("role").and_then(Value::as_str) == Some("user"));
    let text: String =
        first.and_then(|m| m.get("content")).and_then(Value::as_str).unwrap_or("").chars().take(60).collect();
    if text.is_empty() { "Neuer Chat".to_owned() } else { text }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChatCommand {
    /// Chat speichern (`chatUpsert`); `updated` = `now`. Ohne Titel gilt der abgeleitete, ohne
    /// Erstellzeit `now`.
    Save { id: String, title: String, created: String, now: String, messages: Vec<Value> },
    /// Chat löschen (Grabstein, der auch auf anderen Geräten gilt).
    Delete { id: String, now: String },
}

impl Command for ChatCommand {
    fn event(&self, _state: &State) -> Result<Option<Out>, Rule> {
        Ok(Some(match self {
            ChatCommand::Save { id, title, created, now, messages } => {
                let title = if title.is_empty() { derived_chat_title(messages) } else { title.clone() };
                let created = if created.is_empty() { now } else { created };
                (
                    "chatUpsert",
                    json!({ "id": id, "title": title, "created": created, "updated": now, "messages": messages }),
                )
            }
            ChatCommand::Delete { id, now } => ("chatDelete", json!({ "id": id, "deletedAt": now })),
        }))
    }
}

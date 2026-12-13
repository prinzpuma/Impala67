//! Seiten-Befehle: Lebenszyklus, Verschieben und Änderungen über `pageUpdate`.

use serde_json::{Map, Value, json};

use super::{Command, Out, Rule};
use crate::types::{Page, State};

/// Spalte einer Vorlesungsübersicht (`db.schema`); `kind` ist der Notion-Typ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbColumn {
    pub name: String,
    pub kind: String,
}

/// Eine Nutzerabsicht, die höchstens ein Event erzeugt.
#[derive(Debug, Clone, PartialEq)]
pub enum PageCommand {
    /// Seite (samt Unterseiten) in den Papierkorb.
    Trash { id: String },
    /// Aus dem Papierkorb zurückholen.
    Restore { id: String },
    /// Endgültig löschen.
    Delete { id: String },
    /// Seite samt Unterseiten ins Archiv.
    Archive { id: String },
    /// Aus dem Archiv zurückholen.
    Unarchive { id: String },
    /// Unter neue Eltern (`None`: Wurzel) verschieben, auf Wunsch mit neuem Sortierwert.
    Move { id: String, parent: Option<String>, order: Option<f64> },
    /// Titel und/oder Inhalt ändern (`None` = unverändert; beides `None`: kein Event).
    Edit { id: String, title: Option<String>, content: Option<String> },
    /// Seite als Favorit markieren oder die Markierung entfernen.
    SetFavorite { id: String, favorite: bool },
    /// Seite als Vorlage markieren oder die Markierung entfernen.
    SetTemplate { id: String, is_template: bool },
    /// Symbol setzen; `None` oder leer entfernt es.
    SetIcon { id: String, icon: Option<String> },
    /// Farb- bzw. Muster-Cover (`None` oder leer: keins). Ein eigenes Cover-Bild entfällt dabei.
    SetCover { id: String, cover: Option<String> },
    /// Eigenes Cover-Bild (Kennung des gespeicherten Blobs); ein Farb-Cover entfällt dabei.
    SetCoverImage { id: String, image: String },
    /// Symbol und Schlagwörter einer Vorlage übernehmen. Ohne Symbol bleibt das alte.
    ApplyTemplateLook { id: String, icon: Option<String>, tags: Vec<String> },
    /// Fach festlegen oder mit `None`/leer zurück auf automatisch. Gleicher Wert: kein Event.
    SetSubject { id: String, subject: Option<String> },
    /// „Als Vorlesungsübersicht“ (`Some(spalten)`) bzw. „Übersicht aufheben“ (`None`).
    SetDb { id: String, schema: Option<Vec<DbColumn>> },
    /// Einen Zellwert setzen; die übrigen Eigenschaften bleiben. Gleicher Wert: kein Event.
    SetProp { id: String, name: String, value: String },
    /// Arbeitsbereich einer einzelnen Seite (`movePageSubtreeToWorkspace` geht so den Teilbaum durch).
    /// Schon dort: kein Event.
    SetWorkspace { id: String, workspace: String },
}

/// Wahrheitswerte wie `if (pageObj.subject)` als Text (`String(...)`).
pub fn truthy_text(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) if n.as_f64() != Some(0.0) => Some(n.to_string()),
        Value::Bool(true) => Some("true".into()),
        _ => None,
    }
}

/// Zellwerte wie `String(props[name])` in der PWA: Text bleibt, Zahlen und Wahrheitswerte als Text.
pub fn prop_text(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

fn non_empty(v: &Option<String>) -> Option<&str> {
    v.as_deref().filter(|s| !s.is_empty())
}

fn obj<const N: usize>(pairs: [(&str, Value); N]) -> Map<String, Value> {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

impl Command for PageCommand {
    fn event(&self, state: &State) -> Result<Option<Out>, Rule> {
        let id = self.page_id();
        let page = state.pages.get(id).ok_or_else(|| Rule::not_found("page", id))?;
        let only_id = |kind| Some((kind, json!({ "id": id })));
        Ok(match self {
            PageCommand::Trash { .. } => only_id("pageTrash"),
            PageCommand::Restore { .. } => only_id("pageRestore"),
            PageCommand::Delete { .. } => only_id("pageDelete"),
            PageCommand::Archive { .. } => only_id("pageArchive"),
            PageCommand::Unarchive { .. } => only_id("pageUnarchive"),
            PageCommand::Move { parent, order, .. } => {
                if let Some(p) = parent.as_deref().filter(|p| !p.is_empty()) {
                    if !state.pages.contains_key(p) {
                        return Err(Rule::not_found("page", p));
                    }
                    if state.page_in_tree(Some(p), id) {
                        return Err(Rule::IntoOwnSubtree);
                    }
                }
                let mut payload = json!({ "id": id, "parentId": parent });
                if let Some(order) = order {
                    payload["order"] = Value::from(*order);
                }
                Some(("pageMove", payload))
            }
            _ => self.patch(page).map(|patch| ("pageUpdate", json!({ "id": id, "patch": patch }))),
        })
    }
}

impl PageCommand {
    /// Änderungen über `pageUpdate`; `None`: nichts zu ändern.
    fn patch(&self, page: &Page) -> Option<Map<String, Value>> {
        Some(match self {
            PageCommand::Trash { .. }
            | PageCommand::Restore { .. }
            | PageCommand::Delete { .. }
            | PageCommand::Archive { .. }
            | PageCommand::Unarchive { .. }
            | PageCommand::Move { .. } => return None,
            PageCommand::Edit { title, content, .. } => {
                let mut patch = Map::new();
                if let Some(t) = title {
                    patch.insert("title".into(), t.as_str().into());
                }
                if let Some(c) = content {
                    patch.insert("content".into(), c.as_str().into());
                }
                if patch.is_empty() {
                    return None;
                }
                patch
            }
            PageCommand::SetFavorite { favorite, .. } => obj([("favorite", (*favorite).into())]),
            PageCommand::SetTemplate { is_template, .. } => obj([("isTemplate", (*is_template).into())]),
            PageCommand::SetIcon { icon, .. } => obj([("icon", non_empty(icon).into())]),
            PageCommand::SetCover { cover, .. } => obj([("cover", non_empty(cover).into()), ("coverImg", Value::Null)]),
            PageCommand::SetCoverImage { image, .. } => {
                obj([("coverImg", image.as_str().into()), ("cover", Value::Null)])
            }
            PageCommand::ApplyTemplateLook { icon, tags, .. } => {
                let mut patch = obj([("tags", tags.clone().into())]);
                if let Some(icon) = non_empty(icon) {
                    patch.insert("icon".into(), icon.into());
                }
                patch
            }
            PageCommand::SetSubject { subject, .. } => {
                let subject = subject.as_deref().filter(|s| !s.trim().is_empty());
                if truthy_text(page.extra.get("subject")).as_deref() == subject {
                    return None;
                }
                obj([("subject", subject.into())])
            }
            PageCommand::SetDb { schema, .. } => {
                let db = schema.as_ref().map(|cols| {
                    json!({ "schema": cols.iter().map(|c| json!({ "name": c.name, "type": c.kind })).collect::<Vec<_>>() })
                });
                obj([("db", db.into())])
            }
            PageCommand::SetProp { name, value, .. } => {
                let mut props = page.extra.get("props").and_then(Value::as_object).cloned().unwrap_or_default();
                if props.get(name).and_then(prop_text).as_deref() == Some(value.as_str()) {
                    return None;
                }
                props.insert(name.clone(), value.as_str().into());
                obj([("props", Value::Object(props))])
            }
            PageCommand::SetWorkspace { workspace, .. } => {
                if page.workspace() == workspace {
                    return None;
                }
                obj([("workspaceId", workspace.as_str().into())])
            }
        })
    }

    fn page_id(&self) -> &str {
        match self {
            PageCommand::Trash { id }
            | PageCommand::Restore { id }
            | PageCommand::Delete { id }
            | PageCommand::Archive { id }
            | PageCommand::Unarchive { id }
            | PageCommand::Move { id, .. }
            | PageCommand::Edit { id, .. }
            | PageCommand::SetFavorite { id, .. }
            | PageCommand::SetTemplate { id, .. }
            | PageCommand::SetIcon { id, .. }
            | PageCommand::SetCover { id, .. }
            | PageCommand::SetCoverImage { id, .. }
            | PageCommand::ApplyTemplateLook { id, .. }
            | PageCommand::SetSubject { id, .. }
            | PageCommand::SetDb { id, .. }
            | PageCommand::SetProp { id, .. }
            | PageCommand::SetWorkspace { id, .. } => id,
        }
    }
}

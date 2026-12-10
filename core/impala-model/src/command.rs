//! Schreibende Seite der Events: typisierte Befehle → geprüftes Event. Eine Quelle für die
//! Payloads, die heute die PWA (`web/app*.js`) und die FFI-Hülle je selbst bauen.
//!
//! Die Payloads müssen byte-gleich zu den bisherigen bleiben: Sie werden synchronisiert, und
//! ältere Apps lesen sie (Tests unten mit dem genauen JSON-Text, Schlüsselreihenfolge inklusive).
//! Begonnen mit den Seiten-Änderungen über `pageUpdate` (Plan: `docs/FFI-ZIELBILD.md` §2.1).

use serde_json::{Map, Value, json};

use crate::types::{Page, State};

/// Spalte einer Vorlesungsübersicht (`db.schema`); `kind` ist der Notion-Typ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbColumn {
    pub name: String,
    pub kind: String,
}

/// Eine Nutzerabsicht, die höchstens ein Event erzeugt.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Seite (samt Unterseiten) in den Papierkorb.
    PageTrash { id: String },
    /// Aus dem Papierkorb zurückholen.
    PageRestore { id: String },
    /// Endgültig löschen.
    PageDelete { id: String },
    /// Seite samt Unterseiten ins Archiv.
    PageArchive { id: String },
    /// Aus dem Archiv zurückholen.
    PageUnarchive { id: String },
    /// Unter neue Eltern (`None`: Wurzel) verschieben, auf Wunsch mit neuem Sortierwert.
    PageMove { id: String, parent: Option<String>, order: Option<f64> },
    /// Titel und/oder Inhalt ändern (`None` = unverändert; beides `None`: kein Event).
    PageEdit { id: String, title: Option<String>, content: Option<String> },
    /// Seite als Favorit markieren oder die Markierung entfernen.
    PageSetFavorite { id: String, favorite: bool },
    /// Seite als Vorlage markieren oder die Markierung entfernen.
    PageSetTemplate { id: String, is_template: bool },
    /// Symbol setzen; `None` oder leer entfernt es.
    PageSetIcon { id: String, icon: Option<String> },
    /// Farb- bzw. Muster-Cover (`None` oder leer: keins). Ein eigenes Cover-Bild entfällt dabei.
    PageSetCover { id: String, cover: Option<String> },
    /// Eigenes Cover-Bild (Kennung des gespeicherten Blobs); ein Farb-Cover entfällt dabei.
    PageSetCoverImage { id: String, image: String },
    /// Symbol und Schlagwörter einer Vorlage übernehmen. Ohne Symbol bleibt das alte.
    PageApplyTemplateLook { id: String, icon: Option<String>, tags: Vec<String> },
    /// Fach festlegen oder mit `None`/leer zurück auf automatisch. Gleicher Wert: kein Event.
    PageSetSubject { id: String, subject: Option<String> },
    /// „Als Vorlesungsübersicht“ (`Some(spalten)`) bzw. „Übersicht aufheben“ (`None`).
    PageSetDb { id: String, schema: Option<Vec<DbColumn>> },
    /// Einen Zellwert setzen; die übrigen Eigenschaften bleiben. Gleicher Wert: kein Event.
    PageSetProp { id: String, name: String, value: String },
}

/// Warum ein Befehl nicht ausgeführt werden darf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rule {
    /// Die Seite gibt es nicht.
    PageNotFound(String),
    /// Eine Seite kann nicht unter sich selbst oder in ihren eigenen Teilbaum.
    IntoOwnSubtree,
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

impl Command {
    /// Prüft den Befehl gegen den Zustand und baut sein Event (Art, Payload).
    /// `Ok(None)`: Der Befehl ändert nichts, es entsteht kein Event.
    pub fn event(&self, state: &State) -> Result<Option<(&'static str, Value)>, Rule> {
        let id = self.page_id();
        let page = state.pages.get(id).ok_or_else(|| Rule::PageNotFound(id.to_owned()))?;
        let only_id = |kind| Some((kind, json!({ "id": id })));
        Ok(match self {
            Command::PageTrash { .. } => only_id("pageTrash"),
            Command::PageRestore { .. } => only_id("pageRestore"),
            Command::PageDelete { .. } => only_id("pageDelete"),
            Command::PageArchive { .. } => only_id("pageArchive"),
            Command::PageUnarchive { .. } => only_id("pageUnarchive"),
            Command::PageMove { parent, order, .. } => {
                if let Some(p) = parent.as_deref().filter(|p| !p.is_empty()) {
                    if !state.pages.contains_key(p) {
                        return Err(Rule::PageNotFound(p.to_owned()));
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

    /// Änderungen über `pageUpdate`; `None`: nichts zu ändern.
    fn patch(&self, page: &Page) -> Option<Map<String, Value>> {
        Some(match self {
            Command::PageTrash { .. }
            | Command::PageRestore { .. }
            | Command::PageDelete { .. }
            | Command::PageArchive { .. }
            | Command::PageUnarchive { .. }
            | Command::PageMove { .. } => return None,
            Command::PageEdit { title, content, .. } => {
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
            Command::PageSetFavorite { favorite, .. } => obj([("favorite", (*favorite).into())]),
            Command::PageSetTemplate { is_template, .. } => obj([("isTemplate", (*is_template).into())]),
            Command::PageSetIcon { icon, .. } => obj([("icon", non_empty(icon).into())]),
            Command::PageSetCover { cover, .. } => obj([("cover", non_empty(cover).into()), ("coverImg", Value::Null)]),
            Command::PageSetCoverImage { image, .. } => obj([("coverImg", image.as_str().into()), ("cover", Value::Null)]),
            Command::PageApplyTemplateLook { icon, tags, .. } => {
                let mut patch = obj([("tags", tags.clone().into())]);
                if let Some(icon) = non_empty(icon) {
                    patch.insert("icon".into(), icon.into());
                }
                patch
            }
            Command::PageSetSubject { subject, .. } => {
                let subject = subject.as_deref().filter(|s| !s.trim().is_empty());
                if truthy_text(page.extra.get("subject")).as_deref() == subject {
                    return None;
                }
                obj([("subject", subject.into())])
            }
            Command::PageSetDb { schema, .. } => {
                let db = schema.as_ref().map(|cols| {
                    json!({ "schema": cols.iter().map(|c| json!({ "name": c.name, "type": c.kind })).collect::<Vec<_>>() })
                });
                obj([("db", db.into())])
            }
            Command::PageSetProp { name, value, .. } => {
                let mut props = page.extra.get("props").and_then(Value::as_object).cloned().unwrap_or_default();
                if props.get(name).and_then(prop_text).as_deref() == Some(value.as_str()) {
                    return None;
                }
                props.insert(name.clone(), value.as_str().into());
                obj([("props", Value::Object(props))])
            }
        })
    }

    fn page_id(&self) -> &str {
        match self {
            Command::PageTrash { id }
            | Command::PageRestore { id }
            | Command::PageDelete { id }
            | Command::PageArchive { id }
            | Command::PageUnarchive { id }
            | Command::PageMove { id, .. }
            | Command::PageEdit { id, .. }
            | Command::PageSetFavorite { id, .. }
            | Command::PageSetTemplate { id, .. }
            | Command::PageSetIcon { id, .. }
            | Command::PageSetCover { id, .. }
            | Command::PageSetCoverImage { id, .. }
            | Command::PageApplyTemplateLook { id, .. }
            | Command::PageSetSubject { id, .. }
            | Command::PageSetDb { id, .. }
            | Command::PageSetProp { id, .. } => id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Event;
    use crate::model::Model;

    /// Seite `p1` mit Fach „Mathe“ und einem Zellwert, daneben `p0`.
    fn state() -> State {
        let mut m = Model::new();
        let events = [
            ("pageCreate", json!({ "id": "p0", "title": "Z" })),
            ("pageCreate", json!({ "id": "p1", "title": "A" })),
            ("pageUpdate", json!({ "id": "p1", "patch": { "subject": "Mathe", "props": { "Note": "1" } } })),
        ];
        for (i, (kind, payload)) in events.into_iter().enumerate() {
            m.apply_local(Model::local_event(kind, payload, &format!("e{i}"), &format!("2026-01-0{}T00:00:00.000Z", i + 1)));
        }
        m.state().clone()
    }

    /// Event als Text; `None`, wenn der Befehl nichts ändert.
    fn text(state: &State, cmd: Command) -> Option<String> {
        let (kind, payload) = cmd.event(state).unwrap()?;
        // Gegenprobe: der Leser des Modells versteht das Event als Änderung derselben Seite.
        match Event::parse(kind, &payload) {
            Event::PageUpdate { id, .. }
            | Event::PageMove { id, .. }
            | Event::PageTrash { id }
            | Event::PageRestore { id }
            | Event::PageDelete { id }
            | Event::PageArchive { id }
            | Event::PageUnarchive { id } => assert_eq!(id.as_deref(), Some("p1")),
            other => panic!("falsch gedeutet: {other:?}"),
        }
        Some(format!("{kind} {}", serde_json::to_string(&payload).unwrap()))
    }

    #[test]
    fn payloads_byte_gleich_wie_bisher() {
        let s = state();
        let id = || "p1".to_owned();
        let t = |cmd| text(&s, cmd).unwrap_or_default();
        let some = |v: &str| Some(v.to_owned());
        assert_eq!(t(Command::PageEdit { id: id(), title: some("T"), content: some("x") }), r#"pageUpdate {"id":"p1","patch":{"title":"T","content":"x"}}"#);
        assert_eq!(t(Command::PageEdit { id: id(), title: None, content: some("x") }), r#"pageUpdate {"id":"p1","patch":{"content":"x"}}"#);
        assert_eq!(t(Command::PageSetFavorite { id: id(), favorite: true }), r#"pageUpdate {"id":"p1","patch":{"favorite":true}}"#);
        assert_eq!(t(Command::PageSetTemplate { id: id(), is_template: false }), r#"pageUpdate {"id":"p1","patch":{"isTemplate":false}}"#);
        assert_eq!(t(Command::PageSetIcon { id: id(), icon: some("⭐") }), r#"pageUpdate {"id":"p1","patch":{"icon":"⭐"}}"#);
        assert_eq!(t(Command::PageSetIcon { id: id(), icon: some("") }), r#"pageUpdate {"id":"p1","patch":{"icon":null}}"#);
        assert_eq!(t(Command::PageSetCover { id: id(), cover: some("blau") }), r#"pageUpdate {"id":"p1","patch":{"cover":"blau","coverImg":null}}"#);
        assert_eq!(t(Command::PageSetCover { id: id(), cover: None }), r#"pageUpdate {"id":"p1","patch":{"cover":null,"coverImg":null}}"#);
        assert_eq!(t(Command::PageSetCoverImage { id: id(), image: "cover:1".into() }), r#"pageUpdate {"id":"p1","patch":{"coverImg":"cover:1","cover":null}}"#);
        assert_eq!(
            t(Command::PageApplyTemplateLook { id: id(), icon: some("📘"), tags: vec!["a".into()] }),
            r#"pageUpdate {"id":"p1","patch":{"tags":["a"],"icon":"📘"}}"#
        );
        assert_eq!(t(Command::PageApplyTemplateLook { id: id(), icon: None, tags: vec![] }), r#"pageUpdate {"id":"p1","patch":{"tags":[]}}"#);
        assert_eq!(t(Command::PageSetSubject { id: id(), subject: some("Physik") }), r#"pageUpdate {"id":"p1","patch":{"subject":"Physik"}}"#);
        assert_eq!(t(Command::PageSetSubject { id: id(), subject: some("  ") }), r#"pageUpdate {"id":"p1","patch":{"subject":null}}"#);
        let cols = vec![DbColumn { name: "Name".into(), kind: "title".into() }];
        assert_eq!(t(Command::PageSetDb { id: id(), schema: Some(cols) }), r#"pageUpdate {"id":"p1","patch":{"db":{"schema":[{"name":"Name","type":"title"}]}}}"#);
        assert_eq!(t(Command::PageSetDb { id: id(), schema: None }), r#"pageUpdate {"id":"p1","patch":{"db":null}}"#);
        assert_eq!(
            t(Command::PageSetProp { id: id(), name: "Raum".into(), value: "HS1".into() }),
            r#"pageUpdate {"id":"p1","patch":{"props":{"Note":"1","Raum":"HS1"}}}"#
        );
    }

    #[test]
    fn lebenszyklus_und_verschieben_byte_gleich() {
        let s = state();
        let id = || "p1".to_owned();
        let t = |cmd| text(&s, cmd).unwrap_or_default();
        assert_eq!(t(Command::PageTrash { id: id() }), r#"pageTrash {"id":"p1"}"#);
        assert_eq!(t(Command::PageRestore { id: id() }), r#"pageRestore {"id":"p1"}"#);
        assert_eq!(t(Command::PageDelete { id: id() }), r#"pageDelete {"id":"p1"}"#);
        assert_eq!(t(Command::PageArchive { id: id() }), r#"pageArchive {"id":"p1"}"#);
        assert_eq!(t(Command::PageUnarchive { id: id() }), r#"pageUnarchive {"id":"p1"}"#);
        assert_eq!(t(Command::PageMove { id: id(), parent: None, order: None }), r#"pageMove {"id":"p1","parentId":null}"#);
        assert_eq!(
            t(Command::PageMove { id: id(), parent: Some("p0".into()), order: Some(1.5) }),
            r#"pageMove {"id":"p1","parentId":"p0","order":1.5}"#
        );
    }

    #[test]
    fn ohne_aenderung_kein_event() {
        let s = state();
        let id = || "p1".to_owned();
        assert_eq!(text(&s, Command::PageEdit { id: id(), title: None, content: None }), None);
        assert_eq!(text(&s, Command::PageSetSubject { id: id(), subject: Some("Mathe".into()) }), None);
        assert_eq!(text(&s, Command::PageSetProp { id: id(), name: "Note".into(), value: "1".into() }), None);
    }

    #[test]
    fn unbekannte_seite_wird_abgelehnt() {
        let cmd = Command::PageSetFavorite { id: "fehlt".into(), favorite: true };
        assert_eq!(cmd.event(&state()), Err(Rule::PageNotFound("fehlt".into())));
        let cmd = Command::PageMove { id: "p1".into(), parent: Some("fehlt".into()), order: None };
        assert_eq!(cmd.event(&state()), Err(Rule::PageNotFound("fehlt".into())));
    }

    #[test]
    fn nicht_in_den_eigenen_teilbaum() {
        let cmd = Command::PageMove { id: "p1".into(), parent: Some("p1".into()), order: None };
        assert_eq!(cmd.event(&state()), Err(Rule::IntoOwnSubtree));
    }
}

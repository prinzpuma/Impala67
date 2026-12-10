//! Schreibende Seite der Events: typisierte Befehle → geprüftes Event. Eine Quelle für die
//! Payloads, die heute die PWA (`web/app*.js`) und die FFI-Hülle je selbst bauen.
//!
//! Die Payloads müssen byte-gleich zu den bisherigen bleiben: Sie werden synchronisiert, und
//! ältere Apps lesen sie (Tests unten mit dem genauen JSON-Text, Schlüsselreihenfolge inklusive).
//! Begonnen mit den kleinen Seiten-Eigenschaften (Plan: `docs/FFI-ZIELBILD.md` §2.1).

use serde_json::{Map, Value, json};

use crate::types::State;

/// Eine Nutzerabsicht, die genau ein Event erzeugt.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Seite als Favorit markieren oder die Markierung entfernen.
    PageSetFavorite { id: String, favorite: bool },
    /// Seite als Vorlage markieren oder die Markierung entfernen.
    PageSetTemplate { id: String, is_template: bool },
    /// Symbol setzen; `None` oder leer entfernt es.
    PageSetIcon { id: String, icon: Option<String> },
    /// Farb- bzw. Muster-Cover (`None` oder leer: keins). Ein eigenes Cover-Bild entfällt dabei.
    PageSetCover { id: String, cover: Option<String> },
    /// Symbol und Schlagwörter einer Vorlage übernehmen. Ohne Symbol bleibt das alte.
    PageApplyTemplateLook { id: String, icon: Option<String>, tags: Vec<String> },
}

/// Warum ein Befehl nicht ausgeführt werden darf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rule {
    /// Die Seite gibt es nicht.
    PageNotFound(String),
}

fn non_empty(v: &Option<String>) -> Option<&str> {
    v.as_deref().filter(|s| !s.is_empty())
}

impl Command {
    /// Prüft den Befehl gegen den aktuellen Zustand.
    pub fn check(&self, state: &State) -> Result<(), Rule> {
        let id = self.page_id();
        if state.pages.contains_key(id) { Ok(()) } else { Err(Rule::PageNotFound(id.to_owned())) }
    }

    /// Event-Art und Payload, wie sie ins Log gehen.
    pub fn to_event(&self) -> (&'static str, Value) {
        let mut patch = Map::new();
        match self {
            Command::PageSetFavorite { favorite, .. } => {
                patch.insert("favorite".into(), (*favorite).into());
            }
            Command::PageSetTemplate { is_template, .. } => {
                patch.insert("isTemplate".into(), (*is_template).into());
            }
            Command::PageSetIcon { icon, .. } => {
                patch.insert("icon".into(), non_empty(icon).into());
            }
            Command::PageSetCover { cover, .. } => {
                patch.insert("cover".into(), non_empty(cover).into());
                patch.insert("coverImg".into(), Value::Null);
            }
            Command::PageApplyTemplateLook { icon, tags, .. } => {
                patch.insert("tags".into(), tags.clone().into());
                if let Some(icon) = non_empty(icon) {
                    patch.insert("icon".into(), icon.into());
                }
            }
        }
        ("pageUpdate", json!({ "id": self.page_id(), "patch": patch }))
    }

    fn page_id(&self) -> &str {
        match self {
            Command::PageSetFavorite { id, .. }
            | Command::PageSetTemplate { id, .. }
            | Command::PageSetIcon { id, .. }
            | Command::PageSetCover { id, .. }
            | Command::PageApplyTemplateLook { id, .. } => id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Event;

    fn text(cmd: Command) -> String {
        let (kind, payload) = cmd.to_event();
        // Gegenprobe: der Leser des Modells versteht das Event als Änderung derselben Seite.
        match Event::parse(kind, &payload) {
            Event::PageUpdate { id, .. } => assert_eq!(id.as_deref(), Some("p1")),
            other => panic!("falsch gedeutet: {other:?}"),
        }
        format!("{kind} {}", serde_json::to_string(&payload).unwrap())
    }

    #[test]
    fn payloads_byte_gleich_wie_bisher() {
        let id = || "p1".to_owned();
        assert_eq!(text(Command::PageSetFavorite { id: id(), favorite: true }), r#"pageUpdate {"id":"p1","patch":{"favorite":true}}"#);
        assert_eq!(text(Command::PageSetTemplate { id: id(), is_template: false }), r#"pageUpdate {"id":"p1","patch":{"isTemplate":false}}"#);
        assert_eq!(text(Command::PageSetIcon { id: id(), icon: Some("⭐".into()) }), r#"pageUpdate {"id":"p1","patch":{"icon":"⭐"}}"#);
        assert_eq!(text(Command::PageSetIcon { id: id(), icon: Some(String::new()) }), r#"pageUpdate {"id":"p1","patch":{"icon":null}}"#);
        assert_eq!(text(Command::PageSetCover { id: id(), cover: Some("blau".into()) }), r#"pageUpdate {"id":"p1","patch":{"cover":"blau","coverImg":null}}"#);
        assert_eq!(text(Command::PageSetCover { id: id(), cover: None }), r#"pageUpdate {"id":"p1","patch":{"cover":null,"coverImg":null}}"#);
        assert_eq!(
            text(Command::PageApplyTemplateLook { id: id(), icon: Some("📘".into()), tags: vec!["a".into()] }),
            r#"pageUpdate {"id":"p1","patch":{"tags":["a"],"icon":"📘"}}"#
        );
        assert_eq!(
            text(Command::PageApplyTemplateLook { id: id(), icon: None, tags: vec![] }),
            r#"pageUpdate {"id":"p1","patch":{"tags":[]}}"#
        );
    }

    #[test]
    fn unbekannte_seite_wird_abgelehnt() {
        let state = State::default();
        let cmd = Command::PageSetFavorite { id: "fehlt".into(), favorite: true };
        assert_eq!(cmd.check(&state), Err(Rule::PageNotFound("fehlt".into())));
    }
}

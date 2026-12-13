//! Karten-Befehle wie die Anki-Ansicht und der Papierkorb der PWA (`web/app-click-anki.js`,
//! `web/app-click-pages.js`, `web/extras.js`). Bewerten und Rückgängig: `review.rs`, Anlegen: `create.rs`.

use impala_srs::{Srs, Timestamp};
use serde_json::{Map, Value, json};

use super::{Command, Out, Rule};
use crate::types::State;

/// Karten-Befehle; die Karte muss existieren.
#[derive(Debug, Clone, PartialEq)]
pub enum CardCommand {
    /// Archivieren (verschwindet aus Lernen und Liste, bleibt erhalten).
    Archive {
        id: String,
    },
    Unarchive {
        id: String,
    },
    /// In den Papierkorb.
    Trash {
        id: String,
    },
    /// Aus dem Papierkorb holen (ein gelöschter Stapel wird dabei wieder angelegt).
    Restore {
        id: String,
    },
    /// Endgültig löschen. Abweichung von der PWA: nur aus dem Papierkorb heraus; so löscht ein
    /// verirrter Aufruf keine lebende Karte.
    Delete {
        id: String,
    },
    /// Aussetzen oder wieder freigeben.
    SetSuspended {
        id: String,
        suspended: bool,
    },
    /// Lernstand zurücksetzen: wieder neu ab `now`, nicht ausgesetzt, ohne Leech-Markierung
    /// (wie das Werkzeug `reset_flashcards` der PWA).
    Reset {
        id: String,
        now: Timestamp,
    },
    /// Vorder-/Rückseite und Stapel ändern (`None` = unverändert, leerer Stapel zählt als `None`).
    /// Einen neuen Stapel legt die Hülle vorher an. Nichts zu ändern: kein Event.
    Edit {
        id: String,
        front: Option<String>,
        back: Option<String>,
        deck: Option<String>,
    },
}

impl CardCommand {
    fn id(&self) -> &str {
        match self {
            CardCommand::Archive { id }
            | CardCommand::Unarchive { id }
            | CardCommand::Trash { id }
            | CardCommand::Restore { id }
            | CardCommand::Delete { id }
            | CardCommand::SetSuspended { id, .. }
            | CardCommand::Reset { id, .. }
            | CardCommand::Edit { id, .. } => id,
        }
    }
}

impl Command for CardCommand {
    fn event(&self, state: &State) -> Result<Option<Out>, Rule> {
        let id = self.id();
        let card = state.cards.get(id).ok_or_else(|| Rule::not_found("card", id))?;
        let only_id = |kind| Ok(Some((kind, json!({ "id": id }))));
        let update = |patch: Value| Ok(Some(("cardUpdate", json!({ "id": id, "patch": patch }))));
        match self {
            CardCommand::Archive { .. } => only_id("cardArchive"),
            CardCommand::Unarchive { .. } => only_id("cardUnarchive"),
            CardCommand::Trash { .. } => only_id("cardTrash"),
            CardCommand::Restore { .. } => only_id("cardRestore"),
            CardCommand::Delete { .. } => {
                if !card.is_trashed() {
                    return Err(Rule::Invalid("Die Karte liegt nicht im Papierkorb".into()));
                }
                only_id("cardDelete")
            }
            CardCommand::SetSuspended { suspended, .. } => update(json!({ "suspended": suspended })),
            CardCommand::Reset { now, .. } => {
                let srs = serde_json::to_value(Srs::new(*now)).map_err(|e| Rule::Invalid(e.to_string()))?;
                update(json!({ "srs": srs, "leech": false, "suspended": false }))
            }
            CardCommand::Edit { front, back, deck, .. } => {
                let mut patch = Map::new();
                for (k, v) in [("front", front), ("back", back)] {
                    if let Some(v) = v {
                        patch.insert(k.into(), v.as_str().into());
                    }
                }
                if let Some(d) = card_deck(deck) {
                    patch.insert("deck".into(), d.into());
                }
                if patch.is_empty() { Ok(None) } else { update(Value::Object(patch)) }
            }
        }
    }
}

/// Stapel einer Karten-Änderung: leer oder nur Leerzeichen zählt als „unverändert“.
pub fn card_deck(deck: &Option<String>) -> Option<&str> {
    deck.as_deref().filter(|d| !d.trim().is_empty())
}

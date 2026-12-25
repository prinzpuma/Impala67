//! Schreibende Seite der Events: typisierte Befehle → geprüftes Event. Eine Quelle für die
//! Payloads und Regeln, die bisher die PWA (`web/app*.js`) und die FFI-Hülle je selbst bauten.
//!
//! Die Payloads müssen byte-gleich zu den bisherigen bleiben: Sie werden synchronisiert, und
//! ältere Apps lesen sie (Tests mit dem genauen JSON-Text, Schlüsselreihenfolge inklusive).
//! Plan: `docs/FFI-ZIELBILD.md` §2.1.

use serde_json::Value;

use crate::types::State;

mod app;
mod article;
mod card;
pub mod chat_message;
mod create;
mod deck;
mod heft;
mod page;
mod page_save;
mod purge;
mod records;
mod review;
mod shelf;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_app;

pub use app::*;
pub use article::*;
pub use card::*;
pub use create::*;
pub use deck::*;
pub use heft::heft_blob;
pub use page::*;
pub use page_save::PageSave;
pub(crate) use page_save::conflict_copy_title;
pub use purge::{Purge, delete_all_cards, empty_card_trash, purge_deck};
pub use records::*;
pub use review::*;
pub use shelf::*;

/// Event-Art und Payload, wie sie ins Log gehen.
pub type Out = (&'static str, Value);

/// Eine Nutzerabsicht, die höchstens ein Event erzeugt.
pub trait Command {
    /// Prüft den Befehl gegen den Zustand und baut sein Event.
    /// `Ok(None)`: Der Befehl ändert nichts, es entsteht kein Event.
    fn event(&self, state: &State) -> Result<Option<Out>, Rule>;
}

/// Warum ein Befehl nicht ausgeführt werden darf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rule {
    /// Den Eintrag gibt es nicht (`kind`: `page`, `deck`, `card` …). Ein Stapel gilt als vorhanden,
    /// wenn er angelegt ist oder Karten trägt.
    NotFound { kind: &'static str, id: String },
    /// Eine Seite kann nicht unter sich selbst oder in ihren eigenen Teilbaum.
    IntoOwnSubtree,
    /// Nicht erlaubt; die Meldung ist für den Nutzer.
    Invalid(String),
}

impl Rule {
    pub fn not_found(kind: &'static str, id: impl Into<String>) -> Rule {
        Rule::NotFound { kind, id: id.into() }
    }
}

//! Schreibende Seite der Events: typisierte Befehle → geprüftes Event. Eine Quelle für die
//! Payloads und Regeln, die bisher die PWA (`web/app*.js`) und die FFI-Hülle je selbst bauten.
//!
//! Die Payloads müssen byte-gleich zu den bisherigen bleiben: Sie werden synchronisiert, und
//! ältere Apps lesen sie (Tests mit dem genauen JSON-Text, Schlüsselreihenfolge inklusive).
//! Plan: `docs/FFI-ZIELBILD.md` §2.1.

use serde_json::Value;

use crate::types::State;

mod card;
mod deck;
mod page;
#[cfg(test)]
mod tests;

pub use card::*;
pub use deck::*;
pub use page::*;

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
    /// Die Seite gibt es nicht.
    PageNotFound(String),
    /// Eine Seite kann nicht unter sich selbst oder in ihren eigenen Teilbaum.
    IntoOwnSubtree,
    /// Den Stapel gibt es nicht (weder angelegt noch von Karten benutzt).
    DeckNotFound(String),
    /// Die Karte gibt es nicht.
    CardNotFound(String),
    /// Nicht erlaubt; die Meldung ist für den Nutzer.
    Invalid(String),
}

//! Massenlöschen der Karten: Papierkorb leeren und die Gefahrenzone „Alle Karteikarten löschen“
//! (`handleDeleteAllCards`). Mehrere Events, erst Stapel, dann Karten (Reihenfolge wie die PWA).

use serde_json::json;

use super::{DECK_SEP, Out};
use crate::types::State;

/// Events eines Massenlöschens und die Zahl der Karten bzw. Einträge, die die Apps melden.
#[derive(Debug, Clone, PartialEq)]
pub struct Purge {
    pub events: Vec<Out>,
    pub count: u64,
}

fn purge(decks: Vec<String>, cards: Vec<String>, count: usize) -> Purge {
    let decks = decks.into_iter().map(|name| ("deckDelete", json!({ "name": name })));
    let cards = cards.into_iter().map(|id| ("cardDelete", json!({ "id": id })));
    Purge { events: decks.chain(cards).collect(), count: count as u64 }
}

/// Papierkorb der Karten leeren: gelöschte Stapel samt Karten und einzelne gelöschte Karten
/// endgültig entfernen. `count`: Zahl der Stapel-Wurzeln und Einzelkarten.
pub fn empty_card_trash(state: &State) -> Purge {
    let decks = state.trashed_deck_roots();
    let cards: Vec<String> = state.orphan_trashed_cards().iter().map(|c| c.id().to_owned()).collect();
    let count = decks.len() + cards.len();
    purge(decks, cards, count)
}

/// Alle Stapel-Wurzeln und Karten samt Lernstand endgültig entfernen, auch aus Archiv und
/// Papierkorb. `count`: Zahl der Karten.
pub fn delete_all_cards(state: &State) -> Purge {
    let roots: Vec<String> = state.decks.keys().filter(|name| !name.contains(DECK_SEP)).cloned().collect();
    let cards: Vec<String> = state.cards.keys().cloned().collect();
    let count = cards.len();
    purge(roots, cards, count)
}

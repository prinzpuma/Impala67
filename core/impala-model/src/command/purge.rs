//! Massenlöschen der Karten: Papierkorb leeren und die Gefahrenzone „Alle Karteikarten löschen“
//! (`handleDeleteAllCards`). Mehrere Events, erst Stapel, dann Karten (Reihenfolge wie die PWA).

use serde_json::json;

use super::{DECK_SEP, Out, Rule};
use crate::tree::deck_in_tree;
use crate::types::State;

/// Events eines Massenlöschens und die Zahl der Karten bzw. Einträge, die die Apps melden.
#[derive(Debug, Clone, PartialEq)]
pub struct Purge {
    pub events: Vec<Out>,
    pub count: u64,
}

/// Einen Stapel im Papierkorb samt Unterstapeln und Karten endgültig löschen. Liegt inzwischen wieder
/// etwas Aktives darin (neuer Unterstapel, hierher verschobene Karte), bleibt es erhalten: `deckDelete`
/// nähme den ganzen Teilbaum mit. Dann verschwindet nur, was wirklich im Papierkorb lag, und die
/// Stapel darüber kommen mit `deckCreate` leer zurück.
pub fn purge_deck(state: &State, root: &str) -> Result<Vec<Out>, Rule> {
    let tree = || state.decks.iter().filter(|(name, _)| deck_in_tree(name, root));
    if !tree().any(|(_, d)| d.is_trashed()) {
        return Err(Rule::Invalid("Der Stapel liegt nicht im Papierkorb".into()));
    }
    let live: Vec<&str> = tree()
        .filter(|(_, d)| !d.is_trashed())
        .map(|(name, _)| name.as_str())
        .chain(state.cards.values().filter(|c| !c.is_trashed()).map(|c| c.deck_name()))
        .filter(|name| deck_in_tree(name, root))
        .collect();
    if live.is_empty() {
        return Ok(vec![("deckDelete", json!({ "name": root }))]);
    }
    let (keep, gone): (Vec<&str>, Vec<&str>) = tree()
        .filter(|(_, d)| d.is_trashed())
        .map(|(name, _)| name.as_str())
        .partition(|name| live.iter().any(|l| deck_in_tree(l, name)));
    let roots = gone.iter().filter(|n| !gone.iter().any(|p| p != *n && deck_in_tree(n, p)));
    let cards = state
        .cards
        .values()
        .filter(|c| c.is_trashed() && deck_in_tree(c.deck_name(), root))
        .filter(|c| !gone.iter().any(|g| deck_in_tree(c.deck_name(), g)));
    let mut events: Vec<Out> = roots.map(|name| ("deckDelete", json!({ "name": name }))).collect();
    events.extend(cards.map(|c| ("cardDelete", json!({ "id": c.id() }))));
    events.extend(keep.into_iter().map(|name| ("deckCreate", json!({ "name": name }))));
    Ok(events)
}

/// Papierkorb der Karten leeren: gelöschte Stapel samt Karten und einzelne gelöschte Karten
/// endgültig entfernen. `count`: Zahl der Stapel-Wurzeln und Einzelkarten.
pub fn empty_card_trash(state: &State) -> Purge {
    let decks = state.trashed_deck_roots();
    let cards: Vec<String> = state.orphan_trashed_cards().iter().map(|c| c.id().to_owned()).collect();
    let count = (decks.len() + cards.len()) as u64;
    let mut events: Vec<Out> = decks.iter().filter_map(|name| purge_deck(state, name).ok()).flatten().collect();
    events.extend(cards.into_iter().map(|id| ("cardDelete", json!({ "id": id }))));
    Purge { events, count }
}

/// Alle Stapel-Wurzeln und Karten samt Lernstand endgültig entfernen, auch aus Archiv und
/// Papierkorb. `count`: Zahl der Karten.
pub fn delete_all_cards(state: &State) -> Purge {
    let roots: Vec<String> = state.decks.keys().filter(|name| !name.contains(DECK_SEP)).cloned().collect();
    let cards: Vec<String> = state.cards.keys().cloned().collect();
    let count = cards.len() as u64;
    let decks = roots.into_iter().map(|name| ("deckDelete", json!({ "name": name })));
    let cards = cards.into_iter().map(|id| ("cardDelete", json!({ "id": id })));
    Purge { events: decks.chain(cards).collect(), count }
}

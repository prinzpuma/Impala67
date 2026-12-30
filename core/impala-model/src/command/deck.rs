//! Stapel-Befehle (Pfade mit `::`): anlegen, umbenennen, verschieben, sortieren, duplizieren,
//! Archiv, Papierkorb – mit den Events der PWA (`web/app-click-anki.js`, `web/app-sidebar-events.js`).

use serde_json::json;

use super::{Command, Out, Rule};
use crate::js;
use crate::tree::{deck_in_tree, deck_label};
use crate::types::State;

/// Trennzeichen zwischen Eltern- und Unterstapel.
pub const DECK_SEP: &str = "::";
/// Name des Standard-Stapels (nicht umbenennbar, nicht verschiebbar).
pub const DEFAULT_DECK: &str = "Standard";

/// Name bereinigen: Teile trimmen, leere Teile ablehnen (`"A::"`, `"::B"`, `""`).
pub fn clean_deck_name(raw: &str) -> Result<String, Rule> {
    let parts: Vec<&str> = raw.split(DECK_SEP).map(js::trim).collect();
    if parts.iter().any(|p| p.is_empty()) {
        return Err(Rule::Invalid(format!("Ungültiger Stapelname „{raw}“")));
    }
    Ok(parts.join(DECK_SEP))
}

/// Stapel gibt es, wenn er selbst oder ein Unterstapel angelegt ist oder Karten trägt (Eltern ohne
/// eigenen Eintrag zeigt die PWA auch).
pub fn deck_known(state: &State, name: &str) -> bool {
    state.decks.keys().any(|k| deck_in_tree(k, name)) || state.cards.values().any(|c| deck_in_tree(c.deck_name(), name))
}

/// Name nach dem Verschieben unter `target` (`None`: nach oben).
pub fn deck_moved_name(name: &str, target: Option<&str>) -> String {
    let leaf = deck_label(name);
    target.map_or_else(|| leaf.to_owned(), |t| format!("{t}{DECK_SEP}{leaf}"))
}

/// Standardname der ersten Kopie eines Stapels (`"A::B"` → `"A::B (Kopie)"`).
pub fn deck_default_copy_name(from: &str) -> String {
    let leaf = deck_label(from);
    let prefix = from.rfind(DECK_SEP).map_or("", |i| &from[..i + DECK_SEP.len()]);
    format!("{prefix}{leaf} (Kopie)")
}

/// Nächster freier Kopiename (`"Name (Kopie)"`, `"Name (Kopie 2)"`, …).
pub fn deck_duplicate_name(state: &State, from: &str) -> String {
    let base = deck_default_copy_name(from);
    if !deck_known(state, &base) {
        return base;
    }
    let leaf = deck_label(from);
    let prefix = from.rfind(DECK_SEP).map_or("", |i| &from[..i + DECK_SEP.len()]);
    for n in 2u32.. {
        let candidate = format!("{prefix}{leaf} (Kopie {n})");
        if !deck_known(state, &candidate) {
            return candidate;
        }
    }
    unreachable!()
}

/// Stapel-Befehle; Namen sind bereits bereinigt ([`clean_deck_name`]).
#[derive(Debug, Clone, PartialEq)]
pub enum DeckCommand {
    /// Anlegen; lag er im Papierkorb, kommt er zurück. Gibt es ihn schon: kein Event.
    Create {
        name: String,
    },
    /// Vor einer neuen oder verschobenen Karte: `deckCreate`, wenn es den Stapel unter genau diesem
    /// Namen weder als Eintrag noch an einer Karte gibt oder er im Papierkorb liegt. Dann kommt nur der
    /// Stapel selbst zurück (die Karte wäre darin unsichtbar), seine gelöschten Karten nicht.
    Ensure {
        name: String,
    },
    /// Samt Unterstapeln und Karten umbenennen. Der neue Name darf weder vergeben noch Teil des
    /// eigenen Baums sein (die PWA würde zwei Stapel stillschweigend verschmelzen).
    Rename {
        from: String,
        to: String,
    },
    /// Samt Unterstapeln unter `target` hängen (`None`: nach oben).
    Move {
        name: String,
        target: Option<String>,
    },
    /// Sortierwert unter den Geschwistern setzen.
    SetOrder {
        name: String,
        order: u64,
    },
    /// Samt Unterstapeln und aktiven Karten kopieren.
    Duplicate {
        name: String,
    },
    /// Samt Unterstapeln archivieren (Karten bleiben, werden aber nicht gelernt).
    Archive {
        name: String,
    },
    Unarchive {
        name: String,
    },
    /// Samt Unterstapeln und Karten in den Papierkorb.
    Trash {
        name: String,
    },
    /// Samt Unterstapeln und Karten aus dem Papierkorb holen.
    Restore {
        name: String,
    },
}

impl Command for DeckCommand {
    fn event(&self, state: &State) -> Result<Option<Out>, Rule> {
        let known = |name: &str| {
            if deck_known(state, name) { Ok(()) } else { Err(Rule::not_found("deck", name)) }
        };
        let invalid = |msg: String| Err(Rule::Invalid(msg));
        let named = |kind, name: &str| Ok(Some((kind, json!({ "name": name }))));
        match self {
            DeckCommand::Create { name } => {
                // Sonst geschähe sichtbar nichts bzw. der neue Unterstapel läge gleich mit im Archiv.
                if state.is_deck_archived(name) {
                    return invalid(format!("Der Stapel „{name}“ liegt im Archiv"));
                }
                if state.decks.get(name).is_some_and(|d| d.is_trashed()) {
                    named("deckRestore", name)
                } else if !deck_known(state, name) {
                    named("deckCreate", name)
                } else {
                    Ok(None)
                }
            }
            DeckCommand::Ensure { name } => {
                let exists = match state.decks.get(name) {
                    Some(deck) => !deck.is_trashed(),
                    None => name == DEFAULT_DECK || state.cards.values().any(|c| c.deck_name() == name),
                };
                if exists { Ok(None) } else { named("deckCreate", name) }
            }
            DeckCommand::Rename { from, to } => {
                known(from)?;
                if from == DEFAULT_DECK {
                    return invalid("Der Standard-Stapel lässt sich nicht umbenennen".into());
                }
                if from == to {
                    return Ok(None);
                }
                if deck_in_tree(to, from) || deck_known(state, to) {
                    return invalid(format!("Der Stapelname „{to}“ ist nicht verfügbar"));
                }
                Ok(Some(("deckRename", json!({ "from": from, "to": to }))))
            }
            DeckCommand::Move { name, target } => {
                known(name)?;
                if name == DEFAULT_DECK {
                    return invalid("Der Standard-Stapel lässt sich nicht verschieben".into());
                }
                if target.as_deref().is_some_and(|t| deck_in_tree(t, name)) {
                    return invalid("Ein Stapel lässt sich nicht in sich selbst verschieben".into());
                }
                let new_name = deck_moved_name(name, target.as_deref());
                if new_name != *name && deck_known(state, &new_name) {
                    return invalid(format!("Der Stapelname „{new_name}“ ist nicht verfügbar"));
                }
                Ok(Some(("deckMove", json!({ "from": name, "target": target }))))
            }
            DeckCommand::SetOrder { name, order } => {
                known(name)?;
                Ok(Some(("deckReorder", json!({ "name": name, "order": order }))))
            }
            DeckCommand::Duplicate { name } => {
                known(name)?;
                let to = deck_duplicate_name(state, name);
                if to == deck_default_copy_name(name) {
                    named("deckDuplicate", name)
                } else {
                    Ok(Some(("deckDuplicate", json!({ "name": name, "to": to }))))
                }
            }
            DeckCommand::Archive { name } => known(name).and_then(|()| named("deckArchive", name)),
            DeckCommand::Unarchive { name } => known(name).and_then(|()| named("deckUnarchive", name)),
            DeckCommand::Trash { name } => known(name).and_then(|()| named("deckTrash", name)),
            DeckCommand::Restore { name } => known(name).and_then(|()| named("deckRestore", name)),
        }
    }
}

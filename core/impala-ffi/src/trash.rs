//! Papierkorb in einem Aufruf: Seiten, Stapel und einzelne Karten mit Löschdatum (`renderTrash` der PWA).

use crate::views::summary;
use crate::{CoreError, ImpalaCore, PageSummary};

/// Längste Kartenvorschau in Zeichen (wie die PWA).
const CARD_PREVIEW: usize = 60;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TrashedPage {
    pub page: PageSummary,
    /// Gelöscht am (ISO); bei Altbestand die letzte Änderung.
    pub trashed_at: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TrashedDeck {
    /// Voller Name der Wurzel; Unterstapel liegen mit darin.
    pub name: String,
    /// Gelöschte Karten im ganzen Teilbaum.
    pub cards: u64,
    pub trashed_at: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TrashedCard {
    pub id: String,
    /// Vorderseite als eine lesbare, gekürzte Zeile; nie leer.
    pub preview: String,
    pub deck: String,
    pub trashed_at: String,
}

/// Alles im Papierkorb, neueste zuerst. Karten gelöschter Stapel stecken nur in deren Zahl.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Trash {
    pub pages: Vec<TrashedPage>,
    pub decks: Vec<TrashedDeck>,
    pub cards: Vec<TrashedCard>,
}

#[uniffi::export]
impl ImpalaCore {
    // funktion: shell.papierkorb-filter
    pub fn trash(&self) -> Trash {
        let inner = self.read();
        let state = inner.model.state();
        let or_empty = |at: &Option<String>| at.clone().unwrap_or_default();
        Trash {
            pages: (state.trashed_pages().into_iter())
                .map(|p| TrashedPage {
                    page: summary(p),
                    trashed_at: (p.trashed_at.clone().filter(|at| !at.is_empty())).unwrap_or_else(|| or_empty(&p.updated)),
                })
                .collect(),
            decks: (state.trashed_deck_roots().into_iter())
                .map(|name| TrashedDeck {
                    cards: state.trashed_cards_in_deck_tree(&name),
                    trashed_at: state.decks.get(&name).map(|d| or_empty(&d.trashed_at)).unwrap_or_default(),
                    name,
                })
                .collect(),
            cards: (state.orphan_trashed_cards().into_iter())
                .map(|c| TrashedCard {
                    id: c.id().to_owned(),
                    preview: preview(c.front()),
                    deck: c.deck_name().to_owned(),
                    trashed_at: or_empty(&c.trashed_at),
                })
                .collect(),
        }
    }

    /// Papierkorb ganz leeren: Seiten, Stapel samt Karten und einzelne Karten. Liefert die Zahl der Einträge.
    pub fn empty_trash(&self) -> Result<u64, CoreError> {
        Ok(u64::from(self.empty_page_trash()?) + self.empty_card_trash()?)
    }
}

fn preview(front: &str) -> String {
    let line = impala_markdown::card_line(front);
    if line.is_empty() {
        return "(leere Vorderseite)".to_owned();
    }
    match line.char_indices().nth(CARD_PREVIEW) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_and_empties_everything() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let page = core.create_page("Notiz".into(), "".into(), None, None).unwrap();
        core.create_deck("Bio".into()).unwrap();
        core.create_card("Zelle".into(), "x".into(), Some("Bio".into()), None).unwrap();
        let single = core.create_card("**Kraft** ".repeat(20), "F".into(), Some("Physik".into()), None).unwrap();
        core.trash_page(page.clone()).unwrap();
        core.trash_deck("Bio".into()).unwrap();
        core.trash_card(single.clone()).unwrap();

        let trash = core.trash();
        assert_eq!((trash.pages[0].page.id.as_str(), trash.pages[0].trashed_at.is_empty()), (page.as_str(), false));
        assert_eq!((trash.decks[0].name.as_str(), trash.decks[0].cards), ("Bio", 1));
        assert!(!trash.decks[0].trashed_at.is_empty());
        assert_eq!(trash.cards.len(), 1);
        assert_eq!((trash.cards[0].id.as_str(), trash.cards[0].deck.as_str()), (single.as_str(), "Physik"));
        assert_eq!(trash.cards[0].preview.chars().count(), CARD_PREVIEW + 1);

        assert_eq!(core.empty_trash().unwrap(), 3);
        assert_eq!(core.trash(), Trash { pages: vec![], decks: vec![], cards: vec![] });
    }
}

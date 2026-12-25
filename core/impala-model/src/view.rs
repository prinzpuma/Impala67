//! Schnappschuss des Modells zum Lesen ([`ModelView`]).
//!
//! Die nativen Apps lesen aus einem Schnappschuss statt unter der Kern-Sperre: Ein langer
//! Schreiber (Sync-Import, Checkpoint) hält die Oberfläche so nie auf. Der Schnappschuss enthält
//! nur, was Lesende brauchen – den Zustand –, nicht die Buchführung des Modells
//! (Reihenfolge, Checkpoint-Stand), die jedes Event ändert.

use crate::conflict::CONFLICT_PREFIX;
use crate::types::{Page, State};

/// Unveränderlicher Stand des Modells; `clone()` und Erzeugen kosten nur Zählerstände.
#[derive(Debug, Clone, Default)]
pub struct ModelView {
    state: State,
    revision: u64,
    replay_ordered: bool,
}

impl ModelView {
    pub(crate) fn new(
        state: State,
        revision: u64,
        replay_ordered: bool,
    ) -> Self {
        ModelView { state, revision, replay_ordered }
    }

    /// Wie [`crate::Model::replay_ordered`].
    pub fn replay_ordered(&self) -> bool {
        self.replay_ordered
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Wie [`crate::Model::revision`] zum Zeitpunkt des Schnappschusses.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// „Zuletzt bearbeitet“ – eine Regel für Startseite, Link-Menü und Befehlspalette: aktive Seiten
    /// ohne Konfliktkopien, die `keep` gelten lässt, neueste Änderung (bei Heften auch die Striche) zuerst.
    pub fn recent_pages(&self, limit: usize, keep: impl Fn(&Page) -> bool) -> Vec<&Page> {
        recent_pages(&self.state, limit, keep)
    }
}

pub(crate) fn recent_pages<'a>(
    state: &'a State,
    limit: usize,
    keep: impl Fn(&Page) -> bool,
) -> Vec<&'a Page> {
    let mut pages: Vec<&Page> = state
        .active_pages()
        .into_iter()
        // Am Titel, nicht an der ID: „Beide behalten“ benennt die Kopie um, danach ist sie eine normale Seite.
        .filter(|p| !p.title().starts_with(CONFLICT_PREFIX) && keep(p))
        .collect();
    pages.sort_by(|a, b| b.updated().cmp(a.updated()));
    pages.truncate(limit);
    pages
}

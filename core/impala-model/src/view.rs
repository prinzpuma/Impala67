//! Schnappschuss des Modells zum Lesen ([`ModelView`]).
//!
//! Die nativen Apps lesen aus einem Schnappschuss statt unter der Kern-Sperre: Ein langer
//! Schreiber (Sync-Import, Checkpoint) hält die Oberfläche so nie auf. Der Schnappschuss enthält
//! nur, was Lesende brauchen – den Zustand und die Heft-Zeitstempel –, nicht die Buchführung des
//! Modells (Reihenfolge, Checkpoint-Stand), die jedes Event ändert.

use std::collections::HashMap;

use impala_shared::Shared;

use crate::conflict::CONFLICT_PREFIX;
use crate::types::{Page, State};

/// Unveränderlicher Stand des Modells; `clone()` und Erzeugen kosten nur Zählerstände.
#[derive(Debug, Clone, Default)]
pub struct ModelView {
    state: State,
    heft_updated: Shared<HashMap<String, String>>,
    revision: u64,
    replay_ordered: bool,
}

impl ModelView {
    pub(crate) fn new(
        state: State,
        heft_updated: Shared<HashMap<String, String>>,
        revision: u64,
        replay_ordered: bool,
    ) -> Self {
        ModelView { state, heft_updated, revision, replay_ordered }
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

    /// Effektiver Änderungszeitpunkt einer Seite (bei Heften auch die Striche).
    pub fn page_updated<'a>(&'a self, page: &'a Page) -> &'a str {
        page_updated(&self.heft_updated, page)
    }

    /// Zeitpunkt des letzten Heft-Events (`None` ohne Heft-Dokument oder ohne Zeit) – ohne die übrigen
    /// Kennzahlen aus [`crate::Model::heft_meta`], die dafür jeden Strich zählen.
    pub fn heft_updated(&self, page_id: &str) -> Option<&str> {
        self.state.hefte.get(page_id)?;
        self.heft_updated.get(page_id).map(String::as_str).filter(|t| !t.is_empty())
    }

    /// „Zuletzt bearbeitet“ – eine Regel für Startseite, Link-Menü und Befehlspalette: aktive Seiten
    /// ohne Konfliktkopien, die `keep` gelten lässt, neueste Änderung (bei Heften auch die Striche) zuerst.
    pub fn recent_pages(&self, limit: usize, keep: impl Fn(&Page) -> bool) -> Vec<&Page> {
        recent_pages(&self.state, &self.heft_updated, limit, keep)
    }
}

/// Bei Heften das Maximum aus Seiten-`updated` und dem Zeitpunkt des letzten Strichs.
pub(crate) fn page_updated<'a>(heft_updated: &'a HashMap<String, String>, page: &'a Page) -> &'a str {
    let p = page.updated();
    match heft_updated.get(page.id()) {
        Some(h) if h.as_str() > p => h.as_str(),
        _ => p,
    }
}

pub(crate) fn recent_pages<'a>(
    state: &'a State,
    heft_updated: &'a HashMap<String, String>,
    limit: usize,
    keep: impl Fn(&Page) -> bool,
) -> Vec<&'a Page> {
    let mut pages: Vec<&Page> = state
        .active_pages()
        .into_iter()
        // Am Titel, nicht an der ID: „Beide behalten“ benennt die Kopie um, danach ist sie eine normale Seite.
        .filter(|p| !p.title().starts_with(CONFLICT_PREFIX) && keep(p))
        .collect();
    pages.sort_by(|a, b| page_updated(heft_updated, b).cmp(page_updated(heft_updated, a)));
    pages.truncate(limit);
    pages
}

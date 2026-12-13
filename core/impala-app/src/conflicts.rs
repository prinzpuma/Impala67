//! Sync-Konflikte der Sitzung: vormerken, offene auflisten, entscheiden (wie der Konflikt-Dialog der
//! PWA, Logik aus `impala_model::conflict`). Der Import merkt sich die gefundenen Konflikte mit
//! Details in der Datenbank (Meta `pendingConflicts`, in der PWA `impala67_pending_conflicts` im
//! localStorage). Einträge, deren Kopie auf einem anderen Gerät schon erledigt wurde, fallen weg.

use impala_model::State;
use impala_model::command::Rule;
use impala_model::conflict::{Conflict, Resolution, ResolveError, merge_pending};
use impala_storage::{Error, Storage, Write};
use serde_json::Value;

use crate::{AppError, Session};

/// Meta-Schlüssel der offenen Konflikte.
const PENDING_KEY: &str = "pendingConflicts";
/// Mehr merkt sich die Liste nicht (älteste fallen weg).
const PENDING_MAX: usize = 200;
/// Titelanfang einer Konfliktkopie.
const COPY_PREFIX: &str = "⚠ Konflikt";

/// Die Kopie existiert noch als offene Konfliktseite? Sonst ist der Konflikt erledigt
/// (hier, auf einem anderen Gerät oder durch Löschen).
fn copy_is_open(state: &State, c: &Conflict) -> bool {
    match c.conflict_page_id.as_deref().filter(|id| !id.is_empty()) {
        Some(id) => state.pages.get(id).is_some_and(|p| !p.is_trashed() && p.title().starts_with(COPY_PREFIX)),
        None => true,
    }
}

/// Vorgemerkte Konflikte. Ein Lesefehler der Ablage ist ein Fehler (wer danach schreibt, würde
/// sonst alle Vormerkungen löschen); ein beschädigter Eintrag gilt als leer (die Alt-Kopien
/// bleiben auffindbar).
fn pending_conflicts(storage: &(impl Storage + ?Sized)) -> Result<Vec<Conflict>, Error> {
    let raw = storage.meta(PENDING_KEY)?;
    Ok(match raw.and_then(|r| serde_json::from_str::<Value>(&r).ok()) {
        Some(Value::Array(list)) => {
            list.into_iter().filter_map(|v| v.as_object().cloned()).map(Conflict::from_object).collect()
        }
        _ => Vec::new(),
    })
}

/// Offene Konflikte: vorgemerkte (aus `storage`), mit fehlenden Texten aus `state` ergänzt. Frei
/// statt an der Sitzung, damit die Apps sie aus einem Schnappschuss und einer Lese-Verbindung
/// lesen können, ohne auf die Kern-Sperre zu warten.
pub fn open_conflicts(storage: &(impl Storage + ?Sized), state: &State) -> Vec<Conflict> {
    // Nur Anzeige: Liest die Ablage nicht, bleibt die Liste leer.
    pending_conflicts(storage)
        .unwrap_or_default()
        .into_iter()
        .filter(|c| copy_is_open(state, c))
        .map(|c| c.with_texts_from(state))
        .collect()
}

impl Session {
    fn pending_conflicts(&self) -> Result<Vec<Conflict>, Error> {
        pending_conflicts(&self.storage)
    }

    fn save_pending(&mut self, list: &[Conflict]) -> Result<(), Error> {
        let skip = list.len().saturating_sub(PENDING_MAX);
        let value = (!list.is_empty())
            .then(|| Value::Array(list[skip..].iter().map(|c| Value::Object(c.to_object())).collect()).to_string());
        self.storage.apply(vec![Write::SetMeta(PENDING_KEY.into(), value)])?;
        Ok(())
    }

    /// Vom Import gefundene Konflikte vormerken (`mergePendingConflicts`).
    pub fn remember_conflicts(&mut self, found: Vec<Conflict>) -> Result<(), Error> {
        if found.is_empty() {
            return Ok(());
        }
        let merged = merge_pending(self.pending_conflicts()?, found);
        self.save_pending(&merged)
    }

    /// Offene Konflikte: vorgemerkte, mit fehlenden Texten aus dem Zustand ergänzt.
    pub fn open_conflicts(&self) -> Vec<Conflict> {
        open_conflicts(&self.storage, self.model.state())
    }

    /// Konflikt `key` entscheiden und aus der Liste nehmen.
    pub fn resolve_conflict(&mut self, key: &str, how: Resolution) -> Result<(), AppError> {
        let Some(conflict) = self.open_conflicts().into_iter().find(|c| c.key() == key) else {
            return Err(Rule::not_found("conflict", key).into());
        };
        if !conflict.choices().iter().any(|ch| ch.resolution == how) {
            return Err(Rule::Invalid("Diese Entscheidung gibt es für den Konflikt nicht".into()).into());
        }
        let events = conflict.resolve(self.model.state(), how).map_err(|e| match e {
            ResolveError::CopyMissing => AppError::Blocked {
                code: "conflict_copy_missing",
                message: "Die gerettete Kopie fehlt. Es wurde nichts geändert.",
            },
            ResolveError::LoserMissing => AppError::Blocked {
                code: "conflict_loser_missing",
                message: "Der andere Stand ist nicht mehr vorhanden. Es wurde nichts geändert.",
            },
        })?;
        // Vor dem Ändern lesen: Scheitert das, bleibt alles unverändert.
        let rest: Vec<Conflict> = self.pending_conflicts()?.into_iter().filter(|c| c.key() != key).collect();
        for (kind, payload) in events {
            self.dispatch(&kind, payload)?;
        }
        // Quittieren: aus der Liste nehmen (sonst käme derselbe Dialog nach dem Neustart wieder).
        Ok(self.save_pending(&rest)?)
    }
}

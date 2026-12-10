//! Lokalen Speicher sauber halten (wie `DB.compactLocalIfDue` und `DB.storageCheck` der PWA):
//! Event-Log kompaktieren – samt Heft-Bildern, die kein Heft mehr zeigt – und auf Nachfrage
//! prüfen, ob etwas doppelt oder verwaist liegt.

use std::collections::HashSet;

use impala_srs::Timestamp;
use impala_storage::{BlobKeep, Compacted, Error, StorageCheck, StorageExt};

use crate::Session;

/// Schonfrist: neuere Bilder und Heft-Events zählen immer (Rückgängig, Heft-Versionen, Geräte,
/// deren Änderungen noch nicht angekommen sind).
const HEFT_BLOB_GRACE_MS: i64 = 7 * 24 * 60 * 60 * 1000;

impl Session {
    /// Bilder, die ein Heft gerade zeigt, plus Schonfrist – nur, wenn der Zustand sortiert geladen
    /// ist. Sonst `None`: Dann behält die Kompaktierung jedes je referenzierte Bild (alte Regel).
    fn heft_blob_keep(&mut self) -> Option<(HashSet<String>, String)> {
        if !self.model.replay_ordered() {
            return None;
        }
        let live = self.model.state().hefte.referenced_blobs().into_iter().map(str::to_owned).collect();
        let now = Timestamp::parse_iso(&self.clock.now()).map_or(0, Timestamp::millis);
        Some((live, Timestamp::from_millis(now - HEFT_BLOB_GRACE_MS).to_iso()))
    }

    /// Kompaktiert den Log (`force`: sofort, sonst nur wenn fällig). Weggefallene Bilder vergisst
    /// der Zustand; danach gleich ein neuer Checkpoint, sonst spielt der nächste Start alles neu ab.
    pub fn compact_local(&mut self, force: bool) -> Result<usize, Error> {
        // Läuft bei jedem Checkpoint: Nicht fällig → sofort zurück, ohne den Heft-Zustand nach
        // Bildern abzusuchen und ohne WAL-Checkpoint.
        if !force && !self.storage.compact_due()? {
            return Ok(0);
        }
        let now = self.clock.now();
        let keep = self.heft_blob_keep();
        let blobs = keep.as_ref().map(|(live, since)| BlobKeep { live, since });
        let Compacted { dropped, dropped_blobs } = if force {
            self.storage.compact(1, &now, blobs.as_ref())?
        } else {
            self.storage.compact_if_due(&now, blobs.as_ref())?
        };
        if dropped > 0 {
            self.model.forget_heft_blobs(&dropped_blobs);
            self.model.save_checkpoint(&mut self.storage)?;
        }
        // Gelöschte Events und ersetzte Checkpoints geben ihren Platz erst hier frei.
        if force || dropped > 0 {
            self.storage.reclaim()?;
        }
        Ok(dropped)
    }

    /// Kontrolle gegen doppelten oder verwaisten Speicher. Liest alle Bild-Events einmal: nur auf
    /// Nachfrage aufrufen, nie beim Start.
    pub fn storage_check(&mut self) -> Result<StorageCheck, Error> {
        let keep = self.heft_blob_keep();
        let blobs = keep.as_ref().map(|(live, since)| BlobKeep { live, since });
        self.storage.storage_check(blobs.as_ref())
    }
}

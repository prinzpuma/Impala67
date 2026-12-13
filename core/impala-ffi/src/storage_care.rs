//! Lokaler Speicher sauber halten (wie `DB.compactLocalIfDue` und `DB.storageCheck` der PWA);
//! die Regeln stehen in `impala_app` ([`impala_app::Session::compact_local`]), die Texte der
//! Speicher-Kontrolle in `impala_storage` (gleich für PWA, Android und iPad).

use crate::{CoreError, ImpalaCore};

/// Ergebnis von [`ImpalaCore::storage_check`]; im Normalfall alles 0.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct StorageCheckInfo {
    /// Heft-Bilder, die der Checkpoint als Kopie statt als Verweis hält, obwohl sie im Log liegen.
    pub checkpoint_copies: u64,
    pub checkpoint_copies_bytes: u64,
    /// Verweise auf ein Event, das es nicht mehr gibt.
    pub dead_pointers: u64,
    /// Bilder ohne Heftseite, älter als die Schonfrist (fallen bei der nächsten Kompaktierung).
    pub orphan_images: u64,
    pub orphan_images_bytes: u64,
    pub ok: bool,
    /// Zeile „Speicher-Kontrolle“ in den Einstellungen.
    pub text: String,
}

#[uniffi::export]
impl ImpalaCore {
    /// Event-Log jetzt verdichten (Speicher-Einstellungen); liefert die Zahl entfernter Events.
    pub fn compact_local(&self) -> Result<u64, CoreError> {
        Ok(self.lock().compact_local(true)? as u64)
    }

    /// Kontrolle gegen doppelten oder verwaisten Speicher (Speicheranzeige). Liest alle Bild-Events
    /// einmal: nur auf Nachfrage aufrufen, nie beim Start.
    pub fn storage_check(&self) -> Result<StorageCheckInfo, CoreError> {
        // Aus Schnappschuss und Lese-Verbindung: Früher hielt die Kontrolle die Schreibsperre
        // (auf dem iPad 125–180 ms) und hielt damit die Oberfläche an.
        let view = self.read();
        let now = crate::cards::wall_now().to_iso();
        let c = self
            .with_storage(|st| impala_app::storage_check(st, view.model.state(), view.model.replay_ordered(), &now))?;
        Ok(StorageCheckInfo {
            checkpoint_copies: c.checkpoint_copies,
            checkpoint_copies_bytes: c.checkpoint_copies_bytes,
            dead_pointers: c.dead_pointers,
            orphan_images: c.orphan_images,
            orphan_images_bytes: c.orphan_images_bytes,
            ok: c.ok(),
            text: c.text(),
        })
    }
}

/// Rückmeldung nach „Aufräumen“ (entfernte Änderungen, frei gewordener Platz in Bytes).
#[uniffi::export]
pub fn compact_text(dropped: u64, freed_bytes: u64) -> String {
    impala_storage::compact_text(dropped, freed_bytes)
}

/// Speichergröße wie in allen Einstellungen („< 1 MB“, „2,5 MB“, „1,2 GB“).
#[uniffi::export]
pub fn format_mb(bytes: u64) -> String {
    impala_storage::format_mb(bytes)
}

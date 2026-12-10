//! Lokaler Speicher sauber halten (wie `DB.compactLocalIfDue` und `DB.storageCheck` der PWA);
//! die Regeln stehen in `impala_app` ([`impala_app::Session::compact_local`]).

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
        let c = self.lock().storage_check()?;
        Ok(StorageCheckInfo {
            checkpoint_copies: c.checkpoint_copies,
            checkpoint_copies_bytes: c.checkpoint_copies_bytes,
            dead_pointers: c.dead_pointers,
            orphan_images: c.orphan_images,
            orphan_images_bytes: c.orphan_images_bytes,
            ok: c.ok(),
        })
    }
}

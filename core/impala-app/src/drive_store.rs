//! Ablage und Uhr des Google-Drive-Backups (`impala_drive::DriveStore`, `Clock`) über die geteilte
//! Sitzung. Anders als `StorageStore` mit eigenem Präfix für den Drive-Zustand (Meta-Einträge
//! `drive:…`, sonst dieselben Schlüssel wie `localStorage` der PWA) und mit der Konflikt-Prüfung
//! der Sitzung beim Import (Quelle `"drive"`).

use impala_drive::state::{DriveState, KEY_LOG_RESET};
use impala_drive::{Clock, DriveStore, ImportOutcome, LocalBlob, StoreError, SystemClock};
use impala_storage::{Blob, ExportOptions, Storage, StorageExt, Write};
use serde_json::Value;

use crate::{Session, SessionHandle};

/// Präfix der Drive-Einträge in den Meta-Einträgen der Datenbank.
const META_PREFIX: &str = "drive:";

fn store_err(e: impl std::fmt::Display) -> StoreError {
    StoreError(e.to_string())
}

fn meta_key(k: &str) -> String {
    format!("{META_PREFIX}{k}")
}

impl Session {
    /// Gespeicherter Drive-Zustand (Wasserstände, Dateiliste, Anmeldestand).
    pub fn drive_state(&self) -> Result<DriveState, StoreError> {
        let mut failed = None;
        let state = DriveState::from_kv(|k| match self.storage.meta(&meta_key(k)) {
            Ok(v) => v,
            Err(e) => {
                failed.get_or_insert(e);
                None
            }
        });
        failed.map_or(Ok(state), |e| Err(store_err(e)))
    }

    pub fn save_drive_state(&mut self, state: &DriveState) -> Result<(), StoreError> {
        let writes = state.to_kv().into_iter().map(|(k, v)| Write::SetMeta(meta_key(k), v)).collect();
        self.storage.apply(writes).map(drop).map_err(store_err)
    }

    /// Vor dem lokalen Löschen aller Seiten: Das Drive-Backup darf sie beim Verdichten nicht verlieren.
    pub fn mark_drive_log_reset(&mut self) -> Result<(), StoreError> {
        let mark = Write::SetMeta(meta_key(KEY_LOG_RESET), Some("1".into()));
        self.storage.apply(vec![mark]).map(drop).map_err(store_err)
    }
}

/// [`DriveStore`] über die geteilte Sitzung.
pub struct DriveAdapter<H> {
    handle: H,
}

impl<H: SessionHandle> DriveAdapter<H> {
    pub fn new(handle: H) -> Self {
        DriveAdapter { handle }
    }
}

impl<H: SessionHandle> DriveStore for DriveAdapter<H> {
    async fn load_state(&self) -> Result<DriveState, StoreError> {
        self.handle.read().drive_state()
    }

    async fn save_state(&mut self, state: &DriveState) -> Result<(), StoreError> {
        self.handle.write().save_drive_state(state)
    }

    async fn max_seq(&self) -> Result<u64, StoreError> {
        self.handle.with_storage(|st| st.max_seq()).map_err(store_err)
    }

    async fn events_between(&self, after: u64, up_to: u64) -> Result<Vec<Value>, StoreError> {
        let events = self.handle.with_storage(|st| st.events_after(after, Some(up_to), None)).map_err(store_err)?;
        Ok(events.into_iter().map(Value::Object).collect())
    }

    async fn import(
        &mut self,
        payload: Value,
        unsynced_after_seq: u64,
        allow_secrets: bool,
    ) -> Result<ImportOutcome, StoreError> {
        let found = self.handle.write().import_remote(&payload, unsynced_after_seq, "drive", allow_secrets);
        let found = found.map_err(store_err)?;
        Ok(ImportOutcome {
            added: found.imported_count,
            conflicts: found.conflicts.iter().map(|c| Value::Object(c.to_object())).collect(),
            merged: found.merged.iter().filter_map(|m| serde_json::to_value(m).ok()).collect(),
            imported: Vec::new(),
        })
    }

    async fn known_ids(&self, ids: &[String]) -> Result<Vec<String>, StoreError> {
        self.handle.with_storage(|st| st.known_ids(ids)).map(|s| s.into_iter().collect()).map_err(store_err)
    }

    async fn export_snapshot(&self, redact_secrets: bool, exported_at: &str) -> Result<String, StoreError> {
        let opts = ExportOptions { include_blobs: false, redact_secrets, exported_at: exported_at.to_owned() };
        // Eigene Verbindung: Das ganze Log zu lesen dauert bei vielen Daten über eine Sekunde; solange
        // sollen weder Änderungen noch das Lesen von Dateien warten.
        match self.handle.with_storage(|st| st.reopen()) {
            Some(st) => st.export_all(&opts),
            None => self.handle.with_storage(|st| st.export_all(&opts)),
        }
        .map_err(store_err)
    }

    async fn blob_ids(&self) -> Result<Vec<String>, StoreError> {
        self.handle.with_storage(|st| st.blob_keys()).map_err(store_err)
    }

    async fn get_blob(&self, id: &str) -> Result<Option<LocalBlob>, StoreError> {
        let blob = self.handle.with_storage(|st| st.blob(id)).map_err(store_err)?;
        Ok(blob.map(|b| LocalBlob { meta: b.meta.unwrap_or(Value::Null), data: b.bytes }))
    }

    async fn put_blob(&mut self, id: &str, blob: LocalBlob) -> Result<(), StoreError> {
        let write = Write::PutBlob(id.to_owned(), Blob { bytes: blob.data, meta: Some(blob.meta) });
        let mut session = self.handle.write();
        session.storage.apply(vec![write]).map_err(store_err)?;
        session.note_file(id);
        Ok(())
    }
}

/// Systemzeit; die Uhr-Korrektur gegen Drive (`Date`-Header) geht an die Uhr der Sitzung, damit
/// neue Events (auch Konfliktkopien beim Import) schon während des Durchgangs richtig datiert sind.
pub struct DriveClock<H> {
    handle: H,
}

impl<H: SessionHandle> DriveClock<H> {
    pub fn new(handle: H) -> Self {
        DriveClock { handle }
    }
}

impl<H: SessionHandle> Clock for DriveClock<H> {
    fn now_ms(&self) -> f64 {
        SystemClock.now_ms()
    }

    async fn sleep_ms(&self, ms: u64) {
        SystemClock.sleep_ms(ms).await;
    }

    fn set_offset_ms(&self, offset_ms: f64) {
        self.handle.write().clock.set_offset(offset_ms.round() as i64);
    }
}

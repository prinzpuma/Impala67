//! Ablage des Cloudflare-Sync-Clients (`impala_sync::SyncStore`) über die geteilte Sitzung:
//! Wasserstände je Konto als Meta-Schlüssel, Log, Blobs und der Fremd-Import mit Konflikt-Prüfung.

use std::collections::BTreeMap;

use impala_storage::{Blob, Storage, Write};
use impala_sync::{LocalBlob, PageTexts, StoreError, SyncState, SyncStore};
use serde_json::{Value, json};

use crate::SessionHandle;

fn store_err(e: impl std::fmt::Display) -> StoreError {
    StoreError(e.to_string())
}

pub struct SyncAdapter<H> {
    handle: H,
    /// Präfix der Meta-Schlüssel (je Konto).
    prefix: String,
    /// Konflikte seit dem letzten Bericht.
    conflicts: usize,
}

impl<H: SessionHandle> SyncAdapter<H> {
    /// Ablage für das Konto `user_id`.
    pub fn new(handle: H, user_id: &str) -> Self {
        SyncAdapter { handle, prefix: format!("cloudflare:{user_id}:"), conflicts: 0 }
    }

    pub fn handle(&self) -> &H {
        &self.handle
    }

    /// Seit dem letzten Aufruf beim Import gefundene Konflikte.
    pub fn take_conflicts(&mut self) -> usize {
        std::mem::take(&mut self.conflicts)
    }

    fn key(&self, k: &str) -> String {
        format!("{}{k}", self.prefix)
    }
}

impl<H: SessionHandle> SyncStore for SyncAdapter<H> {
    async fn load_state(&self) -> SyncState {
        self.handle.with_storage(|storage| {
            let get = |k: &str| storage.meta(&self.key(k)).ok().flatten();
            let num = |k: &str| get(k).and_then(|v| v.parse().ok()).unwrap_or(0);
            SyncState {
                last_synced_seq: num("recv"),
                last_uploaded_seq: num("send"),
                generation: num("gen"),
                // Beschädigt: leer, die Blobs werden einmal neu geprüft.
                ignored_blobs: get("ignored")
                    .and_then(|v| serde_json::from_str::<BTreeMap<String, String>>(&v).ok())
                    .unwrap_or_default(),
            }
        })
    }

    async fn save_state(&mut self, s: &SyncState) -> Result<(), StoreError> {
        let ignored = (!s.ignored_blobs.is_empty()).then(|| json!(s.ignored_blobs).to_string());
        let writes = vec![
            Write::SetMeta(self.key("recv"), Some(s.last_synced_seq.to_string())),
            Write::SetMeta(self.key("send"), Some(s.last_uploaded_seq.to_string())),
            Write::SetMeta(self.key("gen"), Some(s.generation.to_string())),
            Write::SetMeta(self.key("ignored"), ignored),
        ];
        self.handle.write().storage.apply(writes).map(drop).map_err(store_err)
    }

    async fn max_seq(&self) -> Result<u64, StoreError> {
        self.handle.with_storage(|st| st.max_seq()).map_err(store_err)
    }

    async fn events_after(&self, after_seq: u64, up_to_seq: u64) -> Result<Vec<Value>, StoreError> {
        let up_to = (up_to_seq != u64::MAX).then_some(up_to_seq);
        let events = self.handle.with_storage(|st| st.events_after(after_seq, up_to, None)).map_err(store_err)?;
        Ok(events.into_iter().map(Value::Object).collect())
    }

    fn filter_for_upload(&self, events: Vec<Value>) -> Vec<Value> {
        if self.handle.with_state(|s| s.settings.get("syncSecrets") != Some(Value::Bool(false))) {
            return events;
        }
        events
            .into_iter()
            .filter_map(|ev| match ev {
                Value::Object(o) => impala_storage::event::redact_secrets(o).map(Value::Object),
                other => Some(other),
            })
            .collect()
    }

    async fn import_remote(&mut self, events: Vec<Value>, unsynced_after_seq: u64) -> Result<u64, StoreError> {
        let payload = json!({ "app": "impala67", "events": events });
        let found = {
            let mut session = self.handle.write();
            let allow = session.allow_secrets();
            session.import_remote(&payload, unsynced_after_seq, "cloudflare", allow)
        };
        let found = found.map_err(store_err)?;
        self.conflicts += found.conflicts.len();
        Ok(found.imported_count as u64)
    }

    fn page_texts(&self) -> PageTexts {
        let mut texts = PageTexts::default();
        self.handle.with_state(|state| {
            for (id, page) in state.pages.iter() {
                texts.add_page(id);
                page.for_each_text(|t| texts.add_text(t));
            }
        });
        texts
    }

    async fn blob_ids(&self) -> Result<Vec<String>, StoreError> {
        self.handle.with_storage(|st| st.blob_keys()).map_err(store_err)
    }

    async fn get_blob(&self, id: &str) -> Result<Option<LocalBlob>, StoreError> {
        let blob = self.handle.with_storage(|st| st.blob(id)).map_err(store_err)?;
        Ok(blob.map(|b| LocalBlob { meta: b.meta.unwrap_or_else(|| json!({})), data: b.bytes }))
    }

    async fn put_blob(&mut self, id: &str, blob: LocalBlob) -> Result<(), StoreError> {
        let write = Write::PutBlob(id.to_owned(), Blob { bytes: blob.data, meta: Some(blob.meta) });
        let mut session = self.handle.write();
        session.storage.apply(vec![write]).map_err(store_err)?;
        session.note_file(id);
        Ok(())
    }
}

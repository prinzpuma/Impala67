//! Ablage des Sync-Clients über den gemeinsamen Kern (Meta-Schlüssel, Log, Blobs, Fremd-Import).

use super::*;

// ---------------------------------------------------------------------------
// Ablage über den gemeinsamen Kern

pub(super) struct NativeStore {
    pub(super) core: Shared,
    /// Präfix der Meta-Schlüssel (je Konto).
    pub(super) prefix: String,
    /// Konflikte seit dem letzten Bericht.
    pub(super) conflicts: usize,
}

fn store_err(e: impl std::fmt::Display) -> StoreError {
    StoreError(e.to_string())
}

impl NativeStore {
    fn key(&self, k: &str) -> String {
        format!("{}{k}", self.prefix)
    }
}

impl SyncStore for NativeStore {
    async fn load_state(&self) -> SyncState {
        let inner = crate::guard(&self.core);
        let get = |k: &str| inner.storage.meta(&self.key(k)).ok().flatten();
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
    }

    async fn save_state(&mut self, s: &SyncState) -> Result<(), StoreError> {
        let ignored = (!s.ignored_blobs.is_empty()).then(|| json!(s.ignored_blobs).to_string());
        let writes = vec![
            Write::SetMeta(self.key("recv"), Some(s.last_synced_seq.to_string())),
            Write::SetMeta(self.key("send"), Some(s.last_uploaded_seq.to_string())),
            Write::SetMeta(self.key("gen"), Some(s.generation.to_string())),
            Write::SetMeta(self.key("ignored"), ignored),
        ];
        crate::guard(&self.core).storage.apply(writes).map(drop).map_err(store_err)
    }

    async fn max_seq(&self) -> Result<u64, StoreError> {
        crate::guard(&self.core).storage.log_info().map(|i| i.max_seq).map_err(store_err)
    }

    async fn events_after(&self, after_seq: u64, up_to_seq: u64) -> Result<Vec<Value>, StoreError> {
        let up_to = (up_to_seq != u64::MAX).then_some(up_to_seq);
        let events = crate::guard(&self.core).storage.events_after(after_seq, up_to, None).map_err(store_err)?;
        Ok(events.into_iter().map(Value::Object).collect())
    }

    fn filter_for_upload(&self, events: Vec<Value>) -> Vec<Value> {
        if allow_secrets(&crate::guard(&self.core)) {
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

    async fn import_remote(&mut self, events: Vec<Value>, unsynced_after_seq: u64) -> Result<(), StoreError> {
        let payload = json!({ "app": "impala67", "events": events });
        let found = {
            let mut inner = crate::guard(&self.core);
            let allow = allow_secrets(&inner);
            inner.import_remote(&payload, unsynced_after_seq, "cloudflare", allow)
        };
        self.conflicts += found.map_err(store_err)?.conflicts.len();
        Ok(())
    }

    fn page_texts(&self) -> PageTexts {
        let mut texts = PageTexts::default();
        for (id, page) in crate::guard(&self.core).model.state().pages.iter() {
            texts.add_page(id);
            page.for_each_text(|t| texts.add_text(t));
        }
        texts
    }

    async fn blob_ids(&self) -> Result<Vec<String>, StoreError> {
        crate::guard(&self.core).storage.blob_keys().map_err(store_err)
    }

    async fn get_blob(&self, id: &str) -> Result<Option<LocalBlob>, StoreError> {
        let blob = crate::guard(&self.core).storage.blob(id).map_err(store_err)?;
        Ok(blob.map(|b| LocalBlob { meta: b.meta.unwrap_or_else(|| json!({})), data: b.bytes }))
    }

    async fn put_blob(&mut self, id: &str, blob: LocalBlob) -> Result<(), StoreError> {
        let write = Write::PutBlob(id.to_owned(), Blob { bytes: blob.data, meta: Some(blob.meta) });
        crate::guard(&self.core).storage.apply(vec![write]).map(drop).map_err(store_err)
    }
}

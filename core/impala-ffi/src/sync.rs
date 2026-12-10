//! Cloudflare-Sync für native Apps. Der ganze Ablauf (`SyncClient` aus impala-sync) läuft auf einem
//! eigenen Thread je Konto; die Plattform ruft blockierend aus einem Hintergrund-Thread
//! (`sync`, `handle_server_message` …) und hält nur WebSocket, Timer und Anzeige.
//! Fremd-Events gehen wie in der PWA (`importAll` mit `STATE.importConflicts`) durch die
//! Konflikt-Prüfung des Kerns, werden gespeichert und sofort im Zustand angewandt.

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use impala_crypto::{OsRandom, StorageUsage, SyncCredentials, SyncKey, format_storage_usage};
use impala_model::LogEvent;
use impala_model::conflict::{self, Conflict, ImportContext, Merged};
use impala_net::{HttpClient, UreqClient, block_on};
use impala_storage::{Blob, ImportOptions, Storage, StorageExt, Write};
use impala_sync::api::{ServerMessage, WS_PING_INTERVAL_MS, WS_PING_MESSAGE, parse_server_message};
use impala_sync::{
    CompactReport, DEFAULT_WORKER_URL, Endpoint, LocalBlob, PageTexts, PassReport, StoreError, SyncClient, SyncError,
    SyncState, SyncStore, WsAction,
};
use serde_json::{Value, json};

use crate::{ImpalaCore, Inner, Shared};

mod types;
mod remote;
mod helpers;
pub use types::*;
pub(crate) use remote::*;

// ---------------------------------------------------------------------------
// Ablage über den gemeinsamen Kern

struct NativeStore {
    core: Shared,
    /// Präfix der Meta-Schlüssel (je Konto).
    prefix: String,
    /// Konflikte seit dem letzten Bericht.
    conflicts: usize,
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

// ---------------------------------------------------------------------------
// Sync-Thread

type Reply<T> = Sender<Result<T, SyncError>>;

pub(crate) enum Cmd {
    Sync(bool, Reply<PassReport>),
    Compact(bool, Reply<CompactReport>),
    Reset(Reply<()>),
    /// Alle Pakete der Generation noch einmal abrufen ([`CloudSync::refetch_all`]).
    Refetch(Reply<PassReport>),
    /// WebSocket-Nachricht; ohne Antwortkanal nur den Zustand nachziehen.
    Message(String, Option<Reply<WsAction>>),
    /// Ein gerade gespeichertes lokales Event.
    Local(Value),
}

/// Was der Thread nach jedem Schritt veröffentlicht.
struct Published {
    busy: AtomicBool,
    status: Mutex<SyncStatus>,
    conflicts: Mutex<usize>,
}

fn run<H: HttpClient>(
    mut client: SyncClient<H, NativeStore>,
    rx: Receiver<Cmd>,
    out: Arc<Published>,
    listener: Option<Arc<dyn SyncListener>>,
) {
    let publish = |client: &mut SyncClient<H, NativeStore>| {
        *out.status.lock().unwrap_or_else(|e| e.into_inner()) = status(client.state(), client.usage());
        *out.conflicts.lock().unwrap_or_else(|e| e.into_inner()) = std::mem::take(&mut client.store_mut().conflicts);
    };
    // Ein Durchgang zur Zeit; `stop()` gilt nur für den laufenden.
    let stop = client.stop_flag();
    for cmd in rx {
        match cmd {
            Cmd::Sync(force_all, reply) => {
                stop.store(false, Ordering::Relaxed);
                let r = block_on(client.sync(force_all));
                // Vor dem Freigeben des Aufrufers sortiert nachladen (auch bei Teil-Import vor Fehler).
                // Verdichtet wird nicht hier, sondern mit dem Checkpoint beim Wechsel in den
                // Hintergrund ([`ImpalaCore::save_checkpoint`]): Unter der Kern-Sperre hielt das
                // die Oberfläche bis 0,8 s an.
                settle_remote(&client.store_mut().core);
                publish(&mut client);
                out.busy.store(false, Ordering::Release);
                let _ = reply.send(r);
            }
            Cmd::Compact(bypass, reply) => {
                stop.store(false, Ordering::Relaxed);
                let r = block_on(client.compact_cloud(bypass));
                settle_remote(&client.store_mut().core);
                publish(&mut client);
                out.busy.store(false, Ordering::Release);
                let _ = reply.send(r);
            }
            Cmd::Refetch(reply) => {
                stop.store(false, Ordering::Relaxed);
                let r = block_on(client.refetch_all());
                settle_remote(&client.store_mut().core);
                publish(&mut client);
                out.busy.store(false, Ordering::Release);
                let _ = reply.send(r);
            }
            Cmd::Reset(reply) => {
                stop.store(false, Ordering::Relaxed);
                let r = block_on(client.reset_cloud());
                settle_remote(&client.store_mut().core);
                publish(&mut client);
                out.busy.store(false, Ordering::Release);
                let _ = reply.send(r);
            }
            Cmd::Message(text, reply) => {
                let r = block_on(client.handle_server_message(&text));
                settle_remote(&client.store_mut().core);
                publish(&mut client);
                if let Some(reply) = reply {
                    let _ = reply.send(r);
                }
            }
            Cmd::Local(ev) => {
                if client.note_local_event(&ev)
                    && let Some(l) = &listener
                {
                    l.on_sync_needed();
                }
            }
        }
    }
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Cloudflare-Sync eines Kontos. Neue Zugangsdaten = neues Objekt. Alle Methoden blockieren
/// bis zum Ergebnis: aus einem Hintergrund-Thread rufen.
#[derive(uniffi::Object)]
pub struct CloudSync {
    id: u64,
    core: Shared,
    tx: Sender<Cmd>,
    out: Arc<Published>,
    stop: Arc<AtomicBool>,
    client_id: String,
    endpoint: Endpoint,
}

impl CloudSync {
    pub(crate) fn start<H: HttpClient + Send + 'static>(
        core: &Arc<ImpalaCore>,
        http: H,
        creds: SyncCredentials,
        base_url: &str,
        listener: Option<Arc<dyn SyncListener>>,
    ) -> Arc<CloudSync> {
        let shared = core.shared();
        let client_id = crate::guard(&shared).device_id();
        let endpoint = Endpoint::new(base_url, &creds, &client_id);
        let store =
            NativeStore { core: shared.clone(), prefix: format!("cloudflare:{}:", creds.user_id), conflicts: 0 };
        let out = Arc::new(Published {
            busy: AtomicBool::new(false),
            status: Mutex::new(status(&block_on(store.load_state()), &format_storage_usage(0.0, None))),
            conflicts: Mutex::new(0),
        });
        let (tx, rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel();
        // Der Client ist nicht `Send` (Fortschritts-Rückruf, Zufallsquelle): Er entsteht im Thread und bleibt dort.
        // Startet der Thread nicht (Ressourcenmangel), scheitert jeder Aufruf mit „Sync-Thread beendet“
        // statt eines Panics über die FFI-Grenze.
        let (thread_out, base_url, thread_id) = (out.clone(), base_url.to_owned(), client_id.clone());
        let _ = thread::Builder::new().name("impala-sync".into()).spawn(move || {
            let mut client = block_on(SyncClient::new(http, store, &base_url, &creds, &thread_id));
            if let Some(l) = listener.clone() {
                client.on_progress(move |p| l.on_progress(p.label.to_owned(), p.current, p.total));
            }
            let _ = stop_tx.send(client.stop_flag());
            run(client, rx, thread_out, listener)
        });
        let stop = stop_rx.recv().unwrap_or_default();
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        crate::guard(&shared).sync_tx = Some((id, tx.clone()));
        Arc::new(CloudSync { id, core: shared, tx, out, stop, client_id, endpoint })
    }

    fn call<T>(&self, cmd: impl FnOnce(Reply<T>) -> Cmd) -> Result<T, SyncFailure> {
        let (reply, rx) = mpsc::channel();
        self.tx.send(cmd(reply)).map_err(|_| gone())?;
        Ok(rx.recv().map_err(|_| gone())??)
    }

    fn pass<T>(&self, cmd: impl FnOnce(Reply<T>) -> Cmd) -> Result<T, SyncFailure> {
        self.out.busy.store(true, Ordering::Release);
        let r = self.call(cmd);
        if r.is_err() {
            self.out.busy.store(false, Ordering::Release);
        }
        r
    }

    fn take_conflicts(&self) -> usize {
        std::mem::take(&mut *self.out.conflicts.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

impl Drop for CloudSync {
    fn drop(&mut self) {
        let mut inner = crate::guard(&self.core);
        if inner.sync_tx.as_ref().is_some_and(|(id, _)| *id == self.id) {
            inner.sync_tx = None;
        }
    }
}

#[uniffi::export]
impl CloudSync {
    /// Verbindet `core` mit einem Konto. Leitet den Schlüssel ab (PBKDF2, ~0,1–1 s): im Hintergrund
    /// rufen. `worker_url`: eigener Worker, sonst der Standard.
    #[uniffi::constructor]
    pub fn new(
        core: Arc<ImpalaCore>,
        sync_key: String,
        worker_url: Option<String>,
        listener: Option<Arc<dyn SyncListener>>,
    ) -> Result<Arc<Self>, SyncFailure> {
        let key = SyncKey::parse(&sync_key).map_err(|e| SyncFailure::InvalidKey { reason: e.to_string() })?;
        let url = worker_url.filter(|u| !u.trim().is_empty()).unwrap_or_else(|| DEFAULT_WORKER_URL.to_owned());
        Ok(CloudSync::start(&core, UreqClient::default(), key.derive(), &url, listener))
    }

    /// Ein Durchgang: abrufen → Dateien → senden. Volle Quota verdichtet die Cloud einmal.
    pub fn sync(&self, force_all: bool) -> Result<SyncReport, SyncFailure> {
        let pass = self.pass(|r| Cmd::Sync(force_all, r))?;
        Ok(report(&pass, self.take_conflicts()))
    }

    /// Cloud-Speicher verdichten (`bypass_cooldown`: auch kurz nach der letzten Verdichtung).
    pub fn compact_cloud(&self, bypass_cooldown: bool) -> Result<SyncReport, SyncFailure> {
        let r = self.pass(|r| Cmd::Compact(bypass_cooldown, r))?;
        Ok(report(&r.pass, self.take_conflicts()))
    }

    /// Reparatur: ruft alle Pakete dieser Generation noch einmal ab und übernimmt, was diesem Gerät
    /// fehlt (z. B. Heft-Striche, die nur andere Geräte zeigen). Löscht nichts, weder hier noch auf
    /// dem Server. Liefert, wie viele Events neu ins Log kamen.
    pub fn refetch_all(&self) -> Result<RefetchReport, SyncFailure> {
        let info = || crate::guard(&self.core).storage.log_info().map_or((0, 0), |i| (i.count, i.max_seq));
        let (before, before_seq) = info();
        let pass = self.pass(Cmd::Refetch)?;
        // Was neu kam (höchstens 20, Typ · Zeit · ID): Hinweis, warum es diesem Gerät fehlte.
        let events = crate::guard(&self.core).storage.events_after(before_seq, None, Some(20)).unwrap_or_default();
        let added_events = events
            .iter()
            .filter(|e| e.get("_remote").is_some_and(|v| v.as_bool() == Some(true)))
            .map(|e| {
                let s = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
                format!("{} · {} · {}", s("type"), s("t"), s("id"))
            })
            .collect();
        Ok(RefetchReport {
            fetched: pass.received as u64,
            added: info().0.saturating_sub(before),
            added_events,
            sync: report(&pass, self.take_conflicts()),
        })
    }

    /// Löscht alle Pakete und Dateien auf dem Server (neue Generation); danach `sync(true)`.
    pub fn reset_cloud(&self) -> Result<(), SyncFailure> {
        self.pass(Cmd::Reset)
    }

    /// WebSocket-Nachricht auswerten. Läuft gerade ein Durchgang, kommt die Antwort sofort und
    /// der Zustand wird danach nachgezogen.
    pub fn handle_server_message(&self, text: String) -> Result<ServerAction, SyncFailure> {
        if !self.out.busy.load(Ordering::Acquire) {
            return Ok(self.call(|r| Cmd::Message(text, Some(r)))?.into());
        }
        let action = match parse_server_message(&text, &self.client_id)? {
            ServerMessage::Rejected(message) => ServerAction::Rejected { message },
            ServerMessage::Changed { from_self: true, .. } | ServerMessage::Other => ServerAction::Nothing,
            ServerMessage::Reset { .. } => ServerAction::Sync { force_all: true },
            _ => ServerAction::Sync { force_all: false },
        };
        if action != ServerAction::Nothing {
            self.tx.send(Cmd::Message(text, None)).map_err(|_| gone())?;
        }
        Ok(action)
    }

    /// Bricht den laufenden Durchgang an der nächsten Etappe ab (`SyncFailure::Stopped`).
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn status(&self) -> SyncStatus {
        self.out.status.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// WebSocket-Adresse (`wss://…/ws?…`).
    pub fn ws_url(&self) -> String {
        self.endpoint.ws_url()
    }

    /// Erste Nachricht nach dem Verbinden; trägt den aktuellen Begrüßungsnamen als Kontonamen.
    pub fn ws_auth_message(&self) -> String {
        let settings = serde_json::to_value(&crate::guard(&self.core).model.state().settings).unwrap_or_default();
        self.endpoint.ws_auth_message(settings.get("homeUserName").and_then(|v| v.as_str()).unwrap_or(""))
    }
}

#[cfg(test)]
mod tests;

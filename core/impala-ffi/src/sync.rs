//! Cloudflare-Sync für native Apps. Der ganze Ablauf (`SyncClient` aus impala-sync) läuft auf einem
//! eigenen Thread je Konto; die Plattform ruft blockierend aus einem Hintergrund-Thread
//! (`sync`, `handle_server_message` …) und hält nur WebSocket, Timer und Anzeige.
//! Fremd-Events gehen wie in der PWA (`importAll` mit `STATE.importConflicts`) durch die
//! Konflikt-Prüfung des Kerns, werden gespeichert und sofort im Zustand angewandt.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use impala_app::{SyncAdapter, load_aside};
use impala_crypto::{OsRandom, StorageUsage, SyncCredentials, SyncKey, format_storage_usage};
use impala_net::{HttpClient, UreqClient, block_on};
use impala_storage::Storage;
use impala_sync::api::{ServerMessage, WS_PING_INTERVAL_MS, WS_PING_MESSAGE, parse_server_message};
use impala_sync::{
    CompactReport, DEFAULT_WORKER_URL, Endpoint, PassReport, SyncClient, SyncError, SyncState, SyncStore, WsAction,
};
use serde_json::Value;

use crate::changes::CoreHandle;
use crate::{ImpalaCore, Shared};

mod helpers;
mod status_ui;
mod types;
mod worker;
pub use types::*;
use worker::{Cmd, Published, Reply, run};

/// Nach einem Durchgang mit Importen sortiert nachladen ([`impala_app::Session::settle_remote`]);
/// gemeldet wird beim Freigeben der Sperre. Geladen wird neben der Sitzung über eine eigene
/// Verbindung: Das ganze Log abzuspielen dauert bei vielen Daten Sekunden, und so lange wartete jede
/// Änderung. Unter der Sperre wird nur der fertige Stand eingesetzt.
pub(crate) fn settle_remote(shared: &Shared) {
    // Mehrmals nur, wenn währenddessen ein anderer Transport wieder etwas außer der Reihe importiert.
    for _ in 0..3 {
        let now = {
            let mut session = crate::guard(shared);
            if !session.take_unsettled() {
                return;
            }
            session.clock.now()
        };
        let loaded = shared.with_storage(|st| st.reopen()).and_then(|st| load_aside(st, &now).ok());
        let mut session = crate::guard(shared);
        let old = loaded.and_then(|loaded| session.adopt(loaded).ok());
        if old.is_none() {
            // Im Speicher (Tests) oder Log inzwischen verdichtet: unter der Sperre laden.
            session.remote_imported = true;
            break;
        }
        // Den alten Stand erst nach dem Freigeben der Sperre abräumen.
        drop(session);
        drop(old);
    }
    crate::guard(shared).settle_remote();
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
        let store = SyncAdapter::new(CoreHandle(shared.clone()), &creds.user_id);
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
        let local = tx.clone();
        crate::guard(&shared).connect_sink(id, Box::new(move |ev| drop(local.send(Cmd::Local(ev)))));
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
        crate::guard(&self.core).disconnect_sink(self.id);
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

    /// Cloud-Speicher verdichten.
    pub fn compact_cloud(&self) -> Result<SyncReport, SyncFailure> {
        let r = self.pass(Cmd::Compact)?;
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
        // Aus dem Schnappschuss: Die App ruft das auf dem Hauptthread, während ein Import die Sperre halten kann.
        let name = self.core.view().model.state().settings.get("homeUserName");
        self.endpoint.ws_auth_message(name.as_ref().and_then(Value::as_str).unwrap_or(""))
    }
}

#[cfg(test)]
mod tests;

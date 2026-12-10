//! Google-Drive-Backup für native Apps. Der ganze Ablauf (`DriveBackup` aus impala-drive) läuft
//! auf einem eigenen Thread je Objekt; die Plattform ruft blockierend aus einem Hintergrund-Thread
//! und besitzt nur Anmeldung (natives Google-SDK), Timer und Anzeige.
//! Fremd-Events gehen wie beim Cloudflare-Sync durch `Inner::import_remote` (Konflikt-Prüfung,
//! Quelle `"drive"`) und sind sofort im Zustand. Der Drive-Zustand liegt in den Meta-Einträgen
//! der Datenbank (Präfix `drive:`, sonst dieselben Schlüssel wie `localStorage` der PWA).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use impala_drive::policy::{self, ChangeStep, ChangeTimer, Gate, TimerStep};
use impala_drive::state::DriveState;
use impala_drive::status::{self, AuthState, BackupLevel, DriveAction, SyncUi, UiState};
use impala_drive::{
    Clock, DriveBackup, DriveError, DriveOptions, DriveStore, ImportOutcome, LocalBlob, Phase, StorageInfo, StoreError,
    SystemClock, TokenSource,
};
use impala_net::{HttpClient, NetError, Request, Response, UreqClient, block_on};
use impala_storage::{Blob, ExportOptions, Storage, StorageExt, Write};
use serde_json::Value;

use crate::sync::{allow_secrets, settle_remote};
use crate::{CoreError, ImpalaCore, Inner, Shared};

mod schedule;
mod status_ui;
#[cfg(test)]
mod tests;

/// Präfix der Drive-Einträge in den Meta-Einträgen der Datenbank.
const META_PREFIX: &str = "drive:";

// ---------------------------------------------------------------------------
// Typen an der Grenze

/// Anmeldung der App (natives Google-SDK). Wird vom Drive-Thread aufgerufen, blockierend:
/// ein Hintergrund-Sync öffnet nie ein Fenster, also nur zwischengespeicherte oder still
/// erneuerte Tokens liefern.
#[uniffi::export(with_foreign)]
pub trait DriveTokens: Send + Sync {
    /// Gültiges Zugriffstoken oder `None` (dann: `DriveFailure::SessionExpired`).
    fn access_token(&self) -> Option<String>;
    /// Drive hat `rejected` mit 401 abgelehnt: neues Token (still erneuert) oder `None`.
    fn renew_token(&self, rejected: String) -> Option<String>;
    /// Abgelehnt und nicht erneuerbar: Token verwerfen, Anzeige „Pausiert“.
    fn token_expired(&self);
}

/// Fortschritt eines Durchgangs. Wird vom Drive-Thread aufgerufen: schnell zurückkehren.
#[uniffi::export(with_foreign)]
pub trait DriveProgress: Send + Sync {
    /// Etappe als Text, z. B. „3 Änderungspaket(e) laden…“, und Anteil 0…1 für den
    /// Fortschrittsbalken (`None`: Dauer unbekannt).
    fn on_progress(&self, label: String, fraction: Option<f64>);
}

#[derive(Debug, uniffi::Error)]
pub enum DriveFailure {
    /// Kein gültiges Token und nicht erneuerbar: „Pausiert“ zeigen, beim nächsten bewussten
    /// Sync neu anmelden.
    SessionExpired,
    /// Mit `stop()` abgebrochen.
    Stopped,
    /// `offline`: keine Verbindung bzw. Zeitüberschreitung; `status`: HTTP-Status von Drive.
    Failed { reason: String, status: Option<u16>, offline: bool },
}

impl std::fmt::Display for DriveFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            DriveFailure::SessionExpired => f.write_str(&DriveError::SessionExpired.to_string()),
            DriveFailure::Stopped => f.write_str("Drive-Sync abgebrochen."),
            DriveFailure::Failed { reason: message, .. } => f.write_str(message),
        }
    }
}

impl std::error::Error for DriveFailure {}

impl From<DriveError> for DriveFailure {
    fn from(e: DriveError) -> Self {
        match e {
            DriveError::SessionExpired => DriveFailure::SessionExpired,
            DriveError::Net(NetError::Aborted) => DriveFailure::Stopped,
            DriveError::Net(_) => DriveFailure::Failed { reason: e.to_string(), status: None, offline: true },
            other => DriveFailure::Failed { reason: other.to_string(), status: other.status(), offline: false },
        }
    }
}

fn gone() -> DriveFailure {
    DriveFailure::Failed { reason: "Drive-Thread beendet.".into(), status: None, offline: false }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DriveReport {
    /// Neu übernommene Events.
    pub imported: u64,
    /// Hochgeladene eigene Events.
    pub uploaded: u64,
    /// Konflikte (Konfliktkopien angelegt) beim Übernehmen.
    pub conflicts: u64,
    /// Automatisch zusammengeführte Seiten.
    pub merged: u64,
    pub files_downloaded: u64,
    pub files_uploaded: u64,
    /// Sync-Stand in Drive wurde zu einem Snapshot verdichtet.
    pub compacted: bool,
    /// Fremde Änderungen wurden geholt (Sync-Modus, erster Durchgang, Wiederherstellen).
    pub pulled: bool,
    /// Geräteuhr weicht so weit von Drive ab, dass gewarnt werden soll (Minuten).
    pub clock_warning_minutes: Option<u64>,
    /// „Synchronisiert“ oder „Aktuell“.
    pub label: String,
}

fn report(r: &impala_drive::SyncReport) -> DriveReport {
    DriveReport {
        imported: r.imported as u64,
        uploaded: r.uploaded as u64,
        conflicts: r.conflicts.len() as u64,
        merged: r.merged.len() as u64,
        files_downloaded: r.blobs_downloaded as u64,
        files_uploaded: r.blobs_uploaded as u64,
        compacted: r.compacted,
        pulled: r.pulled,
        clock_warning_minutes: r.clock_warning_minutes,
        label: r.label().to_owned(),
    }
}

/// Geltender Drive-Modus ([`DriveSync::mode`]).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DriveModeInfo {
    /// `backup` (nur hochladen) oder `sync` (auch abholen).
    pub mode: String,
    /// „Sync“ ist wählbar – nur ohne Cloudflare-Schlüssel.
    pub selectable: bool,
}

/// Speicheranzeige (Bytes): Anteil des App-Ordners und Belegung des Google-Kontos.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct DriveStorage {
    pub app_bytes: f64,
    pub used_bytes: f64,
    pub limit_bytes: f64,
}

impl From<StorageInfo> for DriveStorage {
    fn from(i: StorageInfo) -> Self {
        DriveStorage { app_bytes: i.app_bytes, used_bytes: i.used_bytes, limit_bytes: i.limit_bytes }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DriveStatus {
    /// ISO-Zeit des letzten erfolgreichen Syncs.
    pub last_ok: Option<String>,
    /// Höchste lokale `seq`, die in Drive liegt.
    pub uploaded_seq: u64,
    pub synced_seq: u64,
    /// Ein Durchgang läuft gerade.
    pub running: bool,
    /// Letzte Etappe des laufenden Durchgangs (sonst leer).
    pub progress: String,
    /// Im laufenden Durchgang bisher empfangene Bytes (Anzeige „12,3 MB geladen“).
    pub loaded_bytes: u64,
}

// ---------------------------------------------------------------------------
// Ablage über den gemeinsamen Kern

/// [`DriveStore`] über den gemeinsamen Zustand. Anders als `StorageStore` mit eigenem Präfix für
/// den Drive-Zustand und mit der Konflikt-Prüfung des Kerns beim Import.
struct NativeDriveStore {
    core: Shared,
}

fn store_err(e: impl std::fmt::Display) -> StoreError {
    StoreError(e.to_string())
}

fn meta_key(k: &str) -> String {
    format!("{META_PREFIX}{k}")
}

fn read_state(inner: &Inner) -> Result<DriveState, StoreError> {
    let mut failed = None;
    let state = DriveState::from_kv(|k| match inner.storage.meta(&meta_key(k)) {
        Ok(v) => v,
        Err(e) => {
            failed.get_or_insert(e);
            None
        }
    });
    failed.map_or(Ok(state), |e| Err(store_err(e)))
}

fn write_state(inner: &mut Inner, state: &DriveState) -> Result<(), StoreError> {
    let writes = state.to_kv().into_iter().map(|(k, v)| Write::SetMeta(meta_key(k), v)).collect();
    inner.storage.apply(writes).map(drop).map_err(store_err)
}

impl DriveStore for NativeDriveStore {
    async fn load_state(&self) -> Result<DriveState, StoreError> {
        read_state(&crate::guard(&self.core))
    }

    async fn save_state(&mut self, state: &DriveState) -> Result<(), StoreError> {
        write_state(&mut crate::guard(&self.core), state)
    }

    async fn max_seq(&self) -> Result<u64, StoreError> {
        crate::guard(&self.core).storage.log_info().map(|i| i.max_seq).map_err(store_err)
    }

    async fn events_between(&self, after: u64, up_to: u64) -> Result<Vec<Value>, StoreError> {
        let events = crate::guard(&self.core).storage.events_after(after, Some(up_to), None).map_err(store_err)?;
        Ok(events.into_iter().map(Value::Object).collect())
    }

    async fn import(
        &mut self,
        payload: Value,
        unsynced_after_seq: u64,
        allow_secrets: bool,
    ) -> Result<ImportOutcome, StoreError> {
        let found = crate::guard(&self.core).import_remote(&payload, unsynced_after_seq, "drive", allow_secrets);
        let found = found.map_err(store_err)?;
        Ok(ImportOutcome {
            added: found.imported_count,
            conflicts: found.conflicts.iter().map(|c| Value::Object(c.to_object())).collect(),
            merged: found.merged.iter().filter_map(|m| serde_json::to_value(m).ok()).collect(),
            imported: Vec::new(),
        })
    }

    async fn known_ids(&self, ids: &[String]) -> Result<Vec<String>, StoreError> {
        crate::guard(&self.core).storage.known_ids(ids).map(|s| s.into_iter().collect()).map_err(store_err)
    }

    async fn export_snapshot(&self, redact_secrets: bool, exported_at: &str) -> Result<String, StoreError> {
        let opts = ExportOptions { include_blobs: false, redact_secrets, exported_at: exported_at.to_owned() };
        crate::guard(&self.core).storage.export_all(&opts).map_err(store_err)
    }

    async fn blob_ids(&self) -> Result<Vec<String>, StoreError> {
        crate::guard(&self.core).storage.blob_keys().map_err(store_err)
    }

    async fn get_blob(&self, id: &str) -> Result<Option<LocalBlob>, StoreError> {
        let blob = crate::guard(&self.core).storage.blob(id).map_err(store_err)?;
        Ok(blob.map(|b| LocalBlob { meta: b.meta.unwrap_or(Value::Null), data: b.bytes }))
    }

    async fn put_blob(&mut self, id: &str, blob: LocalBlob) -> Result<(), StoreError> {
        let write = Write::PutBlob(id.to_owned(), Blob { bytes: blob.data, meta: Some(blob.meta) });
        crate::guard(&self.core).storage.apply(vec![write]).map(drop).map_err(store_err)
    }
}

// ---------------------------------------------------------------------------
// Uhr, Token, Abbruch

/// Systemzeit; die Uhr-Korrektur gegen Drive (`Date`-Header) geht an die Uhr des Kerns, damit
/// neue Events (auch Konfliktkopien beim Import) schon während des Durchgangs richtig datiert sind.
struct NativeClock {
    core: Shared,
}

impl Clock for NativeClock {
    fn now_ms(&self) -> f64 {
        SystemClock.now_ms()
    }

    async fn sleep_ms(&self, ms: u64) {
        SystemClock.sleep_ms(ms).await;
    }

    fn set_offset_ms(&self, offset_ms: f64) {
        crate::guard(&self.core).clock.set_offset(offset_ms.round() as i64);
    }
}

struct Tokens(Arc<dyn DriveTokens>);

impl TokenSource for Tokens {
    async fn access_token(&self) -> Option<String> {
        self.0.access_token()
    }

    async fn renew(&self, rejected: &str) -> Option<String> {
        self.0.renew_token(rejected.to_owned())
    }

    async fn expired(&self) {
        self.0.token_expired();
    }
}

/// Bricht den Durchgang vor jeder weiteren Anfrage ab (`NetError::Aborted`). Alle Marken sind
/// bis dahin gespeichert, der nächste Durchgang setzt dort fort.
struct Stoppable<H> {
    http: H,
    stop: Arc<AtomicBool>,
    /// Seit Beginn des Durchgangs empfangene Bytes.
    loaded: Arc<AtomicU64>,
}

impl<H: HttpClient> HttpClient for Stoppable<H> {
    async fn send(&self, req: &Request) -> Result<Response, NetError> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(NetError::Aborted);
        }
        // Gestreamt, damit die Anzeige die geladene Menge sieht ([`DriveStatus::loaded_bytes`]).
        let mut body = Vec::new();
        let mut res = self
            .http
            .send_streaming(req, &mut |chunk| {
                body.extend_from_slice(chunk);
                self.loaded.fetch_add(chunk.len() as u64, Ordering::Relaxed);
                !self.stop.load(Ordering::Relaxed)
            })
            .await?;
        res.body = body;
        Ok(res)
    }
}

// ---------------------------------------------------------------------------
// Drive-Thread

type Reply<T> = Sender<Result<T, DriveError>>;

enum Cmd {
    /// `true`: Wiederherstellen ([`DriveSync::restore`]).
    Sync(bool, Option<Arc<dyn DriveProgress>>, Reply<impala_drive::SyncReport>),
    Flush(Reply<usize>),
    Storage(Reply<Option<StorageInfo>>),
    Email(Reply<Option<String>>),
}

/// Was der Thread veröffentlicht.
struct Published {
    running: AtomicBool,
    progress: Mutex<String>,
    loaded: Arc<AtomicU64>,
}

type Backup<H> = DriveBackup<Stoppable<H>, Tokens, NativeDriveStore, NativeClock>;

/// Optionen aus den Einstellungen: Geheimnisse und Modus ([`impala_drive::policy::drive_mode`]).
fn options(inner: &Inner) -> DriveOptions {
    let settings = &inner.model.state().settings;
    let key = settings.get("cfSyncKey");
    let mode = impala_drive::policy::drive_mode(key.as_ref(), settings.get("driveMode").as_ref());
    let has_cloudflare = key.as_ref().and_then(Value::as_str).is_some_and(|k| !k.trim().is_empty());
    DriveOptions { allow_secrets: allow_secrets(inner), mode, has_cloudflare }
}

/// Zugang aus dem Backup übernehmen (erster Durchgang ohne Schlüssel): Der Bestand kommt dann
/// über Cloudflare statt als zweiter Voll-Import aus Drive. Scheitert das Speichern, scheitert wie in
/// der PWA der Durchgang (sonst käme beim nächsten Mal unbemerkt der Voll-Import).
fn adopt_cloudflare(shared: &Shared, login: &impala_drive::CloudflareLogin) -> Result<(), DriveError> {
    let mut patch = serde_json::Map::new();
    patch.insert("cfSyncKey".into(), Value::from(login.key.as_str()));
    if !login.url.is_empty() {
        patch.insert("cfUrl".into(), Value::from(login.url.as_str()));
    }
    crate::guard(shared)
        .dispatch("settingsSet", Value::Object(patch))
        .map(drop)
        .map_err(|e| DriveError::Store(format!("Cloudflare-Zugang nicht übernommen: {e}")))
}

fn run<H: HttpClient>(
    mut backup: Backup<H>,
    rx: Receiver<Cmd>,
    shared: Shared,
    stop: Arc<AtomicBool>,
    out: Arc<Published>,
) {
    let set_progress = |label: &str| *out.progress.lock().unwrap_or_else(|e| e.into_inner()) = label.to_owned();
    for cmd in rx {
        // Ein Durchgang zur Zeit; `stop()` gilt nur für den laufenden.
        stop.store(false, Ordering::Relaxed);
        out.loaded.store(0, Ordering::Relaxed);
        backup.set_options(options(&crate::guard(&shared)));
        match cmd {
            Cmd::Sync(restore, listener, reply) => {
                let mut on_phase = |p: Phase| {
                    let label = p.label();
                    set_progress(&label);
                    if let Some(l) = &listener {
                        l.on_progress(label, p.fraction());
                    }
                };
                let mut r = if restore {
                    block_on(backup.restore(&mut on_phase))
                } else {
                    block_on(backup.sync(&mut on_phase))
                };
                if let Some(Err(e)) =
                    r.as_ref().ok().and_then(|r| r.cloudflare.as_ref()).map(|l| adopt_cloudflare(&shared, l))
                {
                    r = Err(e);
                }
                // Verdichten erst mit dem Checkpoint im Hintergrund (siehe `sync.rs`).
                settle_remote(&shared);
                set_progress("");
                let _ = reply.send(r);
            }
            Cmd::Flush(reply) => {
                let r = block_on(backup.flush_upload());
                let _ = reply.send(r);
            }
            Cmd::Storage(reply) => {
                let r = block_on(backup.storage_info());
                let _ = reply.send(r);
            }
            Cmd::Email(reply) => {
                let r = block_on(backup.account_email());
                let _ = reply.send(r);
            }
        }
    }
}

/// Google-Drive-Backup dieser Datenbank. Alle Methoden blockieren bis zum Ergebnis (mehrere
/// Aufrufe laufen nacheinander): aus einem Hintergrund-Thread rufen.
#[derive(uniffi::Object)]
pub struct DriveSync {
    core: Shared,
    tx: Sender<Cmd>,
    out: Arc<Published>,
    stop: Arc<AtomicBool>,
}

impl DriveSync {
    pub(crate) fn start<H: HttpClient + Send + 'static>(
        core: &Arc<ImpalaCore>,
        http: H,
        tokens: Arc<dyn DriveTokens>,
    ) -> Arc<DriveSync> {
        let shared = core.shared();
        let stop = Arc::new(AtomicBool::new(false));
        let loaded = Arc::new(AtomicU64::new(0));
        let out = Arc::new(Published {
            running: AtomicBool::new(false),
            progress: Mutex::new(String::new()),
            loaded: loaded.clone(),
        });
        let (tx, rx) = mpsc::channel();
        let (thread_shared, thread_stop, thread_out) = (shared.clone(), stop.clone(), out.clone());
        // `DriveBackup` ist nicht `Send` (RefCell): Es entsteht im Thread und bleibt dort. Startet der
        // Thread nicht (Ressourcenmangel), scheitert jeder Aufruf mit „Drive-Thread beendet“ statt
        // eines Panics über die FFI-Grenze.
        let _ = thread::Builder::new().name("impala-drive".into()).spawn(move || {
            let backup = DriveBackup::new(
                Stoppable { http, stop: thread_stop.clone(), loaded },
                Tokens(tokens),
                NativeDriveStore { core: thread_shared.clone() },
                NativeClock { core: thread_shared.clone() },
            );
            run(backup, rx, thread_shared, thread_stop, thread_out)
        });
        Arc::new(DriveSync { core: shared, tx, out, stop })
    }

    fn run_pass(&self, restore: bool, progress: Option<Arc<dyn DriveProgress>>) -> Result<DriveReport, DriveFailure> {
        // `running` meint nur Durchgänge – nicht Speicheranzeige oder Konto-Abfrage.
        self.out.running.store(true, Ordering::Release);
        let r = self.pass(|r| Cmd::Sync(restore, progress, r));
        self.out.running.store(false, Ordering::Release);
        Ok(report(&r?))
    }

    /// Schickt einen Auftrag und wartet auf die Antwort.
    fn pass<T>(&self, cmd: impl FnOnce(Reply<T>) -> Cmd) -> Result<T, DriveFailure> {
        let (reply, rx) = mpsc::channel();
        self.tx.send(cmd(reply)).map_err(|_| gone())?;
        rx.recv().map_err(|_| gone())?.map_err(DriveFailure::from)
    }
}

#[uniffi::export]
impl DriveSync {
    /// Verbindet `core` mit Google Drive. `tokens` liefert die Anmeldung der App.
    #[uniffi::constructor]
    pub fn new(core: Arc<ImpalaCore>, tokens: Arc<dyn DriveTokens>) -> Arc<Self> {
        // Große Snapshots dürfen dauern, aber nie endlos hängen (abgerissene Mobilverbindung).
        let http = UreqClient::with_body_timeout(Duration::from_secs(60), Duration::from_secs(10 * 60));
        DriveSync::start(&core, http, tokens)
    }

    /// Ein Durchgang. Im Backup-Modus (Standard, immer mit Cloudflare-Schlüssel) nur hochladen; im
    /// Sync-Modus auch fremde Änderungen übernehmen. Der erste Durchgang eines Geräts stellt immer
    /// wieder her (Notizen und Einstellungen samt Cloudflare-Schlüssel).
    pub fn sync(&self, progress: Option<Arc<dyn DriveProgress>>) -> Result<DriveReport, DriveFailure> {
        self.run_pass(false, progress)
    }

    /// „Aus Backup wiederherstellen“: holt alles, was diesem Gerät fehlt, und sichert danach.
    /// Löscht nichts.
    pub fn restore(&self, progress: Option<Arc<dyn DriveProgress>>) -> Result<DriveReport, DriveFailure> {
        self.run_pass(true, progress)
    }

    /// Modus, der gerade gilt (`backup` oder `sync`), und ob „Sync“ wählbar ist (nur ohne Cloudflare).
    pub fn mode(&self) -> DriveModeInfo {
        let inner = crate::guard(&self.core);
        let cf = inner.model.state().settings.get("cfSyncKey");
        DriveModeInfo {
            mode: options(&inner).mode.as_str().to_owned(),
            selectable: impala_drive::policy::drive_mode_selectable(cf.as_ref()),
        }
    }

    /// Kurzweg beim Schließen/Hintergrund: nur das eigene Änderungspaket hochladen (kein Ziehen,
    /// keine Dateien). Ohne gültiges Token passiert nichts. Liefert die Zahl hochgeladener Events.
    pub fn flush_upload(&self) -> Result<u64, DriveFailure> {
        Ok(self.pass(Cmd::Flush)? as u64)
    }

    /// Speicheranzeige; ohne gültiges Token `None` (nie Grund für eine Anmeldung).
    pub fn storage_info(&self) -> Result<Option<DriveStorage>, DriveFailure> {
        Ok(self.pass(Cmd::Storage)?.map(DriveStorage::from))
    }

    /// E-Mail des Kontos (nur Anzeige) oder `None`; nur ein abgelehntes Token ist ein Fehler.
    pub fn account_email(&self) -> Result<Option<String>, DriveFailure> {
        self.pass(Cmd::Email)
    }

    /// Bricht den laufenden Durchgang vor der nächsten Anfrage ab (`DriveFailure::Stopped`).
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn status(&self) -> DriveStatus {
        let state = read_state(&crate::guard(&self.core)).unwrap_or_default();
        DriveStatus {
            last_ok: state.last_ok,
            uploaded_seq: state.uploaded_seq.unwrap_or(0),
            synced_seq: state.synced_seq.unwrap_or(0),
            running: self.out.running.load(Ordering::Acquire),
            progress: self.out.progress.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            loaded_bytes: self.out.loaded.load(Ordering::Relaxed),
        }
    }

    /// Vergisst den lokalen Drive-Stand (Dateiindex, Wasserstände, Geräte-ID). Beim Wechsel des
    /// Google-Kontos aufrufen, sonst gälte alles als schon hochgeladen. Die Daten bleiben.
    pub fn reset_state(&self) -> Result<(), CoreError> {
        write_state(&mut crate::guard(&self.core), &DriveState::default())
            .map_err(|e| CoreError::Storage { reason: e.0 })
    }
}

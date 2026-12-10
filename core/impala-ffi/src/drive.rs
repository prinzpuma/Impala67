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

mod worker;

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


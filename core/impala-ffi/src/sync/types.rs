//! Sync-Typen an der Grenze: Rückruf, Fehler, Berichte, Status.

use super::*;

// ---------------------------------------------------------------------------
// Typen an der Grenze

/// Rückrufe der App. Werden vom Sync-Thread aufgerufen: schnell zurückkehren.
#[uniffi::export(with_foreign)]
pub trait SyncListener: Send + Sync {
    /// Fortschritt eines Durchgangs (`label`: Etappe, z. B. Abrufen/Senden/Dateien).
    fn on_progress(&self, label: String, current: u64, total: u64);
    /// Eine lokale Änderung wartet auf den Upload: Durchgang anstoßen (entprellt).
    fn on_sync_needed(&self);
}

#[derive(Debug, uniffi::Error)]
pub enum SyncFailure {
    /// Ungültiger Sync-Schlüssel.
    InvalidKey { reason: String },
    /// Mit `stop()` abgebrochen.
    Stopped,
    /// `retryable`: nach `sync_retry_delay_ms` erneut versuchen; `quota`: Cloud-Speicher voll.
    Failed { reason: String, status: Option<u16>, retryable: bool, quota: bool },
}

impl std::fmt::Display for SyncFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            SyncFailure::InvalidKey { reason: message } | SyncFailure::Failed { reason: message, .. } => {
                f.write_str(message)
            }
            SyncFailure::Stopped => f.write_str("Sync abgebrochen."),
        }
    }
}

impl std::error::Error for SyncFailure {}

impl From<SyncError> for SyncFailure {
    fn from(e: SyncError) -> Self {
        if e == SyncError::Stopped {
            return SyncFailure::Stopped;
        }
        SyncFailure::Failed {
            reason: e.to_string(),
            status: e.status(),
            retryable: e.is_retryable(),
            quota: e.is_quota(),
        }
    }
}

pub(super) fn gone() -> SyncFailure {
    SyncFailure::Failed { reason: "Sync-Thread beendet.".into(), status: None, retryable: false, quota: false }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SyncReport {
    /// Abgerufene Fremd-Events.
    pub received: u64,
    /// Hochgeladene eigene Events.
    pub sent: u64,
    /// Der Server hat den Upload lückenlos bestätigt.
    pub confirmed: bool,
    pub files_uploaded: u64,
    pub files_downloaded: u64,
    /// Dateien über der Größengrenze (Namen), nicht hochgeladen.
    pub oversized_files: Vec<String>,
    /// Konflikte (Konfliktkopien angelegt) beim Übernehmen.
    pub conflicts: u64,
}

/// Ergebnis von [`CloudSync::refetch_all`].
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RefetchReport {
    /// Vom Server abgerufene Events (auch schon bekannte).
    pub fetched: u64,
    /// Davon neu ins Log übernommen – vorher fehlten sie diesem Gerät.
    pub added: u64,
    /// Die ersten neu übernommenen Events (`Typ · Zeit · ID`).
    pub added_events: Vec<String>,
    pub sync: SyncReport,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SyncStatus {
    pub last_synced_seq: u64,
    pub last_uploaded_seq: u64,
    pub generation: u64,
    /// Belegter Cloud-Speicher in Prozent (0, solange unbekannt).
    pub usage_percent: f64,
    /// Lesbar, z. B. „12,3 MB von 1 GB“.
    pub usage_text: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum ServerAction {
    Nothing,
    /// Durchgang starten (`force_all`: nach einem Generationsschnitt alles neu senden).
    Sync {
        force_all: bool,
    },
    /// Server weist ab: Meldung zeigen, Verbindung schließen.
    Rejected {
        message: String,
    },
}

impl From<WsAction> for ServerAction {
    fn from(a: WsAction) -> Self {
        match a {
            WsAction::Nothing => ServerAction::Nothing,
            WsAction::Sync { force_all } => ServerAction::Sync { force_all },
            WsAction::Rejected(message) => ServerAction::Rejected { message },
        }
    }
}

pub(super) fn report(pass: &PassReport, conflicts: usize) -> SyncReport {
    let blobs = pass.blobs.as_ref();
    SyncReport {
        received: pass.received as u64,
        sent: if pass.push.uploaded { pass.push.events as u64 } else { 0 },
        confirmed: pass.push.confirmed,
        files_uploaded: blobs.map_or(0, |b| b.uploaded as u64),
        files_downloaded: blobs.map_or(0, |b| b.downloaded as u64),
        oversized_files: blobs.map(|b| b.oversized.clone()).unwrap_or_default(),
        conflicts: conflicts as u64,
    }
}

pub(super) fn status(state: &SyncState, usage: &StorageUsage) -> SyncStatus {
    SyncStatus {
        last_synced_seq: state.last_synced_seq,
        last_uploaded_seq: state.last_uploaded_seq,
        generation: state.generation,
        usage_percent: usage.percent,
        usage_text: usage.formatted.clone(),
    }
}

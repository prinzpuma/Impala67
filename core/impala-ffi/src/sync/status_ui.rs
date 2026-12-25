//! Statuszeile und Knopf des Live-Syncs (Texte und Zustände aus impala_sync::status).

use impala_sync::status;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SyncUiState {
    Disconnected,
    Connecting,
    Connected,
    Syncing,
    Error,
}

impl From<status::SyncState> for SyncUiState {
    fn from(s: status::SyncState) -> Self {
        match s {
            status::SyncState::Disconnected => SyncUiState::Disconnected,
            status::SyncState::Connecting => SyncUiState::Connecting,
            status::SyncState::Connected => SyncUiState::Connected,
            status::SyncState::Syncing => SyncUiState::Syncing,
            status::SyncState::Error => SyncUiState::Error,
        }
    }
}

impl From<SyncUiState> for status::SyncState {
    fn from(s: SyncUiState) -> Self {
        match s {
            SyncUiState::Disconnected => status::SyncState::Disconnected,
            SyncUiState::Connecting => status::SyncState::Connecting,
            SyncUiState::Connected => status::SyncState::Connected,
            SyncUiState::Syncing => status::SyncState::Syncing,
            SyncUiState::Error => status::SyncState::Error,
        }
    }
}

/// Was der Live-Sync gerade tut.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SyncUiPhase {
    /// Noch keine Verbindungsdaten.
    NotConfigured,
    /// Von Hand getrennt.
    Disconnected,
    Connecting,
    /// Das Gerät hat kein Netz.
    Offline,
    Syncing,
    /// Durchgang gescheitert, der nächste Versuch läuft nach `delay_ms`.
    Retrying { delay_ms: u64 },
    /// Durchgang fertig; `live`: Der WebSocket ist angemeldet.
    Synced { live: bool, conflicts: u64 },
    /// WebSocket angemeldet, ohne neuen Durchgang.
    Live,
    /// `unreachable`: keine Antwort vom Server; `quota`: Cloud-Speicher voll.
    Failed { reason: String, unreachable: bool, quota: bool },
    /// Schlüssel oder Server beim Einrichten abgelehnt.
    SetupFailed { reason: String },
    /// Der Server weist den WebSocket ab.
    Rejected { reason: String },
}

impl From<SyncUiPhase> for status::SyncPhase {
    fn from(p: SyncUiPhase) -> Self {
        use status::SyncPhase as P;
        match p {
            SyncUiPhase::NotConfigured => P::NotConfigured,
            SyncUiPhase::Disconnected => P::Disconnected,
            SyncUiPhase::Connecting => P::Connecting,
            SyncUiPhase::Offline => P::Offline,
            SyncUiPhase::Syncing => P::Syncing,
            SyncUiPhase::Retrying { delay_ms } => P::Retrying { delay_ms },
            SyncUiPhase::Synced { live, conflicts } => P::Synced { live, conflicts },
            SyncUiPhase::Live => P::Live,
            SyncUiPhase::Failed { reason, unreachable, quota } => P::Failed { message: reason, unreachable, quota },
            SyncUiPhase::SetupFailed { reason } => P::SetupFailed { message: reason },
            SyncUiPhase::Rejected { reason } => P::Rejected { message: reason },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SyncUiView {
    pub state: SyncUiState,
    pub label: String,
    pub detail: String,
}

/// Punkt, Zeile und Beschreibung zum Stand des Live-Syncs.
#[uniffi::export]
pub fn sync_ui_view(phase: SyncUiPhase) -> SyncUiView {
    let v = status::sync_view(&phase.into());
    SyncUiView { state: v.state.into(), label: v.label.to_owned(), detail: v.detail }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SyncUiAction {
    /// Verbindungsdaten fehlen.
    Setup,
    Connect,
    Sync,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SyncUiButton {
    pub action: SyncUiAction,
    pub label: String,
    pub enabled: bool,
}

/// Hauptknopf der Sync-Einstellungen; `configured`: Server und Schlüssel sind eingetragen.
#[uniffi::export]
pub fn sync_ui_button(state: SyncUiState, configured: bool) -> SyncUiButton {
    let b = status::sync_button(state.into(), configured);
    let action = match b.action {
        status::SyncAction::Setup => SyncUiAction::Setup,
        status::SyncAction::Connect => SyncUiAction::Connect,
        status::SyncAction::Sync => SyncUiAction::Sync,
    };
    SyncUiButton { action, label: b.label.to_owned(), enabled: b.enabled }
}

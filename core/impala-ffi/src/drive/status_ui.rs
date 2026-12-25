//! Drive-Anzeige: Anmeldestand, Statuszeile und Knopf (Texte und Zustände aus impala_drive::status).

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DriveAuth {
    Disconnected,
    Connecting,
    Connected,
    /// Sitzung bekannt, Token abgelaufen: „Pausiert“.
    RenewalRequired,
}

impl From<DriveAuth> for AuthState {
    fn from(a: DriveAuth) -> Self {
        match a {
            DriveAuth::Disconnected => AuthState::Disconnected,
            DriveAuth::Connecting => AuthState::Connecting,
            DriveAuth::Connected => AuthState::Connected,
            DriveAuth::RenewalRequired => AuthState::RenewalRequired,
        }
    }
}

impl From<AuthState> for DriveAuth {
    fn from(a: AuthState) -> Self {
        match a {
            AuthState::Disconnected => DriveAuth::Disconnected,
            AuthState::Connecting => DriveAuth::Connecting,
            AuthState::Connected => DriveAuth::Connected,
            AuthState::RenewalRequired => DriveAuth::RenewalRequired,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DriveUiState {
    Idle,
    Syncing,
    Waiting,
    Ok,
    Error,
}

impl From<DriveUiState> for UiState {
    fn from(s: DriveUiState) -> Self {
        match s {
            DriveUiState::Idle => UiState::Idle,
            DriveUiState::Syncing => UiState::Syncing,
            DriveUiState::Waiting => UiState::Waiting,
            DriveUiState::Ok => UiState::Ok,
            DriveUiState::Error => UiState::Error,
        }
    }
}

impl From<UiState> for DriveUiState {
    fn from(s: UiState) -> Self {
        match s {
            UiState::Idle => DriveUiState::Idle,
            UiState::Syncing => DriveUiState::Syncing,
            UiState::Waiting => DriveUiState::Waiting,
            UiState::Ok => DriveUiState::Ok,
            UiState::Error => DriveUiState::Error,
        }
    }
}

/// Eine Aussage für die Anzeige.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DriveStatusView {
    pub state: DriveUiState,
    pub label: String,
    pub detail: String,
}

impl From<status::StatusView> for DriveStatusView {
    fn from(v: status::StatusView) -> Self {
        DriveStatusView { state: v.state.into(), label: v.label, detail: v.detail }
    }
}

/// Anmeldezustand aus „Token gültig“ und „Sitzung bekannt“.
#[uniffi::export]
pub fn drive_auth_state(token_valid: bool, session_known: bool) -> DriveAuth {
    status::auth_state(token_valid, session_known).into()
}

/// Ablaufzeit eines frischen Tokens (ms seit 1970): eine Minute Puffer, ohne Angabe eine Stunde.
#[uniffi::export]
pub fn drive_token_expiry_ms(now_ms: f64, expires_in_s: Option<f64>) -> f64 {
    status::token_expiry_ms(now_ms, expires_in_s)
}

/// Anzeige nach einem Sync: Anmeldung, Netz, letzter Sync-Zustand (`sync_state`/`sync_label`/
/// `sync_detail`, leer = `Idle`) und E-Mail (leer, solange unbekannt).
#[uniffi::export]
pub fn drive_status_view(
    auth: DriveAuth,
    sync_state: DriveUiState,
    sync_label: String,
    sync_detail: String,
    online: bool,
    email: String,
) -> DriveStatusView {
    let sync = SyncUi::new(sync_state.into(), &sync_label, &sync_detail);
    status::status_view(auth.into(), &sync, online, &email).into()
}

/// Anzeige-Zustand nach einem erfolgreichen Sync (`DriveReport.label`).
#[uniffi::export]
pub fn drive_synced_ui(label: String) -> DriveStatusView {
    let ui = SyncUi::new(UiState::Ok, &label, "");
    DriveStatusView { state: ui.state.into(), label: ui.label, detail: ui.detail }
}

/// Anzeige-Zustand nach einem gescheiterten Sync (`message` aus `DriveFailure`). `None` bei
/// abgelaufener Anmeldung: Das zeigt `drive_status_view` als „Pausiert“, kein Fehler.
#[uniffi::export]
pub fn drive_failed_ui(message: String, session_expired: bool, online: bool) -> Option<DriveStatusView> {
    let error = if session_expired { DriveError::SessionExpired } else { DriveError::BadResponse(message) };
    SyncUi::failed(&error, online).map(|ui| DriveStatusView {
        state: ui.state.into(),
        label: ui.label,
        detail: ui.detail,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DriveButton {
    /// Client-ID fehlt: erst einrichten.
    Setup,
    Sync,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DriveActionView {
    pub action: DriveButton,
    pub label: String,
}

/// Hauptknopf der Drive-Einstellungen.
#[uniffi::export]
pub fn drive_action_state(has_client: bool, connected: bool, needs_login: bool) -> DriveActionView {
    let (action, label) = status::action_state(has_client, connected, needs_login);
    let action = match action {
        DriveAction::Setup => DriveButton::Setup,
        DriveAction::Sync => DriveButton::Sync,
    };
    DriveActionView { action, label: label.to_owned() }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DriveTone {
    Ok,
    Warn,
    Idle,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DriveAccountView {
    pub tone: DriveTone,
    pub title: String,
    pub detail: String,
}

/// Drive-Block der Einstellungen; `last_ok`: fertig formatierter Zeitpunkt der letzten Sicherung, sonst leer.
#[uniffi::export]
pub fn drive_account_view(
    has_client: bool,
    connected: bool,
    needs_login: bool,
    email: String,
    last_ok: String,
) -> DriveAccountView {
    let account = status::Account {
        has_client,
        connected,
        needs_login,
        email: &email,
        last_ok: &last_ok,
        stale: false,
        silent_renewal: true,
    };
    let v = status::account_view(&account);
    let tone = match v.tone {
        status::Tone::Ok => DriveTone::Ok,
        status::Tone::Warn => DriveTone::Warn,
        status::Tone::Idle => DriveTone::Idle,
    };
    DriveAccountView { tone, title: v.title.to_owned(), detail: v.detail }
}

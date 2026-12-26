//! Statuszeilen und Knöpfe von Live-Sync, Drive und Datensicherheit für die PWA
//! (Regeln und Texte: `impala_sync::status`, `impala_drive::status`).

use impala_drive::status as drive;
use impala_sync::status::{SyncPhase, SyncState, sync_button, sync_view};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

use crate::js::{from_js, to_js};

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

fn flag(v: &Value, key: &str) -> bool {
    v[key].as_bool().unwrap_or(false)
}

/// `{ status, label, detail }` zum Stand des Live-Syncs; `data`: `{ delayMs, live, conflicts, message }`.
#[wasm_bindgen(js_name = syncStatusView)]
pub fn sync_status_view(phase: &str, data: JsValue) -> JsValue {
    let d: Value = from_js(&data).unwrap_or_default();
    let message = text(&d, "message").to_owned();
    let v = sync_view(&match phase {
        "disconnected" => SyncPhase::Disconnected,
        "connecting" => SyncPhase::Connecting,
        "offline" => SyncPhase::Offline,
        "syncing" => SyncPhase::Syncing,
        "retrying" => SyncPhase::Retrying { delay_ms: d["delayMs"].as_f64().unwrap_or(0.0) as u64 },
        "synced" => SyncPhase::Synced {
            live: flag(&d, "live"),
            conflicts: d["conflicts"].as_f64().unwrap_or(0.0) as u64,
        },
        "live" => SyncPhase::Live,
        "failed" => SyncPhase::Failed { quota: message.to_lowercase().contains("quota"), unreachable: false, message },
        "setup-failed" => SyncPhase::SetupFailed { message },
        "rejected" => SyncPhase::Rejected { message },
        _ => SyncPhase::NotConfigured,
    });
    to_js(&json!({ "status": v.state.as_str(), "label": v.label, "detail": v.detail }))
}

/// Hauptknopf des Live-Syncs: `{ action, label, disabled }`.
#[wasm_bindgen(js_name = syncButton)]
pub fn sync_button_js(status: &str, configured: bool) -> JsValue {
    let b = sync_button(SyncState::parse(status), configured);
    to_js(&json!({ "action": b.action.as_str(), "label": b.label, "disabled": !b.enabled }))
}

/// Anmeldezustand: `connected`, `renewal-required` oder `disconnected`.
#[wasm_bindgen(js_name = driveAuthState)]
pub fn drive_auth_state(token_valid: bool, session_known: bool) -> String {
    drive::auth_state(token_valid, session_known).as_str().to_owned()
}

/// `{ state, label, detail }` aus `{ authState, syncState, online, email, label, detail }`.
#[wasm_bindgen(js_name = driveStatusView)]
pub fn drive_status_view(input: JsValue) -> JsValue {
    let d: Value = from_js(&input).unwrap_or_default();
    let auth = match text(&d, "authState") {
        "connecting" => drive::AuthState::Connecting,
        "connected" => drive::AuthState::Connected,
        "renewal-required" => drive::AuthState::RenewalRequired,
        _ => drive::AuthState::Disconnected,
    };
    let state = match text(&d, "syncState") {
        "syncing" => drive::UiState::Syncing,
        "waiting" => drive::UiState::Waiting,
        "ok" => drive::UiState::Ok,
        "error" => drive::UiState::Error,
        _ => drive::UiState::Idle,
    };
    let sync = drive::SyncUi::new(state, text(&d, "label"), text(&d, "detail"));
    let v = drive::status_view(auth, &sync, flag(&d, "online"), text(&d, "email"));
    to_js(&json!({ "state": v.state.as_str(), "label": v.label, "detail": v.detail }))
}

/// Drive-Block der Einstellungen: `{ tone, title, detail, action, button }` aus
/// `{ hasClient, connected, needsLogin, email, lastOk, stale }`.
#[wasm_bindgen(js_name = driveAccountView)]
pub fn drive_account_view(input: JsValue) -> JsValue {
    let d: Value = from_js(&input).unwrap_or_default();
    let account = drive::Account {
        has_client: flag(&d, "hasClient"),
        connected: flag(&d, "connected"),
        needs_login: flag(&d, "needsLogin"),
        email: text(&d, "email"),
        last_ok: text(&d, "lastOk"),
        stale: flag(&d, "stale"),
        silent_renewal: false,
    };
    let v = drive::account_view(&account);
    let (action, button) = drive::action_state(account.has_client, account.connected, account.needs_login);
    let action = match action {
        drive::DriveAction::Setup => "setup",
        drive::DriveAction::Sync => "sync",
    };
    to_js(&json!({ "tone": v.tone.as_str(), "title": v.title, "detail": v.detail, "action": action, "button": button }))
}

/// Datensicherheit: `{ level, since, needsHint, snoozeMs }`.
#[wasm_bindgen(js_name = backupView)]
pub fn backup_view(has_channel: bool, unsafe_since: Option<String>, now_ms: f64) -> JsValue {
    let (level, since) = drive::backup_view(has_channel, unsafe_since.as_deref(), now_ms);
    to_js(&json!({
        "level": level.as_str(), "since": since, "needsHint": level.needs_hint(), "snoozeMs": level.snooze_ms(),
    }))
}

/// Backup-Übersichtskachel: `{ tone, text, action, label? }` aus
/// `{ level, sinceLabel, cloudflare, drive, lastDriveIso, lastDriveLabel, lastExportIso, lastExportLabel, nowMs }`.
#[wasm_bindgen(js_name = backupOverviewView)]
pub fn backup_overview_view(input: JsValue) -> JsValue {
    let d: Value = from_js(&input).unwrap_or_default();
    let level = match text(&d, "level") {
        "pending" => drive::BackupLevel::Pending,
        "stale" => drive::BackupLevel::Stale,
        "local" => drive::BackupLevel::Local,
        _ => drive::BackupLevel::Safe,
    };
    let v = drive::backup_overview_view(&drive::BackupOverviewInput {
        level,
        since_label: d["sinceLabel"].as_str(),
        cloudflare: flag(&d, "cloudflare"),
        drive: flag(&d, "drive"),
        last_drive_iso: d["lastDriveIso"].as_str(),
        last_drive_label: d["lastDriveLabel"].as_str(),
        last_export_iso: d["lastExportIso"].as_str(),
        last_export_label: d["lastExportLabel"].as_str(),
        now_ms: d["nowMs"].as_f64().unwrap_or(0.0),
    });
    let mut out = json!({ "tone": v.tone.as_str(), "text": v.text, "action": v.action.as_str() });
    if let Some(label) = v.label {
        out["label"] = Value::String(label);
    }
    to_js(&out)
}

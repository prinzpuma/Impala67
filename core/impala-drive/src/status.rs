//! Anzeige-Zustand (`web/drive-status.js`, `web/backup-status.js`, Drive-Teil von
//! `web/settings-action-state.js`): EINE Aussage aus Anmeldung, Netz und letztem Sync.

use serde_json::Value;

use crate::DriveError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthState {
    Disconnected,
    Connecting,
    Connected,
    /// Sitzung bekannt, Token abgelaufen (Googles Web-Anmeldung hält eine Stunde – Normalfall).
    RenewalRequired,
}

impl AuthState {
    pub fn as_str(self) -> &'static str {
        match self {
            AuthState::Disconnected => "disconnected",
            AuthState::Connecting => "connecting",
            AuthState::Connected => "connected",
            AuthState::RenewalRequired => "renewal-required",
        }
    }
}

/// `driveAuthState`.
pub fn auth_state(token_valid: bool, session_known: bool) -> AuthState {
    match (token_valid, session_known) {
        (true, _) => AuthState::Connected,
        (false, true) => AuthState::RenewalRequired,
        (false, false) => AuthState::Disconnected,
    }
}

/// Ablaufzeit eines frischen Tokens: eine Minute Puffer, ohne Angabe eine Stunde.
pub fn token_expiry_ms(now_ms: f64, expires_in_s: Option<f64>) -> f64 {
    let secs = expires_in_s.filter(|s| s.is_finite() && *s != 0.0).unwrap_or(3600.0);
    now_ms + secs * 1000.0 - 60_000.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiState {
    Idle,
    Syncing,
    Waiting,
    Ok,
    Error,
}

impl UiState {
    pub fn as_str(self) -> &'static str {
        match self {
            UiState::Idle => "idle",
            UiState::Syncing => "syncing",
            UiState::Waiting => "waiting",
            UiState::Ok => "ok",
            UiState::Error => "error",
        }
    }
}

/// Letzter Sync-Zustand für die Anzeige (`syncUi`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncUi {
    pub state: UiState,
    pub label: String,
    pub detail: String,
}

impl SyncUi {
    pub fn idle() -> SyncUi {
        SyncUi { state: UiState::Idle, label: String::new(), detail: String::new() }
    }

    /// `emitSyncStatus`: ohne Detail gilt die Beschriftung.
    pub fn new(state: UiState, label: &str, detail: &str) -> SyncUi {
        let detail = if detail.is_empty() { label } else { detail };
        SyncUi { state, label: label.to_owned(), detail: detail.to_owned() }
    }

    /// Nach einem gescheiterten Sync. `None`: Anmeldung abgelaufen – das zeigt der Auth-Zustand
    /// („Pausiert“), kein Fehler.
    pub fn failed(error: &DriveError, online: bool) -> Option<SyncUi> {
        if *error == DriveError::SessionExpired {
            return None;
        }
        let message = error.to_string();
        Some(if online {
            SyncUi::new(UiState::Error, "Sync fehlgeschlagen", &message)
        } else {
            SyncUi::new(UiState::Waiting, "Offline", &message)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusView {
    pub state: UiState,
    pub label: String,
    pub detail: String,
}

/// `driveStatusView`.
pub fn status_view(auth: AuthState, sync: &SyncUi, online: bool, email: &str) -> StatusView {
    let view = |state, label: &str, detail: &str| StatusView { state, label: label.into(), detail: detail.into() };
    match auth {
        AuthState::Connecting => view(UiState::Syncing, "Anmeldung läuft…", "Google-Verbindung wird hergestellt"),
        AuthState::Disconnected => view(UiState::Idle, "Nicht verbunden", "Google Drive ist nicht verbunden"),
        _ if !online => view(UiState::Waiting, "Offline", "Drive-Sync wartet auf eine Internetverbindung"),
        AuthState::RenewalRequired => {
            view(UiState::Idle, "Pausiert", "Sichert weiter, sobald du auf „Jetzt sichern“ tippst")
        }
        _ if sync.state != UiState::Idle => {
            let label = if sync.label.is_empty() { "Drive-Sync" } else { &sync.label };
            let detail = if sync.detail.is_empty() { label } else { &sync.detail };
            view(sync.state, label, detail)
        }
        _ if email.is_empty() => view(UiState::Idle, "Verbunden", "Google Drive ist verbunden"),
        _ => view(UiState::Idle, "Verbunden", &format!("Verbunden als {email}")),
    }
}

/// Hauptknopf der Drive-Einstellungen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveAction {
    /// Client-ID fehlt: erst einrichten.
    Setup,
    Sync,
}

/// `driveActionState`: Aktion und Beschriftung.
pub fn action_state(has_client: bool, connected: bool, needs_login: bool) -> (DriveAction, &'static str) {
    match (has_client, needs_login, connected) {
        (false, _, _) => (DriveAction::Setup, "Drive einrichten"),
        (true, true, _) => (DriveAction::Sync, "Jetzt sichern"),
        (true, false, true) => (DriveAction::Sync, "Drive synchronisieren"),
        (true, false, false) => (DriveAction::Sync, "Mit Google anmelden & synchronisieren"),
    }
}

/// Punkt vor dem Drive-Block der Einstellungen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Warn,
    Idle,
}

impl Tone {
    pub fn as_str(self) -> &'static str {
        match self {
            Tone::Ok => "ok",
            Tone::Warn => "warn",
            Tone::Idle => "idle",
        }
    }
}

/// Stand der Drive-Anmeldung für die Einstellungen.
#[derive(Debug, Clone, Copy, Default)]
pub struct Account<'a> {
    /// Client-ID vorhanden.
    pub has_client: bool,
    pub connected: bool,
    pub needs_login: bool,
    pub email: &'a str,
    /// Fertig formatierter Zeitpunkt der letzten Sicherung, sonst leer.
    pub last_ok: &'a str,
    /// Ungesichertes liegt schon länger nur auf diesem Gerät.
    pub stale: bool,
    /// Die Plattform erneuert die Anmeldung still (Apps); im Browser hält sie nur eine Stunde.
    pub silent_renewal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountView {
    pub tone: Tone,
    pub title: &'static str,
    pub detail: String,
}

/// `driveContent`: Titel und Beschreibung des Drive-Blocks.
pub fn account_view(a: &Account) -> AccountView {
    let saved = if a.last_ok.is_empty() { String::new() } else { format!("Zuletzt gesichert {}", a.last_ok) };
    let join = |parts: [&str; 2]| parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ");
    let (tone, title, detail) = if a.needs_login {
        // Im Browser der Normalfall nach einer Stunde, in den Apps muss wirklich jemand handeln.
        let tone = if a.silent_renewal || a.stale { Tone::Warn } else { Tone::Idle };
        let hint = if a.silent_renewal {
            "Google verlangt eine neue Anmeldung – ein Tipp sichert weiter"
        } else {
            "Google meldet dich nach einer Stunde ab – ein Tipp sichert weiter"
        };
        (tone, "Pausiert", join([&saved, hint]))
    } else if a.connected {
        (Tone::Ok, "Verbunden", join([if a.email.is_empty() { "Google Drive" } else { a.email }, &saved]))
    } else if a.has_client {
        (Tone::Idle, "Nicht verbunden", "Google öffnet erst nach deinem Klick ein Anmeldefenster".to_owned())
    } else {
        // Die Apps bringen ihre Client-ID mit; nur im Browser lässt sie sich eintragen.
        let detail = if a.silent_renewal {
            "In dieser App-Version fehlt die Google Client-ID"
        } else {
            "Trag unten eine Google Client-ID ein"
        };
        (Tone::Warn, "Einrichtung erforderlich", detail.to_owned())
    };
    AccountView { tone, title, detail }
}

// ---- Datensicherheit (backup-status.js) ---------------------------------------------

/// Ab diesem Alter gilt Ungesichertes als liegengeblieben.
pub const BACKUP_STALE_MS: f64 = 24.0 * 3600e3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackupLevel {
    /// Nichts Ungesichertes.
    #[default]
    Safe,
    /// Frisch, wird gleich mitgenommen.
    Pending,
    /// Sync eingerichtet, hängt aber hinterher.
    Stale,
    /// Gar kein Sync: Daten nur auf diesem Gerät.
    Local,
}

impl BackupLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            BackupLevel::Safe => "safe",
            BackupLevel::Pending => "pending",
            BackupLevel::Stale => "stale",
            BackupLevel::Local => "local",
        }
    }

    /// Wie lange „Später“ den Hinweis ausblendet (wer bewusst ohne Sync arbeitet: seltener).
    pub fn snooze_ms(self) -> f64 {
        if self == BackupLevel::Local { 14.0 * 24.0 * 3600e3 } else { 3.0 * 24.0 * 3600e3 }
    }

    /// Hinweis auf der Startseite nur bei echtem Handlungsbedarf.
    pub fn needs_hint(self) -> bool {
        matches!(self, BackupLevel::Stale | BackupLevel::Local)
    }
}

/// `backupView`: `unsafe_since` ist der Zeitstempel des ältesten ungesicherten eigenen Events.
pub fn backup_view(has_channel: bool, unsafe_since: Option<&str>, now_ms: f64) -> (BackupLevel, Option<String>) {
    let Some((since, ms)) = unsafe_since.and_then(|s| Some((s, parse_iso_ms(s)?))) else {
        return (BackupLevel::Safe, None);
    };
    let level = if now_ms - ms < BACKUP_STALE_MS {
        BackupLevel::Pending
    } else if has_channel {
        BackupLevel::Stale
    } else {
        BackupLevel::Local
    };
    (level, Some(since.to_owned()))
}

/// Bis zu welcher lokalen `seq` alles außerhalb des Geräts liegt (Cloudflare nur, wenn aktiv;
/// der Drive-Wasserstand gilt auch nach dem Abmelden).
pub fn protected_seq(cloudflare_active: bool, cloudflare_uploaded: u64, drive_uploaded: u64) -> u64 {
    (if cloudflare_active { cloudflare_uploaded } else { 0 }).max(drive_uploaded)
}

/// Zeitstempel des ersten eigenen (nicht importierten, nicht abgeleiteten) Events über dem
/// Wasserstand (`isLocalOnly`). Events in `seq`-Reihenfolge.
pub fn first_unsafe_at(events: &[Value], protected_seq: u64) -> Option<String> {
    let flag = |ev: &Value, k: &str| ev.get(k).is_some_and(|v| !matches!(v, Value::Null | Value::Bool(false)));
    events
        .iter()
        .find(|ev| {
            ev.get("seq").and_then(Value::as_u64).unwrap_or(0) > protected_seq
                && !flag(ev, "_remote")
                && !flag(ev, "_derived")
        })
        .and_then(|ev| ev.get("t").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_owned))
}

/// ISO-Zeit (`YYYY-MM-DDTHH:MM:SS[.sss]Z` oder ohne Uhrzeit) in ms; sonst `None` (`Date.parse` → NaN).
pub fn parse_iso_ms(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    let num = |r: std::ops::Range<usize>| -> Option<i64> {
        let part = s.get(r)?;
        part.bytes().all(|c| c.is_ascii_digit()).then(|| part.parse().ok())?
    };
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    if b.get(4) != Some(&b'-') || b.get(7) != Some(&b'-') || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let mut ms = 0i64;
    if b.len() > 10 {
        if b.get(10) != Some(&b'T') || b.get(13) != Some(&b':') || b.get(16) != Some(&b':') || b.last() != Some(&b'Z') {
            return None;
        }
        let (h, mi, sec) = (num(11..13)?, num(14..16)?, num(17..19)?);
        let frac = match &s[19..s.len() - 1] {
            "" => 0,
            f if f.len() == 4 && f.starts_with('.') => num(20..23)?,
            _ => return None,
        };
        if h > 24 || mi > 59 || sec > 59 {
            return None;
        }
        ms = ((h * 60 + mi) * 60 + sec) * 1000 + frac;
    }
    Some((crate::api::days_from_civil(y, m, d) * 86_400_000 + ms) as f64)
}

// ---- Backup-Übersicht (settings-action-state.js) ------------------------------------

/// Ab diesem Alter gilt die letzte eigenständige Sicherung (Drive oder Datei) als alt.
pub const BACKUP_SNAPSHOT_OLD_MS: f64 = 14.0 * 24.0 * 3600e3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupOverviewAction {
    Now,
    Export,
    Manage,
}

impl BackupOverviewAction {
    pub fn as_str(self) -> &'static str {
        match self {
            BackupOverviewAction::Now => "now",
            BackupOverviewAction::Export => "export",
            BackupOverviewAction::Manage => "manage",
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BackupOverviewInput<'a> {
    pub level: BackupLevel,
    pub since_label: Option<&'a str>,
    pub cloudflare: bool,
    pub drive: bool,
    pub last_drive_iso: Option<&'a str>,
    pub last_drive_label: Option<&'a str>,
    pub last_export_iso: Option<&'a str>,
    pub last_export_label: Option<&'a str>,
    pub now_ms: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupOverviewView {
    pub tone: Tone,
    pub text: String,
    pub action: BackupOverviewAction,
    pub label: Option<String>,
}

/// Kachel „Backup“ der Übersicht (`backupOverviewState`).
pub fn backup_overview_view(input: &BackupOverviewInput<'_>) -> BackupOverviewView {
    let live = if input.cloudflare { " · Live-Sync aktiv" } else { "" };
    let fresh = if input.drive {
        (BackupOverviewAction::Now, Some("Jetzt sichern"))
    } else {
        (BackupOverviewAction::Export, Some("Backup erstellen"))
    };
    if input.level == BackupLevel::Stale {
        return BackupOverviewView {
            tone: Tone::Warn,
            text: format!("Ungesichert seit {}", input.since_label.unwrap_or("")),
            action: BackupOverviewAction::Now,
            label: Some("Jetzt sichern".to_owned()),
        };
    }
    // Ohne Sync zählt eine exportierte Datei; deren Alter bewertet der Rest unten.
    if input.level == BackupLevel::Local && input.last_export_iso.filter(|s| !s.is_empty()).is_none() {
        return BackupOverviewView {
            tone: Tone::Warn,
            text: "Daten liegen nur auf diesem Gerät".to_owned(),
            action: fresh.0,
            label: fresh.1.map(str::to_owned),
        };
    }
    let candidates = [
        ("Google Drive", input.last_drive_iso, input.last_drive_label),
        ("Datei", input.last_export_iso, input.last_export_label),
    ];
    let latest = candidates
        .into_iter()
        .filter_map(|(source, iso, label)| {
            let iso = iso?;
            let ms = parse_iso_ms(iso)?;
            Some((source, iso, label, ms))
        })
        .fold(None, |best: Option<(&str, &str, Option<&str>, f64)>, cur| match best {
            // Gleichstand: Google Drive zuerst (wie stabile absteigende JS-Sortierung).
            Some(b) if b.3 >= cur.3 => Some(b),
            _ => Some(cur),
        });
    let Some((source, latest_iso, latest_label, latest_ms)) = latest else {
        let text = if input.cloudflare {
            "Live-Sync aktiv · noch keine eigene Sicherung"
        } else {
            "Noch kein Backup"
        };
        return BackupOverviewView {
            tone: Tone::Idle,
            text: text.to_owned(),
            action: fresh.0,
            label: fresh.1.map(str::to_owned),
        };
    };
    let age_ms = input.now_ms - latest_ms;
    if age_ms >= BACKUP_SNAPSHOT_OLD_MS {
        let days = (age_ms / 864e5).floor() as i64;
        return BackupOverviewView {
            tone: Tone::Warn,
            text: format!("Letzte Sicherung vor {days} Tagen ({source}){live}"),
            action: fresh.0,
            label: fresh.1.map(str::to_owned),
        };
    }
    let date_label = latest_label
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| latest_iso.chars().take(10).collect());
    BackupOverviewView {
        tone: Tone::Ok,
        text: format!("Gesichert {date_label} ({source}){live}"),
        action: BackupOverviewAction::Manage,
        label: None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn iso() {
        assert_eq!(parse_iso_ms("1970-01-01T00:00:01.500Z"), Some(1500.0));
        assert_eq!(parse_iso_ms("2026-10-27T14:05:00Z"), parse_iso_ms("2026-10-27T14:05:00.000Z"));
        assert_eq!(parse_iso_ms("kaputt"), None);
        assert_eq!(parse_iso_ms("2026-13-01"), None);
    }

    #[test]
    fn unsafe_events() {
        let evs = [
            json!({"seq": 3, "t": "a"}),
            json!({"seq": 4, "t": "b", "_remote": true}),
            json!({"seq": 5, "t": "c", "_derived": true}),
            json!({"seq": 6, "t": "d"}),
        ];
        assert_eq!(first_unsafe_at(&evs, 3).as_deref(), Some("d"));
        assert_eq!(first_unsafe_at(&evs, 2).as_deref(), Some("a"));
        assert_eq!(first_unsafe_at(&evs, 6), None);
        assert_eq!(protected_seq(false, 9, 4), 4);
        assert_eq!(protected_seq(true, 9, 4), 9);
    }

    #[test]
    fn account() {
        let base = Account { has_client: true, last_ok: "24.12.26", ..Account::default() };
        assert_eq!(account_view(&base).title, "Nicht verbunden");
        let v = account_view(&Account { connected: true, ..base });
        assert_eq!((v.tone, v.detail.as_str()), (Tone::Ok, "Google Drive · Zuletzt gesichert 24.12.26"));
        let paused = Account { connected: true, needs_login: true, ..base };
        assert_eq!((account_view(&paused).tone, account_view(&paused).title), (Tone::Idle, "Pausiert"));
        assert_eq!(account_view(&Account { silent_renewal: true, ..paused }).tone, Tone::Warn);
        assert_eq!(account_view(&Account::default()).title, "Einrichtung erforderlich");
    }

    #[test]
    fn failed_sync_ui() {
        assert_eq!(SyncUi::failed(&DriveError::SessionExpired, true), None);
        let ui = SyncUi::failed(&DriveError::Http { status: 500, body: "x".into() }, false).unwrap();
        assert_eq!(
            (ui.state, ui.label.as_str(), ui.detail.as_str()),
            (UiState::Waiting, "Offline", "Drive-Fehler 500: x")
        );
        assert_eq!(token_expiry_ms(0.0, None), 3_540_000.0);
    }

    #[test]
    fn backup_overview() {
        let now = parse_iso_ms("2026-12-26T12:00:00Z").unwrap();
        let fresh_iso = "2026-12-20T12:00:00Z";
        let old_iso = "2026-12-12T12:00:00Z"; // genau 14 Tage alt
        let newer_iso = "2026-12-25T12:00:00Z";

        // Stale überschreibt alles.
        let v = backup_overview_view(&BackupOverviewInput {
            level: BackupLevel::Stale,
            since_label: Some("20.12.26"),
            cloudflare: true,
            drive: false,
            last_drive_iso: Some(newer_iso),
            now_ms: now,
            ..Default::default()
        });
        assert_eq!(
            v,
            BackupOverviewView {
                tone: Tone::Warn,
                text: "Ungesichert seit 20.12.26".into(),
                action: BackupOverviewAction::Now,
                label: Some("Jetzt sichern".into()),
            }
        );

        // Local ohne Export -> Warnung, Aktion je nach drive.
        let v = backup_overview_view(&BackupOverviewInput {
            level: BackupLevel::Local,
            last_export_iso: Some(""),
            drive: false,
            now_ms: now,
            ..Default::default()
        });
        assert_eq!(
            v,
            BackupOverviewView {
                tone: Tone::Warn,
                text: "Daten liegen nur auf diesem Gerät".into(),
                action: BackupOverviewAction::Export,
                label: Some("Backup erstellen".into()),
            }
        );

        // Local mit frischem Export -> Ok, mit altem Export -> Warn nach Alter.
        let v = backup_overview_view(&BackupOverviewInput {
            level: BackupLevel::Local,
            last_export_iso: Some(fresh_iso),
            last_export_label: Some("20.12.26"),
            now_ms: now,
            ..Default::default()
        });
        assert_eq!(
            v,
            BackupOverviewView {
                tone: Tone::Ok,
                text: "Gesichert 20.12.26 (Datei)".into(),
                action: BackupOverviewAction::Manage,
                label: None,
            }
        );
        let v = backup_overview_view(&BackupOverviewInput {
            level: BackupLevel::Local,
            last_export_iso: Some(old_iso),
            now_ms: now,
            ..Default::default()
        });
        assert_eq!(
            v,
            BackupOverviewView {
                tone: Tone::Warn,
                text: "Letzte Sicherung vor 14 Tagen (Datei)".into(),
                action: BackupOverviewAction::Export,
                label: Some("Backup erstellen".into()),
            }
        );

        // Keine gültige Sicherung: Idle mit und ohne Cloudflare.
        let v = backup_overview_view(&BackupOverviewInput {
            cloudflare: false,
            last_drive_iso: Some("kaputt"),
            now_ms: now,
            ..Default::default()
        });
        assert_eq!(
            v,
            BackupOverviewView {
                tone: Tone::Idle,
                text: "Noch kein Backup".into(),
                action: BackupOverviewAction::Export,
                label: Some("Backup erstellen".into()),
            }
        );
        let v = backup_overview_view(&BackupOverviewInput {
            cloudflare: true,
            drive: true,
            now_ms: now,
            ..Default::default()
        });
        assert_eq!(
            v,
            BackupOverviewView {
                tone: Tone::Idle,
                text: "Live-Sync aktiv · noch keine eigene Sicherung".into(),
                action: BackupOverviewAction::Now,
                label: Some("Jetzt sichern".into()),
            }
        );

        // >= 14 Tage mit Drive und Live-Sync.
        let v = backup_overview_view(&BackupOverviewInput {
            cloudflare: true,
            drive: true,
            last_drive_iso: Some(old_iso),
            now_ms: now,
            ..Default::default()
        });
        assert_eq!(
            v,
            BackupOverviewView {
                tone: Tone::Warn,
                text: "Letzte Sicherung vor 14 Tagen (Google Drive) · Live-Sync aktiv".into(),
                action: BackupOverviewAction::Now,
                label: Some("Jetzt sichern".into()),
            }
        );

        // < 14 Tage: Fallback auf ISO-Datum (erste 10 Zeichen) wenn Label fehlt/leer.
        let v = backup_overview_view(&BackupOverviewInput {
            cloudflare: true,
            last_drive_iso: Some(fresh_iso),
            last_drive_label: Some(""),
            now_ms: now,
            ..Default::default()
        });
        assert_eq!(
            v,
            BackupOverviewView {
                tone: Tone::Ok,
                text: "Gesichert 2026-12-20 (Google Drive) · Live-Sync aktiv".into(),
                action: BackupOverviewAction::Manage,
                label: None,
            }
        );

        // Neueres von Google Drive vs Datei gewinnt.
        let v = backup_overview_view(&BackupOverviewInput {
            last_drive_iso: Some(fresh_iso),
            last_export_iso: Some(newer_iso),
            now_ms: now,
            ..Default::default()
        });
        assert_eq!(v.text, "Gesichert 2026-12-25 (Datei)");
        let v = backup_overview_view(&BackupOverviewInput {
            last_drive_iso: Some(newer_iso),
            last_export_iso: Some(fresh_iso),
            now_ms: now,
            ..Default::default()
        });
        assert_eq!(v.text, "Gesichert 2026-12-25 (Google Drive)");

        // Gleichstand: Google Drive zuerst.
        let v = backup_overview_view(&BackupOverviewInput {
            last_drive_iso: Some(fresh_iso),
            last_drive_label: Some("Drive"),
            last_export_iso: Some(fresh_iso),
            last_export_label: Some("Export"),
            now_ms: now,
            ..Default::default()
        });
        assert_eq!(v.text, "Gesichert Drive (Google Drive)");
    }
}

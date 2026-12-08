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

// ---- Datensicherheit (backup-status.js) ---------------------------------------------

/// Ab diesem Alter gilt Ungesichertes als liegengeblieben.
pub const BACKUP_STALE_MS: f64 = 24.0 * 3600e3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupLevel {
    /// Nichts Ungesichertes.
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

/// Ab diesem Alter gilt die letzte eigenständige Sicherung (Drive oder Datei) als alt.
pub const BACKUP_SNAPSHOT_OLD_MS: f64 = 14.0 * 24.0 * 3600e3;

/// Kachel „Backup“ der Einstellungs-Übersicht (`backupOverviewState`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupOverview {
    /// `ok`, `warn` oder `idle` (Farbe des Statuspunkts).
    pub tone: &'static str,
    pub text: String,
    /// `now` (Sync + Drive, Drive darf neu anmelden) · `export` (JSON-Datei) · `manage` (nur Verweis).
    pub action: &'static str,
    pub label: &'static str,
}

/// Kurzes deutsches Datum wie `U.fmtDate` („08.12.26“) in Ortszeit (`utc_offset_min`).
pub fn short_date(iso: &str, utc_offset_min: i64) -> String {
    let Some(ms) = parse_iso_ms(iso) else { return "Invalid Date".into() };
    let local = ms as i64 + utc_offset_min * 60_000;
    let (y, m, d) = impala_srs::civil_from_days(local.div_euclid(86_400_000));
    format!("{d:02}.{m:02}.{:02}", y.rem_euclid(100))
}

/// `backupOverviewState`: `level`/`since` aus [`backup_view`] (liegt Ungesichertes nur hier?), dazu
/// das Alter der jüngsten eigenständigen Sicherung. Der Live-Sync gleicht auch Löschungen ab und
/// ersetzt deshalb kein Backup. `drive`: Drive angemeldet oder wartet auf neue Anmeldung.
#[allow(clippy::too_many_arguments)]
pub fn backup_overview(
    level: BackupLevel,
    since: Option<&str>,
    cloudflare: bool,
    drive: bool,
    last_drive: Option<&str>,
    last_export: Option<&str>,
    now_ms: f64,
    utc_offset_min: i64,
) -> BackupOverview {
    let live = if cloudflare { " · Live-Sync aktiv" } else { "" };
    let fresh = |tone, text: String| {
        let (action, label) = if drive { ("now", "Jetzt sichern") } else { ("export", "Backup erstellen") };
        BackupOverview { tone, text, action, label }
    };
    if level == BackupLevel::Stale {
        let text = format!("Ungesichert seit {}", short_date(since.unwrap_or(""), utc_offset_min));
        return BackupOverview { tone: "warn", text, action: "now", label: "Jetzt sichern" };
    }
    let last_export = last_export.filter(|s| !s.is_empty());
    // Ohne Sync zählt eine exportierte Datei; deren Alter bewertet der Rest unten.
    if level == BackupLevel::Local && last_export.is_none() {
        return fresh("warn", "Daten liegen nur auf diesem Gerät".into());
    }
    let latest = [("Google Drive", last_drive), ("Datei", last_export)]
        .into_iter()
        .filter_map(|(source, iso)| Some((source, iso?, parse_iso_ms(iso?)?)))
        .fold(None, |best: Option<(&str, &str, f64)>, s| match best {
            Some(b) if b.2 >= s.2 => Some(b),
            _ => Some(s),
        });
    let Some((source, iso, t)) = latest else {
        let text = if cloudflare { "Live-Sync aktiv · noch keine eigene Sicherung" } else { "Noch kein Backup" };
        return fresh("idle", text.into());
    };
    if now_ms - t >= BACKUP_SNAPSHOT_OLD_MS {
        let days = ((now_ms - t) / 864e5).floor();
        return fresh("warn", format!("Letzte Sicherung vor {days} Tagen ({source}){live}"));
    }
    BackupOverview {
        tone: "ok",
        text: format!("Gesichert {} ({source}){live}", short_date(iso, utc_offset_min)),
        action: "manage",
        label: "Verwalten",
    }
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

#[cfg(test)]
mod tests {
    #[test]
    fn backup_overview_like_pwa() {
        let now = parse_iso_ms("2026-12-08T12:00:00Z").unwrap();
        let o = |level, since, cf, drive, ld, le| {
            let b = backup_overview(level, since, cf, drive, ld, le, now, 0);
            (b.tone, b.text, b.action)
        };
        use BackupLevel::*;
        assert_eq!(o(Stale, Some("2026-12-01T10:00:00Z"), false, true, None, None), ("warn", "Ungesichert seit 01.12.26".into(), "now"));
        assert_eq!(o(Local, None, false, false, None, None), ("warn", "Daten liegen nur auf diesem Gerät".into(), "export"));
        assert_eq!(o(Local, None, false, true, None, None).2, "now");
        assert_eq!(o(Safe, None, true, false, None, None), ("idle", "Live-Sync aktiv · noch keine eigene Sicherung".into(), "export"));
        assert_eq!(o(Safe, None, false, false, None, None).1, "Noch kein Backup");
        assert_eq!(
            o(Safe, None, true, false, Some("2026-11-01T00:00:00Z"), Some("2026-11-02T00:00:00Z")),
            ("warn", "Letzte Sicherung vor 36 Tagen (Datei) · Live-Sync aktiv".into(), "export")
        );
        assert_eq!(
            o(Safe, None, true, false, Some("2026-12-07T00:00:00Z"), Some("2026-12-01T00:00:00Z")),
            ("ok", "Gesichert 07.12.26 (Google Drive) · Live-Sync aktiv".into(), "manage")
        );
        assert_eq!(o(Local, None, false, false, None, Some("2026-12-05T00:00:00Z")), ("ok", "Gesichert 05.12.26 (Datei)".into(), "manage"));
        // Ortszeit: kurz vor Mitternacht UTC ist in Berlin schon der nächste Tag.
        assert_eq!(short_date("2026-12-07T23:30:00Z", 60), "08.12.26");
        assert_eq!(short_date("kaputt", 0), "Invalid Date");
    }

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
    fn failed_sync_ui() {
        assert_eq!(SyncUi::failed(&DriveError::SessionExpired, true), None);
        let ui = SyncUi::failed(&DriveError::Http { status: 500, body: "x".into() }, false).unwrap();
        assert_eq!(
            (ui.state, ui.label.as_str(), ui.detail.as_str()),
            (UiState::Waiting, "Offline", "Drive-Fehler 500: x")
        );
        assert_eq!(token_expiry_ms(0.0, None), 3_540_000.0);
    }
}

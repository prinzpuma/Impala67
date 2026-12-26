//! Drive-Zeitplan und Datensicherheit: Hinweis „nicht gesichert“, Intervalle, Auto-Sync-Gate, Änderungs-Timer.

use super::*;
use crate::changes::Changes;

// ---------------------------------------------------------------------------
// Datensicherheit (Hinweis „nicht gesichert“)

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DriveBackupLevel {
    /// Nichts Ungesichertes.
    Safe,
    /// Frisch, wird gleich mitgenommen.
    Pending,
    /// Sync eingerichtet, hängt aber hinterher.
    Stale,
    /// Gar kein Sync: Daten nur auf diesem Gerät.
    Local,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DriveBackupView {
    pub level: DriveBackupLevel,
    /// Zeitstempel des ältesten ungesicherten eigenen Events.
    pub unsafe_since: Option<String>,
    /// Hinweis auf der Startseite zeigen.
    pub needs_hint: bool,
    /// So lange blendet „Später“ den Hinweis aus.
    pub snooze_ms: f64,
}

/// Zustand der Datensicherheit aus Drive-Wasserstand und (falls aktiv) Cloudflare-Wasserstand.
/// `cloudflare_uploaded_seq`: `Some(letzte hochgeladene seq)` bei aktivem Cloudflare-Sync, sonst `None`.
/// `drive_active`: Drive ist angemeldet (oder wartet auf neue Anmeldung) – wie in backup-status.js
/// zählt dann auch Drive als Kanal („hängt hinterher“ statt „nur lokal“).
#[uniffi::export]
pub fn drive_backup_view(
    core: Arc<ImpalaCore>,
    cloudflare_uploaded_seq: Option<u64>,
    drive_active: bool,
    now_ms: f64,
) -> DriveBackupView {
    let inner = core.read_locked();
    let drive = inner.drive_state().unwrap_or_default().uploaded_seq.unwrap_or(0);
    let protected =
        status::protected_seq(cloudflare_uploaded_seq.is_some(), cloudflare_uploaded_seq.unwrap_or(0), drive);
    // Nur das erste eigene Event über dem Wasserstand (Index), nicht das Log bis dorthin.
    let first = inner.storage.first_own_event_after(protected).ok().flatten().map(Value::Object);
    let since = first.and_then(|ev| status::first_unsafe_at(std::slice::from_ref(&ev), protected));
    let has_channel = cloudflare_uploaded_seq.is_some() || drive_active;
    let (level, unsafe_since) = status::backup_view(has_channel, since.as_deref(), now_ms);
    let (needs_hint, snooze_ms) = (level.needs_hint(), level.snooze_ms());
    let level = match level {
        BackupLevel::Safe => DriveBackupLevel::Safe,
        BackupLevel::Pending => DriveBackupLevel::Pending,
        BackupLevel::Stale => DriveBackupLevel::Stale,
        BackupLevel::Local => DriveBackupLevel::Local,
    };
    DriveBackupView { level, unsafe_since, needs_hint, snooze_ms }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum BackupOverviewAction {
    Now,
    Export,
    Manage,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BackupOverviewView {
    pub tone: status_ui::DriveTone,
    pub text: String,
    pub action: BackupOverviewAction,
    pub label: Option<String>,
}

/// Kachel „Backup“ der Übersicht (gleiche Regeln wie `web/settings-action-state.js`).
#[allow(clippy::too_many_arguments)]
#[uniffi::export]
pub fn backup_overview_view(
    level: DriveBackupLevel,
    since_label: Option<String>,
    cloudflare: bool,
    drive: bool,
    last_drive_iso: Option<String>,
    last_drive_label: Option<String>,
    last_export_iso: Option<String>,
    last_export_label: Option<String>,
    now_ms: f64,
) -> BackupOverviewView {
    let level = match level {
        DriveBackupLevel::Safe => BackupLevel::Safe,
        DriveBackupLevel::Pending => BackupLevel::Pending,
        DriveBackupLevel::Stale => BackupLevel::Stale,
        DriveBackupLevel::Local => BackupLevel::Local,
    };
    let v = status::backup_overview_view(&status::BackupOverviewInput {
        level,
        since_label: since_label.as_deref(),
        cloudflare,
        drive,
        last_drive_iso: last_drive_iso.as_deref(),
        last_drive_label: last_drive_label.as_deref(),
        last_export_iso: last_export_iso.as_deref(),
        last_export_label: last_export_label.as_deref(),
        now_ms,
    });
    let tone = match v.tone {
        status::Tone::Ok => status_ui::DriveTone::Ok,
        status::Tone::Warn => status_ui::DriveTone::Warn,
        status::Tone::Idle => status_ui::DriveTone::Idle,
    };
    let action = match v.action {
        status::BackupOverviewAction::Now => BackupOverviewAction::Now,
        status::BackupOverviewAction::Export => BackupOverviewAction::Export,
        status::BackupOverviewAction::Manage => BackupOverviewAction::Manage,
    };
    BackupOverviewView { tone, text: v.text, action, label: v.label }
}

// ---------------------------------------------------------------------------
// Timer-Regeln (die App besitzt Timer und Ereignisse)

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DriveIntervalOption {
    pub minutes: u32,
    pub label: String,
}

/// Wählbare Auto-Sync-Intervalle (Einstellung `driveAutoSyncMinutes`).
#[uniffi::export]
pub fn drive_sync_interval_options() -> Vec<DriveIntervalOption> {
    policy::SYNC_INTERVAL_OPTIONS
        .iter()
        .map(|(minutes, label)| DriveIntervalOption { minutes: *minutes, label: (*label).to_owned() })
        .collect()
}

#[uniffi::export]
impl ImpalaCore {
    /// Intervall des Auto-Sync-Timers in ms aus der Einstellung `driveAutoSyncMinutes` (fehlt oder
    /// ungültig: Standard).
    pub fn drive_sync_interval_ms(&self) -> u64 {
        policy::sync_interval_ms(self.read().model.state().settings.get("driveAutoSyncMinutes").as_ref())
    }

    /// Einstellung „Nach jeder Änderung syncen“ (`driveSyncAfterChange`): nur ausdrücklich `true`.
    pub fn drive_sync_after_change(&self) -> bool {
        policy::sync_after_change(self.read().model.state().settings.get("driveSyncAfterChange").as_ref())
    }
}

/// Fokus allein ist keine Eingabe: nur ein Tastendruck in dieser Zeit zählt als Tippen.
#[uniffi::export]
pub fn drive_typing_idle_ms() -> f64 {
    policy::TYPING_IDLE_MS
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DriveAutoReason {
    Start,
    Change,
    Interval,
    Foreground,
    /// App geht in den Hintergrund: sofort, auch mitten in einer Eingabe.
    Background,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DriveGate {
    /// Nicht angemeldet oder schon ein Sync unterwegs: nichts tun.
    Skip,
    /// Offline: Status „Offline · wartet“.
    Offline,
    /// Nutzer tippt/zeichnet: über `DriveChangeTimer` später erneut.
    Defer,
    Run,
}

/// Entscheidung vor einem automatischen Sync. `Background` erzwingt (kein Aufschieben mitten
/// in der Eingabe), ebenso `force` (Ende des Aufschiebens, siehe [`DriveTimerStep::Sync`]).
#[uniffi::export]
pub fn drive_auto_sync_gate(
    reason: DriveAutoReason,
    force: bool,
    connected: bool,
    online: bool,
    editing: bool,
    in_flight: bool,
) -> DriveGate {
    let force = force || reason == DriveAutoReason::Background;
    match policy::auto_sync_gate(connected, online, editing, force, in_flight) {
        Gate::Skip => DriveGate::Skip,
        Gate::Offline => DriveGate::Offline,
        Gate::Defer => DriveGate::Defer,
        Gate::Run => DriveGate::Run,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DriveChangeStep {
    /// Sync nach Änderung ist aus: Timer abbrechen.
    Cancel,
    /// Event zählt nicht (UI-Zustand).
    Ignore,
    /// Timer in `delay_ms` (neu) stellen; Status „Speichert…“.
    Schedule { delay_ms: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DriveTimerStep {
    /// Noch in Eingabe: in `delay_ms` wieder fragen.
    Wait { delay_ms: u64 },
    /// Jetzt syncen; `force`: trotz laufender Eingabe (Aufschieben ausgeschöpft).
    Sync { force: bool },
}

/// Bündelt Änderungen zu einem Sync (Entprellen, höchstens eine Minute aufschieben).
#[derive(uniffi::Object)]
pub struct DriveChangeTimer {
    timer: Mutex<ChangeTimer>,
}

#[uniffi::export]
impl DriveChangeTimer {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(DriveChangeTimer { timer: Mutex::new(ChangeTimer::default()) })
    }

    /// Nach jedem lokalen Event (`event_type` wie im Log, z. B. `pageUpdate`).
    pub fn on_change(&self, now_ms: f64, after_change_enabled: bool, event_type: String) -> DriveChangeStep {
        match self.timer.lock().unwrap_or_else(|e| e.into_inner()).on_change(now_ms, after_change_enabled, &event_type)
        {
            ChangeStep::Cancel => DriveChangeStep::Cancel,
            ChangeStep::Ignore => DriveChangeStep::Ignore,
            ChangeStep::Schedule(delay_ms) => DriveChangeStep::Schedule { delay_ms },
        }
    }

    /// Wie [`Self::on_change`] für eine Änderungs-Meldung des Kerns ([`crate::ChangeListener`]). Fremdes
    /// aus einem Sync zählt nicht: Sonst stieße jeder Durchgang gleich den nächsten an.
    pub fn on_changes(&self, now_ms: f64, after_change_enabled: bool, changes: Changes) -> DriveChangeStep {
        let ui_only = changes.ui && Changes { ui: false, ..changes.clone() } == Changes::default();
        if after_change_enabled && (changes.remote || ui_only) {
            return DriveChangeStep::Ignore;
        }
        self.on_change(now_ms, after_change_enabled, String::new())
    }

    /// Der Timer ist abgelaufen.
    pub fn on_timer(&self, now_ms: f64, editing: bool) -> DriveTimerStep {
        match self.timer.lock().unwrap_or_else(|e| e.into_inner()).on_timer(now_ms, editing) {
            TimerStep::Wait(delay_ms) => DriveTimerStep::Wait { delay_ms },
            TimerStep::Sync { force } => DriveTimerStep::Sync { force },
        }
    }
}

// ---------------------------------------------------------------------------
// Anzeige-Regeln

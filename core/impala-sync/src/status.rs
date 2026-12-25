//! Anzeige des Live-Syncs: Punkt, Zeile und Knopf aus dem Stand der Verbindung, gleich in allen
//! drei Versionen. Wann sich der Stand ändert, weiß die Plattform (WebSocket, Timer, Netz).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncState {
    Disconnected,
    Connecting,
    Connected,
    Syncing,
    Error,
}

impl SyncState {
    pub fn as_str(self) -> &'static str {
        match self {
            SyncState::Disconnected => "disconnected",
            SyncState::Connecting => "connecting",
            SyncState::Connected => "connected",
            SyncState::Syncing => "syncing",
            SyncState::Error => "error",
        }
    }

    pub fn parse(s: &str) -> SyncState {
        match s {
            "connecting" => SyncState::Connecting,
            "connected" => SyncState::Connected,
            "syncing" => SyncState::Syncing,
            "error" => SyncState::Error,
            _ => SyncState::Disconnected,
        }
    }
}

/// Was gerade passiert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncPhase {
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
    Failed { message: String, unreachable: bool, quota: bool },
    /// Schlüssel oder Server beim Einrichten abgelehnt.
    SetupFailed { message: String },
    /// Der Server weist den WebSocket ab.
    Rejected { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncView {
    pub state: SyncState,
    pub label: &'static str,
    pub detail: String,
}

pub fn sync_view(phase: &SyncPhase) -> SyncView {
    const CONNECTING: &str = "Verbindung wird aufgebaut…";
    let view = |state, label, detail: &str| SyncView { state, label, detail: detail.to_owned() };
    let or = |message: &str, fallback: &str| if message.is_empty() { fallback.to_owned() } else { message.to_owned() };
    match phase {
        SyncPhase::NotConfigured => {
            view(SyncState::Disconnected, "Nicht eingerichtet", "Verbinde einen Cloudflare-Sync-Server")
        }
        SyncPhase::Disconnected => view(SyncState::Disconnected, "Getrennt", "Dieses Gerät gleicht gerade nicht ab"),
        SyncPhase::Connecting => view(SyncState::Connecting, CONNECTING, CONNECTING),
        SyncPhase::Offline => view(
            SyncState::Connecting,
            "Offline · wartet",
            "Der Sync läuft weiter, sobald das Gerät wieder online ist.",
        ),
        SyncPhase::Syncing => view(SyncState::Syncing, "Synchronisiere…", "Gleiche Änderungen ab…"),
        SyncPhase::Retrying { delay_ms } => view(
            SyncState::Syncing,
            "Verbindung unterbrochen",
            &format!("Sync wird in {} s fortgesetzt.", delay_ms.div_ceil(1000).max(1)),
        ),
        SyncPhase::Synced { live, conflicts } => {
            let label = if *live { "Live verbunden" } else { "Synchronisiert" };
            let detail = match conflicts {
                0 => "Aktueller Stand synchronisiert".to_owned(),
                1 => "Ein Sync-Konflikt wartet auf deine Entscheidung".to_owned(),
                n => format!("{n} Sync-Konflikte warten auf deine Entscheidung"),
            };
            view(SyncState::Connected, label, &detail)
        }
        SyncPhase::Live => view(SyncState::Connected, "Live verbunden", "Echtzeit-Synchronisierung aktiv"),
        SyncPhase::Failed { quota: true, .. } => {
            view(SyncState::Error, "Cloud-Speicher voll", "Leere den Cloud-Speicher; deine Geräte behalten ihre Daten")
        }
        SyncPhase::Failed { message, unreachable: true, .. } => {
            view(SyncState::Error, "Server nicht erreichbar", &or(message, "Keine Antwort vom Sync-Server"))
        }
        SyncPhase::Failed { message, .. } => view(SyncState::Error, "Sync-Fehler", &or(message, "Sync-Fehler")),
        SyncPhase::SetupFailed { message } => {
            view(SyncState::Error, "Einrichtungsfehler", &or(message, "Einrichtungsfehler"))
        }
        SyncPhase::Rejected { message } => view(SyncState::Error, "Nicht autorisiert", &or(message, "Nicht autorisiert")),
    }
}

/// Was der Hauptknopf tut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncAction {
    /// Verbindungsdaten fehlen.
    Setup,
    Connect,
    Sync,
}

impl SyncAction {
    pub fn as_str(self) -> &'static str {
        match self {
            SyncAction::Setup => "setup",
            SyncAction::Connect => "connect",
            SyncAction::Sync => "sync",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncButton {
    pub action: SyncAction,
    pub label: &'static str,
    pub enabled: bool,
}

/// Hauptknopf der Sync-Einstellungen; `configured`: Server und Schlüssel sind eingetragen.
pub fn sync_button(state: SyncState, configured: bool) -> SyncButton {
    let (action, label, enabled) = match (state, configured) {
        (SyncState::Syncing, _) => (SyncAction::Sync, "Cloudflare synchronisiert…", false),
        (SyncState::Connecting, _) => (SyncAction::Connect, "Cloudflare verbindet…", false),
        (SyncState::Connected, _) => (SyncAction::Sync, "Cloudflare synchronisieren", true),
        (SyncState::Error, true) => (SyncAction::Connect, "Cloudflare erneut verbinden", true),
        (SyncState::Disconnected, true) => (SyncAction::Connect, "Cloudflare verbinden & synchronisieren", true),
        (_, false) => (SyncAction::Setup, "Cloudflare einrichten", true),
    };
    SyncButton { action, label, enabled }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views() {
        let v = sync_view(&SyncPhase::Synced { live: true, conflicts: 2 });
        assert_eq!((v.state, v.label), (SyncState::Connected, "Live verbunden"));
        assert_eq!(v.detail, "2 Sync-Konflikte warten auf deine Entscheidung");
        assert_eq!(sync_view(&SyncPhase::Retrying { delay_ms: 1600 }).detail, "Sync wird in 2 s fortgesetzt.");
        assert_eq!(sync_view(&SyncPhase::Retrying { delay_ms: 0 }).detail, "Sync wird in 1 s fortgesetzt.");
        let failed = |unreachable, quota| {
            sync_view(&SyncPhase::Failed { message: "x".into(), unreachable, quota }).label
        };
        assert_eq!(failed(false, false), "Sync-Fehler");
        assert_eq!(failed(true, false), "Server nicht erreichbar");
        assert_eq!(failed(true, true), "Cloud-Speicher voll");
        assert_eq!(sync_view(&SyncPhase::Rejected { message: String::new() }).detail, "Nicht autorisiert");
    }

    #[test]
    fn button() {
        assert_eq!(sync_button(SyncState::Error, true).label, "Cloudflare erneut verbinden");
        assert_eq!(sync_button(SyncState::Error, false).action, SyncAction::Setup);
        assert!(!sync_button(SyncState::Syncing, true).enabled);
    }
}

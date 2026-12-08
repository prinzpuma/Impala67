//! KI-Zustand für die Einstellungen der Apps (`impala_ai::status`): Status-Kopf, Übersichtskachel und
//! Zustandspunkt je Quelle. Reine Funktionen ohne Kern-Zugriff; die Apps reichen ein, was sie wissen.

use impala_ai::Provider;
use impala_ai::status::{self, StatusAction, Tone};

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AiTone {
    Ok,
    Warn,
    Bad,
    Idle,
    Busy,
}

impl From<Tone> for AiTone {
    fn from(t: Tone) -> Self {
        match t {
            Tone::Ok => AiTone::Ok,
            Tone::Warn => AiTone::Warn,
            Tone::Bad => AiTone::Bad,
            Tone::Idle => AiTone::Idle,
            Tone::Busy => AiTone::Busy,
        }
    }
}

/// Eine Quelle, wie die App sie kennt; den Schlüssel selbst braucht der Zustand nicht.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AiStatusSource {
    pub id: String,
    pub name: String,
    pub base: String,
    pub has_key: bool,
}

impl AiStatusSource {
    fn provider(&self) -> Provider {
        let key = if self.has_key { "1" } else { "" };
        Provider { id: self.id.clone(), name: self.name.clone(), base: self.base.clone(), key: key.into() }
    }
}

/// Zustand einer Quelle für ihre Zeile.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AiSourceState {
    pub tone: AiTone,
    pub text: String,
}

/// Der eine nächste Schritt.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum AiStatusAction {
    /// Zu „Sync & Backup“ → Cloudflare.
    SetupSync,
    /// Zeile dieser Quelle aufklappen.
    EditSource { source_id: String },
}

/// Was „KI bereit?“ zeigt.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AiStatusView {
    pub tone: AiTone,
    pub title: String,
    pub detail: String,
    pub action_label: Option<String>,
    pub action: Option<AiStatusAction>,
}

/// Zustandspunkt und Satz einer Quelle; `sync_key`: Cloudflare-Sync-Schlüssel eingerichtet.
#[uniffi::export]
pub fn ai_source_state(source: AiStatusSource, sync_key: bool) -> AiSourceState {
    let s = status::provider_state(&source.provider(), sync_key);
    AiSourceState { tone: s.tone.into(), text: s.text.into() }
}

/// Status der aktiven Quelle (`None` = keine eingerichtet). `online`: letzte Verbindungsprüfung,
/// `None` solange sie läuft.
#[uniffi::export]
pub fn ai_status(source: Option<AiStatusSource>, model: String, online: Option<bool>, sync_key: bool) -> AiStatusView {
    let provider = source.as_ref().map(AiStatusSource::provider);
    let s = status::ai_status(provider.as_ref(), &model, online, sync_key);
    let (action_label, action) = match s.action {
        Some((label, StatusAction::SetupSync)) => (Some(label.into()), Some(AiStatusAction::SetupSync)),
        Some((label, StatusAction::EditProvider(id))) => {
            (Some(label.into()), Some(AiStatusAction::EditSource { source_id: id }))
        }
        None => (None, None),
    };
    AiStatusView { tone: s.tone.into(), title: s.title, detail: s.detail, action_label, action }
}

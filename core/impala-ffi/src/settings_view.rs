//! Einstellungen als typisierte Sicht (`impala_model::settings_view`): Standardwerte, KI-Vorlagen und
//! Modell-Beschriftung wie die PWA, statt `settingsJson` in jeder App zu zerlegen.

use impala_model::settings_view::{self as view, ProviderView};

use crate::ImpalaCore;

/// Eine KI-Quelle aus `aiProviders`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AiProvider {
    pub id: String,
    pub name: String,
    pub base: String,
    /// Mitsynchronisierter Schlüssel (leer, wenn er nur auf dem Gerät liegt).
    pub key: String,
}

impl From<ProviderView> for AiProvider {
    fn from(p: ProviderView) -> Self {
        Self { id: p.id, name: p.name, base: p.base, key: p.key }
    }
}

/// Was die Apps aus den Einstellungen lesen (fehlende Werte mit den Standards der PWA).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SettingsView {
    pub providers: Vec<AiProvider>,
    /// Aktive Quelle und Modell (`aiProviderId`, `aiModel`); leer = nichts gewählt.
    pub provider_id: String,
    pub model: String,
    pub thinking_enabled: bool,
    pub always_send_tools: bool,
    pub custom_instructions: String,
    /// Begrüßungsname (`homeUserName`).
    pub user_name: String,
    pub home_article: bool,
    pub home_topics: String,
    pub related_pages: bool,
    /// Auto-Sync-Intervall in Minuten; `None`, solange nichts gespeichert ist.
    pub drive_auto_sync_minutes: Option<u32>,
    pub drive_sync_after_change: bool,
    /// Cloudflare-Worker und Sync-Schlüssel (auch für „Impala AI“).
    pub cf_url: String,
    pub cf_sync_key: String,
    /// KI-Schlüssel mitsynchronisieren.
    pub sync_secrets: bool,
    /// Google-Client-ID für Drive.
    pub drive_client_id: String,
    /// Beschriftung des aktiven Modells (`currentModelLabel`).
    pub model_label: String,
}

/// Fertige Anbieter zum Hinzufügen (`PROVIDER_PRESETS` der PWA).
#[uniffi::export]
pub fn ai_provider_presets() -> Vec<AiProvider> {
    view::provider_presets().into_iter().map(AiProvider::from).collect()
}

/// `currentModelLabel` für eine (geänderte) Quellenliste.
#[uniffi::export]
pub fn ai_model_label(providers: Vec<AiProvider>, provider_id: String, model: String) -> String {
    let list: Vec<ProviderView> =
        providers.into_iter().map(|p| ProviderView { id: p.id, name: p.name, base: p.base, key: p.key }).collect();
    view::model_label(&list, &provider_id, &model)
}

#[uniffi::export]
impl ImpalaCore {
    /// Die Einstellungen als typisierte Sicht.
    pub fn settings_view(&self) -> SettingsView {
        let v = view::SettingsView::of(&self.lock().model.state().settings);
        SettingsView {
            providers: v.providers.into_iter().map(AiProvider::from).collect(),
            provider_id: v.provider_id,
            model: v.model,
            thinking_enabled: v.thinking_enabled,
            always_send_tools: v.always_send_tools,
            custom_instructions: v.custom_instructions,
            user_name: v.user_name,
            home_article: v.home_article,
            home_topics: v.home_topics,
            related_pages: v.related_pages,
            drive_auto_sync_minutes: v.drive_auto_sync_minutes,
            drive_sync_after_change: v.drive_sync_after_change,
            cf_url: v.cf_url,
            cf_sync_key: v.cf_sync_key,
            sync_secrets: v.sync_secrets,
            drive_client_id: v.drive_client_id,
            model_label: v.model_label,
        }
    }
}

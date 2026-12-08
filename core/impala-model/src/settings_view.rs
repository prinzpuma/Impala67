//! Einstellungen als typisierte Sicht für die nativen Apps (statt `settingsJson` in jeder App zu
//! zerlegen): Standardwerte wie die PWA (`S.settings.x ?? …`), KI-Vorlagen und die Modell-Beschriftung
//! (`currentModelLabel` in web/render.js).

use serde_json::Value;

use crate::types::{Settings, default_settings};

/// Eine KI-Quelle aus `aiProviders`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderView {
    pub id: String,
    pub name: String,
    pub base: String,
    /// Mitsynchronisierter Schlüssel (leer, wenn er nur auf dem Gerät liegt).
    pub key: String,
}

impl ProviderView {
    fn from_value(v: &Value) -> Option<Self> {
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        let id = text("id");
        (!id.is_empty()).then(|| Self { id, name: text("name"), base: text("base"), key: text("key") })
    }
}

/// Was die Apps aus den Einstellungen lesen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsView {
    pub providers: Vec<ProviderView>,
    /// Aktive Quelle und Modell (`aiProviderId`, `aiModel`); leer = nichts gewählt.
    pub provider_id: String,
    pub model: String,
    pub thinking_enabled: bool,
    pub always_send_tools: bool,
    pub custom_instructions: String,
    pub user_name: String,
    pub home_article: bool,
    pub home_topics: String,
    pub related_pages: bool,
    /// Auto-Sync-Intervall in Minuten; `None`, solange nichts (Gültiges) gespeichert ist.
    pub drive_auto_sync_minutes: Option<u32>,
    pub drive_sync_after_change: bool,
    /// Cloudflare-Worker und Sync-Schlüssel (auch für „Impala AI“).
    pub cf_url: String,
    pub cf_sync_key: String,
    /// KI-Schlüssel mitsynchronisieren.
    pub sync_secrets: bool,
    /// Google-Client-ID für Drive.
    pub drive_client_id: String,
    /// Beschriftung des aktiven Modells („Kein Modell“, „Impala AI“, „OpenAI · gpt-…“).
    pub model_label: String,
}

/// Fertige Anbieter zum Hinzufügen (`PROVIDER_PRESETS`), wie in den Standard-Einstellungen.
pub fn provider_presets() -> Vec<ProviderView> {
    default_settings().ai_providers.unwrap_or_default().iter().filter_map(ProviderView::from_value).collect()
}

/// `currentModelLabel`: Name der aktiven Quelle und Modell.
pub fn model_label(providers: &[ProviderView], provider_id: &str, model: &str) -> String {
    let name = providers.iter().find(|p| p.id == provider_id).map(|p| p.name.as_str());
    if model.is_empty() {
        return "Kein Modell".into();
    }
    if model == "impala-ai" {
        return name.filter(|n| !n.is_empty()).unwrap_or("Impala AI").to_owned();
    }
    match name {
        Some(n) => format!("{n} · {model}"),
        None => model.to_owned(),
    }
}

impl SettingsView {
    pub fn of(s: &Settings) -> Self {
        let get = |k: &str| s.extra.get(k);
        let text = |k: &str| get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        let flag = |k: &str, default: bool| get(k).and_then(Value::as_bool).unwrap_or(default);
        let providers: Vec<ProviderView> =
            s.ai_providers.as_deref().unwrap_or_default().iter().filter_map(ProviderView::from_value).collect();
        let provider_id = text("aiProviderId");
        let model = text("aiModel");
        Self {
            model_label: model_label(&providers, &provider_id, &model),
            providers,
            provider_id,
            model,
            thinking_enabled: flag("thinkingEnabled", true),
            always_send_tools: flag("alwaysSendTools", true),
            custom_instructions: text("customInstructions"),
            user_name: text("homeUserName"),
            home_article: flag("homeArticle", true),
            home_topics: text("homeArticleTopics"),
            related_pages: flag("relatedPages", true),
            drive_auto_sync_minutes: get("driveAutoSyncMinutes")
                .and_then(Value::as_f64)
                .filter(|m| *m >= 1.0)
                .map(|m| m as u32),
            drive_sync_after_change: flag("driveSyncAfterChange", false),
            cf_url: text("cfUrl"),
            cf_sync_key: text("cfSyncKey"),
            sync_secrets: s.sync_secrets.unwrap_or(false),
            drive_client_id: text("driveClientId"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn settings(v: Value) -> Settings {
        match v {
            Value::Object(o) => Settings::from_object(o),
            _ => unreachable!(),
        }
    }

    #[test]
    fn defaults_like_pwa() {
        let v = SettingsView::of(&settings(json!({})));
        assert!(v.providers.is_empty());
        assert!(v.thinking_enabled && v.always_send_tools && v.home_article && v.related_pages);
        assert!(!v.drive_sync_after_change);
        assert_eq!(v.drive_auto_sync_minutes, None);
        assert_eq!(v.model_label, "Kein Modell");
    }

    #[test]
    fn reads_values_and_label() {
        let v = SettingsView::of(&settings(json!({
            "aiProviders": [{ "id": "openai", "name": "OpenAI", "base": "https://api.openai.com/v1" }, { "name": "ohne id" }],
            "aiProviderId": "openai", "aiModel": "gpt-5", "thinkingEnabled": false,
            "driveAutoSyncMinutes": 15, "homeUserName": "Jo", "cfSyncKey": "k", "syncSecrets": true,
        })));
        assert!(v.sync_secrets);
        assert_eq!(v.providers.len(), 1);
        assert_eq!(v.model_label, "OpenAI · gpt-5");
        assert!(!v.thinking_enabled);
        assert_eq!(v.drive_auto_sync_minutes, Some(15));
        assert_eq!((v.user_name.as_str(), v.cf_sync_key.as_str()), ("Jo", "k"));
    }

    #[test]
    fn label_and_presets() {
        let p = provider_presets();
        assert_eq!(p.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["cloudflare", "google", "openai", "local"]);
        assert_eq!(model_label(&p, "cloudflare", "impala-ai"), "Impala AI");
        assert_eq!(model_label(&p, "fehlt", "impala-ai"), "Impala AI");
        assert_eq!(model_label(&p, "fehlt", "m"), "m");
        assert_eq!(model_label(&p, "local", "qwen"), "Lokal (LM Studio) · qwen");
    }
}

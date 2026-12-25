//! Einstellungen für die nativen Apps: der gemeinsame Katalog (Bereiche, Zeilen, Suche) und die
//! synchronisierten Werte als feste Typen mit denselben Standardwerten wie in der PWA.

use impala_drive::policy;
use impala_search::SettingsPlatform as Platform;
use serde_json::Value;

use crate::ImpalaCore;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SettingsPlatform {
    Android,
    Ios,
}

impl From<SettingsPlatform> for Platform {
    fn from(p: SettingsPlatform) -> Self {
        match p {
            SettingsPlatform::Android => Self::Android,
            SettingsPlatform::Ios => Self::Ios,
        }
    }
}

/// Ein Bereich der Einstellungen; `icon` ist der Name in `web/icons.svg`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SettingsSectionDef {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub description: String,
}

/// Eine Einstellung: Beschriftung der Zeile und Treffer der Suche.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SettingsItemDef {
    pub id: String,
    pub section: String,
    pub group: String,
    pub label: String,
    pub description: String,
}

fn item_def(i: &impala_search::SettingsItem) -> SettingsItemDef {
    SettingsItemDef {
        id: i.id.into(),
        section: i.section.into(),
        group: i.group.into(),
        label: i.label.into(),
        description: i.description.into(),
    }
}

/// Bereiche in Anzeigereihenfolge.
#[uniffi::export]
pub fn settings_sections(platform: SettingsPlatform) -> Vec<SettingsSectionDef> {
    impala_search::settings_sections(platform.into())
        .map(|s| SettingsSectionDef {
            id: s.id.into(),
            label: s.label.into(),
            icon: s.icon.into(),
            description: s.description.into(),
        })
        .collect()
}

/// Alle Einstellungen in Anzeigereihenfolge.
#[uniffi::export]
pub fn settings_items(platform: SettingsPlatform) -> Vec<SettingsItemDef> {
    impala_search::settings_items(platform.into()).map(item_def).collect()
}

/// Bereichs-ID zu einem Namen, einer früheren ID oder Kurzform; Unbekanntes führt zu „Allgemein“.
#[uniffi::export]
pub fn resolve_settings_section(name: String, platform: SettingsPlatform) -> String {
    impala_search::resolve_settings_section(&name, platform.into()).into()
}

/// Durchsucht die Einstellungen, bester Treffer zuerst.
#[uniffi::export]
pub fn search_settings(query: String, limit: u32, platform: SettingsPlatform) -> Vec<SettingsItemDef> {
    impala_search::search_settings(&query, limit as usize, platform.into()).into_iter().map(item_def).collect()
}

/// Eine gespeicherte KI-Quelle (`aiProviders`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct StoredAiProvider {
    pub id: String,
    pub name: String,
    pub base: String,
    pub key: String,
}

/// Voreingestellte KI-Quellen zum Hinzufügen (ohne Schlüssel).
#[uniffi::export]
pub fn ai_provider_presets() -> Vec<StoredAiProvider> {
    impala_ai::default_providers()
        .into_iter()
        .map(|p| StoredAiProvider { id: p.id, name: p.name, base: p.base, key: p.key })
        .collect()
}

/// Eingegebene Server-Adresse einer KI-Quelle ohne Endpunkt-Pfad und Schrägstrich am Ende.
#[uniffi::export]
pub fn ai_clean_base(raw: String) -> String {
    impala_ai::server_base(&raw)
}

/// Die synchronisierten Einstellungen. Geändert wird über `update_settings`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct StoredSettings {
    pub providers: Vec<StoredAiProvider>,
    /// Aktive Quelle und Modell; leer = nichts gewählt.
    pub provider_id: String,
    pub model: String,
    pub thinking_enabled: bool,
    pub always_send_tools: bool,
    pub custom_instructions: String,
    pub user_name: String,
    pub home_article: bool,
    pub home_topics: String,
    pub related_pages: bool,
    pub drive_auto_sync_minutes: u32,
    pub drive_sync_after_change: bool,
    pub drive_client_id: String,
    pub sync_secrets: bool,
    pub cf_url: String,
    pub cf_sync_key: String,
}

#[uniffi::export]
impl ImpalaCore {
    /// Synchronisierte Einstellungen mit Standardwerten für alles, was nicht gespeichert ist.
    pub fn stored_settings(&self) -> StoredSettings {
        let inner = self.read();
        let s = &inner.model.state().settings;
        let text = |key: &str| match s.get(key) {
            Some(Value::String(v)) => v,
            _ => String::new(),
        };
        // An, solange nicht ausdrücklich ausgeschaltet (`!== false` in der PWA).
        let on = |key: &str| s.get(key) != Some(Value::Bool(false));
        let field = |p: &Value, key: &str| p[key].as_str().unwrap_or_default().to_owned();
        StoredSettings {
            providers: s
                .ai_providers
                .iter()
                .flatten()
                .filter(|p| p["id"].as_str().is_some_and(|id| !id.is_empty()))
                .map(|p| StoredAiProvider {
                    id: field(p, "id"),
                    name: field(p, "name"),
                    base: field(p, "base"),
                    key: field(p, "key"),
                })
                .collect(),
            provider_id: text("aiProviderId"),
            model: text("aiModel"),
            thinking_enabled: on("thinkingEnabled"),
            always_send_tools: on("alwaysSendTools"),
            custom_instructions: text("customInstructions"),
            user_name: text("homeUserName").trim().to_owned(),
            home_article: on("homeArticle"),
            home_topics: text("homeArticleTopics"),
            related_pages: on("relatedPages"),
            drive_auto_sync_minutes: policy::sync_minutes(s.get("driveAutoSyncMinutes").as_ref()),
            drive_sync_after_change: policy::sync_after_change(s.get("driveSyncAfterChange").as_ref()),
            drive_client_id: text("driveClientId"),
            sync_secrets: on("syncSecrets"),
            cf_url: text("cfUrl"),
            cf_sync_key: text("cfSyncKey"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn werte_mit_standard_und_gespeichert() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let s = core.stored_settings();
        assert!(s.home_article && s.related_pages && s.always_send_tools && s.thinking_enabled);
        assert!(!s.drive_sync_after_change && !s.sync_secrets);
        assert_eq!((s.drive_auto_sync_minutes, s.providers.len()), (30, 4));

        core.update_settings(
            r#"{"homeUserName":" Ada ","relatedPages":false,"driveAutoSyncMinutes":7,"aiProviders":[{"id":"x","name":"X"}]}"#
                .into(),
        )
        .unwrap();
        let s = core.stored_settings();
        assert_eq!((s.user_name.as_str(), s.related_pages, s.drive_auto_sync_minutes), ("Ada", false, 30));
        assert_eq!((s.providers.len(), s.providers[0].base.as_str()), (1, ""));
    }

    #[test]
    fn katalog_je_app() {
        let ids = |p| settings_sections(p).into_iter().map(|s| s.id).collect::<Vec<_>>();
        assert_eq!(ids(SettingsPlatform::Ios), ["general", "appearance", "ai", "learning", "sync", "app"]);
        assert_eq!(search_settings("scanner".into(), 8, SettingsPlatform::Android)[0].id, "scanner");
        assert!(search_settings("scanner".into(), 8, SettingsPlatform::Ios).is_empty());
    }
}

//! App-weite Änderungen: Einstellungen (`settingsSet`), Oberflächen-Zustand (`uiTabsSet`,
//! `uiTreeSet`), Arbeitsbereiche (`workspaceCreate`) und Lern-Telemetrie (`teleEvent`).

use serde_json::{Map, Value, json};

use super::{Command, Out, Rule};
use crate::types::State;

/// So viele Tabs merkt sich die App (wie `saveSessionNow` in `web/tabs.js`).
pub const MAX_TABS: usize = 12;

/// Stapel-Optionen eines Abschnitts von `deckConf`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckConfValues {
    pub new_per_day: u32,
    pub rev_per_day: u32,
    /// Mindestens 1.
    pub leech_threshold: u32,
    /// Leeches aussetzen (`suspend`) statt nur markieren (`mark`).
    pub suspend_leeches: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SettingsCommand {
    /// Neue Werte (dieselben Schlüssel wie in der PWA, z. B. `aiProviders`, `driveAutoSyncMinutes`).
    Patch(Map<String, Value>),
    /// Optionen für einen Stapel bzw. `"*"` (alle) setzen; `None` entfernt den Abschnitt.
    DeckConf { key: String, conf: Option<DeckConfValues> },
    /// Cloudflare-Zugang aus dem Drive-Backup übernehmen (`cfUrl` nur, wenn angegeben).
    CloudflareLogin { key: String, url: String },
}

impl Command for SettingsCommand {
    fn event(&self, state: &State) -> Result<Option<Out>, Rule> {
        let patch = match self {
            SettingsCommand::Patch(patch) => patch.clone(),
            SettingsCommand::DeckConf { key, conf } => {
                let mut all = state.settings.deck_conf.clone().unwrap_or_default();
                match conf {
                    Some(c) => all.insert(
                        key.clone(),
                        json!({
                            "newPerDay": c.new_per_day,
                            "revPerDay": c.rev_per_day,
                            "leechThreshold": c.leech_threshold.max(1),
                            "leechAction": if c.suspend_leeches { "suspend" } else { "mark" },
                        }),
                    ),
                    None => all.remove(key),
                };
                Map::from_iter([("deckConf".to_owned(), Value::Object(all))])
            }
            SettingsCommand::CloudflareLogin { key, url } => {
                let mut patch = Map::from_iter([("cfSyncKey".to_owned(), Value::from(key.as_str()))]);
                if !url.is_empty() {
                    patch.insert("cfUrl".into(), Value::from(url.as_str()));
                }
                patch
            }
        };
        Ok(Some(("settingsSet", Value::Object(patch))))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum UiCommand {
    /// Offene Tabs speichern (höchstens die letzten [`MAX_TABS`]); unverändert: kein Event.
    Tabs { tabs: Vec<String>, active: Option<String> },
    /// Eintrag des Seitenbaums auf- oder zuklappen (`COLLAPSE.toggle`).
    Tree { key: String, open: bool },
}

impl Command for UiCommand {
    fn event(&self, state: &State) -> Result<Option<Out>, Rule> {
        Ok(match self {
            UiCommand::Tabs { tabs, active } => {
                // Erst kürzen, dann vergleichen: Sonst wäre jeder Aufruf mit zu vielen Tabs ein neues Event.
                let tabs = &tabs[tabs.len().saturating_sub(MAX_TABS)..];
                // Ohne gültigen aktiven Tab (Startseite) merkt sich der Zustand den letzten; genauso vergleichen,
                // sonst schrieb jeder Wechsel zur Startseite ein Event und lud die Oberfläche neu.
                let kept = active.as_ref().filter(|a| tabs.contains(a)).or(tabs.last());
                (state.tabs != tabs || state.active_tab_id.as_ref() != kept)
                    .then(|| ("uiTabsSet", json!({ "tabs": tabs, "activeTabId": active })))
            }
            UiCommand::Tree { key, open } => Some(("uiTreeSet", json!({ "key": key, "open": open }))),
        })
    }
}

/// Neuer Arbeitsbereich.
#[derive(Debug, Clone, PartialEq)]
pub struct NewWorkspace {
    pub id: String,
    pub name: String,
}

impl Command for NewWorkspace {
    fn event(&self, _: &State) -> Result<Option<Out>, Rule> {
        Ok(Some(("workspaceCreate", json!({ "id": self.id, "name": self.name }))))
    }
}

/// Telemetrie-Eintrag der Art `kind` (z. B. `review`, `expEvent`), nur lokal ausgewertet.
#[derive(Debug, Clone, PartialEq)]
pub struct Telemetry {
    pub id: String,
    pub kind: String,
    pub data: Map<String, Value>,
}

impl Command for Telemetry {
    fn event(&self, _: &State) -> Result<Option<Out>, Rule> {
        Ok(Some(("teleEvent", json!({ "id": self.id, "kind": self.kind, "data": self.data }))))
    }
}

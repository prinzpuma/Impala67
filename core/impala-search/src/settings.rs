//! Einstellungen: Bereiche, Einträge und Suche über den gemeinsamen Katalog (`settings_catalog.rs`).

use impala_sort::SortExt;
use unicode_normalization::UnicodeNormalization;

use crate::settings_catalog::{ALIASES, ITEMS, SECTIONS};
pub use crate::settings_catalog::{SettingsItem, SettingsSection};

/// Oberfläche, für die der Katalog gelesen wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPlatform {
    Web,
    Android,
    Ios,
}

impl SettingsPlatform {
    pub(crate) const fn bit(self) -> u8 {
        match self {
            Self::Web => 1,
            Self::Android => 2,
            Self::Ios => 4,
        }
    }

    /// `"android"`, `"ios"`, sonst PWA.
    pub fn from_name(name: &str) -> Self {
        match name {
            "android" => Self::Android,
            "ios" => Self::Ios,
            _ => Self::Web,
        }
    }
}

/// Bereiche einer Plattform in Anzeigereihenfolge.
pub fn settings_sections(platform: SettingsPlatform) -> impl Iterator<Item = &'static SettingsSection> {
    SECTIONS.iter().filter(move |s| s.platforms & platform.bit() != 0)
}

/// Einstellungen einer Plattform in Anzeigereihenfolge.
pub fn settings_items(platform: SettingsPlatform) -> impl Iterator<Item = &'static SettingsItem> {
    ITEMS.iter().filter(move |i| i.platforms & platform.bit() != 0)
}

/// Bereichs-ID zu einem Namen, einer früheren ID oder Kurzform; Unbekanntes führt zur Übersicht.
pub fn resolve_settings_section(name: &str, platform: SettingsPlatform) -> &'static str {
    let key = normalize_settings_text(name).replace(' ', "");
    let id = ALIASES.iter().find(|(alias, _)| *alias == key).map_or(key.as_str(), |(_, id)| id);
    settings_sections(platform).find(|s| s.id == id).map_or("overview", |s| s.id)
}

/// Kleinbuchstaben, diakritische Zeichen (NFD) entfernen, Zeichen außerhalb von [a-z0-9] zu Leerzeichen, getrimmt.
pub fn normalize_settings_text(value: &str) -> String {
    let lower = value.to_lowercase();
    let nfd: String = lower.nfd().filter(|&c| !('\u{300}'..='\u{36f}').contains(&c)).collect();
    let mut out = String::with_capacity(nfd.len());
    let mut last_space = true;
    for c in nfd.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Sucht Einstellungen einer Plattform: Jedes Wort muss vorkommen; Treffer am Anfang des Namens zählen
/// am meisten, bei Gleichstand entscheidet der Name.
pub fn search_settings(query: &str, limit: usize, platform: SettingsPlatform) -> Vec<&'static SettingsItem> {
    let query = normalize_settings_text(query);
    let terms: Vec<&str> = query.split_whitespace().collect();
    if terms.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<(u32, String, &'static SettingsItem)> = Vec::new();
    for item in settings_items(platform) {
        let title = normalize_settings_text(item.label);
        let section = SECTIONS.iter().find(|s| s.id == item.section).map_or("", |s| s.label);
        let haystack =
            normalize_settings_text(&[item.label, item.description, item.group, item.keywords, section].join(" "));
        if !terms.iter().all(|t| haystack.contains(t)) {
            continue;
        }
        let score = terms
            .iter()
            .map(|t| {
                if title.starts_with(t) {
                    4
                } else if title.contains(t) {
                    2
                } else {
                    1
                }
            })
            .sum();
        hits.push((score, title, item));
    }
    hits.sort_small_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    hits.truncate(limit);
    hits.into_iter().map(|(_, _, item)| item).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use SettingsPlatform::{Android, Ios, Web};

    fn ids(query: &str, platform: SettingsPlatform) -> Vec<&'static str> {
        search_settings(query, 8, platform).iter().map(|i| i.id).collect()
    }

    #[test]
    fn katalog_ist_in_sich_stimmig() {
        for (n, item) in ITEMS.iter().enumerate() {
            assert!(ITEMS[..n].iter().all(|other| other.id != item.id), "doppelte ID {}", item.id);
            let section = SECTIONS.iter().find(|s| s.id == item.section).expect(item.id);
            assert_eq!(item.platforms & !section.platforms, 0, "{} ohne Bereich auf einer Plattform", item.id);
        }
        for (alias, id) in ALIASES {
            assert_eq!(&normalize_settings_text(alias), alias);
            assert!(SECTIONS.iter().any(|s| s.id == *id), "Alias {alias}");
        }
    }

    #[test]
    fn bereiche_aufloesen() {
        assert_eq!(resolve_settings_section("KI", Web), "ai");
        assert_eq!(resolve_settings_section("Tastenkürzel", Web), "shortcuts");
        assert_eq!(resolve_settings_section("shortcuts", Android), "overview");
        assert_eq!(resolve_settings_section("general", Ios), "general");
        assert_eq!(resolve_settings_section("gibt es nicht", Web), "overview");
    }

    #[test]
    fn suche_je_plattform() {
        assert_eq!(ids("tagesartikel", Web), ["home-article", "home-topics"]);
        assert_eq!(ids("google drive", Android)[0], "drive");
        assert_eq!(ids("KI Quellen", Ios), ["ai-sources"]);
        assert_eq!(ids("oled", Web), ["dark-style"]);
        assert_eq!(ids("Größe", Web)[0], "font-size");
        assert_eq!(ids("scanner", Android), ["scanner"]);
        assert!(ids("scanner", Web).is_empty());
        assert!(ids("", Web).is_empty());
        assert!(ids("nichtvorhanden", Web).is_empty());
    }
}

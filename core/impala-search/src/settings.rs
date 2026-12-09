//! Einstellungssuche über den Katalog (`settings_catalog`) für alle Versionen, dazu die Auflösung von
//! Bereichsnamen (`resolveSettingsSection`).

use impala_sort::SortExt;
use unicode_normalization::UnicodeNormalization;

use std::sync::OnceLock;

use crate::settings_catalog::{SECTION_ALIASES, SECTION_LABELS, SETTINGS_ITEMS, platform_mask, section_label};

/// Normalisierung wie `normalize` in `settings-schema.js`:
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

/// Suchtreffer einer Einstellung.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SettingsHit {
    pub id: String,
    pub section: String,
    pub score: u32,
}

/// Normalisierter Titel und Suchtext je Katalogeintrag (gleiche Reihenfolge wie `SETTINGS_ITEMS`).
fn index() -> &'static [(String, String)] {
    static INDEX: OnceLock<Vec<(String, String)>> = OnceLock::new();
    INDEX.get_or_init(|| {
        SETTINGS_ITEMS
            .iter()
            .map(|i| {
                let haystack = [i.label, i.description, i.group, i.keywords, section_label(i.section)].join(" ");
                (normalize_settings_text(i.label), normalize_settings_text(&haystack))
            })
            .collect()
    })
}

/// Sucht Einstellungen nach `query` wie `searchSettings` der PWA: Jedes Wort muss im Suchtext stehen;
/// Titelanfang zählt 4, Treffer im Titel 2, sonst 1. `platform` wie bei [`platform_mask`].
pub fn search_settings(query: &str, limit: usize, platform: Option<&str>) -> Vec<SettingsHit> {
    let norm_q = normalize_settings_text(query);
    let terms: Vec<&str> = norm_q.split_whitespace().collect();
    if terms.is_empty() {
        return Vec::new();
    }
    let mask = platform_mask(platform);
    let mut hits: Vec<(SettingsHit, &str)> = Vec::new();
    for (item, (title, haystack)) in SETTINGS_ITEMS.iter().zip(index()) {
        if item.platforms & mask == 0 || !terms.iter().all(|&t| haystack.contains(t)) {
            continue;
        }
        let score = terms
            .iter()
            .map(|&t| if title.starts_with(t) { 4 } else if title.contains(t) { 2 } else { 1 })
            .sum();
        hits.push((SettingsHit { id: item.id.to_owned(), section: item.section.to_owned(), score }, title));
    }
    hits.sort_small_by(|a, b| b.0.score.cmp(&a.0.score).then_with(|| a.1.cmp(b.1)));
    hits.truncate(limit);
    hits.into_iter().map(|(h, _)| h).collect()
}

/// Bereich zu einem Namen oder einer früheren Kurzform; Unbekanntes landet in der Übersicht.
pub fn resolve_settings_section(name: &str) -> &'static str {
    let key = normalize_settings_text(name).replace(' ', "");
    let id = SECTION_ALIASES.iter().find(|(alias, _)| *alias == key).map_or(key.as_str(), |(_, id)| id);
    SECTION_LABELS.iter().find(|(s, _)| *s == id).map_or("overview", |(s, _)| s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings_catalog::settings_items;

    #[test]
    fn plattformen_filtern_den_katalog() {
        let ids = |p| settings_items(Some(p)).iter().map(|i| i.id).collect::<Vec<_>>();
        assert!(ids("web").contains(&"mcp-bridge") && !ids("web").contains(&"scanner"));
        assert!(ids("android").contains(&"scanner") && !ids("ios").contains(&"scanner"));
        assert!(ids("ios").contains(&"ai-handwriting") && !ids("android").contains(&"token-sync"));
        for p in ["web", "android", "ios"] {
            let all = ids(p);
            let mut unique = all.clone();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(all.len(), unique.len(), "doppelte ID in {p}");
        }
    }

    #[test]
    fn suche_nutzt_den_text_der_version() {
        let first = |q, p| search_settings(q, 8, Some(p)).first().map(|h| h.id.clone());
        assert_eq!(first("handschrift erkennung", "android").as_deref(), Some("motion"));
        assert_eq!(first("handschrift erkennung", "web"), None);
        assert_eq!(first("vibration", "ios").as_deref(), Some("native-haptics"));
        assert_eq!(first("scanner", "android").as_deref(), Some("scanner"));
        assert!(search_settings("  ", 8, None).is_empty());
    }

    #[test]
    fn bereiche_aufloesen() {
        assert_eq!(resolve_settings_section("Cloudflare"), "sync");
        assert_eq!(resolve_settings_section("ki"), "ai");
        assert_eq!(resolve_settings_section("learning"), "learning");
        assert_eq!(resolve_settings_section("unbekannt"), "overview");
        assert_eq!(resolve_settings_section(""), "overview");
    }
}

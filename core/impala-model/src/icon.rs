//! Zentrale Seiten-Icon-, Farb- und Titel-Auflösung für PWA, Android und iPad.
//!
//! Speicherformat in `Page::icon` (rückwärtskompatibel):
//! - `""` → Standard-Symbol nach Seitentyp (`note`, `notebook`, `file`, `calendar`, `grid`, `folder`)
//! - `"svg:<name>"` → Symbol aus `web/icons.svg` in neutraler Farbe
//! - `"svg:<name>:<color>"` → Symbol mit gewählter Farbe aus [`ICON_COLORS`]
//! - Bestehende Emojis (in `Page::icon` oder führend in `Page::title`) werden automatisch
//!   auf passende SVG-Symbole samt stimmiger Farbe abgebildet.

use serde::Serialize;

/// Aufgelöstes Seiten-Icon für alle Oberflächen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResolvedPageIcon {
    /// Symbolname aus `web/icons.svg` (ohne `svg:`-Präfix).
    pub name: String,
    /// Farbname aus [`ICON_COLORS`] (`""` = neutral/Standard).
    pub color: String,
}

/// Unterstützte Icon-Farben (in allen drei Apps auf Dark- & Lightmode abgestimmt).
pub const ICON_COLORS: &[&str] = &["", "accent", "blue", "violet", "green", "orange", "red", "teal"];

/// Kuratierte SVG-Symbole für den Icon-Picker (alle in `web/icons.svg` vorhanden).
pub const PICKER_ICONS: &[&str] = &[
    "note",
    "file",
    "notebook",
    "folder",
    "book",
    "book-open",
    "library",
    "graduation",
    "laptop",
    "zap",
    "plug",
    "ruler",
    "flask",
    "atom",
    "layers",
    "magnet",
    "brain",
    "bulb",
    "flame",
    "target",
    "star",
    "sparkles",
    "rocket",
    "cards",
    "calendar",
    "clock",
    "chart",
    "grid",
    "link",
    "film",
    "headphones",
    "cart",
    "pin",
    "lock",
    "coffee",
    "sprout",
    "mountain",
    "palette",
    "gamepad",
    "hand",
];

fn valid_color(c: &str) -> bool {
    ICON_COLORS.contains(&c)
}

fn valid_icon_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Parst `"svg:<name>"` oder `"svg:<name>:<color>"`.
pub fn parse_svg_icon(raw: &str) -> Option<ResolvedPageIcon> {
    let rest = raw.trim().strip_prefix("svg:")?;
    let mut parts = rest.splitn(2, ':');
    let name = parts.next().unwrap_or("");
    if !valid_icon_name(name) {
        return None;
    }
    let color = parts.next().unwrap_or("");
    let color = if valid_color(color) { color } else { "" };
    Some(ResolvedPageIcon { name: name.to_string(), color: color.to_string() })
}

/// Formatiert ein gewähltes SVG-Symbol + Farbe für `Page::icon`.
pub fn format_page_icon(name: &str, color: &str) -> String {
    let name = name.trim();
    if !valid_icon_name(name) {
        return String::new();
    }
    let color = color.trim();
    if !color.is_empty() && valid_color(color) { format!("svg:{name}:{color}") } else { format!("svg:{name}") }
}

fn strip_vs(s: &str) -> String {
    s.chars().filter(|&c| c != '\u{FE0E}' && c != '\u{FE0F}').collect()
}

fn is_emoji_base(c: char) -> bool {
    matches!(c as u32,
        0x231A..=0x231B
        | 0x23E9..=0x23F3
        | 0x23F8..=0x23FA
        | 0x25AA..=0x25AB
        | 0x25B6
        | 0x25C0
        | 0x25FB..=0x25FE
        | 0x2600..=0x27BF
        | 0x2934..=0x2935
        | 0x2B05..=0x2B07
        | 0x2B1B..=0x2B1C
        | 0x2B50
        | 0x2B55
        | 0x1F000..=0x1FAFF
    )
}

fn is_emoji_continuation(c: char) -> bool {
    matches!(c as u32, 0xFE0E | 0xFE0F | 0x200D | 0x1F3FB..=0x1F3FF)
}

fn split_leading_emoji(title: &str) -> (Option<String>, &str) {
    let mut iter = title.char_indices().peekable();
    let mut end = 0usize;
    let mut first_end = 0usize;
    let mut found = false;

    while let Some(&(idx, ch)) = iter.peek() {
        if is_emoji_base(ch) {
            found = true;
            iter.next();
            end = idx + ch.len_utf8();
            while let Some(&(cidx, cch)) = iter.peek() {
                if is_emoji_continuation(cch) {
                    iter.next();
                    end = cidx + cch.len_utf8();
                    if cch == '\u{200D}'
                        && let Some(&(nidx, nch)) = iter.peek()
                    {
                        iter.next();
                        end = nidx + nch.len_utf8();
                    }
                } else {
                    break;
                }
            }
            if first_end == 0 {
                first_end = end;
            }
        } else {
            break;
        }
    }

    if !found {
        return (None, title);
    }
    let first = strip_vs(&title[..first_end]);
    let rest = title[end..].trim_start();
    (Some(first), rest)
}

fn emoji_to_icon(emoji: &str) -> Option<(&'static str, &'static str)> {
    let key = strip_vs(emoji.trim());
    let hit = match key.as_str() {
        "🔥" => ("flame", "orange"),
        "🎓" => ("graduation", "accent"),
        "💻" | "🖥" | "⌨" => ("laptop", "blue"),
        "⚡" => ("zap", "orange"),
        "📐" | "📏" => ("ruler", "blue"),
        "🔌" => ("plug", "teal"),
        "🧪" | "⚗" => ("flask", "green"),
        "🧱" | "⚛" => ("atom", "violet"),
        "🏗" => ("layers", "teal"),
        "⚙" | "🔧" => ("gear", "teal"),
        "🧲" => ("magnet", "red"),
        "📚" => ("library", "accent"),
        "📖" => ("book-open", "accent"),
        "📕" | "📗" | "📘" | "📙" => ("book", "accent"),
        "🃏" | "🗂" => ("cards", "violet"),
        "🎬" | "🎥" => ("film", "red"),
        "🛒" => ("cart", "green"),
        "🔗" => ("link", "blue"),
        "🔋" => ("battery-low", "green"),
        "👋" => ("hand", "accent"),
        "💡" => ("bulb", "orange"),
        "🎯" => ("target", "red"),
        "🧠" => ("brain", "violet"),
        "⭐" | "🌟" => ("star", "orange"),
        "✨" => ("sparkles", "orange"),
        "🚀" => ("rocket", "accent"),
        "📌" | "📍" => ("pin", "red"),
        "🔒" => ("lock", ""),
        "☕" => ("coffee", "orange"),
        "🌱" => ("sprout", "green"),
        "⛰" | "🏔" => ("mountain", "teal"),
        "🎉" => ("party", "orange"),
        "🎨" => ("palette", "violet"),
        "🎮" => ("gamepad", "violet"),
        "🎧" => ("headphones", "blue"),
        "📷" => ("camera", "blue"),
        "📊" => ("chart", "blue"),
        "📈" => ("trending-up", "green"),
        "📝" | "📋" => ("note", ""),
        "📄" => ("file", ""),
        "📓" => ("notebook", ""),
        "📅" => ("calendar", ""),
        "📁" | "📂" => ("folder", ""),
        _ => return None,
    };
    Some(hit)
}

/// Bereinigter Anzeigetitel einer Seite (entfernt führende Emojis; Fallback auf Original, falls danach leer).
pub fn display_page_title(title: &str) -> String {
    let (_, rest) = split_leading_emoji(title);
    if rest.is_empty() { title.to_string() } else { rest.to_string() }
}

/// Überschrift einer Seite als reiner Text (Druck): Emoji-Icon und Titel, ohne `svg:`-Symbol.
pub fn plain_heading(icon: &str, title: &str) -> String {
    let icon = if icon.starts_with("svg:") { "" } else { icon.trim() };
    let title = if title.trim().is_empty() { "Unbenannt" } else { title.trim() };
    if icon.is_empty() { title.to_owned() } else { format!("{icon} {title}") }
}

/// Löst Icon-Name und Farbe einer Seite einheitlich für PWA, Android und iPad auf.
pub fn resolve_page_icon(
    raw_icon: &str,
    title: &str,
    kind: &str,
    is_db: bool,
    has_pdf: bool,
    is_daily: bool,
    has_kids: bool,
) -> ResolvedPageIcon {
    if let Some(parsed) = parse_svg_icon(raw_icon) {
        return parsed;
    }
    if !raw_icon.trim().is_empty()
        && let Some((name, color)) = emoji_to_icon(raw_icon)
    {
        return ResolvedPageIcon { name: name.into(), color: color.into() };
    }
    if let (Some(lead_emoji), _) = split_leading_emoji(title)
        && let Some((name, color)) = emoji_to_icon(&lead_emoji)
    {
        return ResolvedPageIcon { name: name.into(), color: color.into() };
    }
    let name = if is_db {
        "grid"
    } else if kind == "heft" {
        "notebook"
    } else if has_pdf {
        "file"
    } else if is_daily {
        "calendar"
    } else if has_kids {
        "folder"
    } else {
        "note"
    };
    ResolvedPageIcon { name: name.into(), color: String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_svg_icon_with_and_without_color() {
        assert_eq!(
            resolve_page_icon("svg:zap:orange", "ET", "note", false, false, false, false),
            ResolvedPageIcon { name: "zap".into(), color: "orange".into() }
        );
        assert_eq!(
            resolve_page_icon("svg:flask", "Chemie", "note", false, false, false, false),
            ResolvedPageIcon { name: "flask".into(), color: String::new() }
        );
        assert_eq!(
            resolve_page_icon("svg:flask:invalid", "Chemie", "note", false, false, false, false),
            ResolvedPageIcon { name: "flask".into(), color: String::new() }
        );
    }

    #[test]
    fn maps_emojis_from_icon_and_title() {
        assert_eq!(
            resolve_page_icon("🔥", "Todo", "note", false, false, false, false),
            ResolvedPageIcon { name: "flame".into(), color: "orange".into() }
        );
        assert_eq!(
            resolve_page_icon("", "🏗️ Kontinuumsmechanik", "note", false, false, false, false),
            ResolvedPageIcon { name: "layers".into(), color: "teal".into() }
        );
        assert_eq!(display_page_title("🏗️ Kontinuumsmechanik"), "Kontinuumsmechanik");
        assert_eq!(display_page_title("📄 Klausur SoSe 2026"), "Klausur SoSe 2026");
        assert_eq!(display_page_title("3. Semester"), "3. Semester");
        assert_eq!(display_page_title("🔥"), "🔥");
    }

    #[test]
    fn falls_back_by_page_kind() {
        assert_eq!(
            resolve_page_icon("", "Mathe", "heft", false, false, false, false),
            ResolvedPageIcon { name: "notebook".into(), color: String::new() }
        );
        assert_eq!(
            resolve_page_icon("", "Semester 3", "note", false, false, false, true),
            ResolvedPageIcon { name: "folder".into(), color: String::new() }
        );
        assert_eq!(format_page_icon("zap", "orange"), "svg:zap:orange");
        assert_eq!(format_page_icon("zap", ""), "svg:zap");
        assert_eq!(plain_heading("svg:zap:orange", "Mathe"), "Mathe");
        assert_eq!(plain_heading("🔥", " "), "🔥 Unbenannt");
    }
}

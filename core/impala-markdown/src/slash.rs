//! Slash-Menü und Eingabe-Auslöser des Block-Editors (`SLASH` in `web/editor-menus.js`,
//! `handleLiveTriggers` in `web/editor.js`) – ein Katalog für PWA, Android und iPad.

use serde::Serialize;

/// Ein Eintrag des Slash-Menüs. `icon`: Name im Icon-Sprite (`web/icons.svg`), sonst zeigt die
/// Oberfläche `glyph` als Zeichen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SlashCommand {
    pub key: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub icon: Option<&'static str>,
    pub glyph: &'static str,
}

const fn cmd(key: &'static str, label: &'static str, hint: &'static str, icon: Option<&'static str>, glyph: &'static str) -> SlashCommand {
    SlashCommand { key, label, hint, icon, glyph }
}

/// Alle Befehle in Menü-Reihenfolge.
pub const SLASH_COMMANDS: [SlashCommand; 22] = [
    cmd("p", "Text", "Einfacher Absatz", None, "¶"),
    cmd("h1", "Überschrift 1", "# ", None, "H1"),
    cmd("h2", "Überschrift 2", "## ", None, "H2"),
    cmd("h3", "Überschrift 3", "### ", None, "H3"),
    cmd("todo", "To-do-Liste", "[] ", Some("check-square"), ""),
    cmd("bullet", "Aufzählung", "- ", None, "•"),
    cmd("number", "Nummerierte Liste", "1. ", None, "1."),
    cmd("toggle", "Toggle-Liste", "> aufklappbar", None, "▸"),
    cmd("quote", "Zitat", "> ", None, "”"),
    cmd("callout", "Callout", "Hervorgehobener Kasten", Some("bulb"), ""),
    cmd("code", "Code", "Codeblock mit Syntax", None, "</>"),
    cmd("math", "Gleichung", "KaTeX-Formel", None, "√"),
    cmd("mermaid", "Diagramm", "Mermaid: Ablauf, Zustände, Zeitachse", Some("graph"), ""),
    cmd("svg", "SVG-Grafik", "Zeichnung als SVG-Code", Some("pen-tool"), ""),
    cmd("table", "Tabelle", "Einfache Tabelle", None, "▦"),
    cmd("columns", "2 Spalten", "Nebeneinander", Some("columns"), ""),
    cmd("divider", "Trennlinie", "---", None, "—"),
    cmd("image", "Bild", "Hochladen", Some("image"), ""),
    cmd("pdf", "PDF", "PDF einbetten", Some("file"), ""),
    cmd("file", "Datei / Medien", "Video, Audio, Sonstige", Some("paperclip"), ""),
    cmd("heft", "Heft", "Handschrift-Einbettung", Some("notebook"), ""),
    cmd("link", "Seite verlinken", "[[", Some("link"), ""),
];

/// Befehle, deren Name oder Schlüssel `query` enthält (Groß-/Kleinschreibung egal; leer = alle).
pub fn slash_commands(query: &str) -> Vec<SlashCommand> {
    let q = query.to_lowercase();
    SLASH_COMMANDS.iter().filter(|c| q.is_empty() || c.label.to_lowercase().contains(&q) || c.key.contains(&q)).copied().collect()
}

/// Welches Menü der Text vor der Schreibmarke öffnet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EditorTrigger {
    /// `[[suche` – Seiten-Link-Menü.
    Link { query: String },
    /// `/befehl` am Zeilenanfang oder nach Leerraum, und mindestens ein Befehl passt.
    Slash { query: String },
}

fn slash_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, 'ä' | 'ö' | 'ü' | 'Ä' | 'Ö' | 'Ü' | 'ß')
}

/// Auslöser direkt vor der Schreibmarke: `[[suche` (ohne `[`, `]`, Zeilenumbruch) hat Vorrang,
/// sonst `/befehl`, dessen Suche nach dem ersten Zeichen auch Leerzeichen und `-` enthalten darf
/// („/überschrift 1“, „/to-do“).
pub fn editor_trigger(before_caret: &str) -> Option<EditorTrigger> {
    if let Some(at) = before_caret.rfind("[[") {
        let query = &before_caret[at + 2..];
        if !query.contains(['[', ']', '\n']) {
            return Some(EditorTrigger::Link { query: query.to_owned() });
        }
    }
    // Längste gültige Suche hinter einem `/`, vor dem Zeilenanfang oder Leerraum steht.
    for (at, _) in before_caret.match_indices('/') {
        let query = &before_caret[at + 1..];
        let ok_query = query.chars().next().is_none_or(slash_char)
            && query.chars().all(|c| slash_char(c) || c == ' ' || c == '-');
        let ok_start = before_caret[..at].chars().next_back().is_none_or(char::is_whitespace);
        if ok_query && ok_start {
            return (!slash_commands(query).is_empty()).then(|| EditorTrigger::Slash { query: query.to_owned() });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slash(q: &str) -> Option<EditorTrigger> {
        Some(EditorTrigger::Slash { query: q.into() })
    }

    #[test]
    fn katalog_filtert_name_und_schluessel() {
        assert_eq!(slash_commands("").len(), 22);
        assert_eq!(slash_commands("ÜBERSCHRIFT 2")[0].key, "h2");
        assert_eq!(slash_commands("todo")[0].label, "To-do-Liste");
        assert!(slash_commands("xyz").is_empty());
    }

    #[test]
    fn ausloeser_wie_pwa() {
        assert_eq!(editor_trigger("/"), slash(""));
        assert_eq!(editor_trigger("Text /über"), slash("über"));
        assert_eq!(editor_trigger("/überschrift 1"), slash("überschrift 1"));
        assert_eq!(editor_trigger("/to-do"), slash("to-do"));
        assert_eq!(editor_trigger("a/b"), None, "kein Leerraum vor /");
        assert_eq!(editor_trigger("/ h1"), None, "Leerzeichen erst nach dem ersten Zeichen");
        assert_eq!(editor_trigger("/xyz"), None, "kein passender Befehl");
        assert_eq!(editor_trigger("siehe [[Zel"), Some(EditorTrigger::Link { query: "Zel".into() }));
        assert_eq!(editor_trigger("[[a]] /h"), slash("h"));
        assert_eq!(editor_trigger("[[a /h"), Some(EditorTrigger::Link { query: "a /h".into() }));
    }
}

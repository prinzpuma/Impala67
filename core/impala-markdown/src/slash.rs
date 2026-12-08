//! Befehle des Slash-Menüs im Editor (`SLASH` in web/editor-menus.js): Schlüssel, Name, Hinweis und
//! Symbol. Was ein Befehl tut, entscheidet die Oberfläche anhand des Schlüssels.

/// Ein Befehl; `icon` ist ein Name aus web/icons.svg, sonst zeigt die Oberfläche `glyph`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlashCommand {
    pub key: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub icon: Option<&'static str>,
    pub glyph: &'static str,
}

const fn cmd(key: &'static str, label: &'static str, hint: &'static str, glyph: &'static str) -> SlashCommand {
    SlashCommand { key, label, hint, icon: None, glyph }
}

const fn icon(key: &'static str, label: &'static str, hint: &'static str, icon: &'static str) -> SlashCommand {
    SlashCommand { key, label, hint, icon: Some(icon), glyph: "" }
}

/// Alle Befehle in Menü-Reihenfolge.
pub const SLASH_COMMANDS: [SlashCommand; 22] = [
    cmd("p", "Text", "Einfacher Absatz", "¶"),
    cmd("h1", "Überschrift 1", "# ", "H1"),
    cmd("h2", "Überschrift 2", "## ", "H2"),
    cmd("h3", "Überschrift 3", "### ", "H3"),
    icon("todo", "To-do-Liste", "[] ", "check-square"),
    cmd("bullet", "Aufzählung", "- ", "•"),
    cmd("number", "Nummerierte Liste", "1. ", "1."),
    cmd("toggle", "Toggle-Liste", "> aufklappbar", "▸"),
    cmd("quote", "Zitat", "> ", "”"),
    icon("callout", "Callout", "Hervorgehobener Kasten", "bulb"),
    cmd("code", "Code", "Codeblock mit Syntax", "</>"),
    cmd("math", "Gleichung", "KaTeX-Formel", "√"),
    icon("mermaid", "Diagramm", "Mermaid: Ablauf, Zustände, Zeitachse", "graph"),
    icon("svg", "SVG-Grafik", "Zeichnung als SVG-Code", "pen-tool"),
    cmd("table", "Tabelle", "Einfache Tabelle", "▦"),
    icon("columns", "2 Spalten", "Nebeneinander", "columns"),
    cmd("divider", "Trennlinie", "---", "—"),
    icon("image", "Bild", "Hochladen", "image"),
    icon("pdf", "PDF", "PDF einbetten", "file"),
    icon("file", "Datei / Medien", "Video, Audio, Sonstige", "paperclip"),
    icon("heft", "Heft", "Handschrift-Einbettung", "notebook"),
    icon("link", "Seite verlinken", "[[", "link"),
];

/// Befehle, deren Name oder Schlüssel `query` enthält (Groß-/Kleinschreibung egal, leer = alle).
pub fn slash_commands(query: &str) -> Vec<SlashCommand> {
    let q = query.to_lowercase();
    SLASH_COMMANDS
        .into_iter()
        .filter(|c| q.is_empty() || c.label.to_lowercase().contains(&q) || c.key.contains(&q))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_wie_pwa() {
        assert_eq!(slash_commands("").len(), 22);
        let keys = |q: &str| slash_commands(q).iter().map(|c| c.key).collect::<Vec<_>>();
        assert_eq!(keys("ÜBER"), ["h1", "h2", "h3"]);
        assert_eq!(keys("h"), ["h1", "h2", "h3", "bullet", "math", "heft"]);
        assert_eq!(keys("pdf"), ["pdf"]);
        assert!(keys("xyz").is_empty());
    }
}

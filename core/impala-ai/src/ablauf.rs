//! Was der Chat zwischen Frage und Antwort zeigt – gleich in PWA, Android und iPad: Gedanken und
//! Werkzeuge gebündelt zu einer Zeile („Nachgedacht · 3 Schritte“), Klartext-Namen der Werkzeuge und
//! die Stufen von „Anpassen“. Die Oberflächen zeichnen nur.

use serde::Serialize;

/// Art eines Eintrags im Verlauf, soweit sie für die Bündelung zählt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Thought,
    Tool,
    ToolFailed,
    /// Frage, Antwort, Änderung, Rückfrage: beendet eine Bündelung.
    Other,
}

/// Aufeinanderfolgende Gedanken und Werkzeuge als eine Zeile: Einträge `start .. start + len`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Flow {
    pub start: usize,
    pub len: usize,
    pub label: String,
}

/// Bündelt einen Verlauf.
pub fn flows(steps: &[Step]) -> Vec<Flow> {
    let mut out = Vec::new();
    let mut start = 0;
    for run in steps.chunk_by(|a, b| (*a == Step::Other) == (*b == Step::Other)) {
        if run[0] != Step::Other {
            out.push(Flow { start, len: run.len(), label: label(run) });
        }
        start += run.len();
    }
    out
}

fn label(run: &[Step]) -> String {
    let count = |s: Step| run.iter().filter(|x| **x == s).count();
    let failed = count(Step::ToolFailed);
    let tools = count(Step::Tool) + failed;
    let mut parts = Vec::new();
    if tools < run.len() {
        parts.push("Nachgedacht".to_owned());
    }
    match tools {
        0 => {}
        1 => parts.push("1 Schritt".to_owned()),
        n => parts.push(format!("{n} Schritte")),
    }
    if failed > 0 {
        parts.push(format!("{failed} fehlgeschlagen"));
    }
    parts.join(" · ")
}

/// Eine Stufe von „Anpassen“: Beschriftung im Menü und Anweisung an das Modell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct RefineMode {
    pub id: &'static str,
    pub label: &'static str,
    /// Name des Symbols in `web/icons.svg`.
    pub icon: &'static str,
    pub prompt: &'static str,
}

/// Stufen in Menü-Reihenfolge.
pub const REFINE_MODES: [RefineMode; 3] = [
    RefineMode {
        id: "longer",
        label: "Länger",
        icon: "arrow-up",
        prompt: "Bitte formuliere deine letzte Antwort ausführlicher und länger, mit mehr Details.",
    },
    RefineMode {
        id: "same",
        label: "Gleich lang, neu formuliert",
        icon: "arrows-h",
        prompt: "Bitte formuliere deine letzte Antwort in etwa gleicher Länge neu — anderer Wortlaut, gleicher Inhalt und Umfang.",
    },
    RefineMode {
        id: "shorter",
        label: "Kürzer",
        icon: "arrow-down",
        prompt: "Bitte formuliere deine letzte Antwort kürzer und knapper, auf das Wesentliche reduziert.",
    },
];

/// Klartext zu einem Werkzeug („Seite gelesen“); unbekannte Namen bleiben, wie sie sind.
/// Auch frühere Werkzeugnamen: Sie stehen in gespeicherten Chats.
pub fn tool_label(name: &str) -> &str {
    match name {
        "inspect" => "App-Daten gelesen",
        "change" => "Änderungen ausgeführt",
        "view_heft_page" | "get_heft_page_image" => "Heftseite angesehen",
        "read_page" => "Seite gelesen",
        "read_pages" => "Seiten gelesen",
        "search_notes" | "search" => "Notizen durchsucht",
        "semantic_search" => "Semantische Suche",
        "create_page" => "Seite erstellt",
        "create_pages" => "Seiten erstellt",
        "append_to_page" => "Seite ergänzt",
        "replace_page_content" => "Seite überschrieben",
        "edit_page" => "Seite bearbeitet",
        "move_page" => "Seite verschoben",
        "delete_page" => "Seite gelöscht",
        "list_pages" => "Seiten aufgelistet",
        "organize_pages" => "Seiten organisiert",
        "create_flashcard" => "Karteikarte erstellt",
        "create_flashcards" | "create_cards" => "Karteikarten erstellt",
        "create_cloze_card" => "Cloze-Karten erstellt",
        "update_flashcard" => "Karte überarbeitet",
        "edit_cards" => "Karten bearbeitet",
        "move_flashcards" => "Karten verschoben",
        "suspend_flashcards" => "Karten pausiert",
        "delete_flashcard" => "Karte gelöscht",
        "delete_flashcards" => "Karten gelöscht",
        "list_flashcards" | "list_cards" => "Karten durchgesehen",
        "list_due_cards" => "Fällige Karten",
        "reset_card_progress" => "Lernfortschritt zurückgesetzt",
        "list_decks" => "Stapel aufgelistet",
        "create_deck" => "Stapel angelegt",
        "rename_deck" => "Stapel umbenannt",
        "move_deck" => "Stapel verschoben",
        "edit_deck" => "Stapel bearbeitet",
        "delete_deck" => "Stapel gelöscht",
        "ask_choice" => "Rückfrage gestellt",
        "get_context" => "Kontext geholt",
        "write_to_heft" => "Ins Heft geschrieben",
        "search_chat_history" | "search_chats" => "Frühere Chats durchsucht",
        "calculate" => "Gerechnet",
        "request_tools" => "Werkzeuge freigeschaltet",
        "organize_library" => "Bibliothek sortiert",
        "set_cover" => "Cover gesetzt",
        "wikipedia" => "Wikipedia gelesen",
        "wikidata" => "Wikidata abgefragt",
        "search_papers" => "Fachartikel gesucht",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::Step::{Other, Thought, Tool, ToolFailed};
    use super::*;

    #[test]
    fn buendelt_bis_zur_antwort() {
        let f = flows(&[Other, Thought, Tool, Tool, Other, Other, Thought, Other, ToolFailed]);
        let got: Vec<_> = f.iter().map(|f| (f.start, f.len, f.label.as_str())).collect();
        assert_eq!(
            got,
            [(1, 3, "Nachgedacht · 2 Schritte"), (6, 1, "Nachgedacht"), (8, 1, "1 Schritt · 1 fehlgeschlagen")]
        );
        assert!(flows(&[]).is_empty());
        assert!(flows(&[Other]).is_empty());
    }

    #[test]
    fn werkzeugnamen() {
        assert_eq!(tool_label("set_cover"), "Cover gesetzt");
        assert_eq!(tool_label("neu_und_unbekannt"), "neu_und_unbekannt");
    }
}

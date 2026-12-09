//! Karte aus einer Problemzone der Lernanalyse (lernmuster.js `cardFromPage`): Die KI schreibt eine
//! Abruf-Karte zur schwierigsten Kernidee einer Notiz; ohne brauchbare Antwort gilt eine Erklär-Karte.

use serde_json::Value;

use crate::feynman::json_in;

/// System-Prompt der Anfrage.
pub const CARD_AUTHOR_SYSTEM: &str = "Du bist ein präziser Karteikarten-Autor. Antworte NUR mit gültigem JSON.";

/// Stapel, in dem die Karte landet.
pub const WEAK_SPOT_DECK: &str = "Problemzonen";

/// Anfrage an die KI (mit [`CARD_AUTHOR_SYSTEM`]); vom Notiztext zählen die ersten 6000 Zeichen.
pub fn weak_spot_prompt(title: &str, content: &str) -> String {
    let content: String = content.chars().take(6000).collect();
    format!(
        "Erstelle aus dieser Notiz GENAU EINE Karteikarte zur schwierigsten Kernidee. \
         Antworte NUR als JSON {{\"front\":\"…\",\"back\":\"…\"}}.\n\n{title}\n\n{content}"
    )
}

/// Vorder- und Rückseite aus der KI-Antwort; ohne beide Seiten die Erklär-Karte zur Notiz `title`.
pub fn weak_spot_card(title: &str, raw: &str) -> (String, String) {
    let j = json_in(raw);
    let side = |key: &str| j.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
    match (side("front"), side("back")) {
        (Some(front), Some(back)) => (front, back),
        _ => (
            format!("Erkläre die Kernaussagen von „{title}“ aus dem Gedächtnis."),
            "Selbst prüfen: Seite öffnen und mit der eigenen Erklärung vergleichen.".to_owned(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anfrage_kuerzt_den_text() {
        let p = weak_spot_prompt("Zelle", &"ä".repeat(7000));
        assert!(p.starts_with("Erstelle aus dieser Notiz GENAU EINE Karteikarte"));
        assert!(p.contains("{\"front\":\"…\",\"back\":\"…\"}.\n\nZelle\n\n"));
        assert_eq!(p.chars().filter(|&c| c == 'ä').count(), 6000);
    }

    #[test]
    fn antwort_oder_ersatzkarte() {
        let ok = weak_spot_card("Zelle", "Hier: {\"front\":\"F\",\"back\":\"B\"} fertig");
        assert_eq!(ok, ("F".into(), "B".into()));
        let (front, back) = weak_spot_card("Zelle", "{\"front\":\"F\",\"back\":\"\"}");
        assert_eq!(front, "Erkläre die Kernaussagen von „Zelle“ aus dem Gedächtnis.");
        assert!(back.starts_with("Selbst prüfen"));
        assert_eq!(weak_spot_card("Zelle", "kaputt").0, front);
    }
}

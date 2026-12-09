//! Feynman-Prüfung beim Lernen (experimente.js `checkFeynman`): Die KI bewertet die eigene
//! Erklärung des Lernenden gegen die Musterantwort als Rubrik und schlägt eine Note vor.

use serde_json::Value;

/// System-Prompt der Lern-Coach-Anfragen.
pub const COACH_SYSTEM: &str = "Du bist ein knapper, präziser Lern-Coach. Antworte auf Deutsch.";

/// Namen der Bewertungen 1–4 (wie die Knöpfe beim Lernen).
pub const GRADE_NAMES: [&str; 4] = ["Nochmal", "Schwer", "Gut", "Einfach"];

/// Auswertung der KI-Antwort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeynmanVerdict {
    /// Getroffene Kernpunkte.
    pub hit: Vec<String>,
    pub missing: Vec<String>,
    pub wrong: Vec<String>,
    pub comment: String,
    /// Vorgeschlagene Note 1–4 (3, wenn die KI keine gültige nennt).
    pub note: u8,
}

impl FeynmanVerdict {
    /// Satz unter der Rubrik: „KI-Vorschlag: „Gut“ — …“.
    pub fn suggestion(&self) -> String {
        format!(
            "KI-Vorschlag: „{}“ — bestätige mit den Bewertungs-Buttons. Die Entscheidung bleibt bei dir.",
            GRADE_NAMES[usize::from(self.note.clamp(1, 4) - 1)]
        )
    }
}

/// Anfrage an die KI (mit [`COACH_SYSTEM`]).
pub fn feynman_prompt(front: &str, back: &str, explanation: &str) -> String {
    format!(
        "Karteikarte:\nFrage: {front}\nMusterantwort: {back}\n\nErklärung des Lernenden:\n{}\n\n\
         Bewerte die Erklärung als Rubrik. Antworte NUR als JSON:\n\
         {{\"getroffen\":[\"Kernpunkt …\"],\"fehlend\":[\"…\"],\"falsch\":[\"…\"],\"note\":3,\"kommentar\":\"1–2 Sätze\"}}\n\
         note: 1=Nochmal, 2=Schwer, 3=Gut, 4=Einfach.",
        explanation.trim()
    )
}

/// Erstes JSON-Objekt der Antwort (vom ersten `{` bis zum letzten `}`), sonst `Null`.
pub(crate) fn json_in(raw: &str) -> Value {
    match (raw.find('{'), raw.rfind('}')) {
        (Some(a), Some(b)) if a < b => serde_json::from_str(&raw[a..=b]).unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

/// KI-Antwort auswerten; fehlende oder kaputte Teile werden leer, die Note 3.
pub fn parse_feynman(raw: &str) -> FeynmanVerdict {
    let j = json_in(raw);
    let list = |key: &str| -> Vec<String> {
        let Some(items) = j.get(key).and_then(Value::as_array) else { return Vec::new() };
        items
            .iter()
            .filter_map(|v| match v {
                Value::String(s) => Some(s.clone()),
                Value::Null | Value::Array(_) | Value::Object(_) => None,
                other => Some(other.to_string()),
            })
            .filter(|s| !s.trim().is_empty())
            .collect()
    };
    // Wie `names[j.note]` in der PWA: 1–4 als Zahl oder Zahltext.
    let note = match j.get("note") {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    }
    .filter(|n| [1.0, 2.0, 3.0, 4.0].contains(n))
    .map_or(3, |n| n as u8);
    FeynmanVerdict {
        hit: list("getroffen"),
        missing: list("fehlend"),
        wrong: list("falsch"),
        comment: j.get("kommentar").and_then(Value::as_str).unwrap_or_default().to_owned(),
        note,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_wie_pwa() {
        let p = feynman_prompt("Was ist 2+2?", "4", "  Vier \n");
        assert!(
            p.starts_with("Karteikarte:\nFrage: Was ist 2+2?\nMusterantwort: 4\n\nErklärung des Lernenden:\nVier\n\n")
        );
        assert!(p.ends_with("{\"getroffen\":[\"Kernpunkt …\"],\"fehlend\":[\"…\"],\"falsch\":[\"…\"],\"note\":3,\"kommentar\":\"1–2 Sätze\"}\nnote: 1=Nochmal, 2=Schwer, 3=Gut, 4=Einfach."));
    }

    #[test]
    fn antwort_auswerten() {
        let v = parse_feynman(
            "Gern!\n```json\n{\"getroffen\":[\"A\",\" \",7],\"fehlend\":[\"B\"],\"falsch\":[],\"note\":\"4\",\"kommentar\":\"Gut so.\"}\n```",
        );
        assert_eq!(v.hit, ["A", "7"]);
        assert_eq!(v.missing, ["B"]);
        assert!(v.wrong.is_empty());
        assert_eq!((v.note, v.comment.as_str()), (4, "Gut so."));
        assert_eq!(
            v.suggestion(),
            "KI-Vorschlag: „Einfach“ — bestätige mit den Bewertungs-Buttons. Die Entscheidung bleibt bei dir."
        );
        for raw in ["kein JSON", "{\"note\":7}", "{\"note\":2.5}", "{kaputt}"] {
            let v = parse_feynman(raw);
            assert_eq!(v.note, 3, "{raw}");
            assert!(v.hit.is_empty() && v.comment.is_empty());
        }
        assert_eq!(parse_feynman("{\"note\":1.0}").note, 1);
    }
}

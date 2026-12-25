//! KI-Aufgaben rund ums Kartenlernen, gleich für PWA, Android und iPad: Prüfung der eigenen Erklärung
//! (Feynman-Modus) und eine Karte aus einer Notiz.

use impala_shared::json_object;
use serde_json::Value;

/// Rolle für kurze Lern-Aufgaben.
pub const COACH: &str = "Du bist ein knapper, präziser Lern-Coach. Antworte auf Deutsch.";
const CARD_AUTHOR: &str = "Du bist ein präziser Karteikarten-Autor. Antworte NUR mit gültigem JSON.";

/// Beschriftung der vier Bewertungen, 1 = „Nochmal“ … 4 = „Einfach“.
pub const GRADES: [&str; 4] = ["Nochmal", "Schwer", "Gut", "Einfach"];

/// Stapel für Karten aus viel gelesenen Seiten.
pub const PROBLEM_DECK: &str = "Problemzonen";
/// So viele Zeichen der Notiz liest die KI für eine Karte.
const NOTE_CHARS: usize = 6000;

/// Anfrage an die KI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub system: &'static str,
    pub prompt: String,
}

/// Ergebnis der Feynman-Prüfung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub hit: Vec<String>,
    pub missing: Vec<String>,
    pub wrong: Vec<String>,
    pub comment: String,
    /// Vorgeschlagene Note 1–4.
    pub grade: u8,
}

impl Verdict {
    /// Schlusssatz unter der Rubrik.
    pub fn suggestion(&self) -> String {
        let name = GRADES[usize::from(self.grade.clamp(1, 4)) - 1];
        format!("KI-Vorschlag: „{name}“ — bestätige mit den Bewertungs-Buttons. Die Entscheidung bleibt bei dir.")
    }
}

/// Vergleicht die Erklärung des Lernenden mit der Rückseite.
pub fn feynman_prompt(front: &str, back: &str, explanation: &str) -> Prompt {
    Prompt {
        system: COACH,
        prompt: format!(
            "Karteikarte:\nFrage: {front}\nMusterantwort: {back}\n\nErklärung des Lernenden:\n{}\n\n\
             Bewerte die Erklärung als Rubrik. Antworte NUR als JSON:\n\
             {{\"getroffen\":[\"Kernpunkt …\"],\"fehlend\":[\"…\"],\"falsch\":[\"…\"],\"note\":3,\"kommentar\":\"1–2 Sätze\"}}\n\
             note: 1=Nochmal, 2=Schwer, 3=Gut, 4=Einfach.",
            explanation.trim()
        ),
    }
}

/// Liest die Rubrik. `None`, wenn die Antwort unbrauchbar ist: Sie galt sonst als „Gut“ ohne Begründung.
pub fn feynman_verdict(raw: &str) -> Option<Verdict> {
    let v = json_object(raw)?;
    let (hit, missing, wrong) = (texts(&v["getroffen"]), texts(&v["fehlend"]), texts(&v["falsch"]));
    let comment = text(&v["kommentar"]).unwrap_or_default();
    let grade = grade(&v["note"]);
    if grade.is_none() && comment.is_empty() && hit.is_empty() && missing.is_empty() && wrong.is_empty() {
        return None;
    }
    Some(Verdict { hit, missing, wrong, comment, grade: grade.unwrap_or(3) })
}

fn grade(v: &Value) -> Option<u8> {
    let n = v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())?;
    // Auch „2,5“ ist eine Antwort; gerundet wird zur strengeren Note.
    (1.0..5.0).contains(&n).then_some(n as u8)
}

/// Text oder Zahl ohne Rand, sonst `None`.
fn text(v: &Value) -> Option<String> {
    let s = match v {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    (!s.is_empty()).then_some(s)
}

/// Liste von Texten; ein einzelner Text zählt als Liste mit einem Eintrag.
fn texts(v: &Value) -> Vec<String> {
    match v {
        Value::Array(list) => list.iter().filter_map(text).collect(),
        v => text(v).into_iter().collect(),
    }
}

/// Vorder- und Rückseite einer neuen Karte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteCard {
    pub front: String,
    pub back: String,
}

/// „＋ Karte“ in den Problemzonen: eine Karte zur schwierigsten Kernidee der Notiz.
pub fn note_card_prompt(title: &str, content: &str) -> Prompt {
    let content = content.char_indices().nth(NOTE_CHARS).map_or(content, |(i, _)| &content[..i]);
    Prompt {
        system: CARD_AUTHOR,
        prompt: format!(
            "Erstelle aus dieser Notiz GENAU EINE Karteikarte zur schwierigsten Kernidee. \
             Antworte NUR als JSON {{\"front\":\"…\",\"back\":\"…\"}}.\n\n{title}\n\n{content}"
        ),
    }
}

/// Die Karte aus der KI-Antwort; ohne KI (`None`) oder bei unbrauchbarer Antwort eine Abruf-Karte zur Seite.
pub fn note_card(title: &str, raw: Option<&str>) -> NoteCard {
    let parsed = raw.and_then(json_object).and_then(|v| Some(NoteCard { front: text(&v["front"])?, back: text(&v["back"])? }));
    parsed.unwrap_or_else(|| NoteCard {
        front: format!("Erkläre die Kernaussagen von „{title}“ aus dem Gedächtnis."),
        back: "Selbst prüfen: Seite öffnen und mit der eigenen Erklärung vergleichen.".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rubrik_lesen() {
        let v = feynman_verdict(
            r#"Klar: {"getroffen":["Kern"," "],"fehlend":"Rand","falsch":null,"note":"2","kommentar":"Es gilt $\frac{1}{2}$."}"#,
        )
        .unwrap();
        assert_eq!((v.hit.as_slice(), v.missing.as_slice(), v.wrong.len()), (&["Kern".to_owned()][..], &["Rand".to_owned()][..], 0));
        assert_eq!((v.grade, v.comment.as_str()), (2, r"Es gilt $\frac{1}{2}$."));
        assert!(v.suggestion().starts_with("KI-Vorschlag: „Schwer“ — bestätige"));
    }

    #[test]
    fn note_und_unbrauchbares() {
        let grade = |note: &str| feynman_verdict(&format!(r#"{{"kommentar":"x","note":{note}}}"#)).unwrap().grade;
        assert_eq!(["1", "4", "4.0", "2.5", "0", "5", "9", "null", "\"gut\""].map(grade), [1, 4, 4, 2, 3, 3, 3, 3, 3]);
        assert_eq!(feynman_verdict("Das war gut!"), None);
        assert_eq!(feynman_verdict("{}"), None);
    }

    #[test]
    fn prompts() {
        let p = feynman_prompt("F", "A", " weil \n");
        assert!(p.prompt.starts_with("Karteikarte:\nFrage: F\nMusterantwort: A\n\nErklärung des Lernenden:\nweil\n\nBewerte"));
        assert!(p.prompt.ends_with("\"kommentar\":\"1–2 Sätze\"}\nnote: 1=Nochmal, 2=Schwer, 3=Gut, 4=Einfach."));
        let long = "ä".repeat(NOTE_CHARS + 5);
        assert_eq!(note_card_prompt("T", &long).prompt.matches('ä').count(), NOTE_CHARS);
    }

    #[test]
    fn karte_aus_notiz() {
        assert_eq!(note_card("T", Some(r#"{"front":"a","back":"b"}"#)), NoteCard { front: "a".into(), back: "b".into() });
        for raw in [None, Some("nein"), Some(r#"{"front":"a","back":" "}"#)] {
            assert_eq!(note_card("Titel", raw).front, "Erkläre die Kernaussagen von „Titel“ aus dem Gedächtnis.");
        }
    }
}

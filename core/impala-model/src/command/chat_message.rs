//! Nachrichten des KI-Assistenten, wie sie im Chat gespeichert und synchronisiert werden
//! (`onEvent` und `sendMessage` in `web/ai.js`). `mid` kennzeichnet die Nachricht im Chat.

use serde_json::{Value, json};

/// Denkschritt des Modells (eingeklappt).
pub fn thought(mid: &str, reasoning: &str) -> Value {
    json!({ "mid": mid, "role": "thought", "reasoning": reasoning, "reasoningExpanded": false })
}

/// Antwort des Modells; `model` leer: ohne Modellangabe.
pub fn assistant(mid: &str, content: &str, model: &str) -> Value {
    let mut m =
        json!({ "mid": mid, "role": "assistant", "content": content, "reasoning": null, "reasoningExpanded": false });
    if !model.is_empty() {
        m["model"] = Value::from(model);
    }
    m
}

/// Werkzeug-Aufruf mit Kurzbeschreibung.
pub fn tool(mid: &str, name: &str, detail: &str, error: bool) -> Value {
    json!({ "mid": mid, "role": "tool", "name": name, "detail": detail, "error": error })
}

/// Änderungs-Karte mit Rückgängig-Satz.
pub fn edit(mid: &str, summary: &str, undo: &Value) -> Value {
    json!({ "mid": mid, "role": "edit", "summary": summary, "undo": undo, "undone": false })
}

/// Rückfrage an den Nutzer (noch unbeantwortet).
pub fn question(mid: &str, question: &str, options: &[String]) -> Value {
    json!({ "mid": mid, "role": "question", "question": question, "options": options, "answered": false })
}

/// Angehängte Datei einer Nutzernachricht (Name und Textinhalt).
pub struct Attachment<'a> {
    pub name: &'a str,
    pub content: &'a str,
}

/// Nachricht des Nutzers, optional mit Bild (dataURL), Text- und PDF-Datei.
pub fn user(
    mid: &str,
    content: &str,
    image: Option<&str>,
    text_file: Option<Attachment>,
    pdf_file: Option<Attachment>,
) -> Value {
    let mut m = json!({ "mid": mid, "role": "user", "content": content });
    if let Some(img) = image {
        m["image"] = Value::from(img);
    }
    for (key, file) in [("textFile", text_file), ("pdfFile", pdf_file)] {
        if let Some(f) = file {
            m[key] = json!({ "name": f.name, "content": f.content });
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genauer_text() {
        let undo = json!({ "ops": [] });
        assert_eq!(
            thought("m", "r").to_string(),
            r#"{"mid":"m","role":"thought","reasoning":"r","reasoningExpanded":false}"#
        );
        assert_eq!(
            assistant("m", "c", "gpt").to_string(),
            r#"{"mid":"m","role":"assistant","content":"c","reasoning":null,"reasoningExpanded":false,"model":"gpt"}"#
        );
        assert_eq!(
            tool("m", "search", "d", true).to_string(),
            r#"{"mid":"m","role":"tool","name":"search","detail":"d","error":true}"#
        );
        assert_eq!(
            edit("m", "s", &undo).to_string(),
            r#"{"mid":"m","role":"edit","summary":"s","undo":{"ops":[]},"undone":false}"#
        );
        assert_eq!(
            question("m", "q", &["Ja".into()]).to_string(),
            r#"{"mid":"m","role":"question","question":"q","options":["Ja"],"answered":false}"#
        );
        let file = Attachment { name: "a.txt", content: "x" };
        assert_eq!(
            user("m", "c", Some("data:"), Some(file), None).to_string(),
            r#"{"mid":"m","role":"user","content":"c","image":"data:","textFile":{"name":"a.txt","content":"x"}}"#
        );
    }
}

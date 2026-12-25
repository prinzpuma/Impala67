//! JSON aus KI-Antworten: Modelle schreiben Text drumherum und Formeln mit einfachem Backslash
//! (`"\frac{1}{2}"`). Der reguläre Parser scheitert daran oder macht aus `\theta` still einen Tabulator
//! mit „heta“.

use serde_json::Value;

/// Erstes JSON-Objekt einer KI-Antwort; `None`, wenn keins lesbar ist.
pub fn json_object(raw: &str) -> Option<Value> {
    // Erst von der ersten bis zur letzten Klammer, dann ab jeder öffnenden bis zu ihrer schließenden.
    if let (Some(start), Some(end)) = (raw.find('{'), raw.rfind('}'))
        && start < end
        && let Some(v) = parse(&raw[start..=end])
    {
        return Some(v);
    }
    let mut from = 0;
    // Begrenzt, damit eine abgeschnittene Antwort voller Klammern nicht quadratisch durchsucht wird.
    for _ in 0..50 {
        let start = from + raw[from..].find('{')?;
        match balanced(&raw[start..]) {
            Some(part) => {
                if let Some(v) = parse(part) {
                    return Some(v);
                }
                from = start + part.len();
            }
            None => from = start + 1,
        }
    }
    None
}

fn parse(text: &str) -> Option<Value> {
    serde_json::from_str::<Value>(&repair(text)).ok().filter(Value::is_object)
}

/// Vom Anfang bis zur Klammer, die die erste schließt; Klammern in Zeichenketten zählen nicht.
fn balanced(text: &str) -> Option<&str> {
    let (mut depth, mut in_string, mut escaped) = (0usize, false, false);
    for (i, b) in text.bytes().enumerate() {
        match b {
            _ if escaped => escaped = false,
            b'\\' if in_string => escaped = true,
            b'"' => in_string = !in_string,
            b'{' if !in_string => depth += 1,
            b'}' if !in_string => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[..=i]);
                }
            }
            _ => {}
        }
    }
    None
}

/// LaTeX-Befehle, die wie ein gültiges `\n`, `\r` oder `\t` anfangen.
const LATEX: &[&str] = &[
    "nabla", "natural", "ne", "nearrow", "neg", "neq", "newline", "nexists", "ngeq", "ni", "nleq", "nmid", "not",
    "notin", "nparallel", "nsim", "nsubseteq", "nu", "nwarrow", "rangle", "rceil", "rfloor", "rho", "right",
    "rightarrow", "rightharpoonup", "rightleftharpoons", "rm", "tag", "tan", "tanh", "tau", "tbinom", "text", "textbf",
    "textit", "textrm", "textsf", "texttt", "tfrac", "therefore", "theta", "thicksim", "tilde", "times", "to", "top",
    "triangle", "triangleleft", "triangleright",
];

/// Verdoppelt Backslashes, die LaTeX meinen, und schreibt rohe Umbrüche in Zeichenketten als `\n`.
fn repair(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut chars = text.char_indices().peekable();
    let mut in_string = false;
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => {
                in_string = !in_string;
                out.push(c);
            }
            '\n' if in_string => out.push_str("\\n"),
            '\r' if in_string => out.push_str("\\r"),
            '\t' if in_string => out.push_str("\\t"),
            '\\' if in_string => {
                let rest = &text[i + 1..];
                out.push('\\');
                if is_escape(rest) {
                    // Das Zeichen gehört zum Escape: ein `\"` beendet die Zeichenkette nicht.
                    if let Some((_, next)) = chars.next() {
                        out.push(next);
                    }
                } else {
                    out.push('\\');
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// Ob nach einem Backslash ein echtes JSON-Escape steht (sonst ist es LaTeX).
fn is_escape(rest: &str) -> bool {
    let word = &rest[..rest.bytes().take_while(u8::is_ascii_alphabetic).count()];
    match rest.as_bytes().first() {
        Some(b'"' | b'\\' | b'/') => true,
        Some(b'u') => rest.as_bytes().get(1..5).is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit)),
        // Rücktaste und Seitenvorschub schreibt kein Modell, `\beta` und `\frac` schon.
        Some(b'b' | b'f') => word.len() == 1,
        Some(b'n' | b'r' | b't') => !LATEX.contains(&word),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn text_drumherum() {
        let want = json!({"a": 1});
        for raw in ["{\"a\":1}", "Hier:\n```json\n{\"a\":1}\n```\nFertig.", "{\"a\":1} – siehe auch {x}", "Menge {1,2}: {\"a\":1}"] {
            assert_eq!(json_object(raw), Some(want.clone()), "{raw}");
        }
        for raw in ["", "nein", "{", "}{", "{\"a\":", "[1,2]", "{{{{"] {
            assert_eq!(json_object(raw), None, "{raw}");
        }
        assert_eq!(json_object(r#"x {"a":"}{"} y {z}"#), Some(json!({"a": "}{"})));
    }

    #[test]
    fn formeln_mit_einfachem_backslash() {
        let get = |raw: &str| json_object(raw).unwrap()["a"].as_str().unwrap().to_owned();
        assert_eq!(get(r#"{"a":"$\frac{1}{2}\cdot\beta \theta \nabla \alpha$"}"#), r"$\frac{1}{2}\cdot\beta \theta \nabla \alpha$");
        assert_eq!(get(r#"{"a":"$\\frac{\\pi}{2}$"}"#), r"$\frac{\pi}{2}$");
        // Echte Escapes bleiben Escapes.
        assert_eq!(get(r#"{"a":"eins\nzwei\n\tdrei \"vier\" \u00e4 \/"}"#), "eins\nzwei\n\tdrei \"vier\" ä /");
        assert_eq!(get(r#"{"a":"\nDann\toben"}"#), "\nDann\toben");
        assert_eq!(get("{\"a\":\"eins\nzwei\"}"), "eins\nzwei");
        assert_eq!(get(r#"{"a":"\\"}"#), "\\");
        assert_eq!(get(r#"{"a":"\unit{m} \ä"}"#), r"\unit{m} \ä");
    }
}

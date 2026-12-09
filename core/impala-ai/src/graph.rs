//! Wissensgraph der Karteikarten (graph.js, Android `GraphAnalysis`): stabile IDs, Einordnung der Stapel in
//! Fach und Thema (KI-Anfrage, Auswertung, Ersatzregeln ohne KI) und die Synthese-Frage zwischen zwei
//! Unterthemen. Der gespeicherte Graph (`settings.knowledgeGraph`) bleibt in allen Versionen gleich.

use serde_json::Value;

use crate::feynman::json_in;

/// FNV-1a über UTF-16-Einheiten, Basis 36 (`hash` in graph.js): gleiche IDs auf allen Geräten.
pub fn graph_hash(text: &str) -> String {
    let mut h: u32 = 2_166_136_261;
    for unit in text.encode_utf16() {
        h ^= u32::from(unit);
        h = h.wrapping_mul(16_777_619);
    }
    to_base36(h)
}

fn to_base36(mut n: u32) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    loop {
        out.push(DIGITS[(n % 36) as usize]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// ID eines Fachs (`sub:…`).
pub fn subject_id(name: &str) -> String {
    format!("sub:{}", graph_hash(&name.to_lowercase()))
}

/// ID eines Themas in einem Fach (`topic:…`).
pub fn topic_id(subject: &str, name: &str) -> String {
    format!("topic:{}", graph_hash(&format!("{}|{}", subject.to_lowercase(), name.to_lowercase())))
}

/// Fach und Thema eines Stapels.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DeckTaxonomy {
    pub deck: String,
    pub subject: String,
    pub topic: String,
}

/// Kurzformen und englische Namen von Fächern auf den deutschen Standardnamen.
pub fn normalize_subject(value: &str) -> String {
    let raw = value.trim();
    match raw.to_lowercase().as_str() {
        "mathe" | "math" | "mathematics" => "Mathematik",
        "bio" => "Biologie",
        "geschichte" | "history" => "Geschichte",
        "info" | "computer_science" => "Informatik",
        _ => raw,
    }
    .to_owned()
}

/// Kurzformen von Themen; ein Thema gleich dem Fach heißt „Grundlagen“.
pub fn normalize_topic(value: &str, subject: &str) -> String {
    let raw = value.trim();
    let alias = match raw.to_lowercase().as_str() {
        "geo" | "geometry" | "geometrie" => "Geometrie",
        "stoch"
        | "stochastik"
        | "statistik"
        | "probability"
        | "wahrscheinlichkeitsrechnung"
        | "wahrscheinlichkeitstheorie" => "Stochastik",
        "analysis" | "calculus" => "Analysis",
        "mathe" | "mathematik" => "Grundlagen",
        _ if raw == subject => "Grundlagen",
        _ => raw,
    };
    alias.to_owned()
}

/// `needle` als eigenes Wort (wie `\bgeo\b`: Nachbarn keine ASCII-Wortzeichen).
fn has_word(text: &str, needle: &str) -> bool {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    text.match_indices(needle)
        .any(|(i, _)| !word(text[..i].chars().next_back()) && !word(text[i + needle.len()..].chars().next()))
}

/// Einordnung ohne KI aus dem Stapelnamen (`Fach::…::Thema`) und Stichwörtern.
pub fn fallback_taxonomy(deck: &str) -> DeckTaxonomy {
    const RULES: &[(&[&str], &str)] = &[
        (
            &[
                "mathe",
                "analysis",
                "algebra",
                "geometr",
                "stochast",
                "statistik",
                "wahrscheinlich",
                "trigonom",
                "integral",
                "differential",
            ],
            "Mathematik",
        ),
        (&["biolog", "zell", "genetik", "ökolog", "evolution", "anatom"], "Biologie"),
        (&["physik", "mechanik", "elektr", "optik", "thermodynam"], "Physik"),
        (&["chemie", "organik", "anorganik", "reaktion", "atom"], "Chemie"),
        (&["geschicht", "antike", "mittelalter", "neuzeit", "krieg"], "Geschichte"),
        (&["informatik", "programm", "algorithm", "datenbank", "netzwerk"], "Informatik"),
        (&["deutsch", "literatur", "grammatik", "sprache"], "Deutsch"),
        (&["englisch", "english"], "Englisch"),
    ];
    let value = deck.to_lowercase();
    let leaf = deck.rsplit("::").next().unwrap_or("").trim();
    let leaf = if leaf.is_empty() { "Grundlagen" } else { leaf };
    let matched = RULES
        .iter()
        .find(|(words, subject)| {
            words.iter().any(|w| value.contains(w)) || (*subject == "Mathematik" && has_word(&value, "geo"))
        })
        .map(|(_, subject)| *subject);
    let first = deck.split("::").next().unwrap_or("").trim();
    let subject = normalize_subject(matched.unwrap_or(if first.is_empty() { "Allgemeines Wissen" } else { first }));
    let topic = normalize_topic(leaf, &subject);
    DeckTaxonomy { deck: deck.to_owned(), topic: if topic.is_empty() { "Grundlagen".into() } else { topic }, subject }
}

/// System-Prompt der Einordnung.
pub const TAXONOMY_SYSTEM: &str = "Du bist ein präziser Lern-Bibliothekar. Verwende kurze deutsche Standardbezeichnungen und antworte nur mit gültigem JSON.";

/// Stapel in Reihenfolge des ersten Auftretens, je mit den ersten drei Vorderseiten (Leerraum
/// zusammengezogen, höchstens 140 Zeichen). `cards`: `(Stapel, Vorderseite)`.
fn deck_samples(cards: &[(String, String)]) -> Vec<(&str, Vec<String>)> {
    let mut out: Vec<(&str, Vec<String>)> = Vec::new();
    for (deck, front) in cards {
        let i = match out.iter().position(|(d, _)| d == deck) {
            Some(i) => i,
            None => {
                out.push((deck, Vec::new()));
                out.len() - 1
            }
        };
        if out[i].1.len() < 3 {
            out[i].1.push(collapse_ws(front).chars().take(140).collect());
        }
    }
    out
}

/// Leerraum zu einem Leerzeichen zusammenziehen (`replace(/\s+/g, " ")`, ohne Trimmen).
fn collapse_ws(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            if !space {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(c);
            space = false;
        }
    }
    out
}

/// Anfrage an die KI (mit [`TAXONOMY_SYSTEM`]): Stapel in Fach und Thema einordnen.
pub fn taxonomy_prompt(cards: &[(String, String)]) -> String {
    let input: Vec<String> = deck_samples(cards)
        .iter()
        .enumerate()
        .map(|(i, (deck, fronts))| {
            let lines: Vec<String> = fronts.iter().map(|f| format!("- {f}")).collect();
            format!("D{i} [{deck}]:\n{}", lines.join("\n"))
        })
        .collect();
    format!(
        "Ordne die folgenden Karteikarten-Stapel in eine allgemeine, fachlich sinnvolle Wissenshierarchie ein. \
         Das Fach ist breit und standardisiert (z. B. Mathematik, Biologie, Geschichte). Das Thema ist ein Teilgebiet \
         (z. B. Analysis, Geometrie, Stochastik). Stapelnamen sind nur Hinweise: nicht jeden Stapel zu einem eigenen Fach machen, \
         Abkürzungen normalisieren und verwandte Stapel zusammenführen.\n\n{}\
         \n\nAntworte nur als JSON: {{\"decks\":[{{\"index\":0,\"subject\":\"Mathematik\",\"topic\":\"Analysis\"}}]}}",
        input.join("\n\n")
    )
}

/// Einordnung aller Stapel aus der KI-Antwort `raw` (leer = keine Antwort); was fehlt oder kaputt ist,
/// ordnen die Ersatzregeln ([`fallback_taxonomy`]) ein. Reihenfolge wie in [`taxonomy_prompt`].
pub fn parse_taxonomy(raw: &str, cards: &[(String, String)]) -> Vec<DeckTaxonomy> {
    let decks: Vec<&str> = deck_samples(cards).into_iter().map(|(d, _)| d).collect();
    let mut mapped: Vec<Option<DeckTaxonomy>> = vec![None; decks.len()];
    let j = json_in(raw);
    for item in j.get("decks").and_then(Value::as_array).into_iter().flatten() {
        let index = match item.get("index") {
            Some(Value::Number(n)) => n.as_f64(),
            Some(Value::String(s)) => s.trim().parse().ok(),
            _ => None,
        };
        let Some(i) = index.filter(|n| n.fract() == 0.0 && *n >= 0.0).map(|n| n as usize) else { continue };
        let Some(deck) = decks.get(i) else { continue };
        let field = |key: &str, max: usize| -> String {
            let s = match item.get(key) {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Null) | None => String::new(),
                Some(other) => other.to_string(),
            };
            s.trim().chars().take(max).collect()
        };
        let subject = normalize_subject(&field("subject", 50));
        let topic = normalize_topic(&field("topic", 60), &subject);
        if !subject.is_empty() && !topic.is_empty() {
            mapped[i] = Some(DeckTaxonomy { deck: (*deck).to_owned(), subject, topic });
        }
    }
    decks.iter().zip(mapped).map(|(deck, m)| m.unwrap_or_else(|| fallback_taxonomy(deck))).collect()
}

/// System-Prompt der Synthese-Frage.
pub const SYNTHESIS_SYSTEM: &str = "Du bist ein präziser Lerncoach.";

/// Anfrage für eine Transferfrage zwischen zwei Unterthemen (mit [`SYNTHESIS_SYSTEM`]).
pub fn synthesis_prompt(a: &str, b: &str) -> String {
    format!(
        "Formuliere eine anspruchsvolle Abruf- und Transferfrage zwischen „{a}“ und „{b}“ samt knapper Musterantwort. \
         Antworte nur als JSON {{\"frage\":\"...\",\"antwort\":\"...\"}}."
    )
}

/// Frage und Antwort aus der KI-Antwort; `None`, wenn kein JSON darin steht.
pub fn parse_synthesis(raw: &str) -> Option<(String, String)> {
    let j = json_in(raw);
    if !j.is_object() {
        return None;
    }
    let text = |key: &str| j.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    Some((text("frage"), text("antwort")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cards(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(d, f)| ((*d).to_owned(), (*f).to_owned())).collect()
    }

    #[test]
    fn hash_wie_graph_js() {
        // Werte aus graph.js `hash` (FNV-1a, >>> 0, toString(36)).
        assert_eq!(graph_hash(""), "ztntfp");
        assert_eq!(graph_hash("a"), "1r9wi7g");
        assert_eq!(graph_hash("mathematik|ä😀"), "1g2pua9");
        assert_eq!(subject_id("Mathematik"), format!("sub:{}", graph_hash("mathematik")));
        assert_eq!(topic_id("Mathe", "Analysis"), format!("topic:{}", graph_hash("mathe|analysis")));
    }

    #[test]
    fn ersatzregeln() {
        let t = fallback_taxonomy("Schule::Geo");
        assert_eq!((t.subject.as_str(), t.topic.as_str()), ("Mathematik", "Geometrie"));
        let t = fallback_taxonomy("Geographie");
        assert_eq!(t.subject, "Geographie", "„geo“ zählt nur als eigenes Wort");
        let t = fallback_taxonomy("Zellbiologie");
        assert_eq!((t.subject.as_str(), t.topic.as_str()), ("Biologie", "Zellbiologie"));
        let t = fallback_taxonomy("Latein::Vokabeln");
        assert_eq!((t.subject.as_str(), t.topic.as_str()), ("Latein", "Vokabeln"));
        let t = fallback_taxonomy("Mathe");
        assert_eq!((t.subject.as_str(), t.topic.as_str()), ("Mathematik", "Grundlagen"));
        let t = fallback_taxonomy("::");
        assert_eq!((t.subject.as_str(), t.topic.as_str()), ("Allgemeines Wissen", "Grundlagen"));
    }

    #[test]
    fn anfrage_und_auswertung() {
        let c = cards(&[
            ("Bio", "Was  ist\neine Zelle?"),
            ("Mathe::Ana", "f'(x)?"),
            ("Bio", "b"),
            ("Bio", "c"),
            ("Bio", "d"),
        ]);
        let p = taxonomy_prompt(&c);
        assert!(p.contains(
            "\n\nD0 [Bio]:\n- Was ist eine Zelle?\n- b\n- c\n\nD1 [Mathe::Ana]:\n- f'(x)?\n\nAntworte nur als JSON"
        ));
        let raw = r#"Gern: {"decks":[{"index":1,"subject":"math","topic":"calculus"},{"index":"0","subject":"Biologie","topic":"Biologie"},{"index":7,"subject":"X","topic":"Y"}]}"#;
        let t = parse_taxonomy(raw, &c);
        assert_eq!(t.len(), 2);
        assert_eq!((t[0].deck.as_str(), t[0].subject.as_str(), t[0].topic.as_str()), ("Bio", "Biologie", "Grundlagen"));
        assert_eq!((t[1].subject.as_str(), t[1].topic.as_str()), ("Mathematik", "Analysis"));
        let t = parse_taxonomy("", &c);
        assert_eq!(t[0], fallback_taxonomy("Bio"));
    }

    #[test]
    fn synthese() {
        assert!(synthesis_prompt("A", "B").contains("zwischen „A“ und „B“ samt"));
        assert_eq!(parse_synthesis(r#"{"frage":"F","antwort":"A"}"#), Some(("F".into(), "A".into())));
        assert_eq!(parse_synthesis("nichts"), None);
    }
}

//! Wissensgraph der Karteikarten (`impala_ai::graph`): IDs, Einordnung der Stapel und Synthese-Frage.
//! Die Anfragen schickt die App über ihren KI-Weg.

use crate::feynman::AiRequest;

/// Eine Karte für die Einordnung: Stapel und Vorderseite.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GraphDeckCard {
    pub deck: String,
    pub front: String,
}

/// Fach und Thema eines Stapels.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GraphTaxonomy {
    pub deck: String,
    pub subject: String,
    pub topic: String,
}

/// Transferfrage zwischen zwei Unterthemen.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GraphSynthesis {
    pub question: String,
    pub answer: String,
}

fn pairs(cards: Vec<GraphDeckCard>) -> Vec<(String, String)> {
    cards.into_iter().map(|c| (c.deck, c.front)).collect()
}

fn taxonomy(t: impala_ai::graph::DeckTaxonomy) -> GraphTaxonomy {
    GraphTaxonomy { deck: t.deck, subject: t.subject, topic: t.topic }
}

/// FNV-1a-Kennung wie `hash` in graph.js (IDs von Unterthemen, Lücken und Verbindungen).
#[uniffi::export]
pub fn graph_hash(text: String) -> String {
    impala_ai::graph::graph_hash(&text)
}

/// ID eines Fachs (`sub:…`).
#[uniffi::export]
pub fn graph_subject_id(name: String) -> String {
    impala_ai::graph::subject_id(&name)
}

/// ID eines Themas (`topic:…`).
#[uniffi::export]
pub fn graph_topic_id(subject: String, name: String) -> String {
    impala_ai::graph::topic_id(&subject, &name)
}

/// Anfrage: Stapel in Fach und Thema einordnen.
#[uniffi::export]
pub fn graph_taxonomy_request(cards: Vec<GraphDeckCard>) -> AiRequest {
    AiRequest {
        prompt: impala_ai::graph::taxonomy_prompt(&pairs(cards)),
        system: impala_ai::graph::TAXONOMY_SYSTEM.to_owned(),
    }
}

/// Einordnung aller Stapel aus der KI-Antwort `raw` (leer = ohne KI, nur Ersatzregeln).
#[uniffi::export]
pub fn graph_taxonomy(raw: String, cards: Vec<GraphDeckCard>) -> Vec<GraphTaxonomy> {
    impala_ai::graph::parse_taxonomy(&raw, &pairs(cards)).into_iter().map(taxonomy).collect()
}

/// Einordnung eines Stapels ohne KI.
#[uniffi::export]
pub fn graph_fallback_taxonomy(deck: String) -> GraphTaxonomy {
    taxonomy(impala_ai::graph::fallback_taxonomy(&deck))
}

/// Anfrage: Transferfrage zwischen den Unterthemen `a` und `b`.
#[uniffi::export]
pub fn graph_synthesis_request(a: String, b: String) -> AiRequest {
    AiRequest {
        prompt: impala_ai::graph::synthesis_prompt(&a, &b),
        system: impala_ai::graph::SYNTHESIS_SYSTEM.to_owned(),
    }
}

/// Frage und Antwort aus der KI-Antwort; `None` ohne JSON.
#[uniffi::export]
pub fn graph_synthesis(raw: String) -> Option<GraphSynthesis> {
    impala_ai::graph::parse_synthesis(&raw).map(|(question, answer)| GraphSynthesis { question, answer })
}

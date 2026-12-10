//! UniFFI-Hülle für die Wissenslandkarte (`impala_model::graph`).

use std::collections::HashSet;

use impala_model::graph::{self, DraftSkill, GraphCard, KnowledgeGraph};

use crate::CoreError;

#[derive(Debug, Clone, uniffi::Record)]
pub struct GraphCardInput {
    pub id: String,
    pub deck: String,
    pub front: String,
    pub back: String,
    pub page_id: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct GraphPromptSpec {
    pub prompt: String,
    pub system: String,
    pub decks: Vec<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct GraphTaxonomy {
    pub deck: String,
    pub subject: String,
    pub topic: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct GraphSynthQuestion {
    pub frage: String,
    pub antwort: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct GraphGroupResult {
    pub drafts_json: String,
    pub used_ids: Vec<String>,
}

fn to_cards(cards: Vec<GraphCardInput>) -> Vec<GraphCard> {
    cards
        .into_iter()
        .map(|c| GraphCard { id: c.id, deck: c.deck, front: c.front, back: c.back, page_id: c.page_id })
        .collect()
}

fn invalid(reason: impl Into<String>) -> CoreError {
    CoreError::Invalid { reason: reason.into() }
}

fn parse_old(old_json: Option<String>) -> Option<KnowledgeGraph> {
    old_json.as_deref().and_then(|s| serde_json::from_str::<KnowledgeGraph>(s).ok())
}

#[uniffi::export]
pub fn graph_hash(text: String) -> String {
    graph::graph_hash(&text)
}

#[uniffi::export]
pub fn graph_fingerprint(cards: Vec<GraphCardInput>, include_back: bool) -> String {
    graph::fingerprint(&to_cards(cards), include_back)
}

#[uniffi::export]
pub fn graph_fallback_taxonomy(deck: String) -> GraphTaxonomy {
    let t = graph::fallback_taxonomy(&deck);
    GraphTaxonomy { deck: t.deck, subject: t.subject, topic: t.topic }
}

#[uniffi::export]
pub fn graph_taxonomy_prompt(cards: Vec<GraphCardInput>) -> GraphPromptSpec {
    let p = graph::taxonomy_prompt(&to_cards(cards));
    GraphPromptSpec { prompt: p.prompt, system: p.system, decks: p.decks }
}

#[uniffi::export]
pub fn graph_parse_taxonomy(raw: String, decks: Vec<String>) -> Vec<GraphTaxonomy> {
    graph::parse_taxonomy_response(&raw, &decks)
        .into_iter()
        .map(|t| GraphTaxonomy { deck: t.deck, subject: t.subject, topic: t.topic })
        .collect()
}

#[uniffi::export]
pub fn graph_group_prompt(subject: String, topic: String, cards: Vec<GraphCardInput>) -> GraphPromptSpec {
    let p = graph::group_naming_prompt(&subject, &topic, &to_cards(cards));
    GraphPromptSpec { prompt: p.prompt, system: p.system, decks: p.decks }
}

#[uniffi::export]
pub fn graph_apply_group(
    subject: String,
    topic: String,
    cards: Vec<GraphCardInput>,
    raw_llm: String,
    old_json: Option<String>,
    used_ids: Vec<String>,
) -> Result<GraphGroupResult, CoreError> {
    let cards = to_cards(cards);
    let old = parse_old(old_json);
    let mut used: HashSet<String> = used_ids.into_iter().collect();
    let drafts = graph::apply_group_naming(&subject, &topic, &cards, &raw_llm, old.as_ref(), &mut used)
        .map_err(invalid)?;
    let drafts_json = serde_json::to_string(&drafts).map_err(|e| invalid(e.to_string()))?;
    let mut used_out: Vec<String> = used.into_iter().collect();
    used_out.sort();
    Ok(GraphGroupResult { drafts_json, used_ids: used_out })
}

#[uniffi::export]
pub fn graph_finalize(
    subjects: Vec<String>,
    drafts_json_list: Vec<String>,
    old_json: Option<String>,
    updated: String,
    model: String,
    fingerprint: String,
) -> Result<String, CoreError> {
    let mut drafts: Vec<DraftSkill> = Vec::new();
    for part in drafts_json_list {
        let mut items: Vec<DraftSkill> =
            serde_json::from_str(&part).map_err(|e| invalid(format!("Entwürfe unlesbar: {e}")))?;
        drafts.append(&mut items);
    }
    let old = parse_old(old_json);
    let g = graph::finalize_graph(&subjects, drafts, old.as_ref(), updated, model, fingerprint);
    serde_json::to_string(&g).map_err(|e| invalid(e.to_string()))
}

#[uniffi::export]
pub fn graph_synth_prompt(skill_a: String, skill_b: String) -> GraphPromptSpec {
    let p = graph::synth_prompt(&skill_a, &skill_b);
    GraphPromptSpec { prompt: p.prompt, system: p.system, decks: p.decks }
}

#[uniffi::export]
pub fn graph_parse_synth(raw: String) -> Result<GraphSynthQuestion, CoreError> {
    let q = graph::parse_synth_response(&raw).map_err(invalid)?;
    Ok(GraphSynthQuestion { frage: q.frage, antwort: q.antwort })
}

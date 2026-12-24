//! WASM-Hülle für die Wissenslandkarte (`impala_model::graph`).

use std::collections::HashSet;

use impala_model::graph::{self, ClusterInput, DraftSkill, GraphCard, KnowledgeGraph};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

use crate::js::{from_js, to_js};

fn parse_cards(v: JsValue) -> Result<Vec<GraphCard>, JsError> {
    let val = from_js(&v).map_err(|e| JsError::new(&e))?;
    serde_json::from_value(val).map_err(|e| JsError::new(&format!("Karten unlesbar: {e}")))
}

fn parse_old(v: JsValue) -> Option<KnowledgeGraph> {
    if v.is_null() || v.is_undefined() {
        return None;
    }
    let val = from_js(&v).ok()?;
    serde_json::from_value(val).ok()
}

fn to_js_val<T: serde::Serialize>(v: &T) -> Result<JsValue, JsError> {
    let val = serde_json::to_value(v).map_err(|e| JsError::new(&format!("Serialisierung: {e}")))?;
    Ok(to_js(&val))
}

#[wasm_bindgen(js_name = graphHash)]
pub fn graph_hash(text: &str) -> String {
    graph::graph_hash(text)
}

#[wasm_bindgen(js_name = graphFingerprint)]
pub fn graph_fingerprint(cards: JsValue, include_back: bool) -> Result<String, JsError> {
    let cards = parse_cards(cards)?;
    Ok(graph::fingerprint(&cards, include_back))
}

#[wasm_bindgen(js_name = graphFallbackTaxonomy)]
pub fn graph_fallback_taxonomy(deck: &str) -> Result<JsValue, JsError> {
    to_js_val(&graph::fallback_taxonomy(deck))
}

#[wasm_bindgen(js_name = graphTaxonomyPrompt)]
pub fn graph_taxonomy_prompt(cards: JsValue) -> Result<JsValue, JsError> {
    let cards = parse_cards(cards)?;
    to_js_val(&graph::taxonomy_prompt(&cards))
}

#[wasm_bindgen(js_name = graphParseTaxonomy)]
pub fn graph_parse_taxonomy(raw: &str, decks: Vec<String>) -> Result<JsValue, JsError> {
    to_js_val(&graph::parse_taxonomy_response(raw, &decks))
}

#[wasm_bindgen(js_name = graphSynthPrompt)]
pub fn graph_synth_prompt(skill_a: &str, skill_b: &str) -> Result<JsValue, JsError> {
    to_js_val(&graph::synth_prompt(skill_a, skill_b))
}

#[wasm_bindgen(js_name = graphParseSynth)]
pub fn graph_parse_synth(raw: &str) -> Result<JsValue, JsError> {
    let q = graph::parse_synth_response(raw).map_err(|e| JsError::new(&e))?;
    to_js_val(&q)
}

#[wasm_bindgen(js_name = graphPlanClusters)]
pub fn graph_plan_clusters(
    subject: &str,
    topic: &str,
    clusters: JsValue,
    cards: JsValue,
    old: JsValue,
    used: Vec<String>,
) -> Result<JsValue, JsError> {
    let clusters: Vec<ClusterInput> = serde_json::from_value(from_js(&clusters).map_err(|e| JsError::new(&e))?)
        .map_err(|e| JsError::new(&format!("Cluster unlesbar: {e}")))?;
    let cards = parse_cards(cards)?;
    let old = parse_old(old);
    let mut used_set: HashSet<String> = used.into_iter().collect();
    let plan = graph::plan_cluster_naming(subject, topic, &clusters, &cards, old.as_ref(), &mut used_set);
    let mut used_out: Vec<String> = used_set.into_iter().collect();
    used_out.sort();
    to_js_val(&json!({
        "prompt": plan.prompt,
        "matchedIds": plan.matched_ids,
        "used": used_out,
    }))
}

#[wasm_bindgen(js_name = graphApplyClusters)]
pub fn graph_apply_clusters(
    subject: &str,
    topic: &str,
    clusters: JsValue,
    matched_ids: JsValue,
    cards: JsValue,
    raw_llm: Option<String>,
    old: JsValue,
) -> Result<JsValue, JsError> {
    let clusters: Vec<ClusterInput> = serde_json::from_value(from_js(&clusters).map_err(|e| JsError::new(&e))?)
        .map_err(|e| JsError::new(&format!("Cluster unlesbar: {e}")))?;
    let matched: Vec<Option<String>> = serde_json::from_value(from_js(&matched_ids).map_err(|e| JsError::new(&e))?)
        .map_err(|e| JsError::new(&format!("matchedIds unlesbar: {e}")))?;
    let cards = parse_cards(cards)?;
    let old = parse_old(old);
    let drafts =
        graph::apply_cluster_naming(subject, topic, &clusters, &matched, &cards, raw_llm.as_deref(), old.as_ref())
            .map_err(|e| JsError::new(&e))?;
    to_js_val(&drafts)
}

#[wasm_bindgen(js_name = graphFinalize)]
pub fn graph_finalize(
    subjects: Vec<String>,
    drafts: JsValue,
    old: JsValue,
    updated: String,
    model: String,
    fingerprint: String,
) -> Result<JsValue, JsError> {
    let val: Value = from_js(&drafts).map_err(|e| JsError::new(&e))?;
    let drafts: Vec<DraftSkill> =
        serde_json::from_value(val).map_err(|e| JsError::new(&format!("Entwürfe unlesbar: {e}")))?;
    let old = parse_old(old);
    let g = graph::finalize_graph(&subjects, drafts, old.as_ref(), updated, model, fingerprint);
    to_js_val(&g)
}

/// Unterthema umbenennen bzw. verschieben: der geänderte Graph oder `undefined`, wenn es fehlt.
#[wasm_bindgen(js_name = graphSaveSkill)]
pub fn graph_save_skill(graph: &JsValue, id: &str, title: &str, topic_id: &str, now: &str) -> Result<JsValue, JsError> {
    edited(graph, |g| impala_karte::edit::save_skill(g, id, title, topic_id, now))
}

/// Zwei Unterthemen verbinden: der geänderte Graph oder `undefined`, wenn das nicht geht.
#[wasm_bindgen(js_name = graphLink)]
pub fn graph_link(graph: &JsValue, from: &str, to: &str, prereq: bool, now: &str) -> Result<JsValue, JsError> {
    edited(graph, |g| impala_karte::edit::link(g, from, to, prereq, now))
}

fn edited(graph: &JsValue, change: impl FnOnce(&mut serde_json::Value) -> bool) -> Result<JsValue, JsError> {
    let mut g = crate::js::from_js(graph).map_err(|e| JsError::new(&e))?;
    Ok(if change(&mut g) { crate::js::to_js(&g) } else { JsValue::UNDEFINED })
}

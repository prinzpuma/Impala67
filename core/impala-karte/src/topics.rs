//! Themenkarte: Fach → Thema → Unterthema aus `settings.knowledgeGraph`, mit Lernstand aus den Karten.

use std::collections::{HashMap, HashSet};

use impala_model::graph::{GraphCard, GraphSkill, KnowledgeGraph, fingerprint};
use impala_model::{Card, State};
use impala_srs::{Plan, Timestamp};

use crate::layout::{Area, Island, Link, arrange};
use crate::text::wrap;
use crate::{Kind, LinkKind, Map, Node};

/// Formatversion des gespeicherten Graphen.
const VERSION: u32 = 5;
/// Kennung der Analyse ohne Embeddings (Android und iPad) in `knowledgeGraph.model`.
pub const NATIVE_MODEL: &str = "android-ai";

/// Lernkarten der Analyse: aktiv und mit Vorderseite.
pub fn graph_cards(state: &State) -> Vec<GraphCard> {
    state
        .active_cards()
        .into_iter()
        .filter(|c| !c.front().trim().is_empty())
        .map(|c| GraphCard {
            id: c.id().to_owned(),
            deck: c.deck_name().to_owned(),
            front: c.front().to_owned(),
            back: c.back().to_owned(),
            page_id: c.get("pageId").and_then(|v| v.as_str().map(str::to_owned)),
        })
        .collect()
}

/// Gespeicherter Graph, falls sein Format passt.
pub fn stored_graph(state: &State) -> Option<KnowledgeGraph> {
    let g: KnowledgeGraph = serde_json::from_value(state.settings.get("knowledgeGraph")?).ok()?;
    (g.v == VERSION).then_some(g)
}

/// Hat sich der Lernstoff seit einer eigenen Analyse der nativen Apps geändert? Analysen der PWA
/// lassen sich hier nicht vergleichen: Ihr Fingerabdruck enthält auch die Rückseiten.
pub fn is_stale_native(state: &State) -> bool {
    stored_graph(state)
        .is_some_and(|g| g.model == NATIVE_MODEL && g.source_fingerprint != fingerprint(&graph_cards(state), false))
}

struct Mastery {
    cards: u32,
    rated: u32,
    due: u32,
    value: f32,
    kind: Kind,
}

fn mastery(cards: &[&Card], gap: bool, plan: &Plan, now: Timestamp) -> Mastery {
    let recall: Vec<(f64, bool)> = cards
        .iter()
        .filter_map(|c| {
            let srs = c.srs_typed()?;
            Some((srs.retrievability_at(plan, now)?, srs.due.millis() <= now.millis()))
        })
        .collect();
    let due = recall.iter().filter(|(_, due)| *due).count();
    let value = if recall.is_empty() { 0.0 } else { recall.iter().map(|(r, _)| r).sum::<f64>() / recall.len() as f64 };
    let kind = if gap {
        Kind::Gap
    } else if recall.is_empty() {
        Kind::Discover
    } else if due > 0 || value < 0.7 {
        Kind::Fragile
    } else if recall.len() >= 3 && value >= 0.85 {
        Kind::Mastered
    } else {
        Kind::Building
    };
    Mastery { cards: cards.len() as u32, rated: recall.len() as u32, due: due as u32, value: value as f32, kind }
}

fn main_deck(cards: &[&Card]) -> Option<String> {
    let mut counts: Vec<(&str, u32)> = Vec::new();
    for c in cards {
        match counts.iter_mut().find(|(d, _)| *d == c.deck_name()) {
            Some((_, n)) => *n += 1,
            None => counts.push((c.deck_name(), 1)),
        }
    }
    // Bei Gleichstand der zuerst genannte Stapel.
    counts.into_iter().reduce(|best, d| if d.1 > best.1 { d } else { best }).map(|(d, _)| d.to_owned())
}

/// Reihenfolge des Wegs durch ein Gebiet: jede Voraussetzung vor dem, was darauf aufbaut, und
/// Zusammenhängendes möglichst direkt nacheinander.
fn trail<'a>(skills: &[&'a GraphSkill]) -> Vec<&'a GraphSkill> {
    let inside: HashSet<&str> = skills.iter().map(|s| s.id.as_str()).collect();
    let mut open: Vec<&GraphSkill> = skills.to_vec();
    let mut place: HashMap<&str, usize> = HashMap::new();
    let mut out = Vec::with_capacity(skills.len());
    while !open.is_empty() {
        // Rang: Position der jüngsten Voraussetzung + 1, ohne Voraussetzung 0; `None` = noch nicht dran.
        let rank = |s: &GraphSkill| {
            s.prereq_ids
                .iter()
                .filter(|p| inside.contains(p.as_str()))
                .try_fold(0, |r, p| Some(r.max(place.get(p.as_str())? + 1)))
        };
        let next = open
            .iter()
            .enumerate()
            .filter_map(|(i, s)| Some((rank(s)?, i)))
            .reduce(|best, x| if x.0 > best.0 { x } else { best })
            // Kreise kann nur ein fremder Stand enthalten: dann einfach der Reihe nach.
            .map_or(0, |(_, i)| i);
        let skill = open.remove(next);
        place.insert(&skill.id, out.len());
        out.push(skill);
    }
    out
}

fn average(values: impl ExactSizeIterator<Item = f32>) -> f32 {
    let n = values.len().max(1) as f32;
    values.sum::<f32>() / n
}

/// Fachfarbe (`--fach-1` … `--fach-8`): bekannte Fächer wie in der Lernzeit, die übrigen die bisher seltenste.
pub(crate) fn color(name: &str, used: &mut [u32; 8]) -> u8 {
    const FIXED: [&str; 6] = ["Mathematik", "Physik", "Elektrotechnik", "Maschinenbau", "Informatik", "Chemie"];
    let known = impala_fach::resolve_subject(name).and_then(|s| FIXED.iter().position(|f| *f == s));
    let slot = known.unwrap_or_else(|| {
        // Freie Farben zuerst von hinten: vorn liegen die festen Studienfächer.
        (0..8).rev().fold(7, |best, i| if used[i] < used[best] { i } else { best })
    });
    used[slot] += 1;
    slot as u8 + 1
}

/// `None`, solange es keine (aktuelle) Analyse gibt oder kein Unterthema sichtbar ist. Der gespeicherte
/// Graph behält archivierte Karten; hier fallen sie und dadurch leere Unterthemen nur aus der Anzeige.
pub fn topic_map(state: &State, now_ms: i64) -> Option<Map> {
    let graph = stored_graph(state)?;
    let now = Timestamp::from_millis(now_ms);
    let plan = state.plan();
    let mut nodes: HashMap<&str, Node> = HashMap::new();
    for s in &graph.skills {
        let cards: Vec<&Card> = s
            .card_ids
            .iter()
            .filter_map(|id| state.cards.get(id))
            .filter(|c| !c.is_trashed() && !state.is_card_archived(c))
            .collect();
        if !s.gap && cards.is_empty() {
            continue;
        }
        let m = mastery(if s.gap { &[] } else { &cards }, s.gap, &plan, now);
        nodes.insert(
            &s.id,
            Node {
                id: s.id.clone(),
                lines: wrap(&s.title),
                title: s.title.clone(),
                description: s.description.clone(),
                x: 0.0,
                y: 0.0,
                r: (11.0 + (m.cards as f32).sqrt() * 1.6).min(22.0),
                kind: m.kind,
                area: 0,
                island: 0,
                value: m.value,
                cards: m.cards,
                rated: m.rated,
                due: m.due,
                deck: main_deck(&cards),
            },
        );
    }
    let shown: Vec<&GraphSkill> = graph.skills.iter().filter(|s| nodes.contains_key(s.id.as_str())).collect();
    let mut used = [0; 8];
    let islands: Vec<Island> = graph
        .subjects
        .iter()
        .map(|subject| {
            let of_subject = shown.iter().filter(|s| s.subject_id == subject.id);
            let areas = graph
                .topics
                .iter()
                .filter(|t| t.subject_id == subject.id)
                .map(|topic| {
                    let skills: Vec<&GraphSkill> = shown.iter().filter(|s| s.topic_id == topic.id).copied().collect();
                    let nodes: Vec<Node> =
                        trail(&skills).iter().filter_map(|s| nodes.get(s.id.as_str()).cloned()).collect();
                    let value = average(nodes.iter().map(|n| n.value));
                    Area { id: topic.id.clone(), name: topic.name.clone(), value, nodes }
                })
                .collect();
            let values: Vec<f32> = of_subject.filter_map(|s| nodes.get(s.id.as_str()).map(|n| n.value)).collect();
            Island {
                id: subject.id.clone(),
                name: subject.name.clone(),
                color: if values.is_empty() { 0 } else { color(&subject.name, &mut used) },
                value: average(values.into_iter()),
                areas,
            }
        })
        .collect();

    let mut links: Vec<Link> = Vec::new();
    let mut seen = HashSet::new();
    for s in &shown {
        for p in &s.prereq_ids {
            links.push(Link { a: p, b: &s.id, kind: LinkKind::Prereq });
            seen.insert((p.as_str(), s.id.as_str()));
        }
    }
    for e in &graph.bridges {
        if !seen.contains(&(&e.a, &e.b)) && !seen.contains(&(&e.b, &e.a)) {
            links.push(Link { a: &e.a, b: &e.b, kind: LinkKind::Bridge });
        }
    }
    let mut map = arrange(islands, &links);
    if map.nodes.is_empty() {
        return None;
    }
    map.next = next_step(&map.nodes);
    Some(map)
}

/// Fälliges zuerst, dann Wackliges, dann Neues; Lücken haben nichts zu lernen.
fn next_step(nodes: &[Node]) -> Option<u32> {
    let score = |n: &Node| {
        let state = match n.kind {
            Kind::Fragile => 40.0,
            Kind::Discover => 15.0,
            _ => 0.0,
        };
        n.due as f32 * 100.0 + state + (1.0 - n.value) * 10.0
    };
    let mut best: Option<(f32, u32)> = None;
    for (i, n) in nodes.iter().enumerate().filter(|(_, n)| matches!(n.kind, Kind::Fragile | Kind::Discover)) {
        if best.is_none_or(|(b, _)| score(n) > b) {
            best = Some((score(n), i as u32));
        }
    }
    best.map(|(_, i)| i)
}

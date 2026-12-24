//! Wissensgraph der nativen Apps: die fertig angeordnete Landkarte (`impala_karte`), Bearbeiten und
//! die Analyse per KI. Die Apps zeichnen nur und melden den Fortschritt.

use std::collections::HashSet;
use std::sync::Arc;

use impala_karte::{self as karte, Kind, LinkKind};
use impala_model::command::SettingsCommand;
use impala_model::graph::{self, DraftSkill, GraphCard, KnowledgeGraph};
use serde_json::{Value, json};

use crate::ai::{AiAssistant, AiFailure};
use crate::{CoreError, ImpalaCore};

/// Lernstand eines Unterthemas bzw. Art einer Seite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum GraphKind {
    Gap,
    Discover,
    Building,
    Fragile,
    Mastered,
    Note,
    Heft,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum GraphLinkKind {
    /// `a` ist Voraussetzung für `b`.
    Prereq,
    Bridge,
    /// Seite `a` erwähnt Seite `b`.
    Mention,
}

/// Insel (`parent` fehlt) oder Gebiet darauf; Linien als `x, y, x, y, …`, geschlossen.
#[derive(Debug, Clone, uniffi::Record)]
pub struct GraphRegion {
    pub id: String,
    /// Leer: Gebiet ohne Beschriftung.
    pub name: String,
    pub parent: Option<u32>,
    /// Fachfarbe 1–8, 0 = neutral.
    pub color: u8,
    pub value: f32,
    pub count: u32,
    /// Mitte der Oberkante.
    pub label: Vec<f32>,
    /// `x, y, b, h`
    pub rect: Vec<f32>,
    pub outline: Vec<Vec<f32>>,
    pub contours: Vec<Vec<f32>>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct GraphNode {
    pub id: String,
    pub title: String,
    pub lines: Vec<String>,
    pub description: String,
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub kind: GraphKind,
    /// Indizes in `regions`.
    pub area: u32,
    pub island: u32,
    pub value: f32,
    pub cards: u32,
    pub rated: u32,
    pub due: u32,
    pub deck: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct GraphEdge {
    /// Indizes in `nodes`.
    pub a: u32,
    pub b: u32,
    pub kind: GraphLinkKind,
    /// Quadratische Kurve `x1, y1, cx, cy, x2, y2`.
    pub path: Vec<f32>,
}

/// Landkarte in Einheiten von Bildpunkten bei Zoom 1, Ursprung oben links.
#[derive(Debug, Clone, uniffi::Record)]
pub struct GraphMap {
    pub regions: Vec<GraphRegion>,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub width: f32,
    pub height: f32,
    /// Nächster Lernschritt (Index in `nodes`).
    pub next: Option<u32>,
}

/// Thema zur Auswahl beim Bearbeiten, `label` = „Fach › Thema“.
#[derive(Debug, Clone, uniffi::Record)]
pub struct GraphTopicChoice {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct GraphQuestion {
    pub frage: String,
    pub antwort: String,
}

/// Ergebnis der Analyse für die Meldung danach.
#[derive(Debug, Clone, uniffi::Record)]
pub struct GraphSummary {
    pub cards: u32,
    pub skills: u32,
    pub gaps: u32,
}

/// Fortschritt der Analyse; kommt auf dem Thread von `analyse_graph`.
#[uniffi::export(with_foreign)]
pub trait GraphListener: Send + Sync {
    fn on_status(&self, title: String, text: String);
}

fn to_map(m: karte::Map) -> GraphMap {
    let kind = |k| match k {
        Kind::Gap => GraphKind::Gap,
        Kind::Discover => GraphKind::Discover,
        Kind::Building => GraphKind::Building,
        Kind::Fragile => GraphKind::Fragile,
        Kind::Mastered => GraphKind::Mastered,
        Kind::Note => GraphKind::Note,
        Kind::Heft => GraphKind::Heft,
    };
    let link = |k| match k {
        LinkKind::Prereq => GraphLinkKind::Prereq,
        LinkKind::Bridge => GraphLinkKind::Bridge,
        LinkKind::Mention => GraphLinkKind::Mention,
    };
    GraphMap {
        regions: m
            .regions
            .into_iter()
            .map(|r| GraphRegion {
                id: r.id,
                name: r.name,
                parent: r.parent,
                color: r.color,
                value: r.value,
                count: r.count,
                label: r.label.to_vec(),
                rect: r.rect.to_vec(),
                outline: r.outline,
                contours: r.contours,
            })
            .collect(),
        nodes: m
            .nodes
            .into_iter()
            .map(|n| GraphNode {
                id: n.id,
                title: n.title,
                lines: n.lines,
                description: n.description,
                x: n.x,
                y: n.y,
                r: n.r,
                kind: kind(n.kind),
                area: n.area,
                island: n.island,
                value: n.value,
                cards: n.cards,
                rated: n.rated,
                due: n.due,
                deck: n.deck,
            })
            .collect(),
        edges: m
            .edges
            .into_iter()
            .map(|e| GraphEdge { a: e.a, b: e.b, kind: link(e.kind), path: e.path.to_vec() })
            .collect(),
        width: m.size[0],
        height: m.size[1],
        next: m.next,
    }
}

#[uniffi::export]
impl ImpalaCore {
    /// Themenkarte mit Lernstand; `None` ohne Analyse. Aus einem Hintergrund-Thread rufen.
    pub fn topic_map(&self, now_ms: i64) -> Option<GraphMap> {
        karte::topic_map(self.read().model.state(), now_ms).map(to_map)
    }

    /// Seitenkarte aus Ordnern und Erwähnungen; `None` ohne Seiten. Aus einem Hintergrund-Thread rufen.
    pub fn page_map(&self) -> Option<GraphMap> {
        karte::page_map(self.read().model.state()).map(to_map)
    }

    /// Kennt die letzte Analyse der nativen Apps den heutigen Lernstoff nicht?
    pub fn graph_is_stale(&self) -> bool {
        karte::is_stale_native(self.read().model.state())
    }

    /// Alle Themen des Graphen zum Umsortieren.
    pub fn graph_topics(&self) -> Vec<GraphTopicChoice> {
        let Some(g) = karte::stored_graph(self.read().model.state()) else { return Vec::new() };
        let subject = |id: &str| g.subjects.iter().find(|s| s.id == id).map_or("", |s| s.name.as_str());
        g.topics
            .iter()
            .map(|t| GraphTopicChoice { id: t.id.clone(), label: format!("{} › {}", subject(&t.subject_id), t.name) })
            .collect()
    }

    /// Unterthema umbenennen und einem Thema zuordnen; `false`, wenn es fehlt.
    pub fn graph_save_skill(&self, id: String, title: String, topic_id: String) -> Result<bool, CoreError> {
        self.edit_graph(|g, now| karte::edit::save_skill(g, &id, &title, &topic_id, now))
    }

    /// Zwei Unterthemen verbinden (`prereq`: `from` ist Voraussetzung für `to`); `false`, wenn das nicht geht.
    pub fn graph_link(&self, from: String, to: String, prereq: bool) -> Result<bool, CoreError> {
        self.edit_graph(|g, now| karte::edit::link(g, &from, &to, prereq, now))
    }
}

impl ImpalaCore {
    fn edit_graph(&self, change: impl FnOnce(&mut Value, &str) -> bool) -> Result<bool, CoreError> {
        let mut inner = self.lock();
        let now = inner.clock.now();
        let Some(mut g) = inner.model.state().settings.get("knowledgeGraph") else { return Ok(false) };
        if !change(&mut g, &now) {
            return Ok(false);
        }
        inner.run_command(SettingsCommand::Patch([("knowledgeGraph".to_owned(), g)].into_iter().collect()))?;
        Ok(true)
    }
}

/// So viele Karten ordnet die KI je Aufruf.
const CARDS_PER_CALL: usize = 80;

#[uniffi::export]
impl AiAssistant {
    /// Alle Karten per KI in Fächer, Themen und Unterthemen ordnen und speichern (ohne Embeddings).
    /// Blockiert (Netz): aus einem Hintergrund-Thread rufen.
    pub fn analyse_graph(&self, listener: Option<Arc<dyn GraphListener>>) -> Result<GraphSummary, AiFailure> {
        let status = |title: String, text: String| listener.iter().for_each(|l| l.on_status(title.clone(), text.clone()));
        let (cards, old) = {
            let inner = self.core();
            let state = inner.model.state();
            let old = state.settings.get("knowledgeGraph").and_then(|g| serde_json::from_value::<KnowledgeGraph>(g).ok());
            (karte::graph_cards(state), old)
        };
        if cards.len() < 4 {
            return Err(AiFailure::Other { reason: "Mindestens vier Karteikarten werden benötigt.".into() });
        }

        status("Erkenne Fächer und Themen".into(), "Stapel sind nur Hinweise – die KI baut eine allgemeine Taxonomie.".into());
        let spec = graph::taxonomy_prompt(&cards);
        // Ohne brauchbare Antwort ordnen die Stapelnamen; die Gruppen darunter braucht es dann erst recht.
        let taxonomy = match self.complete(spec.prompt, Some(spec.system)) {
            Ok(raw) => graph::parse_taxonomy_response(&raw, &spec.decks),
            Err(_) => spec.decks.iter().map(|d| graph::fallback_taxonomy(d)).collect(),
        };
        let mut groups: Vec<((String, String), Vec<GraphCard>)> = Vec::new();
        for card in &cards {
            let tax = taxonomy.iter().find(|t| t.deck == card.deck).cloned();
            let tax = tax.unwrap_or_else(|| graph::fallback_taxonomy(&card.deck));
            let key = (tax.subject, tax.topic);
            match groups.iter_mut().find(|(k, _)| *k == key) {
                Some((_, list)) => list.push(card.clone()),
                None => groups.push((key, vec![card.clone()])),
            }
        }

        let mut drafts: Vec<DraftSkill> = Vec::new();
        let mut used = HashSet::new();
        for ((subject, topic), list) in &groups {
            for part in list.chunks(CARDS_PER_CALL) {
                status(format!("Strukturiere „{subject} › {topic}“"), format!("Die KI ordnet {} Karten zu Unterthemen.", part.len()));
                let spec = graph::group_naming_prompt(subject, topic, part);
                let raw = self.complete(spec.prompt, Some(spec.system))?;
                let named = graph::apply_group_naming(subject, topic, part, &raw, old.as_ref(), &mut used);
                drafts.extend(named.map_err(|reason| AiFailure::Other { reason })?);
            }
        }

        let mut subjects: Vec<String> = Vec::new();
        for ((subject, _), _) in groups {
            if !subjects.contains(&subject) {
                subjects.push(subject);
            }
        }
        let mut inner = self.core();
        let now = inner.clock.now();
        let print = graph::fingerprint(&cards, false);
        let next = graph::finalize_graph(&subjects, drafts, old.as_ref(), now, karte::NATIVE_MODEL.into(), print);
        let gaps = next.skills.iter().filter(|s| s.gap).count();
        let summary =
            GraphSummary { cards: cards.len() as u32, skills: (next.skills.len() - gaps) as u32, gaps: gaps as u32 };
        let patch = [("knowledgeGraph".to_owned(), json!(next))].into_iter().collect();
        inner.run_command(SettingsCommand::Patch(patch)).map_err(|e| AiFailure::Other { reason: e.to_string() })?;
        Ok(summary)
    }

    /// Frage, die zwei Unterthemen verbindet. Blockiert (Netz).
    pub fn graph_question(&self, skill_a: String, skill_b: String) -> Result<GraphQuestion, AiFailure> {
        let spec = graph::synth_prompt(&skill_a, &skill_b);
        let raw = self.complete(spec.prompt, Some(spec.system))?;
        match graph::parse_synth_response(&raw) {
            Ok(q) if !q.frage.is_empty() => Ok(GraphQuestion { frage: q.frage, antwort: q.antwort }),
            Ok(_) => Err(AiFailure::Other { reason: "Die KI hat keine Frage geliefert.".into() }),
            Err(reason) => Err(AiFailure::Other { reason }),
        }
    }
}

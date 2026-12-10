//! Wissenslandkarte (Themengraph): gemeinsame Logik für PWA und native Apps.
//!
//! Enthält Hash/IDs (FNV-1a über UTF-16 wie JS/Kotlin), Normalisierung von Fächern/Themen/Titeln,
//! Taxonomie-Fallback und KI-Prompts, Auswertung der KI-Antworten, Zyklus-Entfernung und
//! Brückenbau (manuell, Lücken, semantisch per Kosinus-Ähnlichkeit). Das gespeicherte Format
//! (`v: 5` in `settings.knowledgeGraph`) bleibt zwischen allen Versionen unverändert austauschbar.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Formatversion des gespeicherten Graphen (`settings.knowledgeGraph.v`).
pub const GRAPH_VERSION: u32 = 5;

/// Eingabekarte für Analyse und Fingerabdruck.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphCard {
    pub id: String,
    #[serde(default)]
    pub deck: String,
    #[serde(default)]
    pub front: String,
    #[serde(default)]
    pub back: String,
    #[serde(default)]
    pub page_id: Option<String>,
}

/// Zugeordnetes Fach und Thema für einen Stapel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckTaxonomy {
    pub deck: String,
    pub subject: String,
    pub topic: String,
}

/// Fertiger Prompt für einen KI-Aufruf (Nutzer- und System-Nachricht).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphPrompt {
    pub prompt: String,
    pub system: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decks: Vec<String>,
}

/// Geparste Synthese-Frage zwischen zwei Unterthemen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynthQuestion {
    pub frage: String,
    pub antwort: String,
}

/// Ein geclusterter Kartenblock (PWA mit Embedding-Zentrum).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClusterInput {
    pub ids: Vec<String>,
    #[serde(default)]
    pub center: Option<Vec<f32>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphSubject {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphTopic {
    pub id: String,
    pub subject_id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphSkill {
    pub id: String,
    pub subject_id: String,
    pub topic_id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub card_ids: Vec<String>,
    #[serde(default)]
    pub page_ids: Vec<String>,
    #[serde(default)]
    pub prereq_ids: Vec<String>,
    #[serde(default)]
    pub manual_prereq_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub gap: bool,
    #[serde(default)]
    pub custom_title: bool,
    #[serde(default)]
    pub custom_subject: bool,
    #[serde(default)]
    pub custom_topic: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphBridge {
    pub id: String,
    pub a: String,
    pub b: String,
    #[serde(default)]
    pub score: f64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub gap: bool,
    #[serde(default)]
    pub manual: bool,
}

/// Gespeicherter Wissensgraph (`settings.knowledgeGraph`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeGraph {
    pub v: u32,
    #[serde(default)]
    pub updated: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub source_fingerprint: String,
    #[serde(default)]
    pub subjects: Vec<GraphSubject>,
    #[serde(default)]
    pub topics: Vec<GraphTopic>,
    #[serde(default)]
    pub skills: Vec<GraphSkill>,
    #[serde(default)]
    pub bridges: Vec<GraphBridge>,
}

/// Zwischenstand eines Unterthemas vor [`finalize_graph`] (trägt Thema-Name und optionales Zentrum).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftSkill {
    pub skill: GraphSkill,
    pub topic_name: String,
    #[serde(default)]
    pub center: Option<Vec<f32>>,
}

/// Vorbereitung für das Benennen von Clustern einer Gruppe (PWA).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClusterPlan {
    pub prompt: Option<GraphPrompt>,
    pub matched_ids: Vec<Option<String>>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// FNV-1a (32-Bit) über UTF-16-Code-Units, Basis-36 – identisch zu JS `hash` und Kotlin `graphHash`.
pub fn graph_hash(text: &str) -> String {
    let mut h: u32 = 2166136261;
    for unit in text.encode_utf16() {
        h ^= u32::from(unit);
        h = h.wrapping_mul(16777619);
    }
    to_base36(h)
}

fn to_base36(mut n: u32) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 {
        return "0".to_owned();
    }
    let mut buf = Vec::with_capacity(8);
    while n > 0 {
        buf.push(DIGITS[(n % 36) as usize]);
        n /= 36;
    }
    buf.reverse();
    String::from_utf8(buf).unwrap_or_default()
}

pub fn subject_id(name: &str) -> String {
    format!("sub:{}", graph_hash(&name.to_lowercase()))
}

pub fn topic_id(subject: &str, name: &str) -> String {
    format!("topic:{}", graph_hash(&format!("{}|{}", subject.to_lowercase(), name.to_lowercase())))
}

pub fn deck_name(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() { "Standard".to_owned() } else { t.to_owned() }
}

fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = false;
    for c in s.chars() {
        if c.is_whitespace() {
            if !prev_ws && !out.is_empty() {
                out.push(' ');
            }
            prev_ws = true;
        } else {
            out.push(c);
            prev_ws = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn take_chars(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// Einheitlicher Kartentext für Embeddings und Fingerabdruck (`front — back`, gekürzt auf 600 Zeichen).
pub fn card_text(front: &str, back: &str) -> String {
    let combined = format!("{front} — {back}");
    take_chars(&collapse_ws(&combined), 600)
}

/// Fingerabdruck einer Kartenliste; bei `include_back = false` nur Vorderseiten (Android-Kompatibilität).
pub fn fingerprint(cards: &[GraphCard], include_back: bool) -> String {
    let mut lines: Vec<String> = cards
        .iter()
        .map(|c| {
            let text = if include_back { card_text(&c.front, &c.back) } else { take_chars(&collapse_ws(&c.front), 600) };
            format!("{}|{}|{text}", c.id, deck_name(&c.deck))
        })
        .collect();
    lines.sort();
    graph_hash(&lines.join("\n"))
}

pub fn normalize_subject(value: &str) -> String {
    let raw = value.trim();
    match raw.to_lowercase().as_str() {
        "mathe" | "math" | "mathematics" => "Mathematik".to_owned(),
        "bio" => "Biologie".to_owned(),
        "geschichte" | "history" => "Geschichte".to_owned(),
        "info" | "computer_science" => "Informatik".to_owned(),
        _ => raw.to_owned(),
    }
}

pub fn normalize_topic(value: &str, subject: &str) -> String {
    let raw = value.trim();
    match raw.to_lowercase().as_str() {
        "geo" | "geometry" | "geometrie" => "Geometrie".to_owned(),
        "stoch" | "stochastik" | "statistik" | "probability" | "wahrscheinlichkeitsrechnung"
        | "wahrscheinlichkeitstheorie" => "Stochastik".to_owned(),
        "analysis" | "calculus" => "Analysis".to_owned(),
        "mathe" | "mathematik" => "Grundlagen".to_owned(),
        _ if raw == subject => "Grundlagen".to_owned(),
        _ => raw.to_owned(),
    }
}

pub fn normalize_node_title(value: &str) -> String {
    let mut s = value.trim().to_owned();
    let lower = s.to_lowercase();
    for prefix in ["wie man ", "wie du "] {
        if lower.starts_with(prefix) {
            s = s[prefix.len()..].trim_start().to_owned();
            break;
        }
    }
    let lower = s.to_lowercase();
    for suffix in [
        " anwenden",
        " lernen",
        " verstehen",
        " erklären",
        " berechnen",
        " bestimmen",
        " lösen",
        " analysieren",
        " kennen",
    ] {
        if lower.ends_with(suffix) {
            let keep = s.len() - suffix.len();
            s = s[..keep].trim_end().to_owned();
            break;
        }
    }
    s
}

fn contains_word(haystack: &str, word: &str) -> bool {
    let bytes = haystack.as_bytes();
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(word) {
        let abs = start + pos;
        let end = abs + word.len();
        let left_ok = abs == 0 || !bytes[abs - 1].is_ascii_alphanumeric();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

/// Lokale Einordnung eines Stapels, wenn die KI nicht erreichbar oder unbrauchbar antwortet.
pub fn fallback_taxonomy(deck: &str) -> DeckTaxonomy {
    let leaf = deck.rsplit("::").next().unwrap_or("").trim();
    let leaf = if leaf.is_empty() { "Grundlagen" } else { leaf };
    let v = deck.to_lowercase();
    let matched = if [
        "mathe", "analysis", "algebra", "geometr", "stochast", "statistik", "wahrscheinlich", "trigonom", "integral",
        "differential",
    ]
    .iter()
    .any(|k| v.contains(k))
        || contains_word(&v, "geo")
    {
        Some("Mathematik")
    } else if ["biolog", "zell", "genetik", "ökolog", "evolution", "anatom"].iter().any(|k| v.contains(k)) {
        Some("Biologie")
    } else if ["physik", "mechanik", "elektr", "optik", "thermodynam"].iter().any(|k| v.contains(k)) {
        Some("Physik")
    } else if ["chemie", "organik", "anorganik", "reaktion", "atom"].iter().any(|k| v.contains(k)) {
        Some("Chemie")
    } else if ["geschicht", "antike", "mittelalter", "neuzeit", "krieg"].iter().any(|k| v.contains(k)) {
        Some("Geschichte")
    } else if ["informatik", "programm", "algorithm", "datenbank", "netzwerk"].iter().any(|k| v.contains(k)) {
        Some("Informatik")
    } else if ["deutsch", "literatur", "grammatik", "sprache"].iter().any(|k| v.contains(k)) {
        Some("Deutsch")
    } else if ["englisch", "english"].iter().any(|k| v.contains(k)) {
        Some("Englisch")
    } else {
        None
    };
    let raw_subject = matched.unwrap_or_else(|| {
        let first = deck.split("::").next().unwrap_or("").trim();
        if first.is_empty() { "Allgemeines Wissen" } else { first }
    });
    let subject = normalize_subject(raw_subject);
    let topic_norm = normalize_topic(leaf, &subject);
    let topic = if topic_norm.is_empty() { "Grundlagen".to_owned() } else { topic_norm };
    DeckTaxonomy { deck: deck.to_owned(), subject, topic }
}

/// Schneidet das äußere JSON-Objekt `{...}` aus einer KI-Antwort aus.
pub fn extract_json_object(raw: &str) -> Option<&str> {
    let start = raw.find('{')?;
    let end = raw.rfind('}')?;
    (end >= start).then(|| &raw[start..=end])
}

/// Baut den KI-Prompt für die allgemeine Fächer-/Themen-Taxonomie aller Stapel.
pub fn taxonomy_prompt(cards: &[GraphCard]) -> GraphPrompt {
    let mut by_deck: IndexMap<String, Vec<String>> = IndexMap::new();
    for c in cards {
        let d = deck_name(&c.deck);
        let entry = by_deck.entry(d).or_default();
        if entry.len() < 3 {
            entry.push(take_chars(&collapse_ws(&c.front), 140));
        }
    }
    let decks: Vec<String> = by_deck.keys().cloned().collect();
    let input = decks
        .iter()
        .enumerate()
        .map(|(i, deck)| {
            let lines = by_deck[deck].iter().map(|t| format!("- {t}")).collect::<Vec<_>>().join("\n");
            format!("D{i} [{deck}]:\n{lines}")
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    let prompt = format!(
        "Ordne die folgenden Karteikarten-Stapel in eine allgemeine, fachlich sinnvolle Wissenshierarchie ein. \
Das Fach ist breit und standardisiert (z. B. Mathematik, Biologie, Geschichte). Das Thema ist ein Teilgebiet \
(z. B. Analysis, Geometrie, Stochastik). Stapelnamen sind nur Hinweise: nicht jeden Stapel zu einem eigenen Fach machen, \
Abkürzungen normalisieren und verwandte Stapel zusammenführen.\n\n{input}\n\n\
Antworte nur als JSON: {{\"decks\":[{{\"index\":0,\"subject\":\"Mathematik\",\"topic\":\"Analysis\"}}]}}"
    );
    let system = "Du bist ein präziser Lern-Bibliothekar. Verwende kurze deutsche Standardbezeichnungen und antworte nur mit gültigem JSON.".to_owned();
    GraphPrompt { prompt, system, decks }
}

#[derive(Deserialize)]
struct TaxResp {
    #[serde(default)]
    decks: Vec<TaxRespItem>,
}

#[derive(Deserialize)]
struct TaxRespItem {
    index: Option<usize>,
    #[serde(default)]
    subject: String,
    #[serde(default)]
    topic: String,
}

/// Parst die Taxonomie-Antwort der KI; fehlende oder unlesbare Stapel fallen auf [`fallback_taxonomy`] zurück.
pub fn parse_taxonomy_response(raw: &str, decks: &[String]) -> Vec<DeckTaxonomy> {
    let mut mapped: HashMap<&str, DeckTaxonomy> = HashMap::new();
    if let Some(json_str) = extract_json_object(raw)
        && let Ok(parsed) = serde_json::from_str::<TaxResp>(json_str)
    {
        for item in parsed.decks {
            if let Some(deck) = item.index.and_then(|i| decks.get(i)) {
                let subject = normalize_subject(&take_chars(item.subject.trim(), 50));
                let topic = normalize_topic(&take_chars(item.topic.trim(), 60), &subject);
                if !subject.is_empty() && !topic.is_empty() {
                    mapped.insert(deck.as_str(), DeckTaxonomy { deck: deck.clone(), subject, topic });
                }
            }
        }
    }
    decks.iter().map(|d| mapped.remove(d.as_str()).unwrap_or_else(|| fallback_taxonomy(d))).collect()
}

/// Prompt für eine Synthese-Frage zwischen zwei Unterthemen.
pub fn synth_prompt(skill_a: &str, skill_b: &str) -> GraphPrompt {
    GraphPrompt {
        prompt: format!(
            "Formuliere eine anspruchsvolle Abruf- und Transferfrage zwischen „{skill_a}“ und „{skill_b}“ \
samt knapper Musterantwort. Antworte nur als JSON {{\"frage\":\"...\",\"antwort\":\"...\"}}."
        ),
        system: "Du bist ein präziser Lerncoach.".to_owned(),
        decks: Vec::new(),
    }
}

/// Parst die KI-Antwort für eine Synthese-Frage.
pub fn parse_synth_response(raw: &str) -> Result<SynthQuestion, String> {
    let json_str = extract_json_object(raw).ok_or_else(|| "Die KI lieferte kein JSON.".to_owned())?;
    let v: serde_json::Value = serde_json::from_str(json_str).map_err(|e| format!("Ungültiges JSON: {e}"))?;
    let frage = v.get("frage").and_then(|x| x.as_str()).unwrap_or("Synthese-Frage").to_owned();
    let antwort = v.get("antwort").and_then(|x| x.as_str()).unwrap_or("").to_owned();
    Ok(SynthQuestion { frage, antwort })
}

/// Sucht im alten Graphen den passenden Skill mit mindestens 55 % Karten-Überlappung (Jaccard).
fn best_old_skill<'a>(
    old: Option<&'a KnowledgeGraph>,
    subject: Option<&str>,
    topic: Option<&str>,
    ids: &[String],
    used: &HashSet<String>,
) -> Option<&'a GraphSkill> {
    let old = old?;
    let legacy = old.v < GRAPH_VERSION;
    let want_sub = subject.map(subject_id);
    let want_top = subject.zip(topic).map(|(s, t)| topic_id(s, t));
    let set: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let mut best: Option<&GraphSkill> = None;
    let mut best_score = 0.0f64;
    for skill in &old.skills {
        if used.contains(&skill.id) {
            continue;
        }
        if !legacy {
            if let Some(ref sid) = want_sub
                && !skill.custom_subject
                && skill.subject_id != *sid
            {
                continue;
            }
            if let Some(ref tid) = want_top
                && !skill.custom_topic
                && !skill.topic_id.is_empty()
                && skill.topic_id != *tid
            {
                continue;
            }
        }
        let overlap = skill.card_ids.iter().filter(|id| set.contains(id.as_str())).count();
        let mut union = set.clone();
        for id in &skill.card_ids {
            union.insert(id.as_str());
        }
        let denom = union.len().max(1) as f64;
        let score = overlap as f64 / denom;
        if score > best_score {
            best_score = score;
            best = Some(skill);
        }
    }
    if best_score >= 0.55 { best } else { None }
}

/// Bereitet das Benennen geclusterter Gruppen (PWA) vor: ordnet bestehende Skills zu und baut
/// den Prompt nur für Cluster ohne eigenen Titel.
pub fn plan_cluster_naming(
    subject: &str,
    topic: &str,
    clusters: &[ClusterInput],
    cards: &[GraphCard],
    old: Option<&KnowledgeGraph>,
    used: &mut HashSet<String>,
) -> ClusterPlan {
    let by_id: HashMap<&str, &GraphCard> = cards.iter().map(|c| (c.id.as_str(), c)).collect();
    let mut matched_ids = Vec::with_capacity(clusters.len());
    let mut unnamed_bodies = Vec::new();
    for (idx, cluster) in clusters.iter().enumerate() {
        let prev = best_old_skill(old, Some(subject), Some(topic), &cluster.ids, used);
        if let Some(p) = prev {
            used.insert(p.id.clone());
            matched_ids.push(Some(p.id.clone()));
            if p.custom_title {
                continue;
            }
        } else {
            matched_ids.push(None);
        }
        let examples = cluster
            .ids
            .iter()
            .take(4)
            .filter_map(|id| by_id.get(id.as_str()))
            .map(|c| format!("- {}", take_chars(&card_text(&c.front, &c.back), 180)))
            .collect::<Vec<_>>()
            .join("\n");
        unnamed_bodies.push(format!("Cluster {idx}:\n{examples}"));
    }
    let prompt = if unnamed_bodies.is_empty() {
        None
    } else {
        let body = unnamed_bodies.join("\n\n");
        Some(GraphPrompt {
            prompt: format!(
                "Benenne die folgenden Karten-Cluster aus „{subject} › {topic}“ als fachliche Unterthemen. \
Bestimme für jeden Cluster außerdem das passende Teilgebiet innerhalb von „{subject}“; der bisherige Themenhinweis „{topic}“ darf korrigiert werden. \
Der Titel ist eine kurze deutsche Nominalbezeichnung ohne Lernverb, zum Beispiel „Kurvendiskussion“, „Integralrechnung“ oder „Binomialverteilung“ – niemals „… anwenden/lernen/verstehen“. \
Ordne nur zwingende Voraussetzungen zu. Nenne außerdem höchstens zwei fachlich sichere, direkt angrenzende Unterthemen, zu denen im Material offenbar noch keine Karten existieren; keine spekulativen Vollständigkeitslisten.\n\n{body}\n\n\
Antworte nur als JSON: {{\"skills\":[{{\"cluster\":0,\"topic\":\"Analysis\",\"title\":\"Kurvendiskussion\",\"description\":\"ein kurzer Satz\",\"prerequisites\":[1]}}],\"gaps\":[{{\"topic\":\"Analysis\",\"title\":\"Grenzwerte\",\"description\":\"Warum dieses Unterthema hier fehlt\",\"connectTo\":[0]}}]}}"
            ),
            system: "Du erstellst eine klare Themenlandkarte aus vorhandenem Lernstoff. Verwende kurze deutsche Fachbegriffe und antworte nur mit gültigem JSON.".to_owned(),
            decks: Vec::new(),
        })
    };
    ClusterPlan { prompt, matched_ids }
}

#[derive(Deserialize)]
struct ClusterResp {
    #[serde(default)]
    skills: Vec<ClusterSkillSpec>,
    #[serde(default)]
    gaps: Vec<GapSpec>,
}

#[derive(Deserialize)]
struct ClusterSkillSpec {
    cluster: Option<usize>,
    #[serde(default)]
    topic: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    prerequisites: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GapSpec {
    #[serde(default)]
    topic: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    connect_to: Vec<usize>,
}

/// Erzeugt die Entwurfs-Skills aus den vorbereiteten Clustern (PWA) und der optionalen KI-Antwort.
pub fn apply_cluster_naming(
    subject: &str,
    topic: &str,
    clusters: &[ClusterInput],
    matched_ids: &[Option<String>],
    cards: &[GraphCard],
    raw_llm: Option<&str>,
    old: Option<&KnowledgeGraph>,
) -> Result<Vec<DraftSkill>, String> {
    let by_id: HashMap<&str, &GraphCard> = cards.iter().map(|c| (c.id.as_str(), c)).collect();
    let old_by_id: HashMap<&str, &GraphSkill> =
        old.map(|g| g.skills.iter().map(|s| (s.id.as_str(), s)).collect()).unwrap_or_default();
    let old_topics: HashMap<&str, &str> =
        old.map(|g| g.topics.iter().map(|t| (t.id.as_str(), t.name.as_str())).collect()).unwrap_or_default();

    let mut labels: HashMap<usize, ClusterSkillSpec> = HashMap::new();
    let mut gap_specs: Vec<GapSpec> = Vec::new();
    if let Some(raw) = raw_llm {
        let json_str = extract_json_object(raw).ok_or_else(|| "Die KI lieferte kein JSON.".to_owned())?;
        let parsed: ClusterResp = serde_json::from_str(json_str).map_err(|e| format!("Ungültiges JSON: {e}"))?;
        for item in parsed.skills {
            if let Some(idx) = item.cluster {
                labels.insert(idx, item);
            }
        }
        gap_specs = parsed.gaps.into_iter().take(2).collect();
    }

    let id_at: Vec<String> = clusters
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if let Some(Some(prev_id)) = matched_ids.get(i) {
                return prev_id.clone();
            }
            let mut sorted = c.ids.clone();
            sorted.sort();
            format!("skill:{}", graph_hash(&format!("{subject}|{topic}|{}", sorted.join("|"))))
        })
        .collect();

    let mut out = Vec::with_capacity(clusters.len() + gap_specs.len());
    for (i, cluster) in clusters.iter().enumerate() {
        let prev = matched_ids.get(i).and_then(|o| o.as_deref()).and_then(|id| old_by_id.get(id).copied());
        let label = labels.get(&i);
        let topic_name = if let Some(p) = prev
            && p.custom_topic
            && let Some(&old_name) = old_topics.get(p.topic_id.as_str())
        {
            old_name.to_owned()
        } else {
            let raw_t = label.map(|l| l.topic.as_str()).filter(|s| !s.trim().is_empty()).unwrap_or(topic);
            let fallback_t = if raw_t.trim().is_empty() { "Grundlagen" } else { raw_t.trim() };
            normalize_topic(&take_chars(fallback_t, 60), subject)
        };
        let mut title = if let Some(p) = prev
            && p.custom_title
        {
            p.title.clone()
        } else {
            let raw_title = label
                .map(|l| l.title.as_str())
                .filter(|s| !s.trim().is_empty())
                .or_else(|| prev.map(|p| p.title.as_str()))
                .unwrap_or("");
            take_chars(&normalize_node_title(raw_title), 60)
        };
        if title.is_empty() || title.to_lowercase() == topic_name.to_lowercase() {
            title = format!("{topic_name}{}", if i > 0 { " – Vertiefung" } else { " – Grundlagen" });
        }
        let final_subject_id =
            if let Some(p) = prev && p.custom_subject { p.subject_id.clone() } else { subject_id(subject) };
        let final_topic_id =
            if let Some(p) = prev && p.custom_topic { p.topic_id.clone() } else { topic_id(subject, &topic_name) };
        let description = take_chars(
            label
                .map(|l| l.description.as_str())
                .filter(|s| !s.is_empty())
                .or_else(|| prev.map(|p| p.description.as_str()))
                .unwrap_or(""),
            240,
        );
        let page_ids = dedup_preserve(
            cluster.ids.iter().filter_map(|id| by_id.get(id.as_str()).and_then(|c| c.page_id.clone())),
        );
        let manual_prereq = prev.map(|p| p.manual_prereq_ids.clone()).unwrap_or_default();
        let mut prereqs: Vec<String> = label
            .map(|l| l.prerequisites.iter().filter_map(|&pi| id_at.get(pi).cloned()).collect())
            .unwrap_or_default();
        prereqs.extend(manual_prereq.iter().cloned());
        let prereq_ids = dedup_preserve(prereqs.into_iter().filter(|id| id != &id_at[i]));

        out.push(DraftSkill {
            skill: GraphSkill {
                id: id_at[i].clone(),
                subject_id: final_subject_id,
                topic_id: final_topic_id,
                title,
                description,
                card_ids: cluster.ids.clone(),
                page_ids,
                prereq_ids,
                manual_prereq_ids: manual_prereq,
                related_ids: Vec::new(),
                gap: false,
                custom_title: prev.is_some_and(|p| p.custom_title),
                custom_subject: prev.is_some_and(|p| p.custom_subject),
                custom_topic: prev.is_some_and(|p| p.custom_topic),
            },
            topic_name,
            center: cluster.center.clone(),
        });
    }

    for gap in gap_specs {
        let title = take_chars(&normalize_node_title(&gap.title), 60);
        if title.is_empty() {
            continue;
        }
        let raw_t = if gap.topic.trim().is_empty() { topic } else { gap.topic.trim() };
        let gap_topic = normalize_topic(&take_chars(if raw_t.is_empty() { "Grundlagen" } else { raw_t }, 60), subject);
        let description = take_chars(
            if gap.description.is_empty() {
                "Für dieses angrenzende Unterthema wurden keine Karten gefunden."
            } else {
                &gap.description
            },
            240,
        );
        let related_ids: Vec<String> = gap.connect_to.iter().filter_map(|&idx| id_at.get(idx).cloned()).collect();
        out.push(DraftSkill {
            skill: GraphSkill {
                id: format!("gap:{}", graph_hash(&format!("{subject}|{gap_topic}|{}", title.to_lowercase()))),
                subject_id: subject_id(subject),
                topic_id: topic_id(subject, &gap_topic),
                title,
                description,
                card_ids: Vec::new(),
                page_ids: Vec::new(),
                prereq_ids: Vec::new(),
                manual_prereq_ids: Vec::new(),
                related_ids,
                gap: true,
                custom_title: false,
                custom_subject: false,
                custom_topic: false,
            },
            topic_name: gap_topic,
            center: None,
        });
    }

    Ok(out)
}

/// Prompt zum direkten Gruppieren von Karten einer Gruppe ohne Embeddings (Android).
pub fn group_naming_prompt(subject: &str, topic: &str, cards: &[GraphCard]) -> GraphPrompt {
    let body = cards
        .iter()
        .enumerate()
        .map(|(i, c)| format!("{i}: {}", take_chars(&collapse_ws(&c.front), 160)))
        .collect::<Vec<_>>()
        .join("\n");
    GraphPrompt {
        prompt: format!(
            "Gruppiere die folgenden Karteikarten aus „{subject} › {topic}“ in fachliche Unterthemen (je Unterthema mindestens zwei Karten, wenn möglich). \
Der Titel ist eine kurze deutsche Nominalbezeichnung ohne Lernverb, zum Beispiel „Kurvendiskussion“ oder „Binomialverteilung“. \
Ordne nur zwingende Voraussetzungen zu (Indizes anderer Unterthemen). Nenne außerdem höchstens zwei fachlich sichere, direkt angrenzende \
Unterthemen, zu denen noch keine Karten existieren.\n\n{body}\n\n\
Antworte nur als JSON: {{\"skills\":[{{\"title\":\"Kurvendiskussion\",\"description\":\"ein kurzer Satz\",\"cards\":[0,3],\"prerequisites\":[1]}}],\"gaps\":[{{\"title\":\"Grenzwerte\",\"description\":\"Warum dieses Unterthema hier fehlt\",\"connectTo\":[0]}}]}}"
        ),
        system: "Du erstellst eine klare Themenlandkarte aus vorhandenem Lernstoff. Verwende kurze deutsche Fachbegriffe und antworte nur mit gültigem JSON.".to_owned(),
        decks: Vec::new(),
    }
}

#[derive(Deserialize)]
struct GroupResp {
    #[serde(default)]
    skills: Vec<GroupSkillSpec>,
    #[serde(default)]
    gaps: Vec<GapSpec>,
}

#[derive(Deserialize)]
struct GroupSkillSpec {
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    cards: Vec<usize>,
    #[serde(default)]
    prerequisites: Vec<usize>,
}

/// Parst die direkte KI-Gruppierung (Android) zu Entwurfs-Skills samt Lücken.
pub fn apply_group_naming(
    subject: &str,
    topic: &str,
    cards: &[GraphCard],
    raw_llm: &str,
    old: Option<&KnowledgeGraph>,
    used: &mut HashSet<String>,
) -> Result<Vec<DraftSkill>, String> {
    let json_str = extract_json_object(raw_llm).ok_or_else(|| "Die KI lieferte kein JSON.".to_owned())?;
    let parsed: GroupResp = serde_json::from_str(json_str).map_err(|e| format!("Ungültiges JSON: {e}"))?;
    let by_id: HashMap<&str, &GraphCard> = cards.iter().map(|c| (c.id.as_str(), c)).collect();
    let old_by_id: HashMap<&str, &GraphSkill> =
        old.map(|g| g.skills.iter().map(|s| (s.id.as_str(), s)).collect()).unwrap_or_default();

    let mut assigned: HashSet<usize> = HashSet::new();
    let mut groups: Vec<(GroupSkillSpec, Vec<String>)> = Vec::new();
    for spec in parsed.skills {
        let ids: Vec<String> = spec
            .cards
            .iter()
            .copied()
            .filter(|&i| i < cards.len() && assigned.insert(i))
            .map(|i| cards[i].id.clone())
            .collect();
        if !ids.is_empty() {
            groups.push((spec, ids));
        }
    }
    let rest: Vec<String> = (0..cards.len()).filter(|i| !assigned.contains(i)).map(|i| cards[i].id.clone()).collect();
    if !rest.is_empty() {
        groups.push((
            GroupSkillSpec {
                title: format!("{topic} – Grundlagen"),
                description: String::new(),
                cards: Vec::new(),
                prerequisites: Vec::new(),
            },
            rest,
        ));
    }

    let sid = subject_id(subject);
    let tid = topic_id(subject, topic);
    let id_at: Vec<String> = groups
        .iter()
        .map(|(_, ids)| {
            if let Some(prev) = best_old_skill(old, None, None, ids, used) {
                used.insert(prev.id.clone());
                prev.id.clone()
            } else {
                let mut sorted = ids.clone();
                sorted.sort();
                format!("skill:{}", graph_hash(&format!("{subject}|{topic}|{}", sorted.join("|"))))
            }
        })
        .collect();

    let mut out = Vec::with_capacity(groups.len() + parsed.gaps.len().min(2));
    for (i, (spec, ids)) in groups.into_iter().enumerate() {
        let prev = old_by_id.get(id_at[i].as_str()).copied();
        let custom = prev.is_some_and(|p| p.custom_title);
        let title = if custom {
            prev.map(|p| p.title.clone()).unwrap_or_default()
        } else {
            let t = take_chars(&normalize_node_title(&spec.title), 60);
            if t.is_empty() { topic.to_owned() } else { t }
        };
        let description = take_chars(
            if spec.description.is_empty() {
                prev.map(|p| p.description.as_str()).unwrap_or("")
            } else {
                &spec.description
            },
            240,
        );
        let manual = prev.map(|p| p.manual_prereq_ids.clone()).unwrap_or_default();
        let mut prereqs: Vec<String> = spec.prerequisites.iter().filter_map(|&pi| id_at.get(pi).cloned()).collect();
        prereqs.extend(manual.iter().cloned());
        let prereq_ids = dedup_preserve(prereqs.into_iter().filter(|id| id != &id_at[i]));
        let page_ids = dedup_preserve(
            ids.iter().filter_map(|id| by_id.get(id.as_str()).and_then(|c| c.page_id.clone())),
        );
        out.push(DraftSkill {
            skill: GraphSkill {
                id: id_at[i].clone(),
                subject_id: sid.clone(),
                topic_id: tid.clone(),
                title,
                description,
                card_ids: ids,
                page_ids,
                prereq_ids,
                manual_prereq_ids: manual,
                related_ids: Vec::new(),
                gap: false,
                custom_title: custom,
                custom_subject: false,
                custom_topic: false,
            },
            topic_name: topic.to_owned(),
            center: None,
        });
    }

    for gap in parsed.gaps.into_iter().take(2) {
        let title = take_chars(&normalize_node_title(&gap.title), 60);
        if title.is_empty() {
            continue;
        }
        let description = take_chars(
            if gap.description.is_empty() {
                "Für dieses angrenzende Unterthema wurden keine Karten gefunden."
            } else {
                &gap.description
            },
            240,
        );
        let related_ids: Vec<String> = gap.connect_to.iter().filter_map(|&idx| id_at.get(idx).cloned()).collect();
        out.push(DraftSkill {
            skill: GraphSkill {
                id: format!("gap:{}", graph_hash(&format!("{subject}|{topic}|{}", title.to_lowercase()))),
                subject_id: sid.clone(),
                topic_id: tid.clone(),
                title,
                description,
                card_ids: Vec::new(),
                page_ids: Vec::new(),
                prereq_ids: Vec::new(),
                manual_prereq_ids: Vec::new(),
                related_ids,
                gap: true,
                custom_title: false,
                custom_subject: false,
                custom_topic: false,
            },
            topic_name: topic.to_owned(),
            center: None,
        });
    }
    Ok(out)
}

/// Entfernt Zyklen und ungültige Referenzen aus `prereq_ids`.
pub fn remove_cycles(skills: &mut [GraphSkill]) {
    let mut adj: HashMap<String, Vec<String>> =
        skills.iter().map(|s| (s.id.clone(), s.prereq_ids.clone())).collect();
    let valid: HashSet<String> = skills.iter().map(|s| s.id.clone()).collect();
    for s in skills.iter_mut() {
        let id = s.id.clone();
        let kept: Vec<String> = s
            .prereq_ids
            .iter()
            .filter(|p| valid.contains(p.as_str()) && p.as_str() != id.as_str() && !reaches(&adj, p, &id))
            .cloned()
            .collect();
        s.prereq_ids = kept.clone();
        adj.insert(id, kept);
    }
}

fn reaches(adj: &HashMap<String, Vec<String>>, from: &str, target: &str) -> bool {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut stack = vec![from];
    while let Some(cur) = stack.pop() {
        if cur == target {
            return true;
        }
        if !seen.insert(cur) {
            continue;
        }
        if let Some(nexts) = adj.get(cur) {
            for n in nexts {
                stack.push(n.as_str());
            }
        }
    }
    false
}

fn cosine(a: &[f32], b: &[f32]) -> f64 {
    let len = a.len().min(b.len());
    if len == 0 {
        return 0.0;
    }
    let mut dot = 0.0f64;
    let mut na = 0.0f64;
    let mut nb = 0.0f64;
    for i in 0..len {
        let x = f64::from(a[i]);
        let y = f64::from(b[i]);
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom == 0.0 { 0.0 } else { dot / denom }
}

fn pair_key(a: &str, b: &str) -> String {
    if a <= b { format!("{a}|{b}") } else { format!("{b}|{a}") }
}

fn build_bridges(drafts: &[DraftSkill], old: Option<&KnowledgeGraph>) -> Vec<GraphBridge> {
    let valid: HashSet<&str> = drafts.iter().map(|d| d.skill.id.as_str()).collect();
    let mut candidates: Vec<(&str, &str, f64)> = Vec::new();
    for i in 0..drafts.len() {
        let Some(ref ca) = drafts[i].center else { continue };
        for j in (i + 1)..drafts.len() {
            let Some(ref cb) = drafts[j].center else { continue };
            let score = cosine(ca, cb);
            if score >= 0.62 {
                candidates.push((&drafts[i].skill.id, &drafts[j].skill.id, score));
            }
        }
    }
    candidates.sort_by(|x, y| y.2.total_cmp(&x.2));

    let mut out: Vec<GraphBridge> = Vec::new();
    if let Some(old) = old {
        for edge in &old.bridges {
            if edge.manual && valid.contains(edge.a.as_str()) && valid.contains(edge.b.as_str()) {
                out.push(edge.clone());
            }
        }
    }
    for d in drafts {
        if !d.skill.gap {
            continue;
        }
        for rel in &d.skill.related_ids {
            let key = pair_key(&d.skill.id, rel);
            out.push(GraphBridge {
                id: format!("bridge:{}", graph_hash(&key)),
                a: d.skill.id.clone(),
                b: rel.clone(),
                score: 1.0,
                gap: true,
                manual: false,
            });
        }
    }
    let max_semantic = 36usize.min(drafts.len() * 2);
    let mut degree: HashMap<&str, usize> = HashMap::new();
    let mut semantic_count = 0usize;
    for (a, b, score) in candidates {
        if *degree.get(a).unwrap_or(&0) >= 3 || *degree.get(b).unwrap_or(&0) >= 3 {
            continue;
        }
        *degree.entry(a).or_insert(0) += 1;
        *degree.entry(b).or_insert(0) += 1;
        let key = pair_key(a, b);
        out.push(GraphBridge {
            id: format!("bridge:{}", graph_hash(&key)),
            a: a.to_owned(),
            b: b.to_owned(),
            score,
            gap: false,
            manual: false,
        });
        semantic_count += 1;
        if semantic_count >= max_semantic {
            break;
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    out.into_iter().filter(|e| seen.insert(pair_key(&e.a, &e.b))).collect()
}

/// Setzt alle Entwurfs-Skills zum fertigen, zyklusfreien `KnowledgeGraph` zusammen (Deduplizierung,
/// Zyklus-Entfernung, Brücken, Fächer- und Themenlisten).
pub fn finalize_graph(
    group_subjects: &[String],
    drafts: Vec<DraftSkill>,
    old: Option<&KnowledgeGraph>,
    updated: String,
    model: String,
    source_fingerprint: String,
) -> KnowledgeGraph {
    let mut unique_map: IndexMap<String, DraftSkill> = IndexMap::new();
    for d in drafts {
        unique_map.insert(d.skill.id.clone(), d);
    }
    let mut unique: Vec<DraftSkill> = unique_map.into_values().collect();
    let mut skills: Vec<GraphSkill> = unique.iter().map(|d| d.skill.clone()).collect();
    remove_cycles(&mut skills);
    for (d, s) in unique.iter_mut().zip(skills.iter()) {
        d.skill = s.clone();
    }
    let bridges = build_bridges(&unique, old);

    let mut subjects_map: IndexMap<String, GraphSubject> = IndexMap::new();
    for name in group_subjects {
        let id = subject_id(name);
        subjects_map.entry(id.clone()).or_insert_with(|| GraphSubject { id, name: name.clone() });
    }
    let mut topics_map: IndexMap<String, GraphTopic> = IndexMap::new();
    for d in &unique {
        let name = if d.topic_name.is_empty() { "Grundlagen".to_owned() } else { d.topic_name.clone() };
        topics_map.entry(d.skill.topic_id.clone()).or_insert_with(|| GraphTopic {
            id: d.skill.topic_id.clone(),
            subject_id: d.skill.subject_id.clone(),
            name,
        });
    }

    KnowledgeGraph {
        v: GRAPH_VERSION,
        updated,
        model,
        source_fingerprint,
        subjects: subjects_map.into_values().collect(),
        topics: topics_map.into_values().collect(),
        skills,
        bridges,
    }
}

fn dedup_preserve(iter: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in iter {
        if seen.insert(item.clone()) {
            out.push(item);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_wie_js_und_kotlin() {
        assert_eq!(graph_hash(""), "ztntfp");
        assert_eq!(subject_id("Mathematik"), format!("sub:{}", graph_hash("mathematik")));
        assert_eq!(topic_id("Mathematik", "Analysis"), format!("topic:{}", graph_hash("mathematik|analysis")));
    }

    #[test]
    fn normalisierung_und_fallback() {
        assert_eq!(normalize_subject("mathe"), "Mathematik");
        assert_eq!(normalize_subject("Info"), "Informatik");
        assert_eq!(normalize_topic("Stoch", "Mathematik"), "Stochastik");
        assert_eq!(normalize_topic("Mathematik", "Mathematik"), "Grundlagen");
        assert_eq!(normalize_node_title("Wie man Integrale berechnen"), "Integrale");

        let f = fallback_taxonomy("Geo::Vektoren");
        assert_eq!(f.subject, "Mathematik");
        assert_eq!(f.topic, "Vektoren");
        let f2 = fallback_taxonomy("Biologie");
        assert_eq!(f2.subject, "Biologie");
        assert_eq!(f2.topic, "Grundlagen");
    }

    #[test]
    fn taxonomie_prompt_und_antwort_mit_fallback() {
        let cards = vec![
            GraphCard { id: "1".into(), deck: "Mathe::Analysis".into(), front: "Ableitung von x^2".into(), back: "2x".into(), page_id: None },
            GraphCard { id: "2".into(), deck: "Bio".into(), front: "Mitose".into(), back: "Zellteilung".into(), page_id: None },
        ];
        let p = taxonomy_prompt(&cards);
        assert_eq!(p.decks, vec!["Mathe::Analysis", "Bio"]);
        assert!(p.prompt.contains("D0 [Mathe::Analysis]:"));
        let res = parse_taxonomy_response("```json\n{\"decks\":[{\"index\":0,\"subject\":\"mathe\",\"topic\":\"calculus\"}]}\n```", &p.decks);
        assert_eq!(res[0], DeckTaxonomy { deck: "Mathe::Analysis".into(), subject: "Mathematik".into(), topic: "Analysis".into() });
        assert_eq!(res[1], DeckTaxonomy { deck: "Bio".into(), subject: "Biologie".into(), topic: "Bio".into() });
    }

    #[test]
    fn zyklen_entfernen_und_bruecken_bauen() {
        let cards = vec![
            GraphCard { id: "c1".into(), deck: "Mathe".into(), front: "f1".into(), back: "b1".into(), page_id: Some("p1".into()) },
            GraphCard { id: "c2".into(), deck: "Mathe".into(), front: "f2".into(), back: "b2".into(), page_id: None },
        ];
        let clusters = vec![
            ClusterInput { ids: vec!["c1".into()], center: Some(vec![1.0, 0.0]) },
            ClusterInput { ids: vec!["c2".into()], center: Some(vec![0.9, 0.1]) },
        ];
        let mut used = HashSet::new();
        let plan = plan_cluster_naming("Mathematik", "Analysis", &clusters, &cards, None, &mut used);
        assert!(plan.prompt.is_some());
        let raw = r#"{"skills":[{"cluster":0,"topic":"Analysis","title":"Ableitung","description":"d1","prerequisites":[1]},{"cluster":1,"topic":"Analysis","title":"Integral","description":"d2","prerequisites":[0]}],"gaps":[{"topic":"Analysis","title":"Grenzwerte","description":"fehlt","connectTo":[0]}]}"#;
        let drafts = apply_cluster_naming("Mathematik", "Analysis", &clusters, &plan.matched_ids, &cards, Some(raw), None).unwrap();
        let g = finalize_graph(&["Mathematik".into()], drafts, None, "2026-12-10T00:00:00Z".into(), "m".into(), "fp".into());
        assert_eq!(g.v, 5);
        assert_eq!(g.subjects.len(), 1);
        assert_eq!(g.topics.len(), 1);
        assert_eq!(g.skills.len(), 3);
        // Zyklus aufgebrochen: höchstens eine Richtung bleibt
        let a_has_b = g.skills[0].prereq_ids.contains(&g.skills[1].id);
        let b_has_a = g.skills[1].prereq_ids.contains(&g.skills[0].id);
        assert!(!(a_has_b && b_has_a));
        // Lücken-Brücke + semantische Brücke vorhanden
        assert!(g.bridges.iter().any(|b| b.gap));
        assert!(g.bridges.iter().any(|b| !b.gap && b.score >= 0.62));
    }

    #[test]
    fn group_naming_ordnet_restkarten_zu() {
        let cards = vec![
            GraphCard { id: "c1".into(), deck: "Info".into(), front: "A".into(), back: "".into(), page_id: None },
            GraphCard { id: "c2".into(), deck: "Info".into(), front: "B".into(), back: "".into(), page_id: None },
        ];
        let mut used = HashSet::new();
        let raw = r#"{"skills":[{"title":"Bäume lernen","description":"d","cards":[0],"prerequisites":[]}],"gaps":[]}"#;
        let drafts = apply_group_naming("Informatik", "Algorithmen", &cards, raw, None, &mut used).unwrap();
        assert_eq!(drafts.len(), 2);
        assert_eq!(drafts[0].skill.title, "Bäume");
        assert_eq!(drafts[1].skill.card_ids, vec!["c2"]);
    }
}

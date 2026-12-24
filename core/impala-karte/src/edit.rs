//! Bearbeiten des gespeicherten Graphen. Gerechnet wird auf dem JSON-Objekt, damit unbekannte Felder
//! anderer Versionen erhalten bleiben.

use serde_json::{Value, json};

use impala_model::graph::graph_hash;

const MAX_TITLE: usize = 60;

fn skill<'a>(graph: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    graph.get_mut("skills")?.as_array_mut()?.iter_mut().find(|s| s["id"] == id)
}

/// Unterthema umbenennen und einem anderen Thema zuordnen; leerer Titel lässt den Namen stehen.
/// `false`: Unterthema unbekannt.
pub fn save_skill(graph: &mut Value, id: &str, title: &str, topic_id: &str, now: &str) -> bool {
    let subject = graph["topics"]
        .as_array()
        .and_then(|ts| ts.iter().find(|t| t["id"] == topic_id))
        .map(|t| t["subjectId"].clone());
    let Some(s) = skill(graph, id) else { return false };
    let title: String = title.trim().chars().take(MAX_TITLE).collect();
    if !title.is_empty() && s["title"] != title.as_str() {
        s["title"] = title.into();
        s["customTitle"] = true.into();
    }
    if let Some(subject) = subject
        && (s["topicId"] != topic_id || s["subjectId"] != subject)
    {
        s["topicId"] = topic_id.into();
        s["subjectId"] = subject;
        s["customTopic"] = true.into();
        s["customSubject"] = true.into();
    }
    graph["updated"] = now.into();
    true
}

/// Zwei Unterthemen verbinden: `from` als Voraussetzung für `to` oder beide als verwandt.
/// `false`: unbekannt, gleich oder die Voraussetzung ergäbe einen Kreis.
pub fn link(graph: &mut Value, from: &str, to: &str, prereq: bool, now: &str) -> bool {
    if from == to || skill(graph, from).is_none() || skill(graph, to).is_none() {
        return false;
    }
    if prereq {
        if needs(graph, from, to) {
            return false;
        }
        let Some(target) = skill(graph, to) else { return false };
        for key in ["prereqIds", "manualPrereqIds"] {
            if !target[key].is_array() {
                target[key] = json!([]);
            }
            if let Some(list) = target[key].as_array_mut().filter(|l| !l.iter().any(|v| v == from)) {
                list.push(from.into());
            }
        }
    } else {
        if !graph["bridges"].is_array() {
            graph["bridges"] = json!([]);
        }
        let (a, b) = if from < to { (from, to) } else { (to, from) };
        let same = |e: &Value| (e["a"] == a && e["b"] == b) || (e["a"] == b && e["b"] == a);
        if let Some(list) = graph["bridges"].as_array_mut().filter(|l| !l.iter().any(same)) {
            let id = format!("bridge:{}", graph_hash(&format!("{a}|{b}")));
            list.push(json!({ "id": id, "a": from, "b": to, "manual": true, "score": 1 }));
        }
    }
    graph["updated"] = now.into();
    true
}

/// Setzt `id` (auch über Umwege) `wanted` voraus?
fn needs(graph: &Value, id: &str, wanted: &str) -> bool {
    let Some(skills) = graph["skills"].as_array() else { return false };
    let mut open = vec![id];
    let mut seen: Vec<&str> = Vec::new();
    while let Some(id) = open.pop() {
        if id == wanted {
            return true;
        }
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        let prereqs = skills.iter().find(|s| s["id"] == id).and_then(|s| s["prereqIds"].as_array());
        open.extend(prereqs.into_iter().flatten().filter_map(Value::as_str));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph() -> Value {
        json!({
            "v": 5, "neu": 1,
            "topics": [{ "id": "t1", "subjectId": "m" }, { "id": "t2", "subjectId": "p" }],
            "skills": [
                { "id": "a", "title": "A", "topicId": "t1", "subjectId": "m", "fremd": true },
                { "id": "b", "title": "B", "topicId": "t1", "subjectId": "m", "prereqIds": ["a"] },
            ],
        })
    }

    #[test]
    fn speichern_behaelt_fremde_felder() {
        let mut g = graph();
        assert!(save_skill(&mut g, "a", " Neu ", "t2", "jetzt"));
        let s = &g["skills"][0];
        assert_eq!(
            (&s["title"], &s["subjectId"], &s["customTopic"], &s["fremd"]),
            (&json!("Neu"), &json!("p"), &json!(true), &json!(true))
        );
        assert_eq!((&g["neu"], &g["updated"]), (&json!(1), &json!("jetzt")));
        assert!(!save_skill(&mut g, "x", "X", "t1", "jetzt"));
    }

    #[test]
    fn verbinden_ohne_kreis_und_doppelte() {
        let mut g = graph();
        assert!(!link(&mut g, "b", "a", true, "n"), "Kreis");
        assert!(!link(&mut g, "a", "a", false, "n"));
        assert!(link(&mut g, "a", "b", true, "n"));
        assert_eq!(g["skills"][1]["prereqIds"], json!(["a"]));
        assert_eq!(g["skills"][1]["manualPrereqIds"], json!(["a"]));
        assert!(link(&mut g, "b", "a", false, "n") && link(&mut g, "a", "b", false, "n"));
        assert_eq!(g["bridges"].as_array().map(Vec::len), Some(1));
    }
}

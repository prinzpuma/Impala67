//! Karten aus einem echten Zustand: Lernstand, Verweise, Aufbau.

use impala_karte::{Kind, LinkKind, page_map, topic_map};
use impala_model::Model;
use serde_json::{Value, json};

const NOW: i64 = 1_767_225_600_000; // 2026-01-01

fn model(events: Vec<(&str, Value)>) -> Model {
    let mut m = Model::new();
    for (i, (kind, payload)) in events.into_iter().enumerate() {
        m.apply_local(Model::local_event(kind, payload, &format!("e{i}"), "2026-01-01T00:00:00.000Z"));
    }
    m
}

fn page(id: &str, title: &str, parent: Option<&str>, content: &str) -> (&'static str, Value) {
    ("pageCreate", json!({ "id": id, "title": title, "parentId": parent, "content": content }))
}

fn learned(id: &str, due: &str) -> (&'static str, Value) {
    let srs = json!({ "state": "review", "stability": 60, "difficulty": 5, "reps": 3, "lapses": 0, "step": 0,
        "last": "2025-12-30T00:00:00.000Z", "due": due });
    ("cardReviewUndo", json!({ "id": id, "srs": srs }))
}

#[test]
fn themen_mit_lernstand_ohne_archivierte_karten() {
    let card = |id: &str| ("cardCreate", json!({ "id": id, "front": id, "back": "", "deck": "Mathe" }));
    let skill = |id: &str, cards: Value, prereq: Value, gap: bool| json!({ "id": id, "subjectId": "s", "topicId": "t", "title": id, "cardIds": cards, "prereqIds": prereq, "gap": gap });
    let graph = json!({
        "v": 5,
        "subjects": [{ "id": "s", "name": "Mathematik" }],
        "topics": [{ "id": "t", "subjectId": "s", "name": "Analysis" }],
        "skills": [
            skill("fällig", json!(["c4"]), json!(["gelernt"]), false),
            skill("gelernt", json!(["c1", "c2", "c3"]), json!([]), false),
            skill("leer", json!(["weg"]), json!([]), false),
            skill("lücke", json!([]), json!(["fällig"]), true),
        ],
        "bridges": [{ "id": "b", "a": "gelernt", "b": "lücke" }, { "id": "b2", "a": "gelernt", "b": "leer" }],
    });
    let later = "2026-02-20T00:00:00.000Z";
    let m = model(vec![
        card("c1"),
        card("c2"),
        card("c3"),
        card("c4"),
        card("weg"),
        ("cardTrash", json!({ "id": "weg" })),
        learned("c1", later),
        learned("c2", later),
        learned("c3", later),
        learned("c4", "2025-12-31T00:00:00.000Z"),
        ("settingsSet", json!({ "knowledgeGraph": graph })),
    ]);
    let map = topic_map(m.state(), NOW).expect("Karte");
    // Der Weg beginnt bei der Voraussetzung, obwohl sie später gespeichert ist.
    let nodes: Vec<_> = map.nodes.iter().map(|n| (n.id.as_str(), n.kind, n.due)).collect();
    assert_eq!(nodes, [("gelernt", Kind::Mastered, 0), ("fällig", Kind::Fragile, 1), ("lücke", Kind::Gap, 0)]);
    assert_eq!(map.next, Some(1));
    let kinds: Vec<_> = map.edges.iter().map(|e| (e.a, e.b, e.kind)).collect();
    assert_eq!(kinds, [(0, 1, LinkKind::Prereq), (1, 2, LinkKind::Prereq), (0, 2, LinkKind::Bridge)]);
    assert_eq!(map.regions.len(), 2);
    assert_eq!((map.regions[0].color, map.regions[1].parent), (1, Some(0)));
    assert!(topic_map(model(vec![]).state(), NOW).is_none());
}

#[test]
fn seiten_mit_ordnern_und_erwaehnungen() {
    let m = model(vec![
        page("a", "Analysis", None, "siehe rotor"),
        page("b", "Blätter", Some("a"), ""),
        page("c", "Tor", Some("b"), "Der ROTOR und die Analysis, nochmal Analysis"),
        page("d", "Rotor", None, "Rotor"),
        page("e", "Rot", None, "ab"),
        page("f", "ab", None, ""),
    ]);
    let map = page_map(m.state()).expect("Karte");
    let id = |i: u32| map.nodes[i as usize].id.as_str();
    let mut links: Vec<_> = map.edges.iter().map(|e| (id(e.a), id(e.b))).collect();
    links.sort_unstable();
    // „Rot“ und „Tor“ stecken in „Rotor“, wie bei den Rückverweisen; die eigene Seite zählt nicht.
    assert_eq!(
        links,
        [("a", "c"), ("a", "d"), ("a", "e"), ("c", "a"), ("c", "d"), ("c", "e"), ("d", "c"), ("d", "e"), ("e", "f"),]
    );
    let names: Vec<_> = map.regions.iter().map(|r| (r.name.as_str(), r.count)).collect();
    assert_eq!(names, [("Analysis", 3), ("", 1), ("Blätter", 2), ("Einzelne Seiten", 3), ("Notizen", 3)]);
    assert!(map.regions.iter().all(|r| r.outline.len() == 1));
    assert!(map.nodes.iter().all(|n| n.x > 0.0 && n.y > 0.0 && n.x < map.size[0] && n.y < map.size[1]));
}

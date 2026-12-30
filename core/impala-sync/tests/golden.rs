//! Vergleich mit dem JS-Original: Die Golden-Files enthalten Event-Listen und die Indizes,
//! die `compactEvents` aus `web/compact-events.js` behielt (eingefrorener letzter JS-Stand; die PWA kompaktiert seit dem Umbau in Rust).

use impala_sync::{Event, Field, JsLike, Kind, Unsupported, compact, decode};
use serde_json::Value;

/// JSON als JS-Wert gelesen.
struct Json<'a>(&'a Value);

impl<'a> JsLike for Json<'a> {
    fn kind(&self) -> Kind {
        match self.0 {
            Value::Null => Kind::Nullish,
            Value::Bool(false) => Kind::Falsy,
            Value::Number(n) if n.as_f64() == Some(0.0) => Kind::Falsy,
            Value::String(_) => Kind::Str,
            Value::Array(_) => Kind::Array,
            Value::Object(_) => Kind::Object,
            _ => Kind::Other,
        }
    }
    fn get(&self, field: Field) -> Self {
        Json(self.0.get(field.name()).unwrap_or(&Value::Null))
    }
    fn as_str(&self) -> Option<String> {
        self.0.as_str().map(str::to_owned)
    }
    fn as_f64(&self) -> Option<f64> {
        self.0.as_f64()
    }
    fn keys(&self) -> Vec<String> {
        self.0.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default()
    }
    fn items(&self) -> Vec<Self> {
        self.0.as_array().map(|a| a.iter().map(Json).collect()).unwrap_or_default()
    }
}

fn parse(json: &str) -> Result<Vec<Event>, Unsupported> {
    let value: Value = serde_json::from_str(json).unwrap();
    value.as_array().unwrap().iter().map(|ev| decode(&Json(ev))).collect()
}

#[test]
fn matches_js_compaction() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/compact");
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    assert!(files.len() >= 5, "Golden-Files fehlen in {dir}");
    for file in files {
        let golden: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let events = parse(&golden["events"].to_string()).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let kept: Vec<usize> =
            golden["kept"].as_array().unwrap().iter().map(|i| i.as_u64().unwrap() as usize).collect();
        // Abweichung (bewusst): Der Seitenverlauf reicht weiter zurück, JS behielt nur die 10 jüngsten Stände.
        // Und Patches, die den Ort setzen, bleiben immer.
        let (same, older): (Vec<_>, Vec<_>) = compact(&events).into_iter().partition(|i| kept.contains(i));
        assert_eq!(same, kept, "{}", file.display());
        for i in older {
            let patch = &golden["events"][i]["payload"]["patch"];
            let places = ["deck", "parentId", "workspaceId", "trashed", "archived"];
            let moved = places.iter().any(|k| patch.get(k).is_some());
            assert!(patch["content"].is_string() || moved, "{} {i}", file.display());
        }
    }
}

/// Aus „Alt“ gerettet, „Alt“ gelöscht, später weitergezogen: Der erste Umzug muss bleiben.
#[test]
fn umzuege_ueberleben_das_verdichten() {
    let ev = |t: u32, kind: &str, payload: Value| serde_json::json!({ "id": format!("e{t}"), "t": format!("2026-01-01T00:00:0{t}.000Z"), "type": kind, "payload": payload });
    let to = |deck: &str| serde_json::json!({ "id": "k", "patch": { "deck": deck, "front": "f" } });
    let events = [
        ev(0, "cardCreate", serde_json::json!({ "id": "k", "deck": "Alt" })),
        ev(1, "cardUpdate", to("Neu")),
        ev(2, "deckDelete", serde_json::json!({ "name": "Alt" })),
        ev(3, "cardUpdate", to("Neu::Teil")),
        ev(4, "cardUpdate", serde_json::json!({ "id": "k", "patch": { "front": "a" } })),
        ev(5, "cardUpdate", serde_json::json!({ "id": "k", "patch": { "front": "b" } })),
    ];
    assert_eq!(impala_sync::compact_values(&events).unwrap(), [0, 1, 2, 3, 5]);
}

#[test]
fn shapes_only_js_handles_are_rejected() {
    for json in [
        r#"[{"type":"pageUpdate","payload":{"id":"a"}}]"#,
        r#"[{"t":5,"type":"pageUpdate"}]"#,
        r#"[{"t":"x","seq":1.5}]"#,
        r#"[{"t":"x","type":"pageUpdate","payload":{"patch":{}}}]"#,
        r#"[{"t":"x","type":"pageUpdate","payload":{"id":"a","patch":"text"}}]"#,
        r#"[{"t":"x","type":"uiTreeSet","payload":{"key":3}}]"#,
        r#"[{"t":"x","type":"heftOps","payload":{"ops":{"0":{}}}}]"#,
        r#"[{"t":"x","type":"heftSnap","payload":{"doc":{"pages":[null]}}}]"#,
        r#"[{"t":"x","type":"heftBlob","payload":{"hash":7}}]"#,
        r#"[{"t":"x","type":"chatUpsert","payload":{"id":"c","updated":12}}]"#,
        r#"[{"t":"x","type":"settingsSet","payload":[1]}]"#,
    ] {
        assert!(parse(json).is_err(), "sollte abgelehnt werden: {json}");
    }
}

#[test]
fn unrelated_events_may_have_any_shape() {
    let events =
        parse(r#"[{"t":"a","type":"teleEvent","payload":{"id":5,"key":{},"ops":3}},{"t":"b","type":7,"payload":"x"}]"#)
            .unwrap();
    assert_eq!(compact(&events), vec![0, 1]);
}

#[test]
fn compares_strings_like_javascript() {
    // UTF-16-Ordnung: U+1F600 (Surrogat 0xD83D) liegt in JS vor U+FF5E – in UTF-8 umgekehrt.
    let events = parse(r#"[{"t":"😀","seq":1,"type":"settingsSet","payload":{"a":1}},{"t":"～","seq":2,"type":"settingsSet","payload":{"a":2}}]"#).unwrap();
    assert_eq!(compact(&events), vec![1]);
}

#[test]
fn images_no_heft_shows_fall_away_after_grace() {
    // A: alt, entfernt (nur im alten i+ referenziert) · B: alt, im Heft sichtbar · C: neu (Schonfrist).
    let events = parse(
        r#"[
        {"t":"2026-01-01","seq":1,"type":"heftBlob","payload":{"hash":"A"}},
        {"t":"2026-01-01","seq":2,"type":"heftBlob","payload":{"hash":"B"}},
        {"t":"2026-01-02","seq":3,"type":"heftOps","payload":{"pageId":"h","ops":[{"t":"i+","p":"p","o":{"id":"a","ref":"A"}},{"t":"i+","p":"p","o":{"id":"b","ref":"B"}}]}},
        {"t":"2026-01-03","seq":4,"type":"heftOps","payload":{"pageId":"h","ops":[{"t":"i-","p":"p","ids":["a"]}]}},
        {"t":"2026-03-01","seq":5,"type":"heftBlob","payload":{"hash":"C"}}
    ]"#,
    )
    .unwrap();
    // Alte Regel: A hängt am alten i+ und bleibt; C (noch von nichts referenziert) fällt sofort.
    assert_eq!(compact(&events), vec![0, 1, 2, 3]);
    let live: std::collections::HashSet<String> = ["B".to_owned()].into();
    let keep = impala_sync::BlobKeep { live: &live, since: "2026-02-01" };
    assert_eq!(impala_sync::compact_with(&events, Some(&keep)), vec![1, 2, 3, 4]);
    // In der Schonfrist zählt auch das alte i+ noch.
    let keep = impala_sync::BlobKeep { live: &live, since: "2026-01-01" };
    assert_eq!(impala_sync::compact_with(&events, Some(&keep)), vec![0, 1, 2, 3, 4]);
}

#[test]
fn json_adapter_matches_test_adapter() {
    // Die öffentliche JSON-Hülle des Crates entscheidet wie die Test-Hülle oben.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/compact");
    for file in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
        let golden: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let events = golden["events"].as_array().unwrap();
        let kept = compact(&parse(&golden["events"].to_string()).unwrap());
        assert_eq!(impala_sync::compact_values(events).unwrap(), kept, "{}", file.display());
    }
}

#[test]
fn seitenverlauf_reicht_ueber_tage() {
    // Je Tag zwei Stunden mit je 20 Tipp-Pausen, über 40 Tage.
    let mut events = Vec::new();
    for day in 0..40 {
        for hour in [8, 17] {
            for minute in 0..20 {
                let t = format!("2026-{:02}-{:02}T{hour:02}:{minute:02}:00.000Z", 3 + day / 28, 1 + day % 28);
                let ev = serde_json::json!({ "id": t, "t": t, "seq": events.len(), "type": "pageUpdate",
                    "payload": { "id": "p", "patch": { "content": t } } });
                events.push(ev);
            }
        }
    }
    let decoded = |list: &[serde_json::Value]| -> Vec<Event> { list.iter().map(|e| decode(&Json(e)).unwrap()).collect() };
    let kept = compact(&decoded(&events));
    // Die 10 jüngsten, die frühere Stunde des letzten Tags, 29 Tage davor mit ihrem letzten Stand.
    assert_eq!(kept.len(), 10 + 1 + 29);
    assert!(kept[..29].iter().all(|i| i % 40 == 39));
    // Ein zweiter Lauf wirft nichts mehr weg.
    let again: Vec<_> = kept.iter().map(|&i| events[i].clone()).collect();
    assert_eq!(compact(&decoded(&again)).len(), kept.len());
}

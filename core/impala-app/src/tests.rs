//! Abläufe der Sitzung ohne UniFFI: schreiben, melden, neu laden, Speicher pflegen.

use std::sync::{Arc, Mutex};

use impala_storage::{PartKind, Storage, StorageExt};
use serde_json::json;

use super::*;

#[test]
fn eigene_aenderungen_werden_gesammelt() {
    let mut s = Session::open_in_memory().unwrap();
    assert!(s.take_changes().everything, "Start meldet alles");
    s.dispatch("pageCreate", json!({ "id": "p", "title": "A", "content": "" })).unwrap();
    s.dispatch("pageUpdate", json!({ "id": "p", "patch": { "content": "Text" } })).unwrap();
    let got = s.take_changes();
    assert_eq!(got.pages, ["p"]);
    assert!(got.pages_meta && !got.remote && !got.everything);
    // Nur Inhalt: Seite gemeldet, aber nichts für Listen und Kopfzeilen.
    s.dispatch("pageUpdate", json!({ "id": "p", "patch": { "content": "Mehr" } })).unwrap();
    let got = s.take_changes();
    assert_eq!(got.pages, ["p"]);
    assert!(!got.pages_meta);
    assert!(s.pending.is_empty());
}

#[test]
fn geraete_id_bleibt_und_neu_laden_behaelt_den_zustand() {
    let mut s = Session::open_in_memory().unwrap();
    let id = s.device_id();
    assert_eq!(s.device_id(), id);
    s.dispatch("pageCreate", json!({ "id": "p", "title": "A", "content": "" })).unwrap();
    s.reload().unwrap();
    assert_eq!(s.load.event_count, 1);
    assert!(!s.load.checkpoint_used);
    assert_eq!(s.model.state().page_info("p").and_then(|p| p.title.clone()), Some(json!("A")));
}

#[test]
fn eigene_events_gehen_an_den_verbundenen_sync() {
    let mut s = Session::open_in_memory().unwrap();
    let sent = Arc::new(Mutex::new(Vec::new()));
    let log = sent.clone();
    s.connect_sink(1, Box::new(move |ev| log.lock().unwrap().push(ev)));
    let id = s.dispatch("pageCreate", json!({ "id": "h", "title": "H", "kind": "heft" })).unwrap();
    s.take_changes();
    let add = HeftOp::PageAdd { at: None, page: "p1".into(), paper: None, height: None };
    s.heft_ops("h", vec![add]).unwrap();
    assert_eq!(s.take_changes().hefte, ["h"]);
    {
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 2);
        assert_eq!((sent[0]["id"].as_str(), sent[0]["type"].as_str()), (Some(id.as_str()), Some("pageCreate")));
        // Heft-Änderung nur als Kurzform ohne die Operationen.
        assert_eq!(sent[1]["type"], "heftOps");
        assert_eq!(sent[1]["payload"], json!({ "pageId": "h" }));
        assert!(sent[1]["seq"].as_u64().unwrap() > 0);
    }
    // Ein älterer Empfänger meldet einen neueren nicht ab.
    s.disconnect_sink(2);
    s.dispatch("pageUpdate", json!({ "id": "h", "patch": { "title": "I" } })).unwrap();
    s.disconnect_sink(1);
    s.dispatch("pageUpdate", json!({ "id": "h", "patch": { "title": "J" } })).unwrap();
    assert_eq!(sent.lock().unwrap().len(), 3);
}

#[test]
fn verwaiste_heft_bilder_fallen_nach_der_schonfrist() {
    let mut s = Session::open_in_memory().unwrap();
    let old = |id: &str, kind: &str, payload: Value| {
        json!({ "id": id, "t": "2020-01-01T00:00:00.000Z", "type": kind, "payload": payload })
            .as_object()
            .cloned()
            .unwrap()
    };
    let ops = |id: &str, ops: Value| old(id, "heftOps", json!({ "pageId": "h", "ops": ops }));
    s.storage
        .add_events(vec![
            old("p", "pageCreate", json!({ "id": "h", "title": "H", "kind": "heft" })),
            old("a", "heftBlob", json!({ "hash": "A", "data": "data:A" })),
            old("b", "heftBlob", json!({ "hash": "B", "data": "data:B" })),
            ops("o1", json!([{ "t": "pg+", "page": { "id": "p" } },
                             { "t": "i+", "p": "p", "o": { "id": "ia", "ref": "A", "x": 0, "y": 0, "w": 1, "h": 1 } },
                             { "t": "i+", "p": "p", "o": { "id": "ib", "ref": "B", "x": 0, "y": 0, "w": 1, "h": 1 } }])),
            ops("o2", json!([{ "t": "i-", "p": "p", "ids": ["ia"] }])),
        ])
        .unwrap();
    s.reload().unwrap();
    assert!(s.model.has_heft_blob("A"));
    assert_eq!(s.storage_check().unwrap().orphan_images, 1);
    assert!(s.compact_local(true).unwrap() >= 1);
    assert!(!s.model.has_heft_blob("A"), "vergessen");
    assert!(s.model.has_heft_blob("B"), "sichtbar, bleibt");
    assert_eq!(s.storage.part(PartKind::HeftBlob, "A").unwrap(), None);
    assert_eq!(s.storage.part(PartKind::HeftBlob, "B").unwrap().as_deref(), Some("data:B"));
    assert!(s.storage_check().unwrap().ok());
    // Nicht fällig: nichts zu tun.
    assert_eq!(s.compact_local(false).unwrap(), 0);
}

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
fn heft_zeitpunkt_ueberlebt_checkpoint_und_neustart() {
    let mut s = Session::open_in_memory().unwrap();
    s.dispatch("pageCreate", json!({ "id": "h", "title": "H", "kind": "heft" })).unwrap();
    s.dispatch("pageCreate", json!({ "id": "n", "title": "N" })).unwrap();
    s.heft_ops("h", vec![HeftOp::PageAdd { at: None, page: "p1".into(), paper: None, height: None }]).unwrap();
    let first = |s: &Session| s.model.recent_pages(1, |_| true).first().map(|p| p.id().to_owned());
    assert_eq!(first(&s).as_deref(), Some("h"));
    let Session { model, storage, .. } = &mut s;
    model.save_checkpoint(storage).unwrap();
    s.reload().unwrap();
    assert!(s.load.checkpoint_used);
    assert_eq!(first(&s).as_deref(), Some("h"));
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
            ops(
                "o1",
                json!([{ "t": "pg+", "page": { "id": "p" } },
                             { "t": "i+", "p": "p", "o": { "id": "ia", "ref": "A", "x": 0, "y": 0, "w": 1, "h": 1 } },
                             { "t": "i+", "p": "p", "o": { "id": "ib", "ref": "B", "x": 0, "y": 0, "w": 1, "h": 1 } }]),
            ),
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

// ---------------------------------------------------------------------------
// Fremd-Import, Konflikte, Sync- und Drive-Ablage

/// Führt ein Future der Ablagen aus (sie warten nie: SQLite antwortet sofort).
fn run<F: std::future::Future>(f: F) -> F::Output {
    use std::task::{Context, Poll, Waker};
    let mut f = std::pin::pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

fn remote_update(id: &str, page: &str, content: &str, t: &str) -> serde_json::Value {
    json!({ "id": id, "t": t, "type": "pageUpdate", "payload": { "id": page, "patch": { "content": content } } })
}

fn content(s: &Session, id: &str) -> String {
    s.model.state().pages.get(id).unwrap().content().to_owned()
}

#[test]
fn fremder_import_mit_konflikt_und_entscheidung() {
    use impala_model::conflict::Resolution;
    let mut s = Session::open_in_memory().unwrap();
    s.dispatch("pageCreate", json!({ "id": "p", "title": "Notiz", "content": "" })).unwrap();
    s.dispatch("pageUpdate", json!({ "id": "p", "patch": { "content": "lokal" } })).unwrap();
    s.take_changes();

    // Fremder Stand, später datiert: gewinnt; der lokale wird zur Konfliktkopie.
    let payload =
        json!({ "app": "impala67", "events": [remote_update("f1", "p", "fremd", "2099-01-01T00:00:00.000Z")] });
    let found = s.import_remote(&payload, 0, "test", true).unwrap();
    // Geschrieben: das fremde Event und die Konfliktkopie.
    assert_eq!((found.imported_count, found.conflicts.len()), (2, 1));
    assert_eq!(content(&s, "p"), "fremd");
    assert!(s.take_changes().remote, "Fremd-Änderung wird gemeldet");
    // Derselbe Import noch einmal: nichts Neues.
    assert_eq!(s.import_remote(&payload, 0, "test", true).unwrap().imported_count, 0);

    let open = s.open_conflicts();
    assert_eq!(open.len(), 1);
    let key = open[0].key();
    assert!(matches!(s.resolve_conflict("nope", Resolution::KeepWinner), Err(AppError::Rule(_))));
    s.resolve_conflict(&key, Resolution::UseLoser).unwrap();
    assert_eq!(content(&s, "p"), "lokal");
    assert!(s.open_conflicts().is_empty());
    assert!(s.resolve_conflict(&key, Resolution::KeepWinner).is_err(), "schon entschieden");
}

#[test]
fn verspaetetes_fremd_event_wird_sortiert_nachgeladen() {
    let mut s = Session::open_in_memory().unwrap();
    s.dispatch("pageCreate", json!({ "id": "p", "title": "A", "content": "neu" })).unwrap();
    assert!(!s.settle_remote(), "ohne Import nichts zu tun");
    // Älter als die eigene Änderung: angewandt außer der Reihe, danach sortiert neu geladen.
    let payload = json!({ "app": "impala67", "events": [remote_update("f1", "p", "alt", "2000-01-01T00:00:00.000Z")] });
    s.import_remote(&payload, u64::MAX, "test", true).unwrap();
    s.settle_remote();
    assert!(s.model.replay_ordered());
    assert!(!s.settle_remote(), "nur einmal je Durchgang");
}

#[test]
fn daneben_geladener_stand_enthaelt_auch_spaetere_aenderungen() {
    let path = std::env::temp_dir().join(format!("impala-app-{}.db", uuid::Uuid::new_v4()));
    let mut s = Session::open(SqliteStorage::open(&path).unwrap()).unwrap();
    s.dispatch("pageCreate", json!({ "id": "p", "title": "A", "content": "neu" })).unwrap();
    s.model.save_checkpoint(&mut s.storage).unwrap();
    let late = |id: &str| json!({ "app": "impala67", "events": [remote_update(id, "p", "alt", "2000-01-01T00:00:00.000Z")] });
    s.import_remote(&late("f1"), u64::MAX, "test", true).unwrap();
    assert!(s.take_unsettled());
    let aside = || load_aside(s.storage.reopen().unwrap(), "2026-01-01T00:00:00.000Z").unwrap();
    let (loaded, outdated) = (aside(), aside());
    // Während des Ladens gespeichert.
    s.dispatch("pageUpdate", json!({ "id": "p", "patch": { "title": "B" } })).unwrap();
    s.dispatch("pageCreate", json!({ "id": "q", "title": "Q", "content": "" })).unwrap();
    s.adopt(loaded).unwrap();
    assert!(s.model.replay_ordered() && !s.take_unsettled());
    assert!(s.take_changes().everything);
    let state = |s: &Session| serde_json::to_value(s.model.state()).unwrap();
    let adopted = state(&s);
    assert_eq!(s.model.state().pages.get("p").unwrap().title(), "B");
    assert_eq!(s.model.save_checkpoint(&mut s.storage).unwrap(), impala_model::CheckpointSave::Written);
    s.reload().unwrap();
    assert_eq!(state(&s), adopted, "wie frisch geladen");
    // Inzwischen verdichtet: Der alte Stand passt nicht mehr zum Log.
    s.storage.clear_pages().unwrap();
    assert!(s.adopt(outdated).is_err());
    drop(s);
    for end in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{end}", path.display()));
    }
}

#[test]
fn sync_ablage_ueber_geteilte_sitzung() {
    use impala_sync::{SyncState, SyncStore};
    let handle = Arc::new(std::sync::RwLock::new(Session::open_in_memory().unwrap()));
    handle.write().dispatch("pageCreate", json!({ "id": "p", "title": "A", "content": "" })).unwrap();
    handle.write().dispatch("pageUpdate", json!({ "id": "p", "patch": { "content": "lokal" } })).unwrap();
    let mut store = SyncAdapter::new(handle.clone(), "konto");
    let state = SyncState {
        last_synced_seq: 3,
        last_uploaded_seq: 2,
        generation: 1,
        ignored_blobs: [("b".to_owned(), "zu groß".to_owned())].into(),
    };
    run(store.save_state(&state)).unwrap();
    let back = run(store.load_state());
    assert_eq!((back.last_synced_seq, back.last_uploaded_seq, back.generation), (3, 2, 1));
    assert_eq!(back.ignored_blobs, state.ignored_blobs);
    assert_eq!(handle.read().storage.meta("cloudflare:konto:recv").unwrap().as_deref(), Some("3"));

    let events = vec![remote_update("f1", "p", "fremd", "2099-01-01T00:00:00.000Z")];
    run(store.import_remote(events, 0)).unwrap();
    assert_eq!(store.take_conflicts(), 1);
    assert_eq!(store.take_conflicts(), 0);
    assert_eq!(content(&handle.read(), "p"), "fremd");
    assert_eq!(handle.read().open_conflicts().len(), 1);
}

#[test]
fn drive_ablage_ueber_geteilte_sitzung() {
    use impala_drive::DriveStore;
    use impala_drive::state::DriveState;
    let handle = Arc::new(std::sync::RwLock::new(Session::open_in_memory().unwrap()));
    let mut store = DriveAdapter::new(handle.clone());
    let state = DriveState { uploaded_seq: Some(5), ..DriveState::default() };
    run(store.save_state(&state)).unwrap();
    assert_eq!(run(store.load_state()).unwrap().uploaded_seq, Some(5));
    assert_eq!(handle.read().drive_state().unwrap().uploaded_seq, Some(5));

    let payload = json!({ "app": "impala67", "events": [
        { "id": "f1", "t": "2024-01-01T00:00:00.000Z", "type": "pageCreate", "payload": { "id": "q", "title": "Drive", "content": "x" } }
    ] });
    let outcome = run(store.import(payload, 0, true)).unwrap();
    assert_eq!((outcome.added, outcome.conflicts.len()), (1, 0));
    assert_eq!(content(&handle.read(), "q"), "x");
    assert_eq!(run(store.max_seq()).unwrap(), 1);
    assert_eq!(run(store.known_ids(&["f1".into(), "nein".into()])).unwrap(), ["f1"]);
}

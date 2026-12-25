//! Laufzeit-Abläufe ohne JS-Gegenstück im Golden: dispatch, Checkpoint-Rundlauf, Heft-Bilder,
//! Konflikt-Auflösung, Anbieter-Schlüssel.

use impala_model::conflict::{Conflict, Resolution, ResolveError};
use impala_model::{CheckpointPrep, CheckpointSave, LogEvent, Model};
use impala_storage::{MemoryStorage, StorageExt};
use serde_json::json;

fn t(i: u32) -> String {
    format!("2026-05-01T10:{:02}:00.000Z", i)
}

#[test]
fn dispatch_checkpoint_und_heftbilder() {
    let mut s = MemoryStorage::new();
    let (mut m, report) = Model::load(&mut s, &t(0)).unwrap();
    assert_eq!(report.reject_reason, Some("missing"));
    let ev =
        m.dispatch(&mut s, "pageCreate", json!({ "id": "h", "title": "Heft", "kind": "heft" }), "e1", &t(1)).unwrap();
    assert_eq!(ev.object["payload"]["created"], json!(t(1)));
    m.dispatch(&mut s, "heftBlob", json!({ "hash": "B", "data": "data:abc" }), "e2", &t(2)).unwrap();
    m.dispatch(
        &mut s,
        "heftOps",
        json!({ "pageId": "h", "ops": [{ "t": "pg+", "page": { "id": "q" } }, { "t": "i+", "p": "q", "o": { "id": "i", "ref": "B" } }, { "t": "ocr", "p": "q", "text": "Hallo" }] }),
        "e3",
        &t(3),
    )
    .unwrap();
    let meta = m.heft_meta("h").unwrap();
    assert_eq!((meta.rev, meta.pages, meta.ocr_text.as_str(), meta.updated.as_str()), (1, 1, "Hallo", t(3).as_str()));
    assert_eq!(meta.bytes, 60 + 8);
    assert_eq!(m.save_checkpoint(&mut s).unwrap(), CheckpointSave::Written);
    assert_eq!(m.save_checkpoint(&mut s).unwrap(), CheckpointSave::Unchanged);
    // Fremdes Event im Log, das das Modell nicht kennt: Checkpoint wäre veraltet.
    s.add_events(vec![LogEvent::new("x", t(4), "teleEvent", json!({ "kind": "k" })).to_object()]).unwrap();
    assert_eq!(m.save_checkpoint(&mut s).unwrap(), CheckpointSave::Stale);

    let (mut again, report) = Model::load(&mut s, &t(9)).unwrap();
    assert!(report.checkpoint_used);
    assert_eq!(report.replayed, 1);
    assert!(again.has_heft_blob("B"));
    assert!(again.state().hefte.blobs.is_empty(), "Bilder bleiben im Checkpoint, bis ein Heft sie braucht");
    assert!(again.hydrate_heft_blobs(&s, Some(&["B".to_owned()])).unwrap());
    assert_eq!(again.state().hefte.blobs["B"], "data:abc");
    assert_eq!(again.release_heft_blobs(&[]), 1);
    assert_eq!(again.heft_meta("h").unwrap().bytes, 68, "Größe aus dem Checkpoint");
    assert_eq!(again.state().page("h").unwrap().updated(), t(3));
}

#[test]
fn checkpoint_vorbereiten_und_spaeter_schreiben() {
    let mut s = MemoryStorage::new();
    let (mut m, _) = Model::load(&mut s, &t(0)).unwrap();
    m.dispatch(&mut s, "pageCreate", json!({ "id": "a", "title": "A" }), "e1", &t(1)).unwrap();
    // Zwischen Vorbereiten und Schreiben kommt ein Event dazu: Geschrieben wird der neue Stand.
    let CheckpointPrep::Draft(draft) = m.prepare_checkpoint(&s).unwrap() else { panic!("Entwurf erwartet") };
    m.dispatch(&mut s, "pageCreate", json!({ "id": "b", "title": "B" }), "e2", &t(2)).unwrap();
    assert_eq!(m.commit_checkpoint(&mut s, draft).unwrap(), CheckpointSave::Written);
    assert!(matches!(m.prepare_checkpoint(&s).unwrap(), CheckpointPrep::Done(CheckpointSave::Unchanged)));
    let (again, report) = Model::load(&mut s, &t(9)).unwrap();
    assert!(report.checkpoint_used);
    assert_eq!(report.replayed, 0);
    assert!(again.state().pages.contains_key("b"));
    // Ohne Änderung dazwischen wird der Entwurf unverändert geschrieben.
    m.dispatch(&mut s, "pageCreate", json!({ "id": "c", "title": "C" }), "e3", &t(3)).unwrap();
    let CheckpointPrep::Draft(draft) = m.prepare_checkpoint(&s).unwrap() else { panic!("Entwurf erwartet") };
    assert_eq!(m.commit_checkpoint(&mut s, draft).unwrap(), CheckpointSave::Written);
    assert_eq!(m.save_checkpoint(&mut s).unwrap(), CheckpointSave::Unchanged);
}
#[test]
fn hefte_bleiben_text_bis_gebraucht() {
    let mut s = MemoryStorage::new();
    let (mut m, _) = Model::load(&mut s, &t(0)).unwrap();
    for (i, id) in ["a", "b"].iter().enumerate() {
        m.dispatch(
            &mut s,
            "heftOps",
            json!({ "pageId": id, "ops": [{ "t": "pg+", "page": { "id": "p" } }, { "t": "s+", "p": "p", "o": { "id": "s", "pts": [[1.5, 2, 0.5]] } }] }),
            &format!("e{i}"),
            &t(i as u32 + 1),
        )
        .unwrap();
    }
    assert_eq!(m.save_checkpoint(&mut s).unwrap(), CheckpointSave::Written);
    let before = m.state().hefte.get("a").unwrap().clone();

    let (mut again, report) = Model::load(&mut s, &t(9)).unwrap();
    assert!(report.checkpoint_used);
    assert!(!again.state().hefte.is_loaded("a"), "Heft erst beim ersten Zugriff lesen");
    assert_eq!(again.state().hefte.get("a").unwrap(), &before);
    assert!(again.state().hefte.is_loaded("a") && !again.state().hefte.is_loaded("b"));
    // Unverändert: der nächste Checkpoint liest und schreibt kein Heft neu.
    again.dispatch(&mut s, "teleEvent", json!({ "kind": "k" }), "e8", &t(10)).unwrap();
    assert_eq!(again.save_checkpoint(&mut s).unwrap(), CheckpointSave::Written);
    assert!(!again.state().hefte.is_loaded("b"));
    // Geändert: neu geschrieben, und ein Start danach sieht die Änderung.
    again
        .dispatch(
            &mut s,
            "heftOps",
            json!({ "pageId": "b", "ops": [{ "t": "s-", "p": "p", "ids": ["s"] }] }),
            "e9",
            &t(11),
        )
        .unwrap();
    assert_eq!(again.save_checkpoint(&mut s).unwrap(), CheckpointSave::Written);
    let (third, _) = Model::load(&mut s, &t(12)).unwrap();
    assert!(third.state().hefte.get("b").unwrap().pages[0].strokes.is_empty());
    assert_eq!(third.state().hefte.get("a").unwrap(), &before);
}

#[test]
fn verspaetetes_fremdes_event_sperrt_checkpoint() {
    let mut s = MemoryStorage::new();
    let (mut m, _) = Model::load(&mut s, &t(0)).unwrap();
    m.dispatch(&mut s, "pageCreate", json!({ "id": "a" }), "e1", &t(5)).unwrap();
    m.dispatch(&mut s, "pageUpdate", json!({ "id": "a", "patch": { "content": "neu" } }), "e2", &t(6)).unwrap();
    // Älter, aber andere Seite: darf hinten angehängt werden.
    let safe = LogEvent::new("r1", t(4), "pageUpdate", json!({ "id": "b", "patch": {} }));
    s.add_events(vec![safe.to_object()]).unwrap();
    m.apply_remote(vec![safe]);
    assert!(m.replay_ordered());
    // Älter und dieselbe Seite: der Speicher weicht vom sortierten Replay ab.
    let late = LogEvent::new("r2", t(4), "pageUpdate", json!({ "id": "a", "patch": { "content": "alt" } }));
    s.add_events(vec![late.to_object()]).unwrap();
    m.apply_remote(vec![late]);
    assert!(!m.replay_ordered());
    assert_eq!(m.state().page("a").unwrap().content(), "alt");
    assert_eq!(m.save_checkpoint(&mut s).unwrap(), CheckpointSave::OutOfOrder);
    // Der nächste Start sortiert richtig ein.
    let (fresh, _) = Model::load(&mut s, &t(9)).unwrap();
    assert_eq!(fresh.state().page("a").unwrap().content(), "neu");
}

#[test]
fn konflikt_aufloesen() {
    let mut m = Model::new();
    for (i, (kind, p)) in [
        ("pageCreate", json!({ "id": "p", "title": "Plan", "content": "gewonnen" })),
        ("pageCreate", json!({ "id": "conflictpg-x", "title": "⚠ Konflikt: Plan — Stand 2026-05-01 09:00", "content": "verloren" })),
    ]
    .into_iter()
    .enumerate()
    {
        m.apply_remote(vec![LogEvent::new(format!("e{i}"), t(i as u32), kind, p)]);
    }
    let both = Conflict::from_object(
        json!({ "pageId": "p", "winner": "remote", "conflictPageId": "conflictpg-x", "loserContent": "verloren", "title": "Plan" })
            .as_object()
            .unwrap()
            .clone(),
    );
    let st = m.state();
    assert_eq!(both.recommended(), Some(Resolution::KeepWinner));
    assert_eq!(
        both.resolve(st, Resolution::UseLoser).unwrap(),
        vec![
            ("pageUpdate".to_owned(), json!({ "id": "p", "patch": { "content": "verloren" } })),
            ("pageTrash".to_owned(), json!({ "id": "conflictpg-x" })),
        ]
    );
    assert_eq!(
        both.resolve(st, Resolution::KeepBoth).unwrap(),
        vec![("pageUpdate".to_owned(), json!({ "id": "conflictpg-x", "patch": { "title": "Plan (Kopie)" } }))]
    );
    let gone = Conflict::from_object(
        json!({ "conflictType": "delete-change", "conflictPageId": "fehlt" }).as_object().unwrap().clone(),
    );
    assert_eq!(gone.resolve(st, Resolution::UseLoser), Err(ResolveError::CopyMissing));
    assert_eq!(gone.resolve(st, Resolution::KeepWinner).unwrap(), vec![]);
    // Gespeichert ohne Texte (Platz knapp): aus dem Zustand ergänzen.
    let slim = Conflict::from_object(
        json!({ "pageId": "p", "conflictPageId": "conflictpg-x", "winner": "remote" }).as_object().unwrap().clone(),
    );
    let full = slim.with_texts_from(st);
    assert_eq!(full.get("localContent"), Some(json!("verloren")));
    assert_eq!(full.get("remoteContent"), Some(json!("gewonnen")));
}

#[test]
fn anbieter_schluessel_bleibt_bei_patch_ohne_schluessel() {
    let mut s = MemoryStorage::new();
    let (mut m, _) = Model::load(&mut s, &t(0)).unwrap();
    let mut providers = m.state().settings.ai_providers.clone().unwrap();
    providers[1]["key"] = json!("g-key");
    m.dispatch(&mut s, "settingsSet", json!({ "aiProviders": providers }), "e1", &t(1)).unwrap();
    let providers = m.state().settings.ai_providers.clone().unwrap();
    assert_eq!(providers[1]["key"], json!("g-key"));
    // Ein späterer Patch ohne Schlüssel löscht ihn nicht.
    m.dispatch(
        &mut s,
        "settingsSet",
        json!({ "aiProviders": providers.iter().map(|p| json!({ "id": p["id"] })).collect::<Vec<_>>() }),
        "e2",
        &t(2),
    )
    .unwrap();
    assert_eq!(m.state().settings.ai_providers.as_ref().unwrap()[1]["key"], json!("g-key"));
    assert!(s.all_events().unwrap().len() == 2);
}

#[test]
fn seite_ohne_sichtbare_elternseite_steht_an_der_wurzel() {
    let mut s = MemoryStorage::new();
    let (mut m, _) = Model::load(&mut s, &t(0)).unwrap();
    for (i, (kind, p)) in [
        ("pageCreate", json!({ "id": "a" })),
        ("pageCreate", json!({ "id": "b", "parentId": "a" })),
        ("pageTrash", json!({ "id": "a" })),
        // Unterseite einzeln wiederhergestellt; offline unter einer endgültig gelöschten Seite angelegt.
        ("pageRestore", json!({ "id": "b" })),
        ("pageCreate", json!({ "id": "c", "parentId": "weg" })),
    ]
    .into_iter()
    .enumerate()
    {
        m.dispatch(&mut s, kind, p, &format!("e{i}"), &t(i as u32 + 1)).unwrap();
    }
    let roots = |m: &Model| m.state().children_of(None, None, None).iter().map(|p| p.id().to_owned()).collect::<Vec<_>>();
    assert_eq!(roots(&m), ["b", "c"]);
    // Kommt die Elternseite zurück, steht die Unterseite wieder bei ihr.
    m.dispatch(&mut s, "pageRestore", json!({ "id": "a" }), "e9", &t(9)).unwrap();
    assert_eq!(roots(&m), ["a", "c"]);
    assert_eq!(m.state().children_of(Some("a"), None, None)[0].id(), "b");
}

#[test]
fn texterkennung_ist_keine_bearbeitung() {
    let mut s = MemoryStorage::new();
    let (mut m, _) = Model::load(&mut s, &t(0)).unwrap();
    let image = |x: u32, ocr: Option<&str>| {
        let mut o = json!({ "id": "i", "ref": "B", "x": x });
        if let Some(text) = ocr {
            o["ocr"] = json!(text);
        }
        o
    };
    m.dispatch(&mut s, "pageCreate", json!({ "id": "h", "title": "Heft", "kind": "heft" }), "e1", &t(1)).unwrap();
    let ops = json!([{ "t": "pg+", "page": { "id": "q" } }, { "t": "i+", "p": "q", "o": image(5, None) }]);
    m.dispatch(&mut s, "heftOps", json!({ "pageId": "h", "ops": ops }), "e2", &t(2)).unwrap();
    m.dispatch(&mut s, "pageCreate", json!({ "id": "n", "title": "Notiz" }), "e3", &t(3)).unwrap();
    let stamp = |m: &Model| m.state().page("h").unwrap().index_stamp();
    assert_eq!(stamp(&m), t(2));

    // Nur Text und ein Scan-Bild samt Text: Datum und Reihenfolge bleiben, der Index-Stand ändert sich.
    let ops = json!([{ "t": "i=", "p": "q", "o": image(5, Some("Satz")) }, { "t": "ocr", "p": "q", "text": "Satz" }]);
    m.dispatch(&mut s, "heftOps", json!({ "pageId": "h", "ops": ops }), "e4", &t(4)).unwrap();
    assert_eq!(m.state().page("h").unwrap().updated(), t(2));
    assert_eq!(m.recent_pages(1, |_| true)[0].id(), "n");
    assert_eq!(m.heft_meta("h").unwrap().ocr_text, "Satz");
    let after_ocr = stamp(&m);
    assert_ne!(after_ocr, t(2));

    // Der Index-Stand übersteht den Neustart, auch über den schnellen Weg der Apps.
    let ops = vec![impala_heft::HeftOp::from_value(json!({ "t": "ocr", "p": "q", "text": "Neu" }))];
    m.dispatch_heft_ops(&mut s, "h", ops, "e5", &t(5)).unwrap();
    assert_ne!(stamp(&m), after_ocr);
    m.save_checkpoint(&mut s).unwrap();
    let (mut m, report) = Model::load(&mut s, &t(9)).unwrap();
    assert!(report.checkpoint_used);
    assert_eq!((m.state().page("h").unwrap().updated().to_owned(), stamp(&m)), (t(2), format!("{}|{}", t(2), t(5))));

    // Bild zugleich verschoben: eine Bearbeitung.
    let ops = json!([{ "t": "i=", "p": "q", "o": image(9, Some("Satz")) }, { "t": "ocr", "p": "q", "text": "Satz" }]);
    m.dispatch(&mut s, "heftOps", json!({ "pageId": "h", "ops": ops }), "e6", &t(6)).unwrap();
    assert_eq!(m.state().page("h").unwrap().updated(), t(6));
}

#[test]
fn suche_nach_stueckweisem_aufbau_wie_in_einem_zug() {
    let mut m = Model::new();
    for i in 0..30 {
        let text = if i % 3 == 0 { "Photosynthese im Blatt" } else { "Fotosynthese und Licht" };
        let page = json!({ "id": format!("p{i}"), "title": format!("Seite {i}"), "content": text });
        m.apply_local(LogEvent::new(format!("e{i}"), t(i), "pageCreate", page));
    }
    let mut warm = impala_model::search::NoteSearch::new();
    assert!(!warm.warm(&m, 7));
    // Mitten im Aufbau ändert und verschwindet je eine Seite.
    m.apply_local(LogEvent::new("x", t(40), "pageUpdate", json!({ "id": "p2", "patch": { "content": "Licht Licht" } })));
    m.apply_local(LogEvent::new("y", t(41), "pageTrash", json!({ "id": "p20" })));
    while !warm.warm(&m, 7) {}
    for q in ["licht", "fotosynthese", "photosintese"] {
        let cold = impala_model::search::NoteSearch::new().search(&m, q, true);
        assert!(!cold.is_empty(), "{q}");
        assert_eq!(warm.search(&m, q, true), cold, "{q}");
    }
}

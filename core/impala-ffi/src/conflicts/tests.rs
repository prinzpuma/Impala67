use serde_json::{Value, json};

use super::*;

/// Fremdes Event, das nach den lokalen entstand.
fn remote_update(id: &str, page: &str, content: &str, t: &str) -> Value {
    json!({ "id": id, "t": t, "type": "pageUpdate", "payload": { "id": page, "patch": { "content": content } } })
}

#[test]
fn import_konflikt_und_aufloesen() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let p = core.create_page("Notiz".into(), String::new(), None, None).unwrap();
    core.update_page(p.clone(), None, Some("lokal".into())).unwrap();
    assert!(core.conflicts().is_empty());

    // Fremder Stand, später datiert: gewinnt; der lokale wird zur Konfliktkopie.
    let payload = serde_json::json!({
        "app": "impala67",
        "events": [remote_update("fremd-1", &p, "fremd", "2099-01-01T00:00:00.000Z")],
    });
    let found = core.lock().import_remote(&payload, 0, "test", true).unwrap();
    assert_eq!(found.conflicts.len(), 1);
    let list = core.conflicts();
    assert_eq!(list.len(), 1);
    let c = &list[0];
    assert_eq!(
        (c.kind, c.winner, c.page_id.as_deref()),
        (ConflictType::Both, Some(ConflictSide::Remote), Some(p.as_str()))
    );
    assert_eq!((c.local_content.as_deref(), c.remote_content.as_deref()), (Some("lokal"), Some("fremd")));
    assert_eq!(c.title, "Notiz");
    assert!(c.reason.as_deref().is_some_and(|r| r.contains("derselben Stelle")));
    assert_eq!(c.recommended, Some(ConflictResolution::KeepWinner));
    assert_eq!(c.choices.len(), 3);
    assert_eq!(core.conflict_count(), 1);
    assert_eq!(core.page(p.clone()).unwrap().content, "fremd");

    // Entscheidung, die nicht angeboten wird, und unbekannter Schlüssel.
    assert!(core.resolve_conflict("nope".into(), ConflictResolution::KeepWinner).is_err());
    // Den unterlegenen (lokalen) Stand übernehmen: Seite bekommt ihn, Kopie in den Papierkorb.
    core.resolve_conflict(c.key.clone(), ConflictResolution::UseLoser).unwrap();
    assert_eq!(core.page(p.clone()).unwrap().content, "lokal");
    assert!(core.conflicts().is_empty());
    assert_eq!(core.trashed_pages().len(), 1);
    // Zweiter Versuch: nichts mehr offen.
    assert!(core.resolve_conflict(c.key.clone(), ConflictResolution::KeepWinner).is_err());
}

#[test]
fn vormerkung_ueberlebt_neustart_und_beide_behalten() {
    let dir = std::env::temp_dir().join(format!("impala-conflicts-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("db.sqlite").to_string_lossy().into_owned();
    let page = {
        let core = ImpalaCore::open(path.clone()).unwrap();
        let p = core.create_page("Heft".into(), String::new(), None, None).unwrap();
        core.update_page(p.clone(), None, Some("a".into())).unwrap();
        let payload = serde_json::json!({
            "app": "impala67",
            "events": [remote_update("f1", &p, "b", "2099-01-01T00:00:00.000Z")],
        });
        core.lock().import_remote(&payload, 0, "test", true).unwrap();
        p
    };
    let core = ImpalaCore::open(path).unwrap();
    let list = core.conflicts();
    assert_eq!(list.len(), 1, "{list:?}");
    let key = list[0].key.clone();
    core.resolve_conflict(key, ConflictResolution::KeepBoth).unwrap();
    assert!(core.conflicts().is_empty());
    // Die Kopie bleibt als eigene Seite „… (Kopie)“, die Seite behält den Gewinner.
    assert_eq!(core.page(page).unwrap().content, "b");
    assert!(core.search("Kopie".into(), false).iter().any(|h| h.title.ends_with("(Kopie)")));
    drop(core);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn alte_kopien_sind_normale_seiten_und_sammelaufloesung() {
    let core = ImpalaCore::open_in_memory().unwrap();
    // Eine früher gerettete Kopie ist heute eine gewöhnliche Seite, kein Konflikt.
    let old = core
        .create_page("⚠ Konflikt: Mathe — Stand 2026-01-01 10:00".into(), "Zeile 1".into(), None, None)
        .unwrap();
    assert!(core.conflicts().is_empty());

    let p = core.create_page("Notiz".into(), String::new(), None, None).unwrap();
    core.update_page(p.clone(), None, Some("lokal".into())).unwrap();
    let payload =
        json!({ "app": "impala67", "events": [remote_update("f1", &p, "fremd", "2099-01-01T00:00:00.000Z")] });
    core.lock().import_remote(&payload, 0, "test", true).unwrap();
    assert_eq!(core.conflict_count(), 1);
    let r = core.resolve_conflicts_recommended();
    assert_eq!((r.resolved, r.error), (1, None));
    assert_eq!(core.conflict_count(), 0);
    assert_eq!(core.page(p).unwrap().content, "fremd");
    assert!(!core.page(old).unwrap().trashed);
}

#[test]
fn vergleich_und_abgleich() {
    assert_eq!(conflict_diff_rows("a\nb".into(), "a\nb".into()).unwrap().len(), 2);
    let rows = conflict_diff_rows("a\nb\nc".into(), "a\nB\nc".into()).unwrap();
    assert!(
        matches!(&rows[1], DiffRow::Line { left: Some(l), right: Some(r), changed: true, start: true } if l == "b" && r == "B")
    );
    // Lange unveränderte Strecken klappen ein.
    let long: String = (0..30).map(|i| format!("z{i}\n")).collect();
    let rows = conflict_diff_rows(format!("{long}x"), format!("{long}y")).unwrap();
    assert!(rows.iter().any(|r| matches!(r, DiffRow::Gap { count } if *count > 0)));
    let big: String = (0..450).map(|i| format!("l{i}\n")).collect();
    assert_eq!(conflict_diff_rows(big, String::new()), None);

    assert_eq!(merge_texts("a\nb\nc".into(), "A\nb\nc".into(), "a\nb\nC".into()).as_deref(), Some("A\nb\nC"));
    assert_eq!(merge_texts("a".into(), "b".into(), "c".into()), None);
}

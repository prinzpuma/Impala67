use serde_json::{Value, json};

use super::*;
use crate::event::Event;
use crate::model::Model;

pub(super) fn build<const N: usize>(events: [(&str, Value); N]) -> State {
    let mut m = Model::new();
    for (i, (kind, payload)) in events.into_iter().enumerate() {
        m.apply_local(Model::local_event(
            kind,
            payload,
            &format!("e{i}"),
            &format!("2026-01-0{}T00:00:00.000Z", i + 1),
        ));
    }
    m.state().clone()
}

/// Seite `p1` mit Fach „Mathe“ und einem Zellwert, daneben `p0`.
fn state() -> State {
    build([
        ("pageCreate", json!({ "id": "p0", "title": "Z" })),
        ("pageCreate", json!({ "id": "p1", "title": "A" })),
        ("pageUpdate", json!({ "id": "p1", "patch": { "subject": "Mathe", "props": { "Note": "1" } } })),
    ])
}

/// Stapel `Standard`, `Mathe::Analysis` und `Bio` (im Papierkorb).
fn deck_state() -> State {
    build([
        ("deckCreate", json!({ "name": "Standard" })),
        ("deckCreate", json!({ "name": "Mathe" })),
        ("deckCreate", json!({ "name": "Mathe::Analysis" })),
        ("deckCreate", json!({ "name": "Bio" })),
        ("deckTrash", json!({ "name": "Bio" })),
    ])
}

fn deck_text(state: &State, cmd: DeckCommand) -> Result<Option<String>, Rule> {
    Ok(cmd.event(state)?.map(|(kind, payload)| format!("{kind} {}", serde_json::to_string(&payload).unwrap())))
}

#[test]
fn stapel_befehle_byte_gleich_und_geprueft() {
    let s = deck_state();
    let t = |cmd| deck_text(&s, cmd);
    let ok = |v: &str| Ok(Some(v.to_owned()));
    let name = |n: &str| n.to_owned();
    assert_eq!(t(DeckCommand::Create { name: name("Neu") }), ok(r#"deckCreate {"name":"Neu"}"#));
    assert_eq!(t(DeckCommand::Create { name: name("Bio") }), ok(r#"deckRestore {"name":"Bio"}"#));
    assert_eq!(t(DeckCommand::Create { name: name("Mathe") }), Ok(None));
    assert_eq!(
        t(DeckCommand::Rename { from: name("Mathe"), to: name("Physik") }),
        ok(r#"deckRename {"from":"Mathe","to":"Physik"}"#)
    );
    assert_eq!(t(DeckCommand::Rename { from: name("Mathe"), to: name("Mathe") }), Ok(None));
    assert!(matches!(t(DeckCommand::Rename { from: name("Standard"), to: name("X") }), Err(Rule::Invalid(_))));
    assert!(matches!(
        t(DeckCommand::Rename { from: name("Mathe"), to: name("Mathe::Analysis::X") }),
        Err(Rule::Invalid(_))
    ));
    assert_eq!(t(DeckCommand::Rename { from: name("Fehlt"), to: name("X") }), Err(Rule::not_found("deck", "Fehlt")));
    assert_eq!(
        t(DeckCommand::Move { name: name("Mathe::Analysis"), target: None }),
        ok(r#"deckMove {"from":"Mathe::Analysis","target":null}"#)
    );
    assert!(matches!(
        t(DeckCommand::Move { name: name("Mathe"), target: Some(name("Mathe::Analysis")) }),
        Err(Rule::Invalid(_))
    ));
    assert_eq!(
        t(DeckCommand::SetOrder { name: name("Mathe"), order: 2000 }),
        ok(r#"deckReorder {"name":"Mathe","order":2000}"#)
    );
    assert_eq!(t(DeckCommand::Archive { name: name("Mathe") }), ok(r#"deckArchive {"name":"Mathe"}"#));
    assert!(matches!(purge_deck(&s, "Mathe"), Err(Rule::Invalid(_))));
    assert_eq!(purge_deck(&s, "Bio"), Ok(vec![("deckDelete", json!({ "name": "Bio" }))]));
    // Karte in einen Stapel im Papierkorb: nur der Stapel selbst kommt zurück.
    assert_eq!(t(DeckCommand::Ensure { name: name("Bio") }), ok(r#"deckCreate {"name":"Bio"}"#));
    assert_eq!(clean_deck_name(" A :: B "), Ok(name("A::B")));
    assert!(clean_deck_name("A::").is_err());
    assert_eq!(deck_moved_name("Mathe::Analysis", Some("Bio")), "Bio::Analysis");
}

#[test]
fn stapel_duplizieren_vermeidet_namenskollision() {
    let mut m = Model::new();
    let apply = |m: &mut Model, id: &str, t: &str, kind: &str, payload: Value| {
        m.apply_local(Model::local_event(kind, payload, id, t));
    };
    apply(&mut m, "e1", "2026-01-01T00:00:01.000Z", "cardCreate", json!({ "id": "c1", "front": "F", "back": "B", "deck": "A::B" }));

    // Erste Kopie: ohne "to"-Feld (Kompatibilität mit älteren Apps und Golden-Tests).
    let (k1, p1) = DeckCommand::Duplicate { name: "A".into() }.event(m.state()).unwrap().unwrap();
    assert_eq!(k1, "deckDuplicate");
    assert_eq!(serde_json::to_string(&p1).unwrap(), r#"{"name":"A"}"#);
    apply(&mut m, "e2", "2026-01-01T00:00:02.000Z", k1, p1);
    assert_eq!(m.state().cards_in_deck_tree("A (Kopie)", false).len(), 1);
    assert!(m.state().decks.contains_key("A (Kopie)::B"));

    // Zweite Kopie: eigener Name "A (Kopie 2)" mit "to"-Feld, kein Verschmelzen.
    let (k2, p2) = DeckCommand::Duplicate { name: "A".into() }.event(m.state()).unwrap().unwrap();
    assert_eq!(k2, "deckDuplicate");
    assert_eq!(serde_json::to_string(&p2).unwrap(), r#"{"name":"A","to":"A (Kopie 2)"}"#);
    apply(&mut m, "e3", "2026-01-01T00:00:03.000Z", k2, p2);
    assert_eq!(m.state().cards_in_deck_tree("A (Kopie)", false).len(), 1);
    assert_eq!(m.state().cards_in_deck_tree("A (Kopie 2)", false).len(), 1);
    assert!(m.state().decks.contains_key("A (Kopie 2)::B"));

    // Dritte Kopie: "A (Kopie 3)".
    let (k3, p3) = DeckCommand::Duplicate { name: "A".into() }.event(m.state()).unwrap().unwrap();
    assert_eq!(k3, "deckDuplicate");
    assert_eq!(serde_json::to_string(&p3).unwrap(), r#"{"name":"A","to":"A (Kopie 3)"}"#);

    // Unterstapel doppelt duplizieren.
    let (ks1, ps1) = DeckCommand::Duplicate { name: "A::B".into() }.event(m.state()).unwrap().unwrap();
    assert_eq!(serde_json::to_string(&ps1).unwrap(), r#"{"name":"A::B"}"#);
    apply(&mut m, "e4", "2026-01-01T00:00:04.000Z", ks1, ps1);
    let (ks2, ps2) = DeckCommand::Duplicate { name: "A::B".into() }.event(m.state()).unwrap().unwrap();
    assert_eq!(ks2, "deckDuplicate");
    assert_eq!(serde_json::to_string(&ps2).unwrap(), r#"{"name":"A::B","to":"A::B (Kopie 2)"}"#);
    apply(&mut m, "e5", "2026-01-01T00:00:05.000Z", ks2, ps2);
    assert_eq!(m.state().cards_in_deck_tree("A::B (Kopie)", false).len(), 1);
    assert_eq!(m.state().cards_in_deck_tree("A::B (Kopie 2)", false).len(), 1);

    // Altes deckDuplicate-Event ohne "to" landet weiterhin unter "… (Kopie)".
    let mut legacy = Model::new();
    apply(&mut legacy, "l1", "2026-01-01T00:00:01.000Z", "cardCreate", json!({ "id": "c1", "front": "F", "back": "B", "deck": "X::Y" }));
    apply(&mut legacy, "l2", "2026-01-01T00:00:02.000Z", "deckDuplicate", json!({ "name": "X" }));
    assert_eq!(legacy.state().cards_in_deck_tree("X (Kopie)", false).len(), 1);
    assert!(legacy.state().decks.contains_key("X (Kopie)::Y"));
}

/// Event als Text; `None`, wenn der Befehl nichts ändert.
fn text(state: &State, cmd: PageCommand) -> Option<String> {
    let (kind, payload) = cmd.event(state).unwrap()?;
    // Gegenprobe: der Leser des Modells versteht das Event als Änderung derselben Seite.
    match Event::parse(kind, &payload) {
        Event::PageUpdate { id, .. }
        | Event::PageMove { id, .. }
        | Event::PageTrash { id }
        | Event::PageRestore { id }
        | Event::PageDelete { id }
        | Event::PageArchive { id }
        | Event::PageUnarchive { id } => assert_eq!(id.as_deref(), Some("p1")),
        other => panic!("falsch gedeutet: {other:?}"),
    }
    Some(format!("{kind} {}", serde_json::to_string(&payload).unwrap()))
}

#[test]
fn payloads_byte_gleich_wie_bisher() {
    let s = state();
    let id = || "p1".to_owned();
    let t = |cmd| text(&s, cmd).unwrap_or_default();
    let some = |v: &str| Some(v.to_owned());
    assert_eq!(
        t(PageCommand::Edit { id: id(), title: some("T"), content: some("x") }),
        r#"pageUpdate {"id":"p1","patch":{"title":"T","content":"x"}}"#
    );
    assert_eq!(
        t(PageCommand::Edit { id: id(), title: None, content: some("x") }),
        r#"pageUpdate {"id":"p1","patch":{"content":"x"}}"#
    );
    assert_eq!(
        t(PageCommand::SetFavorite { id: id(), favorite: true }),
        r#"pageUpdate {"id":"p1","patch":{"favorite":true}}"#
    );
    assert_eq!(
        t(PageCommand::SetTemplate { id: id(), is_template: false }),
        r#"pageUpdate {"id":"p1","patch":{"isTemplate":false}}"#
    );
    assert_eq!(
        t(PageCommand::SetIcon { id: id(), icon: some("⭐") }),
        r#"pageUpdate {"id":"p1","patch":{"icon":"⭐"}}"#
    );
    assert_eq!(t(PageCommand::SetIcon { id: id(), icon: some("") }), r#"pageUpdate {"id":"p1","patch":{"icon":null}}"#);
    assert_eq!(
        t(PageCommand::SetCover { id: id(), cover: some("blau") }),
        r#"pageUpdate {"id":"p1","patch":{"cover":"blau","coverImg":null}}"#
    );
    assert_eq!(
        t(PageCommand::SetCover { id: id(), cover: None }),
        r#"pageUpdate {"id":"p1","patch":{"cover":null,"coverImg":null}}"#
    );
    assert_eq!(
        t(PageCommand::SetCoverImage { id: id(), image: "cover:1".into() }),
        r#"pageUpdate {"id":"p1","patch":{"coverImg":"cover:1","cover":null}}"#
    );
    assert_eq!(
        t(PageCommand::ApplyTemplateLook { id: id(), icon: some("📘"), tags: vec!["a".into()] }),
        r#"pageUpdate {"id":"p1","patch":{"tags":["a"],"icon":"📘"}}"#
    );
    assert_eq!(
        t(PageCommand::ApplyTemplateLook { id: id(), icon: None, tags: vec![] }),
        r#"pageUpdate {"id":"p1","patch":{"tags":[]}}"#
    );
    assert_eq!(
        t(PageCommand::SetSubject { id: id(), subject: some("Physik") }),
        r#"pageUpdate {"id":"p1","patch":{"subject":"Physik"}}"#
    );
    assert_eq!(
        t(PageCommand::SetSubject { id: id(), subject: some("  ") }),
        r#"pageUpdate {"id":"p1","patch":{"subject":null}}"#
    );
    let cols = vec![DbColumn { name: "Name".into(), kind: "title".into() }];
    assert_eq!(
        t(PageCommand::SetDb { id: id(), schema: Some(cols) }),
        r#"pageUpdate {"id":"p1","patch":{"db":{"schema":[{"name":"Name","type":"title"}]}}}"#
    );
    assert_eq!(t(PageCommand::SetDb { id: id(), schema: None }), r#"pageUpdate {"id":"p1","patch":{"db":null}}"#);
    assert_eq!(
        t(PageCommand::SetProp { id: id(), name: "Raum".into(), value: "HS1".into() }),
        r#"pageUpdate {"id":"p1","patch":{"props":{"Note":"1","Raum":"HS1"}}}"#
    );
}

#[test]
fn lebenszyklus_und_verschieben_byte_gleich() {
    let s = state();
    let id = || "p1".to_owned();
    let t = |cmd| text(&s, cmd).unwrap_or_default();
    assert_eq!(t(PageCommand::Trash { id: id() }), r#"pageTrash {"id":"p1"}"#);
    assert_eq!(t(PageCommand::Restore { id: id() }), r#"pageRestore {"id":"p1"}"#);
    assert_eq!(t(PageCommand::Delete { id: id() }), r#"pageDelete {"id":"p1"}"#);
    assert_eq!(t(PageCommand::Archive { id: id() }), r#"pageArchive {"id":"p1"}"#);
    assert_eq!(t(PageCommand::Unarchive { id: id() }), r#"pageUnarchive {"id":"p1"}"#);
    assert_eq!(t(PageCommand::Move { id: id(), parent: None, order: None }), r#"pageMove {"id":"p1","parentId":null}"#);
    assert_eq!(
        t(PageCommand::Move { id: id(), parent: Some("p0".into()), order: Some(1.5) }),
        r#"pageMove {"id":"p1","parentId":"p0","order":1.5}"#
    );
}

#[test]
fn ohne_aenderung_kein_event() {
    let s = state();
    let id = || "p1".to_owned();
    assert_eq!(text(&s, PageCommand::Edit { id: id(), title: None, content: None }), None);
    assert_eq!(text(&s, PageCommand::SetSubject { id: id(), subject: Some("Mathe".into()) }), None);
    assert_eq!(text(&s, PageCommand::SetProp { id: id(), name: "Note".into(), value: "1".into() }), None);
}

#[test]
fn unbekannte_seite_wird_abgelehnt() {
    let cmd = PageCommand::SetFavorite { id: "fehlt".into(), favorite: true };
    assert_eq!(cmd.event(&state()), Err(Rule::not_found("page", "fehlt")));
    let cmd = PageCommand::Move { id: "p1".into(), parent: Some("fehlt".into()), order: None };
    assert_eq!(cmd.event(&state()), Err(Rule::not_found("page", "fehlt")));
}

#[test]
fn nicht_in_den_eigenen_teilbaum() {
    let cmd = PageCommand::Move { id: "p1".into(), parent: Some("p1".into()), order: None };
    assert_eq!(cmd.event(&state()), Err(Rule::IntoOwnSubtree));
}

/// Karte `c1` (lebend) und `c2` (im Papierkorb).
fn card_state() -> State {
    build([
        ("cardCreate", json!({ "id": "c1", "front": "F", "back": "B", "deck": "Mathe" })),
        ("cardCreate", json!({ "id": "c2", "front": "F", "back": "B", "deck": "Mathe" })),
        ("cardTrash", json!({ "id": "c2" })),
    ])
}

#[test]
fn karten_befehle_byte_gleich_und_geprueft() {
    let s = card_state();
    let t = |cmd: CardCommand| {
        cmd.event(&s).map(|ev| ev.map(|(k, p)| format!("{k} {}", serde_json::to_string(&p).unwrap())))
    };
    let ok = |v: &str| Ok(Some(v.to_owned()));
    let id = |v: &str| v.to_owned();
    assert_eq!(t(CardCommand::Archive { id: id("c1") }), ok(r#"cardArchive {"id":"c1"}"#));
    assert_eq!(t(CardCommand::Trash { id: id("c1") }), ok(r#"cardTrash {"id":"c1"}"#));
    assert_eq!(t(CardCommand::Restore { id: id("c2") }), ok(r#"cardRestore {"id":"c2"}"#));
    assert_eq!(t(CardCommand::Delete { id: id("c2") }), ok(r#"cardDelete {"id":"c2"}"#));
    assert!(matches!(t(CardCommand::Delete { id: id("c1") }), Err(Rule::Invalid(_))));
    assert_eq!(t(CardCommand::Archive { id: id("fehlt") }), Err(Rule::not_found("card", "fehlt")));
    assert_eq!(
        t(CardCommand::SetSuspended { id: id("c1"), suspended: true }),
        ok(r#"cardUpdate {"id":"c1","patch":{"suspended":true}}"#)
    );
    let now = impala_srs::Timestamp::from_millis(1_700_000_000_000);
    let srs = serde_json::to_string(&impala_srs::Srs::new(now)).unwrap();
    assert_eq!(
        t(CardCommand::Reset { id: id("c1"), now }),
        Ok(Some(format!(r#"cardUpdate {{"id":"c1","patch":{{"srs":{srs},"leech":false,"suspended":false}}}}"#)))
    );
    assert_eq!(
        t(CardCommand::Edit { id: id("c1"), front: Some(id("V")), back: None, deck: Some(id("Bio")) }),
        ok(r#"cardUpdate {"id":"c1","patch":{"front":"V","deck":"Bio"}}"#)
    );
    assert_eq!(t(CardCommand::Edit { id: id("c1"), front: None, back: None, deck: Some(id("  ")) }), Ok(None));
}

#[test]
fn noten_und_lernzeit_byte_gleich_und_geprueft() {
    let s = State::default();
    let t = |cmd: RecordCommand| {
        cmd.event(&s).map(|ev| ev.map(|(k, p)| format!("{k} {}", serde_json::to_string(&p).unwrap())))
    };
    let grade = |grade: f64, weight: Option<f64>| RecordCommand::GradeAdd {
        id: "g1".into(),
        subject: " Mathe ".into(),
        grade,
        weight,
        date: "2026-12-10".into(),
        comment: Some(" Klausur ".into()),
    };
    assert_eq!(
        t(grade(2.0, None)),
        Ok(Some(r#"gradeAdd {"id":"g1","subject":"Mathe","grade":2.0,"weight":1.0,"date":"2026-12-10","comment":"Klausur"}"#.into()))
    );
    assert!(t(grade(2.0, Some(0.1))).unwrap().unwrap().contains(r#""weight":0.25"#));
    assert!(matches!(t(grade(7.0, None)), Err(Rule::Invalid(_))));
    assert_eq!(t(RecordCommand::GradeDelete { id: "g1".into() }), Err(Rule::not_found("grade", "g1")));
    let session = SessionInput {
        id: "s1".into(),
        started_at: "a".into(),
        ended_at: "b".into(),
        duration_seconds: 60,
        segments: vec![("a".into(), "b".into())],
        category: String::new(),
        subject: Some("Mathe".into()),
        subject_source: None,
        source_id: Some("p1".into()),
    };
    assert_eq!(
        t(RecordCommand::SessionSave(Box::new(session.clone()))),
        Ok(Some(
            r#"learningSessionUpsert {"id":"s1","startedAt":"a","endedAt":"b","durationSeconds":60,"segments":[{"startedAt":"a","endedAt":"b"}],"category":"other","subject":"Mathe","sourceId":"p1"}"#.into()
        ))
    );
    let empty = SessionInput { ended_at: String::new(), ..session };
    assert!(matches!(t(RecordCommand::SessionSave(Box::new(empty))), Err(Rule::Invalid(_))));
    assert_eq!(t(RecordCommand::SessionDelete { id: "s1".into() }), Err(Rule::not_found("learning_session", "s1")));
}

#[test]
fn regal_und_chats_byte_gleich_und_geprueft() {
    let s = build([
        ("gnFolderCreate", json!({ "id": "f1", "title": "Mathe", "parentId": null, "order": 1.0 })),
        ("gnFolderCreate", json!({ "id": "f2", "title": "Analysis", "parentId": "f1", "order": 2.0 })),
        ("pageCreate", json!({ "id": "h1", "title": "Heft", "kind": "heft" })),
        ("pageCreate", json!({ "id": "p1", "title": "Notiz" })),
    ]);
    let t = |cmd: &dyn Command| {
        cmd.event(&s).map(|ev| ev.map(|(k, p)| format!("{k} {}", serde_json::to_string(&p).unwrap())))
    };
    let ok = |v: &str| Ok(Some(v.to_owned()));
    let some = |v: &str| Some(v.to_owned());
    assert_eq!(
        t(&ShelfCommand::FolderCreate { id: "f3".into(), title: " Bio ".into(), parent: some("f1"), order: 5.0 }),
        ok(r#"gnFolderCreate {"id":"f3","title":"Bio","parentId":"f1","order":5.0}"#)
    );
    assert!(matches!(
        t(&ShelfCommand::FolderCreate { id: "x".into(), title: " ".into(), parent: None, order: 1.0 }),
        Err(Rule::Invalid(_))
    ));
    assert_eq!(
        t(&ShelfCommand::FolderCreate { id: "x".into(), title: "A".into(), parent: some("fehlt"), order: 1.0 }),
        Err(Rule::not_found("folder", "fehlt"))
    );
    assert_eq!(
        t(&ShelfCommand::FolderMove { id: "f2".into(), parent: some(""), order: 3.0 }),
        ok(r#"gnFolderMove {"id":"f2","parentId":null,"order":3.0}"#)
    );
    assert!(matches!(
        t(&ShelfCommand::FolderMove { id: "f1".into(), parent: some("f2"), order: 3.0 }),
        Err(Rule::Invalid(_))
    ));
    assert_eq!(t(&ShelfCommand::FolderDelete { id: "f2".into() }), ok(r#"gnFolderDelete {"id":"f2"}"#));
    assert_eq!(
        t(&ShelfCommand::ItemMove { heft: "h1".into(), folder: some("f1"), order: 4.0 }),
        ok(r#"gnItemMove {"id":"h1","folderId":"f1","order":4.0}"#)
    );
    assert!(matches!(
        t(&ShelfCommand::ItemMove { heft: "p1".into(), folder: None, order: 4.0 }),
        Err(Rule::Invalid(_))
    ));
    let msgs = vec![json!({ "role": "user", "content": "Hallo" })];
    assert_eq!(
        t(&ChatCommand::Save {
            id: "c1".into(),
            title: String::new(),
            created: String::new(),
            now: "T".into(),
            messages: msgs
        }),
        ok(
            r#"chatUpsert {"id":"c1","title":"Hallo","created":"T","updated":"T","messages":[{"role":"user","content":"Hallo"}]}"#
        )
    );
    assert_eq!(
        t(&ChatCommand::Delete { id: "c1".into(), now: "T".into() }),
        ok(r#"chatDelete {"id":"c1","deletedAt":"T"}"#)
    );
    assert_eq!(derived_chat_title(&[]), "Neuer Chat");
}

#[test]
fn speichern_aus_dem_editor_behaelt_fremde_aenderungen() {
    let s = build([("pageCreate", json!({ "id": "p", "title": "A", "content": "eins\n\nmitte\n\nzwei FREMD" }))]);
    let save = |mine: &str, base: &str| {
        let save = PageSave {
            id: "p".into(),
            title: None,
            content: Some(mine.into()),
            base: base.into(),
            copy_id: "k".into(),
        };
        save.events(&s).unwrap()
    };
    let update = |content: &str| ("pageUpdate", json!({ "id": "p", "patch": { "content": content } }));
    // Nichts Fremdes: der Text des Editors.
    assert_eq!(save("eins neu\n\nmitte\n\nzwei FREMD", "eins\n\nmitte\n\nzwei FREMD"), [update("eins neu\n\nmitte\n\nzwei FREMD")]);
    // Fremde Änderung an anderer Stelle: beides.
    assert_eq!(save("eins neu\n\nmitte\n\nzwei", "eins\n\nmitte\n\nzwei"), [update("eins neu\n\nmitte\n\nzwei FREMD")]);
    // Hier nichts geändert: der fremde Stand bleibt, kein Event.
    assert_eq!(save("eins\n\nmitte\n\nzwei", "eins\n\nmitte\n\nzwei"), []);
    // Dieselbe Zeile: der Editor gilt, der fremde Stand wird vorher als Kopie gesichert.
    let out = save("eins\n\nmitte\n\nzwei HIER", "eins\n\nmitte\n\nzwei");
    assert_eq!(out[0].0, "pageCreate");
    assert_eq!(out[0].1["content"], "eins\n\nmitte\n\nzwei FREMD");
    assert_eq!(out[1], update("eins\n\nmitte\n\nzwei HIER"));
}

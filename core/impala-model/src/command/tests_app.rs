//! Befehle für Anlegen, Bewerten, Massenlöschen, Einstellungen, Oberfläche, Telemetrie und
//! Tagesartikel: genauer JSON-Text wie bisher in der FFI-Hülle.

use impala_srs::{Fuzz, Rating, Timestamp};
use serde_json::{Map, Value, json};

use super::tests::build;
use super::*;

fn text(state: &State, cmd: &dyn Command) -> Result<Option<String>, Rule> {
    Ok(cmd.event(state)?.map(|(kind, payload)| format!("{kind} {}", serde_json::to_string(&payload).unwrap())))
}

fn ok(v: &str) -> Result<Option<String>, Rule> {
    Ok(Some(v.to_owned()))
}

fn s(v: &str) -> String {
    v.to_owned()
}

#[test]
fn seiten_karten_und_tagesseiten_anlegen() {
    let st = build([
        ("pageCreate", json!({ "id": "p1", "title": "A", "workspaceId": "uni" })),
        ("cardCreate", json!({ "id": "c1", "front": "F", "back": "B", "deck": "Bio" })),
        ("deckCreate", json!({ "name": "Mathe::Analysis" })),
    ]);
    let t = |cmd: &dyn Command| text(&st, cmd);
    let page = |parent: Option<&str>, workspace: Option<&str>, kind: Option<&str>| NewPage {
        id: s("n"),
        title: s("T"),
        content: s("C"),
        parent: parent.map(s),
        workspace: workspace.map(s),
        kind: kind.map(s),
    };
    assert_eq!(
        t(&page(None, None, None)),
        ok(r#"pageCreate {"id":"n","title":"T","content":"C","parentId":null,"workspaceId":"default"}"#)
    );
    assert_eq!(
        t(&page(Some("p1"), None, Some("heft"))),
        ok(r#"pageCreate {"id":"n","title":"T","content":"C","parentId":"p1","workspaceId":"uni","kind":"heft"}"#)
    );
    assert_eq!(
        t(&page(Some(""), Some("w2"), None)),
        ok(r#"pageCreate {"id":"n","title":"T","content":"C","parentId":null,"workspaceId":"w2"}"#)
    );
    assert_eq!(t(&page(Some("fehlt"), None, None)), Err(Rule::not_found("parent", "fehlt")));

    let pdf = |name: &str| NewPdfPage { id: s("q"), file_name: s(name), pdf_id: s("file:1") };
    let content = serde_json::to_string(PDF_PLACEHOLDER).unwrap();
    assert_eq!(
        t(&pdf("Skript.PDF")),
        ok(&format!(
            r#"pageCreate {{"id":"q","title":"Skript","parentId":null,"content":{content},"pdfId":"file:1","tags":[],"workspaceId":"default"}}"#
        ))
    );
    for (name, title) in [("Blatt 3", "Blatt 3"), ("ä.pdf", "ä"), (".pdf", ""), ("x.pdfa", "x.pdfa")] {
        let got = t(&pdf(name)).unwrap().unwrap();
        assert!(got.contains(&format!(r#""title":"{title}","#)), "{got}");
    }

    let card = NewCard { id: s("k"), front: s("F"), back: s("B"), deck: Some(s(" ")), page_id: Some(s("p1")) };
    assert_eq!(t(&card), ok(r#"cardCreate {"id":"k","front":"F","back":"B","deck":null,"pageId":"p1"}"#));
    let cloze = NewClozeCard { id: s("z"), src: s("{{c1::a}} b"), index: 1, deck: Some(s("Bio")), page_id: None };
    let cloze_text = t(&cloze).unwrap().unwrap();
    assert!(cloze_text.starts_with(r#"cardCreate {"id":"z","front":"#), "{cloze_text}");
    assert!(
        cloze_text.ends_with(r#","pageId":null,"deck":"Bio","type":"cloze","cloze":{"src":"{{c1::a}} b","index":1}}"#)
    );

    let mut archived = st.clone();
    archived.apply(&crate::LogEvent::new("e", "2026-01-01T00:00:00.000Z", "deckArchive", json!({ "name": "Alt" })));
    let create = |name: &str| DeckCommand::Create { name: s(name) }.event(&archived);
    assert!(matches!(create("Alt"), Err(Rule::Invalid(_))) && create("Alt::Neu").is_err() && create("Frisch").is_ok());

    let ensure = |name: &str| t(&DeckCommand::Ensure { name: s(name) });
    assert_eq!(ensure("Bio"), Ok(None));
    assert_eq!(ensure("Standard"), Ok(None));
    assert_eq!(ensure("Mathe::Analysis"), Ok(None));
    // Genau dieser Name fehlt (nur ein Unterstapel ist angelegt): wie bisher neu anlegen.
    assert_eq!(ensure("Mathe"), ok(r#"deckCreate {"name":"Mathe"}"#));

    let day = DailyCommand::Day { id: s("d"), key: s("2026-12-10"), title: s("Donnerstag") };
    assert_eq!(t(&day), Err(Rule::not_found("page", "Daily Notes")));
    assert_eq!(
        t(&DailyCommand::Root { id: s("r") }),
        ok(r#"pageCreate {"id":"r","title":"Daily Notes","icon":null,"workspaceId":"default","dailyRoot":true}"#)
    );
    let with_root = build([
        ("pageCreate", json!({ "id": "r", "title": "Daily Notes", "workspaceId": "uni", "dailyRoot": true })),
        ("pageCreate", json!({ "id": "d1", "title": "Mi", "parentId": "r", "daily": "2026-12-09" })),
    ]);
    assert_eq!(text(&with_root, &DailyCommand::Root { id: s("x") }), Ok(None));
    assert_eq!(
        text(&with_root, &day),
        ok(
            r#"pageCreate {"id":"d","title":"Donnerstag","parentId":"r","workspaceId":"uni","icon":null,"daily":"2026-12-10","content":""}"#
        )
    );
    let old_day = DailyCommand::Day { id: s("x"), key: s("2026-12-09"), title: s("Mi") };
    assert_eq!(text(&with_root, &old_day), Ok(None));
    assert_eq!(daily_page(&with_root, "2026-12-09").map(|p| p.id()), Some("d1"));
}

#[test]
fn bewerten_und_zuruecknehmen() {
    let st = build([("cardCreate", json!({ "id": "c1", "front": "F", "back": "B", "deck": "Bio" }))]);
    let now = Timestamp::parse_iso("2026-12-10T10:00:00.000Z").unwrap();
    let rate = |grade| ReviewCommand::Rate { id: s("c1"), grade, now, fuzz: 0.5, review_id: s("r1") };
    let card = st.cards.get("c1").unwrap();
    let srs = card_srs(card, now).unwrap().rate(&st.plan(), Vec::new, Rating::from_grade(3.0), now, Fuzz::Sample(0.5));
    let expected = format!(
        r#"cardReview {{"id":"c1","srs":{},"grade":3,"reviewId":"r1","deck":"Bio","first":true,"learning":false,"subject":"Biologie","subjectSource":"deck-root","dueAt":{},"previousReviewAt":null,"intervalDays":null}}"#,
        serde_json::to_string(&srs).unwrap(),
        serde_json::to_string(&card.srs_due()).unwrap(),
    );
    assert_eq!(text(&st, &rate(3)), Ok(Some(expected)));
    assert!(matches!(text(&st, &rate(5)), Err(Rule::Invalid(_))));
    let missing = ReviewCommand::Rate { id: s("x"), grade: 2, now, fuzz: 0.5, review_id: s("r") };
    assert_eq!(text(&st, &missing), Err(Rule::not_found("card", "x")));
    assert_eq!(stored_srs(card, now).unwrap(), card.srs().cloned().unwrap());

    let undo =
        ReviewCommand::Undo { id: s("c1"), review_id: s("r1"), srs: json!({ "due": "D" }), was_suspended: false };
    assert_eq!(
        text(&st, &undo),
        ok(r#"cardReviewUndo {"id":"c1","reviewId":"r1","srs":{"due":"D"},"unsuspend":true}"#)
    );
}

#[test]
fn massenloeschen_erst_stapel_dann_karten() {
    let st = build([
        ("deckCreate", json!({ "name": "Bio" })),
        ("deckCreate", json!({ "name": "Bio::Zelle" })),
        ("cardCreate", json!({ "id": "c1", "front": "F", "back": "B", "deck": "Bio::Zelle" })),
        ("cardCreate", json!({ "id": "c2", "front": "F", "back": "B" })),
        ("deckTrash", json!({ "name": "Bio" })),
    ]);
    let lines = |p: Purge| {
        p.events.iter().map(|(k, v)| format!("{k} {}", serde_json::to_string(v).unwrap())).collect::<Vec<_>>()
    };
    let trash = empty_card_trash(&st);
    assert_eq!(trash.count, 1);
    assert_eq!(lines(trash), [r#"deckDelete {"name":"Bio"}"#]);
    let all = delete_all_cards(&st);
    assert_eq!(all.count, 2);
    // Wurzeln „Bio“ und „Standard“ (Karte ohne Stapel), dann beide Karten.
    let all = lines(all);
    assert_eq!(all.len(), 4);
    assert!(all.contains(&r#"deckDelete {"name":"Bio"}"#.to_owned()));
    assert!(all[..2].iter().all(|l| l.starts_with("deckDelete ")));
    assert!(all[2..].iter().all(|l| l.starts_with(r#"cardDelete {"id":"c"#)));
}

/// Neuer Unterstapel und hierher verschobene Karte unter einem gelöschten Stapel überleben das Leeren.
#[test]
fn papierkorb_leeren_laesst_aktives_stehen() {
    let mut st = build([
        ("cardCreate", json!({ "id": "alt", "front": "F", "back": "B", "deck": "Bio" })),
        ("cardCreate", json!({ "id": "zelle", "front": "F", "back": "B", "deck": "Bio::Zelle" })),
        ("cardCreate", json!({ "id": "c3", "front": "F", "back": "B", "deck": "Mathe" })),
        ("deckTrash", json!({ "name": "Bio" })),
        ("cardCreate", json!({ "id": "neu", "front": "F", "back": "B", "deck": "Bio::Neu" })),
        ("cardUpdate", json!({ "id": "c3", "patch": { "deck": "Bio" } })),
    ]);
    let purge = empty_card_trash(&st);
    assert_eq!(purge.count, 1);
    for (i, (kind, payload)) in purge.events.into_iter().enumerate() {
        st.apply(&crate::LogEvent::new(format!("p{i}"), "2026-12-10T00:00:00.000Z", kind, payload));
    }
    let mut cards: Vec<&str> = st.cards.values().map(|c| c.id()).collect();
    cards.sort_unstable();
    assert_eq!(cards, ["c3", "neu"]);
    assert_eq!(st.active_deck_names(None), ["Standard", "Bio", "Bio::Neu", "Mathe"]);
    assert!(st.trashed_deck_roots().is_empty());
}

#[test]
fn einstellungen_oberflaeche_telemetrie() {
    let st = build([
        ("settingsSet", json!({ "deckConf": { "*": { "newPerDay": 5 } } })),
        ("uiTabsSet", json!({ "tabs": ["anki:main"], "activeTabId": "anki:main" })),
    ]);
    let t = |cmd: &dyn Command| text(&st, cmd);
    let mut patch = Map::new();
    patch.insert(s("theme"), Value::from("dark"));
    assert_eq!(t(&SettingsCommand::Patch(patch)), ok(r#"settingsSet {"theme":"dark"}"#));
    let conf = DeckConfValues { new_per_day: 10, rev_per_day: 100, leech_threshold: 0, suspend_leeches: true };
    assert_eq!(
        t(&SettingsCommand::DeckConf { key: s("Bio"), conf: Some(conf) }),
        ok(
            r#"settingsSet {"deckConf":{"*":{"newPerDay":5},"Bio":{"newPerDay":10,"revPerDay":100,"leechThreshold":1,"leechAction":"suspend"}}}"#
        )
    );
    assert_eq!(t(&SettingsCommand::DeckConf { key: s("*"), conf: None }), ok(r#"settingsSet {"deckConf":{}}"#));
    assert_eq!(
        t(&SettingsCommand::CloudflareLogin { key: s("k"), url: String::new() }),
        ok(r#"settingsSet {"cfSyncKey":"k"}"#)
    );
    assert_eq!(
        t(&SettingsCommand::CloudflareLogin { key: s("k"), url: s("https://u") }),
        ok(r#"settingsSet {"cfSyncKey":"k","cfUrl":"https://u"}"#)
    );

    assert_eq!(t(&UiCommand::Tabs { tabs: vec![s("anki:main")], active: Some(s("anki:main")) }), Ok(None));
    let many: Vec<String> = (0..14).map(|i| i.to_string()).collect();
    assert_eq!(
        t(&UiCommand::Tabs { tabs: many, active: None }),
        ok(r#"uiTabsSet {"tabs":["2","3","4","5","6","7","8","9","10","11","12","13"],"activeTabId":null}"#)
    );
    assert_eq!(t(&UiCommand::Tree { key: s("ws:x"), open: false }), ok(r#"uiTreeSet {"key":"ws:x","open":false}"#));
    assert_eq!(t(&NewWorkspace { id: s("w"), name: s("Uni") }), ok(r#"workspaceCreate {"id":"w","name":"Uni"}"#));
    let mut data = Map::new();
    data.insert(s("ms"), Value::from(5));
    assert_eq!(
        t(&Telemetry { id: s("t"), kind: s("review"), data }),
        ok(r#"teleEvent {"id":"t","kind":"review","data":{"ms":5}}"#)
    );

    let pages = build([("pageCreate", json!({ "id": "p", "title": "A", "workspaceId": "uni" }))]);
    let ws = |w: &str| text(&pages, &PageCommand::SetWorkspace { id: s("p"), workspace: s(w) });
    assert_eq!(ws("uni"), Ok(None));
    assert_eq!(ws("privat"), ok(r#"pageUpdate {"id":"p","patch":{"workspaceId":"privat"}}"#));
}

#[test]
fn tagesartikel_ganz_mit_anlagezeit() {
    let st = build([(
        "homeArticleUpsert",
        json!({ "id": "a1", "day": "2026-12-09", "created": "C", "updated": "U", "readAt": null, "topics": ["x"],
                "focus": null, "title": "T", "body": "B", "sources": [{ "id": "p", "title": "P", "archived": true }] }),
    )]);
    let t = |cmd: &dyn Command| text(&st, cmd);
    let save = |id: &str, body: &str| ArticleCommand::Save {
        id: s(id),
        day: s("2026-12-10"),
        title: s("Neu"),
        body: s(body),
        topics: vec![s("y")],
        focus: Some(s("f")),
        sources: vec![ArticleSource { id: s("q"), title: s("Q"), archived: false }],
        now: s("N"),
    };
    assert_eq!(
        t(&save("a1", "Text")),
        ok(
            r#"homeArticleUpsert {"id":"a1","day":"2026-12-10","created":"C","updated":"N","readAt":null,"topics":["y"],"focus":"f","title":"Neu","body":"Text","sources":[{"id":"q","title":"Q"}]}"#
        )
    );
    assert!(t(&save("neu", "Text")).unwrap().unwrap().contains(r#""created":"N","updated":"N""#));
    assert!(matches!(t(&save("a1", "  ")), Err(Rule::Invalid(_))));
    assert_eq!(
        t(&ArticleCommand::MarkRead { id: s("a1"), now: s("R") }),
        ok(
            r#"homeArticleUpsert {"id":"a1","day":"2026-12-09","created":"C","updated":"R","readAt":"R","topics":["x"],"focus":null,"title":"T","body":"B","sources":[{"id":"p","title":"P","archived":true}]}"#
        )
    );
    assert_eq!(t(&ArticleCommand::MarkRead { id: s("x"), now: s("R") }), Err(Rule::not_found("article", "x")));
}

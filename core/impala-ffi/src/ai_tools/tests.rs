use serde_json::json;

use super::*;

fn env<'a>(core: &'a Shared, transcript: &'a RefCell<Vec<Value>>, notify: &'a dyn Fn(&Value)) -> Env<'a> {
    let now = LocalTime { year: 2026, month: 10, day: 28, weekday: 3, hour: 14, minute: 5 };
    Env {
        core,
        search: None,
        platform: None,
        active_page: None,
        heft_index: 0,
        now,
        utc_offset: 60,
        transcript,
        notify,
        http: None,
    }
}

fn run(e: &mut Env<'_>, name: &str, args: Value) -> (Value, Option<Value>) {
    e.exec(name, &args)
}

#[test]
fn change_legt_an_und_macht_rueckgaengig() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let existing = core.create_page("Mathe".into(), "Zeile A\nZeile B".into(), None, None).unwrap();
    let (transcript, notify) = (RefCell::new(vec![]), |_: &Value| {});
    let mut e = env(&core.inner, &transcript, &notify);

    let ops = json!({ "operations": [
        { "op": "page.create", "title": "Neu", "content": "Hallo", "parent": "Mathe" },
        { "op": "page.patch", "title": "Mathe", "search": "Zeile B", "replace": "Zeile C" },
        { "op": "card.create", "front": "Was ist 1+1?", "back": "2", "deck": "Rechnen" },
    ]});
    let (res, undo) = run(&mut e, "change", ops);
    assert_eq!(res["ok"], true, "{res}");
    assert_eq!(res["operations"], 3);
    let undo = undo.unwrap();
    assert!(undo["pages"].as_array().unwrap().len() == 2 && undo["cards"].as_array().unwrap().len() == 1);
    assert_eq!(core.page(existing.clone()).unwrap().content, "Zeile A\nZeile C");
    let neu = core.children_of(Some(existing.clone()), None);
    assert_eq!(neu[0].title, "Neu");
    assert_eq!(core.cards_in_deck("Rechnen".into()).len(), 1);

    core.undo_ai_changes(undo.to_string()).unwrap();
    assert_eq!(core.page(existing.clone()).unwrap().content, "Zeile A\nZeile B");
    assert!(core.children_of(Some(existing), None).is_empty());
    assert!(core.cards_in_deck("Rechnen".into()).is_empty());
}

#[test]
fn fehlerhafte_operation_nimmt_alles_zurueck() {
    let core = ImpalaCore::open_in_memory().unwrap();
    core.create_page("Seite".into(), "Text".into(), None, None).unwrap();
    let (transcript, notify) = (RefCell::new(vec![]), |_: &Value| {});
    let mut e = env(&core.inner, &transcript, &notify);
    let (res, undo) = run(
        &mut e,
        "change",
        json!({ "operations": [
            { "op": "page.create", "title": "Eins" },
            { "op": "page.patch", "title": "Seite", "search": "gibtsnicht", "replace": "x" },
        ]}),
    );
    assert!(undo.is_none());
    // Die Vorprüfung lehnt ab, bevor irgendetwas geschrieben wird.
    let msg = res["error"].as_str().unwrap();
    assert!(msg.contains("Operation 2 (page.patch)") && msg.contains("Keine Änderungen ausgeführt"), "{res}");
    assert_eq!(core.children_of(None, None).len(), 1);
    // Trockenlauf: geprüft, nichts geschrieben.
    let (res, undo) =
        run(&mut e, "change", json!({ "dry_run": true, "operations": [{ "op": "page.create", "title": "Zwei" }] }));
    assert_eq!((res["dryRun"].clone(), undo), (Value::Bool(true), None));
    assert_eq!(core.children_of(None, None).len(), 1);
    // Validierung vor der Ausführung.
    let (res, _) = run(&mut e, "change", json!({ "operations": [{ "op": "page.create" }] }));
    assert!(res["error"].as_str().unwrap().contains("title fehlt"));
}

#[test]
fn undo_scheitert_nach_spaeterer_aenderung_und_heft_wird_ergaenzt() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let heft = core.create_heft("Skizzen".into(), None, None).unwrap();
    let (transcript, notify) = (RefCell::new(vec![]), |_: &Value| {});
    let mut e = env(&core.inner, &transcript, &notify);
    let (res, undo) = run(
        &mut e,
        "change",
        json!({ "operations": [{ "op": "heft.append", "title": "Skizzen", "text": "Notiz im Heft" }] }),
    );
    assert_eq!(res["ok"], true, "{res}");
    let page_id = core.heft_page_ids(heft.clone())[0].clone();
    assert_eq!(core.heft_page(heft.clone(), page_id.clone()).unwrap().texts[0].text, "Notiz im Heft");
    let undo = undo.unwrap();
    assert_eq!(undo["heftDocs"].as_array().unwrap().len(), 1);

    // Spätere Änderung am Heft → Rückgängig verweigert, bis sie zurückgenommen ist.
    let (_, second) = run(
        &mut e,
        "change",
        json!({ "operations": [{ "op": "heft.append", "title": "Skizzen", "text": "Zweite Notiz" }] }),
    );
    assert!(core.undo_ai_changes(undo.to_string()).is_err());
    core.undo_ai_changes(second.unwrap().to_string()).unwrap();
    core.undo_ai_changes(undo.to_string()).unwrap();
    assert!(core.heft_page(heft, page_id).unwrap().texts.is_empty());
}

#[test]
fn lesen_und_karten_werkzeuge() {
    let core = ImpalaCore::open_in_memory().unwrap();
    core.create_page("Analysis".into(), "Integrale und Ableitungen".into(), None, None).unwrap();
    core.create_card("Was ist ein Integral?".into(), "Fläche".into(), Some("Mathe".into()), None).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(10));
    let (transcript, notify) = (RefCell::new(vec![]), |_: &Value| {});
    let mut e = env(&core.inner, &transcript, &notify);

    let (r, _) = run(&mut e, "inspect", json!({ "kind": "page", "titles": ["analysis"] }));
    assert_eq!(r["pages"][0]["content"], "Integrale und Ableitungen");
    let (r, _) = run(&mut e, "inspect", json!({ "kind": "search", "query": "ableitungen" }));
    assert_eq!(r["results"][0]["title"], "Analysis");
    let (r, _) = run(&mut e, "inspect", json!({ "kind": "decks" }));
    let mathe = r["decks"].as_array().unwrap().iter().find(|d| d["name"] == "Mathe").expect("Stapel Mathe");
    assert_eq!(mathe["cards"], 1);
    let (r, _) = run(&mut e, "inspect", json!({ "kind": "cards", "query": "integral" }));
    assert_eq!(r["totalMatches"], 1);
    let (r, _) = run(&mut e, "inspect", json!({ "kind": "context" }));
    assert!(r["now"].as_str().unwrap().starts_with("Mittwoch, 28. Oktober 2026, 14:05"), "{r}");
    let (r, _) = run(&mut e, "inspect", json!({ "kind": "semantic-quatsch" }));
    assert!(r["error"].is_string());
    // Mehrdeutig/unbekannt → Fehlertexte für das Modell.
    let (r, _) = run(&mut e, "change", json!({ "operations": [{ "op": "deck.trash", "deck": "gibts-nicht" }] }));
    assert!(r["error"].as_str().unwrap().contains("Stapel nicht gefunden"), "{r}");
    let (r, _) = run(&mut e, "calculate", json!({ "expression": "a = 2; a + 1" }));
    assert_eq!(r["result"], "3");
    let (r, _) = run(&mut e, "gibts_nicht", json!({}));
    assert!(r["error"].as_str().unwrap().contains("nicht verfügbar"));
}

#[test]
fn deck_und_card_change_bleiben_ohne_pages_klon_rueckgaengig() {
    let core = ImpalaCore::open_in_memory().unwrap();
    core.create_card("Frage 1".into(), "Antwort 1".into(), Some("Alt".into()), None).unwrap();
    let (transcript, notify) = (RefCell::new(vec![]), |_: &Value| {});
    let mut e = env(&core.inner, &transcript, &notify);

    let (res, undo) =
        run(&mut e, "change", json!({ "operations": [{ "op": "deck.rename", "deck": "Alt", "to": "Neu" }] }));
    assert_eq!(res["ok"], true, "{res}");
    let undo = undo.unwrap();
    assert_eq!(undo["pages"], json!([]));
    assert_eq!(undo["cards"].as_array().unwrap().len(), 1);
    assert_eq!(core.cards_in_deck("Neu".into()).len(), 1);

    core.undo_ai_changes(undo.to_string()).unwrap();
    assert_eq!(core.cards_in_deck("Alt".into()).len(), 1);
    assert!(core.cards_in_deck("Neu".into()).is_empty());
}

#[test]
fn list_pages_ordner_pfad_und_duplikat_schutz() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let km = core.create_page("Kontinuumsmechanik".into(), String::new(), None, None).unwrap();
    let vl = core.create_page("Vorlesungen".into(), String::new(), Some(km.clone()), None).unwrap();
    core.create_page("4 · Lager".into(), String::new(), Some(vl), None).unwrap();
    let mathe = core.create_page("Mathe".into(), String::new(), None, None).unwrap();
    core.create_page("Vorlesungen".into(), String::new(), Some(mathe), None).unwrap();
    let (transcript, notify) = (RefCell::new(vec![]), |_: &Value| {});
    let mut e = env(&core.inner, &transcript, &notify);

    // Ordnerfilter liefert nur Nachkommen von Kontinuumsmechanik (inkl. Unterordner).
    let (r, _) = run(&mut e, "inspect", json!({ "kind": "pages", "parent": "Kontinuumsmechanik" }));
    let titles: Vec<&str> = r["pages"].as_array().unwrap().iter().map(|p| p["title"].as_str().unwrap()).collect();
    assert_eq!(titles.len(), 2, "{titles:?}");
    assert!(titles.contains(&"4 · Lager") && titles.contains(&"Kontinuumsmechanik/Vorlesungen"));

    // Pfad-Query findet Nachkommen auch ohne parent.
    let (r, _) = run(&mut e, "inspect", json!({ "kind": "pages", "query": "Kontinuumsmechanik/Vorlesungen/4" }));
    assert_eq!(r["pages"].as_array().unwrap().len(), 1);

    // Unbekannter Ordner liefert klaren Fehler.
    let (r, _) = run(&mut e, "inspect", json!({ "kind": "pages", "parent": "GibtsNicht" }));
    assert!(r["error"].as_str().unwrap().contains("Ordner nicht gefunden"));

    // Duplikat im selben Ordner wird abgelehnt, im anderen Ordner erlaubt.
    let (r, _) = run(
        &mut e,
        "change",
        json!({ "operations": [{ "op": "page.create", "title": "Vorlesungen", "parent": "Kontinuumsmechanik" }] }),
    );
    assert!(r["error"].as_str().unwrap().contains("existiert bereits"));
    let (r, _) = run(
        &mut e,
        "change",
        json!({ "operations": [{ "op": "page.create", "title": "4 · Lager", "parent": "Mathe" }] }),
    );
    assert_eq!(r["ok"], true, "{r}");

    // Nach Löschen (page.trash) darf im selben Batch neu angelegt werden.
    let (r, _) = run(
        &mut e,
        "change",
        json!({ "operations": [
            { "op": "page.trash", "title": "Mathe/4 · Lager" },
            { "op": "page.create", "title": "4 · Lager", "parent": "Mathe" },
        ]}),
    );
    assert_eq!(r["ok"], true, "{r}");
}

/// Plattform, deren WebView jede Seite „zeichnet“ (oder scheitert).
struct Screen {
    works: bool,
    pages: std::sync::Mutex<Vec<String>>,
}

impl AiPlatform for Screen {
    fn ask(&self, _: String, _: Vec<String>) -> Option<String> {
        None
    }
    fn heft_page_image(&self, _: String, _: u32) -> Option<String> {
        None
    }
    fn run_page(&self, html: String) -> Option<String> {
        let mut pages = self.pages.lock().unwrap();
        pages.push(html);
        self.works.then(|| format!("data:image/webp;base64,AAA{}", pages.len()))
    }
}

#[test]
fn arbeitsblatt_als_neues_heft_anhaengen_und_zuruecknehmen() {
    let core = ImpalaCore::open_in_memory().unwrap();
    core.create_page("Physik".into(), String::new(), None, None).unwrap();
    let screen = Arc::new(Screen { works: true, pages: Default::default() });
    let platform: Arc<dyn AiPlatform> = screen.clone();
    let (transcript, notify) = (RefCell::new(vec![]), |_: &Value| {});
    let mut e = Env { platform: Some(&platform), ..env(&core.inner, &transcript, &notify) };
    let blocks = json!([{ "type": "rechenbox", "prompt": "Berechne $U = R \\cdot I$.", "solution": "12 V" }]);

    let args = json!({ "title": "Ohmsches Gesetz", "parent": "Physik", "blocks": blocks, "include_solutions": true });
    let (dry, undo) = run(&mut e, "create_worksheet", json!({ "dry_run": true, "title": "Test", "blocks": blocks }));
    assert!(dry["dryRun"] == true && undo.is_none() && screen.pages.lock().unwrap().is_empty(), "{dry}");

    // Neues Heft: Die leere Startseite weicht, jede Seite trägt Bild und Text.
    let (res, first) = run(&mut e, "create_worksheet", args.clone());
    assert_eq!((&res["ok"], &res["pagesAdded"], &res["pageCount"]), (&json!(true), &json!(2), &json!(2)), "{res}");
    let id = res["id"].as_str().unwrap().to_owned();
    assert_eq!(core.page(id.clone()).unwrap().summary.title, "Ohmsches Gesetz");
    let ids = core.heft_page_ids(id.clone());
    let page = core.heft_page(id.clone(), ids[0].clone()).unwrap();
    assert!(page.images.iter().any(|i| i.background), "{page:?}");
    let doc = guard(&core.inner).model.state().hefte.get(&id).unwrap().clone();
    assert!(doc.pages[0].ocr_text.contains("Berechne") && doc.pages[1].ocr_text.contains("12 V"));

    // Anhängen über den Titel; Rückgängig stellt genau den Stand davor her.
    let append = json!({ "title": "Mehr", "heft": "ohmsches gesetz", "blocks": blocks });
    let (res, second) = run(&mut e, "create_worksheet", append);
    assert_eq!((&res["id"], &res["pageCount"]), (&json!(id), &json!(3)), "{res}");
    let first = first.unwrap().to_string();
    assert!(core.undo_ai_changes(first.clone()).is_err(), "das Heft hat sich seitdem geändert");
    core.undo_ai_changes(second.unwrap().to_string()).unwrap();
    assert_eq!(core.heft_page_ids(id.clone()), ids);
    core.undo_ai_changes(first).unwrap();
    assert!(core.page(id).is_none());

    // Fehler: unbekanntes Heft, kein Heft, Bild gescheitert (dann bleibt auch kein leeres Heft).
    for (heft, part) in [("Fehlt", "nicht gefunden"), ("Physik", "nicht gefunden")] {
        let (res, _) = run(&mut e, "create_worksheet", json!({ "title": "X", "heft": heft, "blocks": blocks }));
        assert!(res["error"].as_str().unwrap().contains(part), "{res}");
    }
    let platform: Arc<dyn AiPlatform> = Arc::new(Screen { works: false, pages: Default::default() });
    let mut e = Env { platform: Some(&platform), ..env(&core.inner, &transcript, &notify) };
    let (res, undo) = run(&mut e, "create_worksheet", args);
    assert!(res["error"].as_str().unwrap().contains("nicht gezeichnet") && undo.is_none(), "{res}");
    assert_eq!(core.children_of(None, None).len(), 1);
}

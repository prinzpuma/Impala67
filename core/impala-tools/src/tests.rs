use impala_model::Model;
use impala_model::search::NoteSearch;
use serde_json::{Value, json};

use crate::{Context, Host, run, run_flat, undo};

/// Modell im Speicher; Events bekommen fortlaufende IDs und Zeiten.
#[derive(Default)]
struct Mem {
    m: Model,
    s: NoteSearch,
    n: u64,
}

impl Host for Mem {
    fn model(&self) -> &Model {
        &self.m
    }
    fn search(&mut self, query: &str, include_archived: bool) -> Vec<impala_model::search::NoteHit> {
        self.s.search(&self.m, query, include_archived)
    }
    fn backlinks(&mut self, id: &str) -> Vec<String> {
        self.s.backlinks(&self.m, id)
    }
    fn dispatch(&mut self, kind: &str, payload: Value) -> Result<(), String> {
        let id = self.new_id();
        let n = self.n;
        let now = format!("2026-11-19T10:{:02}:{:02}.{:03}Z", n / 60_000 % 60, n / 1000 % 60, n % 1000);
        self.m.apply_local(Model::local_event(kind, payload, &id, &now));
        Ok(())
    }
    fn new_id(&mut self) -> String {
        self.n += 1;
        format!("id-{}", self.n)
    }
}

impl Mem {
    fn page(&mut self, title: &str, parent: Option<&str>) -> String {
        let id = self.new_id();
        self.dispatch(
            "pageCreate",
            json!({ "id": id, "title": title, "parentId": parent, "content": "", "workspaceId": "default" }),
        )
        .unwrap();
        id
    }
    fn content(&self, id: &str) -> String {
        self.m.state().pages.get(id).map(|p| p.content().to_owned()).unwrap_or_default()
    }
}

fn ctx() -> Context {
    // Mittwoch, 28. Oktober 2026, 14:05 (UTC+1)
    Context::at(1_793_192_700_000, 60)
}

#[test]
fn change_legt_an_und_macht_rueckgaengig() {
    let mut h = Mem::default();
    let mathe = h.page("Mathe", None);
    h.dispatch("pageUpdate", json!({ "id": mathe, "patch": { "content": "Zeile A\nZeile B" } })).unwrap();
    let ops = json!({ "operations": [
        { "op": "page.create", "title": "Neu", "content": "Hallo", "parent": "Mathe" },
        { "op": "page.patch", "title": "Mathe", "search": "Zeile B", "replace": "Zeile C" },
        { "op": "card.create", "front": "Was ist 1+1?", "back": "2", "deck": "Rechnen" },
    ]});
    let (res, set) = run(&mut h, &ctx(), "change", &ops).unwrap();
    assert_eq!(res["ok"], true, "{res}");
    let set = set.unwrap();
    assert_eq!(set["pages"].as_array().unwrap().len(), 2);
    assert_eq!(h.content(&mathe), "Zeile A\nZeile C");
    assert_eq!(h.m.state().active_cards().len(), 1);

    undo(&mut h, &set).unwrap();
    assert_eq!(h.content(&mathe), "Zeile A\nZeile B");
    assert!(h.m.state().active_cards().is_empty());
    assert!(h.m.state().find_page("Neu", true).is_none());
}

/// „Mathe“ gab es nur als Oberstapel von „Mathe::Analysis“. Die KI legt ihn an; Rückgängig darf den
/// Unterstapel und seine Karten nicht mitlöschen.
#[test]
fn rueckgaengig_loescht_keine_fremden_unterstapel() {
    let mut h = Mem::default();
    h.dispatch("cardCreate", json!({ "id": "k", "front": "F", "back": "B", "deck": "Mathe::Analysis" })).unwrap();
    let ops = json!({ "operations": [
        { "op": "card.create", "front": "Neu", "back": "x", "deck": "Mathe" },
        { "op": "card.create", "front": "Tief", "back": "x", "deck": "Physik::Mechanik" },
    ]});
    let (res, set) = run(&mut h, &ctx(), "change", &ops).unwrap();
    assert_eq!(res["ok"], true, "{res}");
    undo(&mut h, &set.unwrap()).unwrap();
    let state = h.m.state();
    assert_eq!(state.cards.keys().collect::<Vec<_>>(), ["k"]);
    assert!(state.decks.contains_key("Mathe::Analysis"));
    assert!(!state.decks.keys().any(|d| d.starts_with("Physik")), "leere neue Stapel verschwinden");
}

/// Ein von der KI angelegtes Heft, in das inzwischen geschrieben wurde, löscht „Rückgängig“ nicht.
#[test]
fn rueckgaengig_loescht_kein_beschriebenes_heft() {
    let mut h = Mem::default();
    let create = json!({ "operations": [{ "op": "page.create", "title": "Blatt 5", "heft": true }] });
    let (_, set) = run(&mut h, &ctx(), "change", &create).unwrap();
    let set = set.unwrap();
    let id = h.m.state().find_page("Blatt 5", true).unwrap().id().to_owned();
    let page = h.m.state().hefte.get(&id).unwrap().pages[0].id.clone();
    let stroke = json!({ "t": "s+", "p": page, "o": { "id": "s1", "pts": [[1, 2, 0.5], [9, 9, 0.5]] } });
    h.dispatch("heftOps", json!({ "pageId": id, "ops": [stroke] })).unwrap();
    assert!(undo(&mut h, &set).unwrap_err().contains("erneut geändert"));
    assert_eq!(h.m.state().hefte.get(&id).unwrap().pages[0].strokes.len(), 1);
    // Wieder leer: Dann geht es.
    h.dispatch("heftOps", json!({ "pageId": id, "ops": [{ "t": "s-", "p": page, "ids": ["s1"] }] })).unwrap();
    undo(&mut h, &set).unwrap();
    assert!(!h.m.state().pages.contains_key(&id));
}

/// `page.append` auf ein Heft schreibt ein Textfeld: Auch das nimmt eine gescheiterte Aktion zurück.
#[test]
fn gescheiterte_aktion_nimmt_hefttext_zurueck() {
    let mut h = Mem::default();
    let heft = h.new_id();
    h.dispatch("pageCreate", json!({ "id": heft, "title": "Heft", "kind": "heft" })).unwrap();
    h.dispatch("heftOps", json!({ "pageId": heft, "ops": [{ "t": "pg+", "page": { "id": "p1" } }] })).unwrap();
    let texts = |h: &Mem| h.m.state().hefte.get(&heft).unwrap().pages[0].texts.len();
    let append = json!({ "op": "page.append", "title": "Heft", "content": "mehr" });
    let ops = json!({ "operations": [append, { "op": "deck.trash", "deck": "Fehlt" }] });
    let (res, _) = run(&mut h, &ctx(), "change", &ops).unwrap();
    assert!(res["error"].as_str().unwrap().contains("zurückgenommen"), "{res}");
    assert_eq!(texts(&h), 0);
    let (_, set) = run(&mut h, &ctx(), "change", &json!({ "operations": [append] })).unwrap();
    assert_eq!(texts(&h), 1);
    undo(&mut h, &set.unwrap()).unwrap();
    assert_eq!(texts(&h), 0);
}

#[test]
fn ordnerfilter_pfade_und_duplikat_schutz() {
    let mut h = Mem::default();
    let km = h.page("Kontinuumsmechanik", None);
    let vl = h.page("Vorlesungen", Some(&km));
    h.page("4 · Lager", Some(&vl));
    let mathe = h.page("Mathe", None);
    h.page("Vorlesungen", Some(&mathe));
    let c = ctx();

    let (r, _) = run_flat(&mut h, &c, "list_pages", &json!({ "parent": "Kontinuumsmechanik" })).unwrap();
    let titles: Vec<&str> = r["pages"].as_array().unwrap().iter().map(|p| p["title"].as_str().unwrap()).collect();
    assert_eq!(titles.len(), 2, "{titles:?}");
    assert!(titles.contains(&"4 · Lager") && titles.contains(&"Kontinuumsmechanik/Vorlesungen"));
    let (r, _) = run_flat(&mut h, &c, "list_pages", &json!({ "query": "Kontinuumsmechanik/Vorlesungen/4" })).unwrap();
    assert_eq!(r["pages"].as_array().unwrap().len(), 1);
    let (r, _) = run_flat(&mut h, &c, "list_pages", &json!({ "parent": "GibtsNicht" })).unwrap();
    assert!(r["error"].as_str().unwrap().contains("Ordner nicht gefunden"));

    let dup = json!({ "pages": [{ "title": "Vorlesungen", "parent": "Kontinuumsmechanik" }] });
    let (r, _) = run_flat(&mut h, &c, "create_pages", &dup).unwrap();
    assert!(r["error"].as_str().unwrap().contains("existiert bereits"), "{r}");
    let (r, _) =
        run_flat(&mut h, &c, "create_pages", &json!({ "pages": [{ "title": "4 · Lager", "parent": "Mathe" }] }))
            .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    // Heft anlegen: kind heft, ID in der Antwort und in list_pages
    let (r, _) =
        run_flat(&mut h, &c, "create_pages", &json!({ "pages": [{ "title": "Blatt 5", "heft": true }] })).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    let heft = h.m.state().find_page("Blatt 5", true).map(|p| (p.is_heft(), p.id().to_owned())).unwrap();
    assert!(heft.0);
    let (r, _) = run_flat(&mut h, &c, "list_pages", &json!({ "query": "Blatt 5" })).unwrap();
    assert_eq!(r["pages"][0]["id"], heft.1, "{r}");
    assert_eq!(r["pages"][0]["pageCount"], 1, "{r}");
    assert_eq!(r["pages"][0]["hasPdf"], false, "{r}");
    h.dispatch(
        "heftOps",
        json!({ "pageId": heft.1, "ops": [
            { "t": "pg+", "page": { "id": "pg1" } },
            { "t": "pgb", "p": "pg1", "bg": { "id": "bg1", "ref": "blob1", "x": 0, "y": 0, "w": 1000, "h": 1414 } }
        ] }),
    )
    .unwrap();
    let (r, _) = run_flat(&mut h, &c, "list_pages", &json!({ "query": "Blatt 5" })).unwrap();
    assert_eq!(r["pages"][0]["hasPdf"], true, "{r}");
    assert_eq!(r["pages"][0]["pageCount"], 2, "{r}");
    let (r, _) = run_flat(&mut h, &c, "read_pages", &json!({ "ids": [heft.1] })).unwrap();
    assert_eq!(r["pages"][0]["hasPdf"], true, "{r}");
    // Teil-Treffer in der Suche
    h.dispatch("pageUpdate", json!({ "id": mathe, "patch": { "content": "Eigenwerte und Eigenvektoren" } })).unwrap();
    let (r, _) = run_flat(&mut h, &c, "search", &json!({ "query": "eigenwert" })).unwrap();
    assert_eq!(r["results"][0]["title"], "Mathe", "{r}");
}

#[test]
fn trockenlauf_und_validierung() {
    let mut h = Mem::default();
    h.page("Seite", None);
    let c = ctx();
    let (r, set) =
        run_flat(&mut h, &c, "create_pages", &json!({ "dry_run": true, "pages": [{ "title": "Zwei" }] })).unwrap();
    assert_eq!((r["dryRun"].clone(), set), (Value::Bool(true), None));
    assert_eq!(r["ops"][0]["op"], "page.create");
    assert!(h.m.state().find_page("Zwei", true).is_none());
    let (r, _) = run(
        &mut h,
        &c,
        "change",
        &json!({ "operations": [
            { "op": "page.create", "title": "Eins" },
            { "op": "page.patch", "title": "Seite", "search": "gibtsnicht", "replace": "x" },
        ]}),
    )
    .unwrap();
    assert!(r["error"].as_str().unwrap().contains("Keine Änderungen ausgeführt"), "{r}");
    assert!(h.m.state().find_page("Eins", true).is_none());
    let (r, _) = run(&mut h, &c, "inspect", &json!({ "kind": "context" })).unwrap();
    assert!(r["now"].as_str().unwrap().starts_with("Mittwoch, 28. Oktober 2026, 14:05"), "{r}");
    assert!(run(&mut h, &c, "calculate", &json!({})).is_none());
}

#[test]
fn chats_aus_dem_kontext() {
    let mut h = Mem::default();
    let mut c = ctx();
    c.chats = Some(vec![json!({ "id": "c1", "title": "Lernplan", "updated": "2026-11-01T10:00:00Z",
        "messages": [{ "role": "user", "content": "Wann ist die Klausur in Analysis?" }] })]);
    let (r, _) = run(&mut h, &c, "inspect", &json!({ "kind": "chats", "query": "klausur" })).unwrap();
    assert_eq!(r["totalMatches"], 1, "{r}");
    assert_eq!(r["results"][0]["chatTitle"], "Lernplan");
}

#[test]
fn suche_filter_und_backlinks() {
    let mut h = Mem::default();
    let s1 = h.page("Semester 1", None);
    let s3 = h.page("Semester 3", None);
    let alt = h.page("Mechanik Alt", Some(&s1));
    let neu = h.page("Spannungstensor", Some(&s3));
    let index = h.page("Übersicht", Some(&s3));
    h.m.apply_local(Model::local_event(
        "pageUpdate",
        json!({ "id": alt, "patch": { "content": "Spannung im Stab", "archived": true } }),
        "e-alt",
        "2026-06-01T10:00:00.000Z",
    ));
    h.m.apply_local(Model::local_event(
        "pageUpdate",
        json!({ "id": neu, "patch": { "content": "Spannung im 3D-Körper" } }),
        "e-neu",
        "2026-12-07T10:00:00.000Z",
    ));
    h.m.apply_local(Model::local_event(
        "pageUpdate",
        json!({ "id": index, "patch": { "content": "Siehe auch Spannungstensor für 3D-Spannung." } }),
        "e-idx",
        "2026-12-10T10:00:00.000Z",
    ));
    let c = ctx();

    // parent + archived=false + since + sort=updated + id/updated in Treffern
    let (r, _) =
        run_flat(&mut h, &c, "search", &json!({ "query": "Spannung", "parent": "Semester 3", "sort": "updated" }))
            .unwrap();
    let res = r["results"].as_array().unwrap();
    assert_eq!(res.len(), 2, "{r}");
    assert_eq!(res[0]["id"], index);
    assert_eq!(res[0]["updated"], "2026-12-10");
    assert_eq!(res[1]["id"], neu);

    let (r, _) = run_flat(&mut h, &c, "search", &json!({ "query": "Spannung", "archived": true })).unwrap();
    assert_eq!(r["totalMatches"], 1, "{r}");
    assert_eq!(r["results"][0]["id"], alt);

    let (r, _) = run_flat(&mut h, &c, "search", &json!({ "query": "Spannung", "since": "2026-12-08" })).unwrap();
    assert_eq!(r["totalMatches"], 1, "{r}");
    assert_eq!(r["results"][0]["id"], index);

    // Backlinks beim Lesen + Einzel-String-Toleranz (`title` statt `titles`)
    let (r, _) = run_flat(&mut h, &c, "read_pages", &json!({ "title": "Spannungstensor" })).unwrap();
    assert_eq!(r["pages"][0]["backlinks"], json!(["Übersicht"]), "{r}");
    let (r, _) = run_flat(&mut h, &c, "read_pages", &json!({ "ids": [index] })).unwrap();
    assert!(r["pages"][0].get("backlinks").is_none(), "{r}");

    // list_pages mit since & limit
    let (r, _) =
        run_flat(&mut h, &c, "list_pages", &json!({ "parent": "Semester 3", "since": "2026-12-08", "limit": 1 }))
            .unwrap();
    assert_eq!(r["pages"].as_array().unwrap().len(), 1, "{r}");
    assert_eq!(r["pages"][0]["id"], index);

    // headings bei abgeschnittener langer Seite
    let lang = h.page("Lang", None);
    let body = format!("# Intro\n{}\n## Zweiter Teil\n```md\n## Ignorieren\n```\n### Detail\n", "x".repeat(12_000));
    h.dispatch("pageUpdate", json!({ "id": lang, "patch": { "content": body } })).unwrap();
    let (r, _) = run_flat(&mut h, &c, "read_pages", &json!({ "ids": [lang] })).unwrap();
    assert_eq!(r["pages"][0]["headings"], json!(["# Intro", "## Zweiter Teil", "### Detail"]), "{r}");
}

impl Mem {
    fn heft(&mut self, title: &str) -> String {
        let id = self.new_id();
        self.dispatch(
            "pageCreate",
            json!({ "id": id, "title": title, "content": "", "workspaceId": "default", "kind": "heft" }),
        )
        .unwrap();
        id
    }
    /// Regal-Reihenfolge eines Ordners als Titel.
    fn shelf(&self, folder: Option<&str>) -> Vec<String> {
        let s = self.m.state();
        impala_model::library::gn_shelf(s, folder, "all", "")
            .items
            .iter()
            .map(|e| match e.kind.as_str() {
                "folder" => format!("[{}]", s.gn_folders.get(&e.id).unwrap().title.clone().unwrap_or_default()),
                _ => s.pages.get(&e.id).unwrap().title().to_owned(),
            })
            .collect()
    }
}

#[test]
fn regal_sortieren_und_rueckgaengig() {
    let mut h = Mem::default();
    let (ana, phy, bio) = (h.heft("Analysis"), h.heft("Physik"), h.heft("Biologie"));
    let c = ctx();
    let args = json!({
        "create_folders": [{ "name": "Uni/Mathe" }, "Schule"],
        "moves": [
            { "item": "Analysis", "to": "Uni/Mathe" },
            { "item": "Physik", "to": "Uni" },
            { "item": "Biologie", "to": "Schule" },
            { "item": "Schule", "position": 1 },
        ],
    });
    let (dry, _) = run_flat(
        &mut h,
        &c,
        "organize_library",
        &json!({ "dry_run": true, "moves": args["moves"], "create_folders": args["create_folders"] }),
    )
    .unwrap();
    assert_eq!(dry["dryRun"], true, "{dry}");
    assert!(h.m.state().gn_folders.is_empty());

    let (r, set) = run_flat(&mut h, &c, "organize_library", &args).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(h.shelf(None), ["[Schule]", "[Uni]"]);
    let uni = h.m.state().gn_folders.values().find(|f| f.title.as_deref() == Some("Uni")).and_then(|f| f.id.clone());
    assert_eq!(h.shelf(uni.as_deref()), ["[Mathe]", "Physik"]);

    let (view, _) = run_flat(&mut h, &c, "organize_library", &json!({})).unwrap();
    assert_eq!(view["shelf"][1]["items"][0]["items"][0]["heft"], "Analysis", "{view}");

    let (r, _) =
        run_flat(&mut h, &c, "organize_library", &json!({ "moves": [{ "item": "Uni", "to": "Uni/Mathe" }] })).unwrap();
    assert!(r["error"].as_str().unwrap().contains("in sich selbst"), "{r}");
    let (r, _) = run_flat(&mut h, &c, "organize_library", &json!({ "moves": [{ "item": "Gibtsnicht" }] })).unwrap();
    assert!(r["error"].as_str().unwrap().contains("Gibtsnicht"), "{r}");

    undo(&mut h, &set.unwrap()).unwrap();
    assert!(h.m.state().gn_folders.is_empty());
    for id in [ana, phy, bio] {
        assert!(h.m.state().pages.get(&id).unwrap().gn_folder().is_none());
    }
}

#[test]
fn regal_umbenennen_und_loeschen() {
    let mut h = Mem::default();
    h.heft("Analysis");
    let c = ctx();
    run_flat(
        &mut h,
        &c,
        "organize_library",
        &json!({ "create_folders": ["Mathe"], "moves": [{ "item": "Analysis", "to": "Mathe" }] }),
    )
    .unwrap();
    let (r, set) = run_flat(
        &mut h,
        &c,
        "organize_library",
        &json!({ "rename_folders": [{ "folder": "Mathe", "to": "Mathematik" }], "delete_folders": ["Mathematik"] }),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(h.shelf(None), ["Analysis"]);
    undo(&mut h, &set.unwrap()).unwrap();
    assert_eq!(h.shelf(None), ["[Mathe]"]);
}

#[test]
fn cover_setzen_und_rueckgaengig() {
    let mut h = Mem::default();
    let id = h.page("Paris", None);
    let c = ctx();
    let (r, set) = run_flat(&mut h, &c, "set_cover", &json!({ "title": "Paris", "color": "ocean" })).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(h.m.state().pages.get(&id).unwrap().get("cover"), Some(json!("ocean")));
    let (r, _) = run_flat(&mut h, &c, "set_cover", &json!({ "title": "Paris", "color": "pink" })).unwrap();
    assert!(r["error"].as_str().unwrap().contains("Unbekannte Farbe"), "{r}");
    let (r, _) = run_flat(&mut h, &c, "set_cover", &json!({ "title": "Paris", "image": "Eiffelturm" })).unwrap();
    assert!(r["error"].as_str().unwrap().contains("Bildsuche"), "{r}");
    let (r, set2) =
        run_flat(&mut h, &c, "set_cover", &json!({ "title": "Paris", "image": "x", "cover_img": "cover:abc" }))
            .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(h.m.state().pages.get(&id).unwrap().get("coverImg"), Some(json!("cover:abc")));
    undo(&mut h, &set2.unwrap()).unwrap();
    assert_eq!(h.m.state().pages.get(&id).unwrap().get("cover"), Some(json!("ocean")));
    undo(&mut h, &set.unwrap()).unwrap();
    assert!(h.m.state().pages.get(&id).unwrap().get("cover").is_none_or(|v| v.is_null()));
}

#[test]
fn heft_cover_ohne_banner_muster() {
    let mut h = Mem::default();
    let id = h.heft("Mathe");
    let c = ctx();
    for dry in [true, false] {
        let (r, _) =
            run_flat(&mut h, &c, "set_cover", &json!({ "title": "Mathe", "color": "karo", "dry_run": dry })).unwrap();
        assert!(r["error"].as_str().unwrap().contains("kein Banner"), "{r}");
    }
    let (r, _) = run_flat(&mut h, &c, "set_cover", &json!({ "title": "Mathe", "color": "forest" })).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(h.m.state().pages.get(&id).unwrap().get("cover"), Some(json!("forest")));
}

/// Zwei KI-Aktionen nacheinander, dann die spätere und die frühere zurücknehmen: danach ist alles wie vorher.
#[test]
fn karten_und_stapel_nacheinander_zuruecknehmen() {
    let first = json!({ "op": "card.update", "front": "Was?", "new_back": "Neu" });
    let deck_first = json!({ "op": "deck.create", "deck": "Leer" });
    let later = [
        json!({ "op": "card.trash", "fronts": ["Was?"] }),
        json!({ "op": "card.reset", "front": "Was?" }),
        json!({ "op": "card.suspend", "fronts": ["Was?"], "suspended": true }),
        json!({ "op": "card.move", "fronts": ["Was?"], "to": "Neu" }),
        json!({ "op": "deck.trash", "deck": "Bio" }),
        json!({ "op": "deck.rename", "deck": "Bio", "to": "Biologie" }),
        json!({ "op": "deck.trash", "deck": "Leer" }),
    ];
    for op in later {
        let mut h = Mem::default();
        h.dispatch("cardCreate", json!({ "id": "k", "front": "Was?", "back": "Alt", "deck": "Bio" })).unwrap();
        let c = ctx();
        let mut sets = vec![];
        for o in [&deck_first, &first, &op] {
            let (r, set) = run(&mut h, &c, "change", &json!({ "operations": [o] })).unwrap();
            assert_eq!(r["ok"], true, "{o}: {r}");
            sets.push(set.unwrap());
        }
        for set in sets.iter().rev() {
            undo(&mut h, set).unwrap_or_else(|e| panic!("{op}: {e}"));
        }
        let state = h.m.state();
        let card = state.cards.get("k").unwrap();
        assert!(!card.is_trashed() && !card.is_suspended() && card.deck_name() == "Bio", "{op}");
        assert_eq!(card.get("back"), Some(json!("Alt")), "{op}");
        assert_eq!(state.decks.keys().collect::<Vec<_>>(), ["Standard", "Bio"], "{op}");
    }
}

/// Lernoptionen wandern beim Umbenennen mit und kommen beim Zurücknehmen wieder; belegte Namen (auch im
/// Papierkorb) lehnt das Werkzeug ab, statt zwei Stapel zu verschmelzen.
#[test]
fn stapel_umbenennen_behaelt_optionen_und_verschmilzt_nicht() {
    let (mut h, c) = (Mem::default(), ctx());
    for (id, deck) in [("a", "Bio"), ("b", "Alt"), ("z", "Uni::Physik")] {
        h.dispatch("cardCreate", json!({ "id": id, "front": id, "back": "B", "deck": deck })).unwrap();
    }
    h.dispatch("deckTrash", json!({ "name": "Alt" })).unwrap();
    let conf = json!({ "Bio": { "newPerDay": 3 } });
    h.dispatch("settingsSet", json!({ "deckConf": conf })).unwrap();
    let rename = |to: &str| json!({ "operations": [{ "op": "deck.rename", "deck": "Bio", "to": to }] });
    let (_, set) = run(&mut h, &c, "change", &rename("Chemie")).unwrap();
    undo(&mut h, &set.unwrap()).unwrap();
    assert_eq!(serde_json::to_value(&h.m.state().settings.deck_conf).unwrap(), conf);
    for taken in ["Alt", "Uni"] {
        let (r, _) = run(&mut h, &c, "change", &rename(taken)).unwrap();
        assert!(r["error"].as_str().is_some_and(|e| e.contains("bereits einen Stapel")), "{r}");
    }
    let (r, _) = run(&mut h, &c, "inspect", &json!({ "kind": "decks" })).unwrap();
    let names: Vec<&str> = r["decks"].as_array().unwrap().iter().map(|d| d["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Bio", "Standard", "Uni", "Uni::Physik"], "{r}");
}

/// Eine lange Seite voller Formeln passt als JSON ins Werkzeug-Ergebnis, samt Hinweis zum Weiterlesen.
#[test]
fn lange_formelseite_behaelt_den_hinweis_zum_weiterlesen() {
    let (mut h, c) = (Mem::default(), ctx());
    let id = h.page("Formeln", None);
    let body = "$\\frac{a}{b} \\cdot \\alpha$\n".repeat(900);
    h.dispatch("pageUpdate", json!({ "id": id, "patch": { "content": body } })).unwrap();
    let (r, _) = run(&mut h, &c, "inspect", &json!({ "kind": "page", "titles": ["Formeln"] })).unwrap();
    assert!(r.to_string().encode_utf16().count() <= 12_000);
    assert!(r["pages"][0]["content"].as_str().unwrap().contains("offset"), "{r}");
}

/// Eine einzeln gelöschte Karte bleibt im Papierkorb, wenn eine KI-Änderung am Stapel zurückgenommen wird,
/// und eine archivierte Seite kommt samt Unterseiten in genau den alten Stand.
#[test]
fn ruecknahme_laesst_geloeschtes_und_archiviertes_wie_vorher() {
    let (mut h, c) = (Mem::default(), ctx());
    for id in ["k1", "k2"] {
        h.dispatch("cardCreate", json!({ "id": id, "front": id, "back": "B", "deck": "Bio" })).unwrap();
    }
    h.dispatch("cardTrash", json!({ "id": "k1" })).unwrap();
    for op in [json!({ "op": "deck.rename", "deck": "Bio", "to": "Chemie" }), json!({ "op": "deck.trash", "deck": "Bio" })]
    {
        let (_, set) = run(&mut h, &c, "change", &json!({ "operations": [op] })).unwrap();
        undo(&mut h, &set.unwrap()).unwrap();
        assert!(h.m.state().cards.get("k1").unwrap().is_trashed(), "{op}");
        assert!(!h.m.state().cards.get("k2").unwrap().is_trashed(), "{op}");
    }

    let parent = h.page("Oben", None);
    h.page("Unten", Some(&parent));
    let mut sets = vec![];
    for op in ["page.archive", "page.unarchive"] {
        let ops = json!({ "operations": [{ "op": op, "title": "Oben" }] });
        sets.push(run(&mut h, &c, "change", &ops).unwrap().1.unwrap());
    }
    for set in sets.iter().rev() {
        undo(&mut h, set).unwrap();
    }
    assert!(h.m.state().pages.values().all(|p| !p.is_archived()));
}

use super::*;

const LIB: &str = "view:library";
const ALL: Exists = &|_| true;

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn back(n: &TabNav) -> Vec<&str> {
    n.steps(false, ALL).into_iter().map(|s| s.1).collect()
}

#[test]
fn seite_ersetzt_den_aktiven_tab_und_zurueck_holt_sie_wieder() {
    let mut n = TabNav::default();
    assert!(n.open("a"));
    assert!(n.open("b"));
    assert!(!n.open("b"));
    assert_eq!((n.tabs(), n.active_tab()), (&names(&["b"])[..], Some("b")));
    assert!(n.step(false, ALL));
    assert_eq!((n.tabs(), n.current()), (&names(&["a"])[..], "a"));
    assert!(n.step(false, ALL));
    assert_eq!((n.tabs(), n.current(), n.active_tab()), (&names(&["a"])[..], HOME, None));
    assert!(!n.step(false, ALL));
    assert!(n.step(true, ALL) && n.step(true, ALL) && !n.step(true, ALL));
    assert_eq!(n.current(), "b");
}

#[test]
fn jeder_tab_hat_seinen_verlauf() {
    let mut n = TabNav::default();
    n.open("a");
    n.open_new_tab("b");
    n.open("c");
    n.open_tab("a");
    assert_eq!(back(&n), [HOME]);
    // Schon in einem anderen Tab offen: dorthin wechseln, ohne den Verlauf zu verlängern.
    assert!(!n.open("c"));
    assert_eq!((n.tabs(), back(&n)), (&names(&["a", "c"])[..], vec!["b", HOME]));
    // Tab antippen, nachdem „Zurück“ bis zur Startseite führte.
    n.step(false, ALL);
    n.step(false, ALL);
    assert_eq!(n.current(), HOME);
    n.open_tab("b");
    assert_eq!(n.current(), "b");
}

#[test]
fn bibliothek_ist_ein_weg_ohne_tab() {
    let mut n = TabNav::default();
    n.open("a");
    assert!(n.open(LIB) && !n.open(LIB));
    assert_eq!((n.active_tab(), back(&n)), (None, vec![HOME]));
    n.open("heft");
    assert_eq!((n.tabs(), back(&n)), (&names(&["a", "heft"])[..], vec![LIB, HOME]));
    // Aus der Bibliothek zu einem offenen Tab: Sie steht danach genau einmal davor.
    n.open(LIB);
    n.open("a");
    assert_eq!(back(&n), [LIB, HOME]);
    n.open(LIB);
    n.open("a");
    assert_eq!(back(&n), [LIB, HOME]);
    // Zwischenschritte bleiben im Verlauf des Tabs.
    n.open("step:pdf");
    assert_eq!((n.active_tab(), back(&n)), (None, vec!["a", LIB, HOME]));
}

#[test]
fn schliessen_zeigt_den_nachbarn() {
    let mut n = TabNav::default();
    for t in ["a", "b", "c"] {
        n.open_new_tab(t);
    }
    n.close("a");
    assert_eq!(n.current(), "c");
    n.close("c");
    assert_eq!(n.current(), "b");
    // Schließt sich der Tab hinter einer Ansicht aus seinem Verlauf, bleibt die Ansicht stehen.
    n.open(LIB);
    n.open("b");
    n.step(false, ALL);
    n.close("b");
    assert_eq!((n.current(), back(&n), n.tabs().len()), (LIB, vec![HOME], 0));
    n.open("x");
    n.close("x");
    assert_eq!(n.current(), HOME);
}

/// „Zurück“ führte im Tab „a“ zu „x“, das zugleich einen eigenen Tab hat.
#[test]
fn schliessen_eines_verdeckten_tabs_laesst_die_offene_seite_stehen() {
    let mut n = TabNav::default();
    n.open("x");
    n.open("a");
    n.open_new_tab("x");
    n.open_tab("a");
    n.step(false, ALL);
    assert_eq!((n.tabs(), n.active_tab()), (&names(&["a", "x"])[..], Some("x")));
    let mut other_device = n.clone();
    n.close("a");
    assert_eq!((n.tabs(), n.current(), back(&n)), (&names(&["x"])[..], "x", vec![HOME]));
    // Dasselbe, wenn ein anderes Gerät den Tab schließt; sind beide weg, bleibt die Startseite.
    other_device.set_tabs(names(&["x"]));
    assert_eq!(other_device.current(), "x");
    other_device.set_tabs(Vec::new());
    assert_eq!(other_device.current(), HOME);
}

#[test]
fn geloeschtes_wird_uebersprungen_und_geschlossen() {
    let mut n = TabNav::default();
    for t in ["a", "x", "a", "b"] {
        n.open(t);
    }
    let exists: Exists = &|e| e != "x";
    let steps: Vec<&str> = n.steps(false, exists).into_iter().map(|s| s.1).collect();
    assert_eq!(steps, ["a", HOME]);
    // Ein neuer Chat ist noch nicht gespeichert, ein bekannter ohne Datensatz ist gelöscht.
    n.open_new_tab("chat:1");
    n.close_missing(&|e| !is_chat(e));
    assert_eq!(n.current(), "chat:1");
    n.close_missing(ALL);
    n.close_missing(&|e| !is_chat(e));
    assert_eq!((n.tabs(), n.current()), (&names(&["b"])[..], "b"));
}

#[test]
fn grenzen_halten() {
    let mut n = TabNav::default();
    for i in 0..60 {
        n.open(&format!("p{i}"));
    }
    assert_eq!((back(&n).len(), back(&n).last().copied()), (MAX_HISTORY - 1, Some(HOME)));
    for i in 0..20 {
        n.open_new_tab(&format!("t{i}"));
    }
    assert_eq!((n.tabs().len(), n.current(), n.histories.len()), (MAX_TABS, "t19", MAX_TABS));
}

#[test]
fn start_und_andere_geraete() {
    let mut n = TabNav::default();
    let saved = names(&["a", "anki:main", "b"]);
    let exists: Exists = &|e| e != "anki:main";
    n.restore(&saved, Some("a"), &[], exists);
    assert_eq!((n.tabs(), n.current()), (&names(&["a", "b"])[..], "a"));
    n.restore(&saved, None, &names(&[HOME, LIB]), exists);
    assert_eq!((n.current(), n.tabs().len()), (LIB, 2));
    n.restore(&saved, None, &names(&[HOME, "z", "b"]), exists);
    assert_eq!((n.current(), back(&n)), ("b", vec!["z", HOME]));
    n.restore(&[], None, &[], ALL);
    assert_eq!(n.current(), HOME);

    n.restore(&names(&["a", "b", "c"]), Some("b"), &[], ALL);
    n.adopt(&names(&["c", "d"]), ALL);
    assert_eq!((n.tabs(), n.current()), (&names(&["c", "b", "d"])[..], "b"));
    n.open_new_tab("chat:neu");
    n.open_tab("c");
    n.adopt(&names(&["c", "b"]), &|e| !is_chat(e));
    assert_eq!((n.tabs(), n.current()), (&names(&["c", "b", "chat:neu"])[..], "c"));
    // Die offene Seite wurde anderswo gelöscht.
    n.adopt(&names(&["b"]), &|e| e == "b");
    assert_eq!((n.current(), n.tabs().contains(&"c".to_owned())), (HOME, false));
    n.move_tab("chat:neu", "b");
    assert_eq!(n.tabs(), names(&["chat:neu", "b"]));
}

use super::*;

fn names(core: &ImpalaCore) -> Vec<String> {
    core.cards_overview(60).decks.into_iter().map(|d| d.name).collect()
}

#[test]
fn anlegen_umbenennen_verschieben() {
    let core = ImpalaCore::open_in_memory().unwrap();
    assert_eq!(core.create_deck("  Mathe :: Analysis ".into()).unwrap(), "Mathe::Analysis");
    assert!(core.create_deck("Mathe::".into()).is_err());
    assert!(core.create_deck("   ".into()).is_err());
    core.create_card("f".into(), "b".into(), Some("Mathe::Analysis".into()), None).unwrap();
    assert_eq!(names(&core), ["Standard", "Mathe", "Mathe::Analysis"]);
    // Doppeltes Anlegen ändert nichts (deckCreate würde die Reihenfolge verwerfen).
    core.reorder_decks(vec!["Mathe::Analysis".into()]).unwrap();
    core.create_deck("Mathe::Analysis".into()).unwrap();
    assert_eq!(core.cards_overview(60).decks.iter().find(|d| d.name == "Mathe::Analysis").unwrap().order, Some(1000.0));

    assert_eq!(core.rename_deck("Mathe".into(), "Math".into()).unwrap(), "Math");
    assert_eq!(core.cards_in_deck_tree("Math".into(), false).len(), 1);
    assert_eq!(core.cards_in_deck("Math::Analysis".into()).len(), 1);
    assert!(core.rename_deck("Math".into(), "Math::Neu".into()).is_err());
    assert!(core.rename_deck("Standard".into(), "X".into()).is_err());
    assert!(core.rename_deck("Nope".into(), "X".into()).is_err());

    core.create_deck("Uni".into()).unwrap();
    assert_eq!(core.move_deck("Math".into(), Some("Uni".into())).unwrap(), "Uni::Math");
    assert!(names(&core).contains(&"Uni::Math::Analysis".to_owned()));
    assert!(core.move_deck("Uni".into(), Some("Uni::Math".into())).is_err());
    assert_eq!(core.move_deck("Uni::Math".into(), None).unwrap(), "Math");
}

#[test]
fn duplizieren_archivieren_papierkorb() {
    let core = ImpalaCore::open_in_memory().unwrap();
    core.create_card("f".into(), "b".into(), Some("A::B".into()), None).unwrap();
    assert_eq!(core.duplicate_deck("A".into()).unwrap(), "A (Kopie)");
    assert_eq!(core.cards_in_deck_tree("A (Kopie)".into(), false).len(), 1);
    assert_eq!(core.duplicate_deck("A::B".into()).unwrap(), "A::B (Kopie)");

    core.archive_deck("A".into()).unwrap();
    assert_eq!(core.archived_decks().len(), 1);
    assert_eq!(core.archived_decks()[0].cards, 2);
    assert!(!names(&core).contains(&"A".to_owned()));
    core.unarchive_deck("A".into()).unwrap();
    assert!(core.archived_decks().is_empty());

    assert!(core.delete_deck("A (Kopie)".into()).is_err());
    core.trash_deck("A (Kopie)".into()).unwrap();
    assert_eq!(core.trashed_decks()[0].name, "A (Kopie)::B");
    core.restore_deck("A (Kopie)".into()).unwrap();
    assert!(core.trashed_decks().is_empty());
    core.trash_deck("A (Kopie)".into()).unwrap();
    core.delete_deck("A (Kopie)".into()).unwrap();
    assert!(core.cards_in_deck_tree("A (Kopie)".into(), true).is_empty());
    // Der Name ist danach wieder frei.
    assert_eq!(core.create_deck("A (Kopie)".into()).unwrap(), "A (Kopie)");
}

#[test]
fn doppeltes_duplizieren_erstellt_eigene_kopien() {
    let core = ImpalaCore::open_in_memory().unwrap();
    core.create_card("f".into(), "b".into(), Some("A".into()), None).unwrap();
    assert_eq!(core.duplicate_deck("A".into()).unwrap(), "A (Kopie)");
    assert_eq!(core.duplicate_deck("A".into()).unwrap(), "A (Kopie 2)");
    let first = core.cards_in_deck_tree("A (Kopie)".into(), false);
    let second = core.cards_in_deck_tree("A (Kopie 2)".into(), false);
    assert_eq!(first.len(), 1);
    assert_eq!(second.len(), 1);
    assert_ne!(first[0].id, second[0].id);
}

#[test]
fn ueberblick_und_optionen() {
    let core = ImpalaCore::open_in_memory().unwrap();
    for i in 0..3 {
        core.create_card(format!("f{i}"), "b".into(), Some("Bio::Zelle".into()), None).unwrap();
    }
    // Neue Karten sind erst ab ihrem Event-Zeitpunkt fällig.
    std::thread::sleep(std::time::Duration::from_millis(10));
    let bio = core.cards_overview(60).decks.into_iter().find(|d| d.name == "Bio").unwrap();
    assert_eq!((bio.total, bio.new), (3, 3));
    core.set_card_suspended(core.cards_in_deck("Bio::Zelle".into())[0].id.clone(), true).unwrap();
    let bio = core.cards_overview(60).decks.into_iter().find(|d| d.name == "Bio").unwrap();
    assert_eq!((bio.total, bio.suspended, bio.new), (3, 1, 2));

    let base = core.deck_config(None);
    assert_eq!((base.new_per_day, base.rev_per_day, base.leech_threshold), (20, 200, 8));
    assert_eq!(base.leech_action, LeechAction::Suspend);
    let own = DeckConfig { new_per_day: 1, rev_per_day: 5, leech_threshold: 0, leech_action: LeechAction::Mark };
    core.set_deck_config(Some("Bio".into()), own).unwrap();
    // Unterstapel erben, Schwelle mindestens 1; das Tageslimit gilt.
    let inherited = core.deck_config(Some("Bio::Zelle".into()));
    assert_eq!((inherited.new_per_day, inherited.leech_threshold, inherited.leech_action), (1, 1, LeechAction::Mark));
    assert_eq!(core.study_queue(Some("Bio".into()), 60, false).new, 1);
    core.reset_deck_config(Some("Bio".into())).unwrap();
    assert_eq!(core.deck_config(Some("Bio::Zelle".into())).new_per_day, 20);
    core.set_deck_config(None, DeckConfig { new_per_day: 7, ..base }).unwrap();
    assert_eq!(core.deck_config(Some("Bio".into())).new_per_day, 7);
}

#[test]
fn stapelbaum_hierarchie_und_eingeklappt() {
    let core = ImpalaCore::open_in_memory().unwrap();
    core.create_deck("Mathe".into()).unwrap();
    core.create_deck("Mathe::Analysis".into()).unwrap();
    core.create_deck("Mathe::Analysis::Integral".into()).unwrap();
    core.create_deck("Mathe::LinAlg".into()).unwrap();
    core.create_deck("Informatik".into()).unwrap();

    core.create_card("f1".into(), "b1".into(), Some("Mathe::Analysis::Integral".into()), None).unwrap();
    core.create_card("f2".into(), "b2".into(), Some("Mathe::LinAlg".into()), None).unwrap();
    core.create_card("f3".into(), "b3".into(), Some("Informatik".into()), None).unwrap();

    // 1. Alle ausgeklappt
    let tree = core.cards_overview(60).decks;
    let names_depth: Vec<(&str, i32, bool)> = tree.iter().map(|e| (e.name.as_str(), e.depth, e.has_kids)).collect();
    assert_eq!(
        names_depth,
        [
            ("Standard", 0, false),
            ("Informatik", 0, false),
            ("Mathe", 0, true),
            ("Mathe::Analysis", 1, true),
            ("Mathe::Analysis::Integral", 2, false),
            ("Mathe::LinAlg", 1, false),
        ]
    );

    // Summiert Karten je Knoten: Mathe hat 2 Karten (Integral + LinAlg)
    let mathe = tree.iter().find(|e| e.name == "Mathe").unwrap();
    assert_eq!(mathe.total, 2);
    assert_eq!(mathe.label, "Mathe");
    assert_eq!(mathe.parent, None);

    let analysis = tree.iter().find(|e| e.name == "Mathe::Analysis").unwrap();
    assert_eq!(analysis.total, 1);
    assert_eq!(analysis.label, "Analysis");
    assert_eq!(analysis.parent, Some("Mathe".into()));
    assert_eq!(analysis.due_now, 0);
    // Ob die neue Karte schon fällig ist, hängt am Takt: Event-Zeitstempel laufen bei schnellen
    // Folgen der Wanduhr um wenige ms voraus (clock.rs). Daher nur die Kopplung prüfen.
    assert_eq!(analysis.open, analysis.new > 0);

    // 2. Mit eingeklapptem Mathe::Analysis
    let tree2 = flatten_decks(core.cards_overview(60).decks, vec!["Mathe::Analysis".into()]);
    let names2: Vec<&str> = tree2.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names2, ["Standard", "Informatik", "Mathe", "Mathe::Analysis", "Mathe::LinAlg"]);
    let ana2 = tree2.iter().find(|e| e.name == "Mathe::Analysis").unwrap();
    assert!(ana2.collapsed);

    // 3. Mit eingeklapptem Mathe
    let tree3 = flatten_decks(core.cards_overview(60).decks, vec!["Mathe".into()]);
    let names3: Vec<&str> = tree3.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names3, ["Standard", "Informatik", "Mathe"]);

    // 4. flatten_decks liefert dieselbe Struktur aus einer flachen Übersicht
    let overview = core.cards_overview(60).decks;
    let flat = flatten_decks(overview, vec!["Mathe::Analysis".into()]);
    let flat_names: Vec<&str> = flat.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(flat_names, names2);
    assert_eq!(flat[3].name, "Mathe::Analysis");
    assert!(flat[3].collapsed);

    // 5. Hilfsfunktionen
    assert_eq!(deck_label("Mathe::Analysis".into()), "Analysis");
    assert_eq!(deck_parent("Mathe::Analysis".into()), Some("Mathe".into()));
    assert_eq!(deck_parent("Mathe".into()), None);
}

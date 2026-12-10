use crate::ImpalaCore;

#[test]
fn ordner_und_hefte_einsortieren() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let uni = core.heft_folder_create("  Uni ".into(), None).unwrap();
    let mathe = core.heft_folder_create("Mathe".into(), Some(uni.clone())).unwrap();
    assert!(core.heft_folder_create("  ".into(), None).is_err());
    assert!(core.heft_folder_create("X".into(), Some("nix".into())).is_err());
    assert_eq!(core.heft_folders(None)[0].title, "Uni");
    assert_eq!(core.heft_folders(Some(uni.clone()))[0].id, mathe);
    assert_eq!(
        core.heft_folder_path(mathe.clone()).iter().map(|f| f.title.as_str()).collect::<Vec<_>>(),
        ["Uni", "Mathe"]
    );

    let heft = core.create_heft("Analysis".into(), None, None).unwrap();
    assert_eq!(core.heft_in_folder(None)[0].id, heft);
    core.heft_move_to_folder(heft.clone(), Some(mathe.clone()), None).unwrap();
    assert!(core.heft_in_folder(None).is_empty());
    assert_eq!(core.heft_in_folder(Some(mathe.clone()))[0].id, heft);
    let note = core.create_page("Notiz".into(), String::new(), None, None).unwrap();
    assert!(core.heft_move_to_folder(note, None, None).is_err());
    assert!(core.heft_move_to_folder(heft.clone(), Some("nix".into()), None).is_err());

    // Kein Zyklus; Ordner in den Stamm.
    assert!(core.heft_folder_move(uni.clone(), Some(mathe.clone()), None).is_err());
    assert!(core.heft_folder_move(uni.clone(), Some(uni.clone()), None).is_err());
    core.heft_folder_move(mathe.clone(), None, Some(1.0)).unwrap();
    assert_eq!(
        core.heft_folders(None).iter().map(|f| f.id.as_str()).collect::<Vec<_>>(),
        [mathe.as_str(), uni.as_str()]
    );

    // Löschen reicht Hefte nach oben (hier: in den Stamm).
    core.heft_folder_delete(mathe.clone()).unwrap();
    assert_eq!(core.heft_in_folder(None)[0].id, heft);
    assert!(core.heft_folder_delete(mathe).is_err());
}

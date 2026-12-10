use crate::{ImpalaCore, PageKind};

#[test]
fn heft_anlegen_zeichnen_radieren() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let heft = core.create_heft("Skizzen".into(), None, None).unwrap();
    assert_eq!(core.page(heft.clone()).unwrap().summary.kind, PageKind::Heft);
    let pages = core.heft_page_ids(heft.clone());
    assert_eq!(pages.len(), 1);

    let pts = vec![100.0, 100.0, 0.5, 150.0, 120.0, 0.6, 200.0, 140.0, 0.7];
    let s1 = core.heft_add_stroke(heft.clone(), pages[0].clone(), "pen".into(), "#000".into(), 3.0, pts).unwrap();
    let page = core.heft_page(heft.clone(), pages[0].clone()).unwrap();
    assert_eq!(page.strokes.len(), 1);
    assert_eq!(page.strokes[0].points.len(), 9);
    assert_eq!(page.paper, "lined");

    assert_eq!(
        core.heft_strokes_at(heft.clone(), pages[0].clone(), 150.0, 120.0, 5.0).unwrap(),
        std::slice::from_ref(&s1)
    );
    assert!(core.heft_strokes_at(heft.clone(), pages[0].clone(), 800.0, 800.0, 5.0).unwrap().is_empty());
    core.heft_remove_strokes(heft.clone(), pages[0].clone(), vec![s1]).unwrap();
    assert!(core.heft_page(heft.clone(), pages[0].clone()).unwrap().strokes.is_empty());

    let second = core.heft_add_page(heft.clone(), None, Some("grid".into())).unwrap();
    assert_eq!(core.heft_page_ids(heft.clone()), [pages[0].clone(), second.clone()]);
    assert_eq!(core.heft_page(heft.clone(), second.clone()).unwrap().paper, "grid");
    core.heft_remove_page(heft.clone(), second).unwrap();
    assert_eq!(core.heft_page_ids(heft.clone()).len(), 1);
    assert!(core.heft_add_stroke(heft, pages[0].clone(), "pen".into(), "#000".into(), 3.0, vec![1.0]).is_err());
}

#[test]
fn striche_gebuendelt_als_ein_event() {
    use super::HeftStroke;
    let core = ImpalaCore::open_in_memory().unwrap();
    let heft = core.create_heft("Skizzen".into(), None, None).unwrap();
    let hp = core.heft_page_ids(heft.clone())[0].clone();
    let stroke = |id: &str| HeftStroke {
        id: id.into(),
        tool: "pen".into(),
        color: "#000".into(),
        size: 3.0,
        points: vec![10.0, 10.0, 0.5, 40.0, 30.0, 0.5],
        shape: None,
    };
    core.heft_commit_strokes(heft.clone(), hp.clone(), vec![stroke("a"), stroke("b")], vec![]).unwrap();
    core.heft_commit_strokes(heft.clone(), hp.clone(), vec![stroke("c")], vec!["a".into()]).unwrap();
    let ids: Vec<String> =
        core.heft_page(heft.clone(), hp.clone()).unwrap().strokes.into_iter().map(|s| s.id).collect();
    assert_eq!(ids, ["b", "c"]);
    core.heft_commit_strokes(heft, hp, vec![], vec![]).unwrap();
}

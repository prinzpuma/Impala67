//! Tests zu den Heft-Methoden (`heft_items.rs`, `heft_lasso_edit.rs`, `heft_images.rs`).

use crate::ImpalaCore;
use crate::heft::{HeftShape, HeftStroke};
use crate::heft_items::*;
use crate::view::StateReads;

fn setup() -> (std::sync::Arc<ImpalaCore>, String, String) {
    let core = ImpalaCore::open_in_memory().unwrap();
    let heft = core.create_heft("Test".into(), None, None).unwrap();
    let page = core.heft_page_ids(heft.clone())[0].clone();
    (core, heft, page)
}

fn rev(core: &ImpalaCore, heft: &str) -> u64 {
    core.lock().heft(heft).unwrap().rev
}

fn stroke(id: &str, x: f32) -> HeftStroke {
    HeftStroke {
        id: id.into(),
        tool: "pen".into(),
        color: "#000".into(),
        size: 3.0,
        points: vec![x, 100.0, 0.5, x + 50.0, 120.0, 0.6, x + 100.0, 100.0, 0.5],
        shape: None,
    }
}

fn strokes(core: &ImpalaCore, heft: &str, page: &str) -> Vec<HeftStroke> {
    core.heft_page(heft.into(), page.into()).unwrap().strokes
}

#[test]
fn gesten_sind_ein_event_mit_umkehr() {
    let (core, heft, page) = setup();
    let before = rev(&core, &heft);
    let add = |s: HeftStroke| HeftChange::AddStroke { page: page.clone(), stroke: s };
    let edit = core.heft_apply(heft.clone(), vec![add(stroke("a", 100.0)), add(stroke("b", 400.0))]).unwrap();
    assert_eq!(edit.ids, ["a", "b"]);
    assert_eq!(rev(&core, &heft), before + 1);

    // Verschieben und Umfärben, danach alles zurück und wieder vor.
    core.heft_move_strokes(heft.clone(), page.clone(), vec!["a".into()], 10.0, 20.0).unwrap();
    let moved = strokes(&core, &heft, &page);
    assert_eq!((moved[0].points[0], moved[0].points[1]), (110.0, 120.0));
    let styled = core
        .heft_style_strokes(heft.clone(), page.clone(), vec!["a".into(), "b".into()], Some("#f00".into()), Some(5.0))
        .unwrap();
    assert!(strokes(&core, &heft, &page).iter().all(|s| s.color == "#f00" && s.size == 5.0));
    let redo = core.heft_apply_ops(heft.clone(), styled.undo).unwrap();
    assert!(strokes(&core, &heft, &page).iter().all(|s| s.color == "#000" && s.size == 3.0));
    core.heft_apply_ops(heft.clone(), redo.undo).unwrap();
    assert!(strokes(&core, &heft, &page).iter().all(|s| s.color == "#f00"));

    let removed = core.heft_remove_strokes(heft.clone(), page.clone(), vec!["a".into()]);
    assert!(removed.is_ok());
    assert_eq!(strokes(&core, &heft, &page).len(), 1);
    let gone = core
        .heft_apply(heft.clone(), vec![HeftChange::RemoveStrokes { page: page.clone(), ids: vec!["b".into()] }])
        .unwrap();
    assert!(strokes(&core, &heft, &page).is_empty());
    core.heft_apply_ops(heft.clone(), gone.undo).unwrap();
    assert_eq!(strokes(&core, &heft, &page)[0].id, "b");
    assert!(core.heft_apply_ops(heft, r#"[{"t":"zz"}]"#.into()).is_err());
}

#[test]
fn skalieren_duplizieren_lasso() {
    let (core, heft, page) = setup();
    core.heft_set_strokes(heft.clone(), page.clone(), vec![stroke("a", 100.0)]).unwrap();
    let (h, p) = (heft.clone(), page.clone());
    let scaled = core
        .heft_scale_lasso(h, p, HeftSelection { strokes: vec!["a".into()], ..Default::default() }, 100.0, 100.0, 2.0)
        .unwrap();
    let s = &strokes(&core, &heft, &page)[0];
    assert_eq!((s.points[3], s.size), (200.0, 6.0));
    core.heft_apply_ops(heft.clone(), scaled.undo).unwrap();
    assert_eq!(strokes(&core, &heft, &page)[0].points[3], 150.0);
    assert!(core.heft_scale_lasso(heft.clone(), page.clone(), HeftSelection::default(), 0.0, 0.0, -1.0).is_err());

    let dup = core
        .heft_duplicate_lasso(
            heft.clone(),
            page.clone(),
            HeftSelection { strokes: vec!["a".into()], ..Default::default() },
        )
        .unwrap();
    assert_eq!(dup.selection.strokes.len(), 1);
    let all = strokes(&core, &heft, &page);
    assert_eq!((all[1].points[0], all[1].points[1]), (128.0, 128.0));

    let around = vec![50.0, 50.0, 400.0, 50.0, 400.0, 300.0, 50.0, 300.0];
    let hit = core.heft_select_lasso(heft.clone(), page.clone(), around).unwrap();
    assert_eq!(hit.selection.strokes.len(), 2);
    let far = vec![600.0, 600.0, 700.0, 600.0, 700.0, 700.0];
    assert!(core.heft_select_lasso(heft.clone(), page.clone(), far).unwrap().selection.strokes.is_empty());
    let b = hit.bounds.unwrap();
    assert!(b.min_x <= 100.0 && b.max_x >= 228.0);
}

#[test]
fn formen_erkennen_und_speichern() {
    let (core, heft, page) = setup();
    // Geschlossenes Rechteck aus vielen Punkten.
    let mut pts = Vec::new();
    let corners = [(100.0f32, 100.0f32), (300.0, 100.0), (300.0, 250.0), (100.0, 250.0), (100.0, 100.0)];
    for w in corners.windows(2) {
        for i in 0..40 {
            let r = i as f32 / 40.0;
            pts.extend([w[0].0 + (w[1].0 - w[0].0) * r, w[0].1 + (w[1].1 - w[0].1) * r, 0.5]);
        }
    }
    pts.extend([100.0, 100.0, 0.5]);
    let shape = heft_fit_shape(pts).expect("Form erkannt");
    assert!(matches!(shape, HeftShape::Rect { .. }), "{shape:?}");
    assert!(heft_fit_shape(vec![1.0, 1.0, 0.5]).is_none());

    let edit = core.heft_add_shape(heft.clone(), page.clone(), "#00f".into(), 4.0, shape.clone()).unwrap();
    let s = &strokes(&core, &heft, &page)[0];
    assert_eq!((s.id.as_str(), s.tool.as_str()), (edit.ids[0].as_str(), "shape"));
    assert_eq!(s.shape, Some(shape.clone()));
    assert!(s.points.len() > 30 && heft_shape_outline(shape).len() == s.points.len() / 3 * 2);

    // Form verschieben: bleibt Form, Treffer folgen.
    core.heft_move_strokes(heft.clone(), page.clone(), vec![edit.ids[0].clone()], 50.0, 0.0).unwrap();
    assert!(matches!(strokes(&core, &heft, &page)[0].shape, Some(HeftShape::Rect { x1, .. }) if x1 == 150.0));
    assert_eq!(core.heft_strokes_at(heft.clone(), page.clone(), 350.0, 175.0, 3.0).unwrap().len(), 1);
    // Werkzeug shape ohne Form ist ungültig.
    let bad = HeftStroke { tool: "shape".into(), ..stroke("x", 0.0) };
    assert!(core.heft_set_strokes(heft, page, vec![bad]).is_err());
}

#[test]
fn form_behaelt_anfang_und_ende_beim_zurueckschreiben() {
    let (core, heft, page) = setup();
    let rect = HeftShape::Rect { x1: 10.0, y1: 20.0, x2: 110.0, y2: 70.0, angle: 0.0 };
    core.heft_add_shape(heft.clone(), page.clone(), "#000".into(), 2.0, rect).unwrap();
    let pts = |core: &ImpalaCore| {
        let s = core.lock().heft(&heft).unwrap().pages[0].strokes[0].pts.clone();
        s.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>()
    };
    assert_eq!(pts(&core), [(10.0, 20.0), (110.0, 70.0)]);
    // Die Plattform schreibt den Strich so zurück, wie sie ihn bekam (Punkte = Umriss).
    core.heft_set_strokes(heft.clone(), page.clone(), strokes(&core, &heft, &page)).unwrap();
    assert_eq!(pts(&core), [(10.0, 20.0), (110.0, 70.0)]);
}

#[test]
fn ocr_auftraege_nach_wiederherstellen() {
    let (core, heft, page) = setup();
    core.heft_set_strokes(heft.clone(), page.clone(), vec![stroke("a", 100.0)]).unwrap();
    let has_job = |core: &ImpalaCore| core.heft_ocr_jobs("pwa".into()).iter().any(|j| j.page_id == heft);
    assert!(has_job(&core));
    core.trash_page(heft.clone()).unwrap();
    assert!(!has_job(&core));
    // Wiederherstellen setzt `trashed: false` – das Heft muss wieder erkannt werden.
    core.restore_page(heft.clone()).unwrap();
    assert!(has_job(&core));
}

fn png(n: u8) -> Vec<u8> {
    vec![0x89, b'P', b'N', b'G', n, 1, 2, 3]
}

#[test]
fn bilder_als_heftblob() {
    let (core, heft, page) = setup();
    let add = |bytes: Vec<u8>| {
        core.heft_add_image(heft.clone(), page.clone(), bytes, "image/png".into(), 10.0, 20.0, 300.0, 200.0)
    };
    let first = add(png(1)).unwrap();
    let second = add(png(1)).unwrap();
    // Gleicher Inhalt = gleicher Hash = ein Blob.
    assert_eq!(core.lock().model.state().hefte.blobs.len(), 1);
    let images = core.heft_page(heft.clone(), page.clone()).unwrap().images;
    assert_eq!(images.len(), 2);
    assert_eq!(images[0].blob_id, images[1].blob_id);
    assert!(images[0].blob_id.as_deref().is_some_and(|b| b.starts_with('b')));

    let data = core.heft_image_data(heft.clone(), page.clone(), first.ids[0].clone()).unwrap().unwrap();
    assert_eq!((data.bytes, data.mime.as_str()), (png(1), "image/png"));

    let frame =
        core.heft_set_image_frame(heft.clone(), page.clone(), second.ids[0].clone(), 5.0, 6.0, 7.0, 8.0).unwrap();
    let moved = &core.heft_page(heft.clone(), page.clone()).unwrap().images[1];
    assert_eq!((moved.x, moved.w, moved.blob_id.clone()), (5.0, 7.0, images[1].blob_id.clone()));
    core.heft_apply_ops(heft.clone(), frame.undo).unwrap();
    assert_eq!(core.heft_page(heft.clone(), page.clone()).unwrap().images[1].x, 10.0);

    core.heft_set_image_text(heft.clone(), page.clone(), first.ids[0].clone(), "Skript".into()).unwrap();
    assert_eq!(core.heft_page(heft.clone(), page.clone()).unwrap().images[0].ocr.as_deref(), Some("Skript"));
    let removed = core.heft_remove_images(heft.clone(), page.clone(), first.ids.clone()).unwrap();
    assert_eq!(core.heft_page(heft.clone(), page.clone()).unwrap().images.len(), 1);
    core.heft_apply_ops(heft.clone(), removed.undo).unwrap();
    assert_eq!(core.heft_page(heft.clone(), page.clone()).unwrap().images.len(), 2);

    assert!(core.heft_add_image(heft.clone(), page.clone(), vec![], "image/png".into(), 0.0, 0.0, 1.0, 1.0).is_err());
    assert!(core.heft_add_image(heft, page, png(2), "text/html".into(), 0.0, 0.0, 1.0, 1.0).is_err());
}

#[test]
fn bilddaten_ueberleben_checkpoint_und_neustart() {
    let path = std::env::temp_dir().join(format!("impala-ffi-heft-{}.db", uuid::Uuid::new_v4()));
    let db = path.to_string_lossy().into_owned();
    let (heft, page, image) = {
        let core = ImpalaCore::open(db.clone()).unwrap();
        let heft = core.create_heft("Scan".into(), None, None).unwrap();
        let page = core.heft_page_ids(heft.clone())[0].clone();
        let edit =
            core.heft_add_image(heft.clone(), page.clone(), png(7), "image/png".into(), 0.0, 0.0, 10.0, 10.0).unwrap();
        core.save_checkpoint().unwrap();
        (heft, page, edit.ids[0].clone())
    };
    let core = ImpalaCore::open(db).unwrap();
    let data = core.heft_image_data(heft.clone(), page.clone(), image).unwrap().unwrap();
    assert_eq!(data.bytes, png(7));
    assert!(core.heft_page_svg(heft, page, "#888".into()).unwrap().contains("<image"));
    drop(core);
    for ext in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{ext}", path.display()));
    }
}

#[test]
fn textfelder() {
    let (core, heft, page) = setup();
    let added = core
        .heft_add_text(
            heft.clone(),
            page.clone(),
            "Hallo".into(),
            50.0,
            60.0,
            Some(300.0),
            Some("#123".into()),
            Some(32.0),
        )
        .unwrap();
    let id = added.ids[0].clone();
    let mut t = core.heft_page(heft.clone(), page.clone()).unwrap().texts[0].clone();
    assert_eq!((t.text.as_str(), t.w, t.size), ("Hallo", Some(300.0), Some(32.0)));
    t.text = "Welt".into();
    t.x = 70.0;
    t.color = None;
    let set = core.heft_set_text(heft.clone(), page.clone(), t).unwrap();
    let now = &core.heft_page(heft.clone(), page.clone()).unwrap().texts[0];
    assert_eq!((now.text.as_str(), now.x, now.color.clone()), ("Welt", 70.0, None));
    core.heft_apply_ops(heft.clone(), set.undo).unwrap();
    assert_eq!(core.heft_page(heft.clone(), page.clone()).unwrap().texts[0].text, "Hallo");
    core.heft_remove_texts(heft.clone(), page.clone(), vec![id]).unwrap();
    assert!(core.heft_page(heft, page).unwrap().texts.is_empty());
}

#[test]
fn seiten_papier_text_reihenfolge() {
    let (core, heft, first) = setup();
    let second = core.heft_add_page(heft.clone(), None, None).unwrap();
    core.heft_move_page(heft.clone(), second.clone(), 0).unwrap();
    assert_eq!(core.heft_page_ids(heft.clone()), [second.clone(), first.clone()]);
    assert!(core.heft_move_page(heft.clone(), second.clone(), 9).is_err());
    let order = core.heft_apply(heft.clone(), vec![HeftChange::SetPageOrder { order: vec![first.clone()] }]);
    assert!(order.is_err());

    core.heft_set_paper(heft.clone(), first.clone(), "dots".into()).unwrap();
    assert_eq!(core.heft_page(heft.clone(), first.clone()).unwrap().paper, "dots");
    assert!(core.heft_set_paper(heft.clone(), first.clone(), "x".into()).is_err());
    core.heft_set_page_text(heft.clone(), first.clone(), "Integral".into()).unwrap();
    assert_eq!(core.search("integral".into(), false).len(), 1);

    // Seite samt Inhalt löschen und wiederherstellen.
    core.heft_set_strokes(heft.clone(), first.clone(), vec![stroke("a", 100.0)]).unwrap();
    let gone = core.heft_apply(heft.clone(), vec![HeftChange::RemovePage { page: first.clone() }]).unwrap();
    assert_eq!(core.heft_page_ids(heft.clone()), std::slice::from_ref(&second));
    assert!(core.heft_apply(heft.clone(), vec![HeftChange::RemovePage { page: second.clone() }]).is_err());
    core.heft_apply_ops(heft.clone(), gone.undo).unwrap();
    assert_eq!(core.heft_page_ids(heft.clone()), [second, first.clone()]);
    let back = core.heft_page(heft.clone(), first.clone()).unwrap();
    assert_eq!((back.paper.as_str(), back.strokes.len(), back.ocr_text.as_str()), ("dots", 1, "Integral"));
}

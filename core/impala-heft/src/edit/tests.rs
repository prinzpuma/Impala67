use serde_json::json;

use super::*;
use crate::doc::Paper;
use crate::lasso::LassoTransformOp;
use crate::ops::{HeftOp, ItemKind};

fn doc() -> HeftDoc {
    HeftDoc::from_value(json!({ "v": 2, "pages": [
        { "id": "a", "paper": "lined", "strokes": [
            { "id": "s1", "tool": "pen", "color": "#000", "size": 3, "pts": [[10, 10, 0.5], [20, 20, 0.5]] },
            { "id": "s2", "tool": "pen", "color": "#000", "size": 3, "pts": [[500, 500, 0.5], [510, 510, 0.5]] }
        ] },
        { "id": "b", "paper": "grid" }
    ] }))
}

fn stroke(id: &str) -> StrokeInput {
    StrokeInput {
        id: id.into(),
        tool: "pen".into(),
        color: "#111".into(),
        size: 0.0,
        points: vec![1.0, 2.0, 0.5],
        shape: None,
    }
}

#[test]
fn aenderungen_werden_geprueft_und_uebersetzt() {
    let d = doc();
    let add = Change::AddStroke { page: "a".into(), stroke: stroke("n") };
    let ops = change_ops(&d, vec![add.clone()]).unwrap();
    assert!(matches!(&ops[..], [HeftOp::Add { page, .. }] if page == "a"));
    assert_eq!(added_ids(&[add]), ["n"]);
    let missing = Change::AddStroke { page: "x".into(), stroke: stroke("n") };
    assert_eq!(change_ops(&d, vec![missing]), Err(EditError::Invalid("Keine Heftseite x".into())));
    assert_eq!(build_stroke(None, &stroke("")), Err(EditError::Invalid("Strich ohne ID".into())));
    assert_eq!(build_stroke(None, &stroke("k")).unwrap().size, Some(3.0));
    assert!(matches!(parse_paper("karo"), Err(EditError::Invalid(_))));
    assert!(change_ops(&d, vec![Change::SetPageOrder { order: vec!["b".into()] }]).is_err());
}

#[test]
fn letzte_seite_bleibt() {
    let d = doc();
    let remove = |p: &str| Change::RemovePage { page: p.into() };
    assert_eq!(change_ops(&d, vec![remove("a"), remove("b")]), Err(EditError::LastPage));
    assert!(change_ops(&d, vec![remove("a")]).is_ok());
    // Eine im selben Schritt angelegte Seite zählt mit.
    let add = Change::AddPage { at: None, page: "c".into(), paper: None };
    assert!(change_ops(&d, vec![add, remove("a"), remove("b")]).is_ok());
}

#[test]
fn lasso_auswaehlen_duplizieren_loeschen() {
    let d = doc();
    let pg = page(&d, "a").unwrap();
    let (sel, bounds) = select(pg, &[[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]]);
    assert_eq!(sel.strokes, ["s1"]);
    assert!(bounds.is_some());
    let mut n = 0;
    let (ops, copy, copy_bounds) = duplicate(pg, &sel, &mut || {
        n += 1;
        format!("k{n}")
    });
    assert_eq!(ops.len(), 1);
    assert_eq!(copy.strokes, ["k1"]);
    assert!(copy_bounds.is_some());
    let del = delete("a", sel.clone());
    assert!(matches!(&del[..], [HeftOp::Remove { kind: ItemKind::Stroke, ids, .. }] if ids == &["s1"]));
    assert!(delete("a", Selection::default()).is_empty());
    let moved = transform(pg, &sel, LassoTransformOp::Move { dx: 5.0, dy: 0.0 }).unwrap();
    assert_eq!(moved.len(), 1);
    let bad = LassoTransformOp::Scale { ax: 0.0, ay: 0.0, factor: 0.0 };
    assert_eq!(transform(pg, &sel, bad), Err(EditError::Invalid("Skalierungsfaktor muss positiv sein".into())));
}

#[test]
fn bilddaten_und_hintergrundseite() {
    let (data, hash) = image_data_url(&[1, 2, 3], "image/png", "Bild").unwrap();
    assert_eq!(data, "data:image/png;base64,AQID");
    assert_eq!(hash, crate::blob_id(&data));
    assert_eq!(split_data_url(&data), Some(("image/png".into(), vec![1, 2, 3])));
    assert_eq!(split_data_url("data:text/plain,a%20b"), Some(("text/plain".into(), b"a b".to_vec())));
    assert!(image_data_url(&[1], "image/png;x", "Hintergrund").is_err());
    let ops = background_page_ops(Some(1), "p", "bg".into(), hash, (1000.0, 2000.0), Some(" Text ".into()));
    assert!(matches!(&ops[0], HeftOp::PageAdd { at: Some(a), paper: Some(Paper::Blank), .. } if *a == 1.0));
    assert!(matches!(ops.last(), Some(HeftOp::Ocr { text, .. }) if text.contains("Text")));
}

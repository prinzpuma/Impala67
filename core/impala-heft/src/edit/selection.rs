//! Lasso-Auswahl einer Heftseite: auswählen, Grenzen, verschieben/skalieren/drehen, duplizieren,
//! löschen – jeweils als Operationen für EIN `heftOps`-Event.

use std::collections::HashSet;

use super::{EditError, finite, invalid, remove_op};
use crate::doc::{BBox, HeftPage, Stroke};
use crate::lasso::{
    LassoTransformOp, duplicate_images, duplicate_strokes, duplicate_texts, lasso_selection_bounds,
    select_images_by_lasso, select_texts_by_lasso, transform_image, transform_text,
};
use crate::ops::{HeftOp, Item, ItemKind};
use crate::select_strokes_by_lasso;

/// Gewählte Elemente einer Heftseite (IDs).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    pub strokes: Vec<String>,
    pub images: Vec<String>,
    pub texts: Vec<String>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty() && self.images.is_empty() && self.texts.is_empty()
    }
}

/// IDs einer Auswahl als Mengen (für das Filtern der Seite).
struct Wanted<'a> {
    strokes: HashSet<&'a str>,
    images: HashSet<&'a str>,
    texts: HashSet<&'a str>,
}

impl<'a> Wanted<'a> {
    fn of(sel: &'a Selection) -> Self {
        let set = |ids: &'a [String]| ids.iter().map(String::as_str).collect();
        Wanted { strokes: set(&sel.strokes), images: set(&sel.images), texts: set(&sel.texts) }
    }
}

/// Was das Lasso (`polygon`: Punkte `[x, y]`) umschließt, und die gemeinsamen Grenzen.
pub fn select(pg: &HeftPage, polygon: &[[f64; 2]]) -> (Selection, Option<BBox>) {
    let s_idx = select_strokes_by_lasso(&pg.strokes, polygon);
    let i_idx = select_images_by_lasso(&pg.images, polygon);
    let t_idx = select_texts_by_lasso(&pg.texts, polygon);
    let bounds = lasso_selection_bounds(
        s_idx.iter().map(|&i| &pg.strokes[i]),
        i_idx.iter().map(|&i| &pg.images[i]),
        t_idx.iter().map(|&i| &pg.texts[i]),
    );
    let sel = Selection {
        strokes: s_idx.into_iter().map(|i| pg.strokes[i].id.clone()).collect(),
        images: i_idx.into_iter().map(|i| pg.images[i].id.clone()).collect(),
        texts: t_idx.into_iter().map(|i| pg.texts[i].id.clone()).collect(),
    };
    (sel, bounds)
}

/// Gemeinsame Grenzen der gewählten Elemente (`None`: nichts davon auf der Seite).
pub fn bounds(pg: &HeftPage, sel: &Selection) -> Option<BBox> {
    let w = Wanted::of(sel);
    lasso_selection_bounds(
        pg.strokes.iter().filter(|s| w.strokes.contains(s.id.as_str())),
        pg.images.iter().filter(|i| w.images.contains(i.id.as_str())),
        pg.texts.iter().filter(|t| w.texts.contains(t.id.as_str())),
    )
}

/// Verschieben, skalieren (Faktor positiv) oder drehen (Radiant); alle Werte endlich.
pub fn transform(pg: &HeftPage, sel: &Selection, op: LassoTransformOp) -> Result<Vec<HeftOp>, EditError> {
    match op {
        LassoTransformOp::Move { dx, dy } => finite(&[dx, dy], "Verschiebung")?,
        LassoTransformOp::Scale { ax, ay, factor } => {
            finite(&[ax, ay, factor], "Skalierung")?;
            if factor <= 0.0 {
                return Err(invalid("Skalierungsfaktor muss positiv sein"));
            }
        }
        LassoTransformOp::Rotate { cx, cy, angle } => finite(&[cx, cy, angle], "Drehung")?,
    }
    let w = Wanted::of(sel);
    let set = |item| HeftOp::Set { page: pg.id.clone(), item };
    let mut ops = Vec::with_capacity(w.strokes.len() + w.images.len() + w.texts.len());
    for s in pg.strokes.iter().filter(|s| w.strokes.contains(s.id.as_str())) {
        let mut next = s.clone();
        let g = next.geometry();
        match op {
            LassoTransformOp::Move { dx, dy } => next.move_from(&g, dx, dy),
            LassoTransformOp::Scale { ax, ay, factor } => next.scale_from(&g, ax, ay, factor),
            LassoTransformOp::Rotate { cx, cy, angle } => next.rotate_from(&g, cx, cy, angle),
        }
        ops.push(set(Item::Stroke(next)));
    }
    for img in pg.images.iter().filter(|i| w.images.contains(i.id.as_str())) {
        let mut next = img.clone();
        transform_image(&mut next, op);
        ops.push(set(Item::Image(next)));
    }
    for tb in pg.texts.iter().filter(|t| w.texts.contains(t.id.as_str())) {
        let mut next = tb.clone();
        transform_text(&mut next, op);
        ops.push(set(Item::Text(next)));
    }
    Ok(ops)
}

/// Kopien der Auswahl, 28 Einheiten versetzt: Operationen, die neue Auswahl und ihre Grenzen.
pub fn duplicate(
    pg: &HeftPage,
    sel: &Selection,
    new_id: &mut dyn FnMut() -> String,
) -> (Vec<HeftOp>, Selection, Option<BBox>) {
    let w = Wanted::of(sel);
    let strokes = duplicate_strokes(pg.strokes.iter().filter(|s| w.strokes.contains(s.id.as_str())), &mut *new_id);
    let images = duplicate_images(pg.images.iter().filter(|i| w.images.contains(i.id.as_str())), &mut *new_id);
    let texts = duplicate_texts(pg.texts.iter().filter(|t| w.texts.contains(t.id.as_str())), &mut *new_id);
    let bounds = lasso_selection_bounds(strokes.iter(), images.iter(), texts.iter());
    let copy = Selection {
        strokes: strokes.iter().map(|s| s.id.clone()).collect(),
        images: images.iter().map(|i| i.id.clone()).collect(),
        texts: texts.iter().map(|t| t.id.clone()).collect(),
    };
    let add = |item| HeftOp::Add { page: pg.id.clone(), item };
    let mut ops = Vec::with_capacity(strokes.len() + images.len() + texts.len());
    ops.extend(strokes.into_iter().map(|s| add(Item::Stroke(s))));
    ops.extend(images.into_iter().map(|i| add(Item::Image(i))));
    ops.extend(texts.into_iter().map(|t| add(Item::Text(t))));
    (ops, copy, bounds)
}

/// Die Auswahl löschen (Striche, Bilder, Textfelder je eine Operation, leere fallen weg).
pub fn delete(page: &str, sel: Selection) -> Vec<HeftOp> {
    [(ItemKind::Stroke, sel.strokes), (ItemKind::Image, sel.images), (ItemKind::Text, sel.texts)]
        .into_iter()
        .filter_map(|(kind, ids)| remove_op(page.to_owned(), kind, ids))
        .collect()
}

/// Striche um `dx`/`dy` verschieben.
pub fn move_strokes(pg: &HeftPage, ids: &[String], dx: f64, dy: f64) -> Result<Vec<HeftOp>, EditError> {
    finite(&[dx, dy], "Verschiebung")?;
    Ok(edit_strokes(pg, ids, |s| s.translate(dx, dy)))
}

/// Farbe und/oder Dicke der Striche ändern (`None`: unverändert); die Dicke positiv.
pub fn style_strokes(
    pg: &HeftPage,
    ids: &[String],
    color: Option<&str>,
    size: Option<f64>,
) -> Result<Vec<HeftOp>, EditError> {
    if size.is_some_and(|s| !s.is_finite() || s <= 0.0) {
        return Err(invalid("Dicke muss positiv sein"));
    }
    Ok(edit_strokes(pg, ids, |s| {
        if let Some(c) = color {
            s.color = Some(c.to_owned());
        }
        if let Some(size) = size {
            s.size = Some(size);
            s.refresh_bounds();
        }
    }))
}

/// `Set` für die gewählten Striche nach `change`; der Rest der Seite bleibt unberührt.
fn edit_strokes(pg: &HeftPage, ids: &[String], change: impl Fn(&mut Stroke)) -> Vec<HeftOp> {
    let want: HashSet<&str> = ids.iter().map(String::as_str).collect();
    pg.strokes
        .iter()
        .filter(|s| want.contains(s.id.as_str()))
        .map(|s| {
            let mut copy = s.clone();
            change(&mut copy);
            HeftOp::Set { page: pg.id.clone(), item: Item::Stroke(copy) }
        })
        .collect()
}

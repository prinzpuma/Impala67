//! Lasso-Auswahl einer Heftseite: auswählen, Grenzen, verschieben/skalieren/drehen, duplizieren,
//! löschen – jeweils als Operationen für EIN `heftOps`-Event.

use std::collections::HashSet;

use super::{EditError, finite, invalid, remove_op};
use crate::doc::{BBox, HeftPage, Image, PAGE_H, PAGE_W, Stroke, TextBox};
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

/// Serialisierbare Heft-Zwischenablage für Kopieren/Ausschneiden/Einfügen über Seiten und Plattformen hinweg.
#[derive(Debug, Clone)]
pub struct HeftClipboard {
    pub strokes: Vec<Stroke>,
    pub images: Vec<Image>,
    pub texts: Vec<TextBox>,
    pub bounds: BBox,
}

impl HeftClipboard {
    pub fn to_value(&self) -> serde_json::Value {
        serde_json::json!({
            "strokes": self.strokes,
            "images": self.images,
            "texts": self.texts,
            "bounds": self.bounds,
        })
    }

    pub fn from_value(v: serde_json::Value) -> Option<Self> {
        let strokes = v
            .get("strokes")
            .and_then(|a| a.as_array())
            .map(|arr| arr.iter().filter_map(|x| Stroke::from_value(x.clone())).collect())
            .unwrap_or_default();
        let images = v
            .get("images")
            .and_then(|a| a.as_array())
            .map(|arr| arr.iter().filter_map(|x| Image::from_value(x.clone())).collect())
            .unwrap_or_default();
        let texts = v
            .get("texts")
            .and_then(|a| a.as_array())
            .map(|arr| arr.iter().filter_map(|x| TextBox::from_value(x.clone())).collect())
            .unwrap_or_default();
        let bounds = v.get("bounds").and_then(BBox::from_value)?;
        Some(Self { strokes, images, texts, bounds })
    }
}

/// Auswahl einer Seite für die Zwischenablage kopieren (`None`: nichts davon gefunden).
pub fn copy_selection(pg: &HeftPage, sel: &Selection) -> Option<HeftClipboard> {
    let w = Wanted::of(sel);
    let strokes: Vec<Stroke> = pg.strokes.iter().filter(|s| w.strokes.contains(s.id.as_str())).cloned().collect();
    let images: Vec<Image> = pg.images.iter().filter(|i| w.images.contains(i.id.as_str())).cloned().collect();
    let texts: Vec<TextBox> = pg.texts.iter().filter(|t| w.texts.contains(t.id.as_str())).cloned().collect();
    if strokes.is_empty() && images.is_empty() && texts.is_empty() {
        return None;
    }
    let bounds = lasso_selection_bounds(strokes.iter(), images.iter(), texts.iter())?;
    Some(HeftClipboard { strokes, images, texts, bounds })
}

/// Inhalt der Zwischenablage auf eine Zielseite einfügen (neue IDs, auf Seitenfläche geklemmt).
/// Ohne `center` wird um +28/+28 Einheiten versetzt eingefügt.
pub fn paste_clipboard(
    target_page_id: &str,
    page_h: f64,
    clip: &HeftClipboard,
    center: Option<[f64; 2]>,
    new_id: &mut dyn FnMut() -> String,
) -> (Vec<HeftOp>, Selection, Option<BBox>) {
    let page_h = if page_h.is_finite() && page_h > 0.0 { page_h } else { PAGE_H };
    let b = &clip.bounds;
    let (raw_dx, raw_dy) = match center {
        Some([cx, cy]) if cx.is_finite() && cy.is_finite() => {
            (cx - (b.min_x + b.max_x) / 2.0, cy - (b.min_y + b.max_y) / 2.0)
        }
        _ => (28.0, 28.0),
    };
    let clamp = |d: f64, lo: f64, hi: f64, page: f64| {
        if hi - lo <= page { d.clamp(-lo, page - hi) } else { d.clamp(20.0 - hi, page - 20.0 - lo) }
    };
    let dx = clamp(raw_dx, b.min_x, b.max_x, PAGE_W);
    let dy = clamp(raw_dy, b.min_y, b.max_y, page_h);

    let mut strokes = Vec::with_capacity(clip.strokes.len());
    for s in &clip.strokes {
        let mut c = Stroke {
            id: new_id(),
            tool: s.tool.clone(),
            color: s.color.clone(),
            size: s.size,
            pts: s.pts.clone(),
            shape: s.shape.clone(),
            ..Default::default()
        };
        if let Some(op) = s.extra.get("opacity").filter(|v| !v.is_null()) {
            c.extra.insert("opacity".into(), op.clone());
        }
        c.refresh_bounds();
        c.translate(dx, dy);
        strokes.push(c);
    }
    let mut images = Vec::with_capacity(clip.images.len());
    for i in &clip.images {
        let mut c = i.clone();
        c.id = new_id();
        c.x = Some(c.x.unwrap_or(0.0) + dx);
        c.y = Some(c.y.unwrap_or(0.0) + dy);
        images.push(c);
    }
    let mut texts = Vec::with_capacity(clip.texts.len());
    for t in &clip.texts {
        let mut c = t.clone();
        c.id = new_id();
        c.x = Some(c.x.unwrap_or(0.0) + dx);
        c.y = Some(c.y.unwrap_or(0.0) + dy);
        texts.push(c);
    }
    let bounds = lasso_selection_bounds(strokes.iter(), images.iter(), texts.iter());
    let sel = Selection {
        strokes: strokes.iter().map(|s| s.id.clone()).collect(),
        images: images.iter().map(|i| i.id.clone()).collect(),
        texts: texts.iter().map(|t| t.id.clone()).collect(),
    };
    let add = |item| HeftOp::Add { page: target_page_id.to_owned(), item };
    let mut ops = Vec::with_capacity(strokes.len() + images.len() + texts.len());
    ops.extend(strokes.into_iter().map(|s| add(Item::Stroke(s))));
    ops.extend(images.into_iter().map(|i| add(Item::Image(i))));
    ops.extend(texts.into_iter().map(|t| add(Item::Text(t))));
    (ops, sel, bounds)
}

/// Farbe aller gewählten Striche und Textfelder ändern (IDs bleiben erhalten).
pub fn recolor_selection(pg: &HeftPage, sel: &Selection, color: &str) -> Result<Vec<HeftOp>, EditError> {
    if color.trim().is_empty() {
        return Err(invalid("Farbe darf nicht leer sein"));
    }
    let w = Wanted::of(sel);
    let mut ops = Vec::with_capacity(w.strokes.len() + w.texts.len());
    for s in pg.strokes.iter().filter(|s| w.strokes.contains(s.id.as_str()) && s.color.as_deref() != Some(color)) {
        let mut copy = s.clone();
        copy.color = Some(color.to_owned());
        ops.push(HeftOp::Set { page: pg.id.clone(), item: Item::Stroke(copy) });
    }
    for t in pg.texts.iter().filter(|t| w.texts.contains(t.id.as_str()) && t.color.as_deref() != Some(color)) {
        let mut copy = t.clone();
        copy.color = Some(color.to_owned());
        ops.push(HeftOp::Set { page: pg.id.clone(), item: Item::Text(copy) });
    }
    Ok(ops)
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

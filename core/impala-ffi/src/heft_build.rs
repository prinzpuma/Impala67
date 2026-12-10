//! Bausteine für Heft-Änderungen: Eingaben prüfen, Striche, Bilder und Textfelder bauen und
//! [`HeftChange`]s in `heftOps` übersetzen. Die Methoden dafür stehen in `heft_items.rs`.

use std::collections::HashSet;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use impala_heft::{HeftOp, Image, Item, ItemKind, Point, Shape, Stroke, TextBox, Tool};

use crate::heft::{HeftImage, HeftStroke, HeftText, parse_paper};
use crate::heft_items::*;
use crate::{CoreError, Inner, LAST_HEFT_PAGE, invalid, rule};
use impala_heft::undo::inverse;

pub(crate) fn finite(values: &[f64], what: &str) -> Result<(), CoreError> {
    if values.iter().all(|v| v.is_finite()) { Ok(()) } else { Err(invalid(format!("{what}: keine endliche Zahl"))) }
}

/// Anfangs- und Endpunkt einer Form (die PWA speichert diese beiden als `pts` des Strichs).
pub(crate) fn shape_ends(shape: &Shape) -> [[f64; 2]; 2] {
    let corners = shape.corner_points();
    if let (Some(a), Some(b)) = (corners.first(), corners.last()) {
        return [*a, *b];
    }
    match *shape {
        Shape::Ellipse { cx, cy, rx, ry } => [[cx - rx, cy - ry], [cx + rx, cy + ry]],
        Shape::Circle { cx, cy, r } => [[cx - r, cy - r], [cx + r, cy + r]],
        _ => [[0.0; 2]; 2],
    }
}

/// Strich aus dem Datensatz der Plattform; `existing` liefert die unbekannten Felder (`Set`).
pub(crate) fn build_stroke(existing: Option<&Stroke>, s: &HeftStroke) -> Result<Stroke, CoreError> {
    if s.id.is_empty() {
        return Err(invalid("Strich ohne ID"));
    }
    if !s.points.len().is_multiple_of(3) || s.points.iter().any(|v| !v.is_finite()) {
        return Err(invalid("Punkte als [x, y, druck, …]"));
    }
    let mut stroke = existing.cloned().unwrap_or_default();
    stroke.id.clone_from(&s.id);
    stroke.color = Some(s.color.clone());
    stroke.size = Some(if s.size.is_finite() && s.size > 0.0 { s.size } else { 3.0 });
    let pts: Vec<Point> = s
        .points
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[x, y, p]| Point::new(f64::from(x), f64::from(y), f64::from(p)))
        .collect();
    match &s.shape {
        Some(shape) => {
            let shape = shape.to_core();
            let ends = shape_ends(&shape);
            finite(&ends.concat(), "Form")?;
            // `pts` einer Form = Anfang und Ende des Zugs (PWA). Nur zwei Punkte sind das; mehr ist der
            // abgetastete Umriss aus `stroke_data` (bei Rechteck und Ellipse fallen dessen Enden zusammen).
            let unchanged = existing.is_some_and(|e| e.shape.as_ref() == Some(&shape) && e.pts.len() >= 2);
            stroke.pts = match pts.as_slice() {
                [a, b] => vec![*a, *b],
                _ if unchanged => std::mem::take(&mut stroke.pts),
                _ => ends.iter().map(|[x, y]| Point::new(*x, *y, 1.0)).collect(),
            };
            stroke.shape = Some(shape);
            stroke.tool = Some(Tool::Shape);
        }
        // Eine Form, die diese Version nicht kennt, bleibt unangetastet (Farbe/Dicke ändern sich trotzdem).
        None if matches!(stroke.shape, Some(Shape::Other(_))) => {}
        None => {
            if pts.is_empty() {
                return Err(invalid("Strich ohne Punkte"));
            }
            if s.tool == "shape" {
                return Err(invalid("Werkzeug shape braucht eine Form"));
            }
            stroke.pts = pts;
            stroke.shape = None;
            stroke.tool = Some(Tool::parse(&s.tool));
        }
    }
    stroke.bbox = None;
    stroke.refresh_bounds();
    Ok(stroke)
}

pub(crate) fn build_image(existing: Option<&Image>, im: &HeftImage) -> Result<Image, CoreError> {
    if im.id.is_empty() {
        return Err(invalid("Bild ohne ID"));
    }
    finite(&[im.x, im.y, im.w, im.h], "Bildrahmen")?;
    let mut image = existing.cloned().unwrap_or_default();
    image.id.clone_from(&im.id);
    if let Some(blob) = im.blob_id.as_ref().filter(|b| !b.is_empty()) {
        image.r#ref = Some(blob.clone());
        image.src = None;
    }
    if image.r#ref.as_deref().is_none_or(str::is_empty) && image.src.is_none() {
        return Err(invalid("Bild ohne Bilddaten"));
    }
    (image.x, image.y, image.w, image.h) = (Some(im.x), Some(im.y), Some(im.w), Some(im.h));
    image.ocr.clone_from(&im.ocr);
    Ok(image)
}

pub(crate) fn build_text(existing: Option<&TextBox>, t: &HeftText) -> Result<TextBox, CoreError> {
    if t.id.is_empty() {
        return Err(invalid("Textfeld ohne ID"));
    }
    finite(&[t.x, t.y], "Textposition")?;
    if let Some(w) = t.w {
        finite(&[w], "Textbreite")?;
    }
    if let Some(h) = t.h {
        finite(&[h], "Texthöhe")?;
    }
    if let Some(size) = t.size {
        finite(&[size], "Schriftgröße")?;
        if size <= 0.0 {
            return Err(invalid("Schriftgröße muss positiv sein"));
        }
    }
    let mut text = existing.cloned().unwrap_or_default();
    text.id.clone_from(&t.id);
    (text.x, text.y, text.w, text.h) = (Some(t.x), Some(t.y), t.w, t.h);
    text.text = Some(t.text.clone());
    text.color.clone_from(&t.color);
    text.size = t.size;
    Ok(text)
}

pub(crate) fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub(crate) fn remove_op(page: String, kind: ItemKind, ids: Vec<String>) -> Option<HeftOp> {
    (!ids.is_empty()).then_some(HeftOp::Remove { page, kind, ids })
}

/// dataURL → (MIME, Bytes). Nur Base64 und Prozent-Kodierung, wie `readAsDataURL` sie schreibt.
pub(crate) fn split_data_url(url: &str) -> Option<(String, Vec<u8>)> {
    let (head, body) = url.strip_prefix("data:")?.split_once(',')?;
    let mut parts = head.split(';');
    let mime = parts.next().filter(|m| !m.is_empty()).unwrap_or("application/octet-stream").to_owned();
    let bytes = if parts.any(|p| p.eq_ignore_ascii_case("base64")) {
        STANDARD.decode(body.trim()).ok()?
    } else {
        let raw = body.as_bytes();
        let mut out = Vec::with_capacity(raw.len());
        let mut i = 0;
        while i < raw.len() {
            let hex = |b: u8| (b as char).to_digit(16);
            match (raw[i], raw.get(i + 1).and_then(|b| hex(*b)), raw.get(i + 2).and_then(|b| hex(*b))) {
                (b'%', Some(h), Some(l)) => {
                    out.push((h * 16 + l) as u8);
                    i += 3;
                }
                (b, ..) => {
                    out.push(b);
                    i += 1;
                }
            }
        }
        out
    };
    Some((mime, bytes))
}

impl Inner {
    pub(crate) fn change_op(&self, page_id: &str, change: HeftChange) -> Result<Option<HeftOp>, CoreError> {
        let item = |page: String, item: Item| Some(HeftOp::Add { page, item });
        Ok(match change {
            HeftChange::AddStroke { page, stroke } => {
                self.heft_page(page_id, &page)?;
                item(page, Item::Stroke(build_stroke(None, &stroke)?))
            }
            HeftChange::SetStroke { page, stroke } => {
                let old = self.heft_page(page_id, &page)?.stroke(&stroke.id);
                let new = build_stroke(old, &stroke)?;
                Some(HeftOp::Set { page, item: Item::Stroke(new) })
            }
            HeftChange::RemoveStrokes { page, ids } => {
                self.heft_page(page_id, &page)?;
                remove_op(page, ItemKind::Stroke, ids)
            }
            HeftChange::AddImage { page, image } => {
                self.heft_page(page_id, &page)?;
                item(page, Item::Image(build_image(None, &image)?))
            }
            HeftChange::SetImage { page, image } => {
                let old = self.heft_page(page_id, &page)?.images.iter().find(|i| i.id == image.id);
                let new = build_image(old, &image)?;
                Some(HeftOp::Set { page, item: Item::Image(new) })
            }
            HeftChange::RemoveImages { page, ids } => {
                self.heft_page(page_id, &page)?;
                remove_op(page, ItemKind::Image, ids)
            }
            HeftChange::AddText { page, text } => {
                self.heft_page(page_id, &page)?;
                item(page, Item::Text(build_text(None, &text)?))
            }
            HeftChange::SetText { page, text } => {
                let old = self.heft_page(page_id, &page)?.texts.iter().find(|t| t.id == text.id);
                let new = build_text(old, &text)?;
                Some(HeftOp::Set { page, item: Item::Text(new) })
            }
            HeftChange::RemoveTexts { page, ids } => {
                self.heft_page(page_id, &page)?;
                remove_op(page, ItemKind::Text, ids)
            }
            HeftChange::AddPage { at, page, paper } => {
                if page.is_empty() {
                    return Err(invalid("Seite ohne ID"));
                }
                let paper = Some(parse_paper(paper.as_deref().unwrap_or("lined"))?);
                Some(HeftOp::PageAdd { at: at.map(f64::from), page, paper, height: None })
            }
            HeftChange::RemovePage { page } => {
                let doc = self.heft(page_id)?;
                self.heft_page(page_id, &page)?;
                if !impala_heft::pages::can_delete_pages(doc.pages.len(), 1) {
                    return Err(rule("last_heft_page", LAST_HEFT_PAGE));
                }
                Some(HeftOp::PageRemove { page })
            }
            HeftChange::SetPageOrder { order } => {
                let doc = self.heft(page_id)?;
                let known: HashSet<&str> = doc.pages.iter().map(|p| p.id.as_str()).collect();
                let given: HashSet<&str> = order.iter().map(String::as_str).collect();
                if known != given || order.len() != known.len() {
                    return Err(invalid("Die Reihenfolge muss genau die Seiten des Hefts enthalten"));
                }
                Some(HeftOp::PageOrder { order })
            }
            HeftChange::SetPaper { page, paper } => {
                self.heft_page(page_id, &page)?;
                Some(HeftOp::PagePaper { page, paper: parse_paper(&paper)? })
            }
            HeftChange::SetPageText { page, text } => {
                let pg = self.heft_page(page_id, &page)?;
                Some(HeftOp::Ocr { page, text, src: String::new(), key: impala_heft::ocr::content_key(pg) })
            }
        })
    }

    pub(crate) fn change_ops(&self, page_id: &str, changes: Vec<HeftChange>) -> Result<Vec<HeftOp>, CoreError> {
        let mut ops = Vec::with_capacity(changes.len());
        let mut added_pages: HashSet<String> = HashSet::new();
        let mut removed_pages: HashSet<String> = HashSet::new();
        for change in changes {
            if let Some(op) = self.change_op(page_id, change)? {
                match &op {
                    HeftOp::PageAdd { page, .. } => {
                        removed_pages.remove(page);
                        added_pages.insert(page.clone());
                    }
                    HeftOp::PageRemove { page } if !added_pages.remove(page) => {
                        removed_pages.insert(page.clone());
                    }
                    _ => {}
                }
                ops.push(op);
            }
        }
        if !removed_pages.is_empty() {
            let total = self.heft(page_id)?.pages.len() + added_pages.len();
            if !impala_heft::pages::can_delete_pages(total, removed_pages.len()) {
                return Err(rule("last_heft_page", LAST_HEFT_PAGE));
            }
        }
        Ok(ops)
    }

    /// Ein Event schreiben und die Umkehr dazu berechnen (vor dem Schreiben, aus dem alten Stand).
    pub(crate) fn heft_edit(
        &mut self,
        page_id: &str,
        ops: Vec<HeftOp>,
        ids: Vec<String>,
    ) -> Result<HeftEdit, CoreError> {
        let doc = self.heft(page_id)?;
        if ops.is_empty() {
            return Ok(HeftEdit { ids, undo: "[]".into() });
        }
        let undo = serde_json::to_string(&inverse(doc, &ops)).map_err(|e| invalid(e.to_string()))?;
        self.heft_ops(page_id, ops)?;
        Ok(HeftEdit { ids, undo })
    }

    /// `Set` für die gewählten Striche, Rest der Seite unberührt.
    pub(crate) fn stroke_edit(
        &mut self,
        page_id: &str,
        heft_page_id: &str,
        ids: &[String],
        change: impl Fn(&mut Stroke),
    ) -> Result<HeftEdit, CoreError> {
        let want: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let ops = self
            .heft_page(page_id, heft_page_id)?
            .strokes
            .iter()
            .filter(|s| want.contains(s.id.as_str()))
            .map(|s| {
                let mut copy = s.clone();
                change(&mut copy);
                HeftOp::Set { page: heft_page_id.to_owned(), item: Item::Stroke(copy) }
            })
            .collect();
        self.heft_edit(page_id, ops, Vec::new())
    }

    pub(crate) fn added_ids(changes: &[HeftChange]) -> Vec<String> {
        changes
            .iter()
            .filter_map(|c| match c {
                HeftChange::AddStroke { stroke, .. } => Some(stroke.id.clone()),
                HeftChange::AddImage { image, .. } => Some(image.id.clone()),
                HeftChange::AddText { text, .. } => Some(text.id.clone()),
                HeftChange::AddPage { page, .. } => Some(page.clone()),
                _ => None,
            })
            .collect()
    }
}

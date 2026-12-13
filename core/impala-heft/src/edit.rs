//! Heft-Änderungen bauen und prüfen: Striche, Bilder und Textfelder aus den Eingaben der Apps,
//! Seitenregeln, Lasso (verschieben, skalieren, drehen, duplizieren, löschen), Hintergrundseiten
//! und Bilddaten. Ergebnis sind immer `heftOps` ([`HeftOp`]); schreiben und die Umkehr berechnen
//! tut die Sitzung. Plan: `docs/FFI-ZIELBILD.md` §2.4.

use crate::doc::{HeftDoc, HeftPage, Image, Point, Shape, Stroke, TextBox, Tool};

mod changes;
mod media;
mod selection;
#[cfg(test)]
mod tests;

pub use changes::*;
pub use media::*;
pub use selection::*;

/// Warum eine Heft-Änderung nicht geht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    /// Ungültige Eingabe; die Meldung ist für den Nutzer.
    Invalid(String),
    /// Die letzte Seite eines Hefts lässt sich nicht löschen.
    LastPage,
}

fn invalid(message: impl Into<String>) -> EditError {
    EditError::Invalid(message.into())
}

/// Seite `id` des Hefts.
pub fn page<'a>(doc: &'a HeftDoc, id: &str) -> Result<&'a HeftPage, EditError> {
    doc.pages.iter().find(|p| p.id == id).map(|p| &**p).ok_or_else(|| invalid(format!("Keine Heftseite {id}")))
}

/// Alle Werte endlich, sonst `"{what}: keine endliche Zahl"`.
pub fn finite(values: &[f64], what: &str) -> Result<(), EditError> {
    if values.iter().all(|v| v.is_finite()) { Ok(()) } else { Err(invalid(format!("{what}: keine endliche Zahl"))) }
}

/// Strich, wie ihn eine App schickt. `points`: `[x, y, druck, …]`; bei Formen zählen nur erster
/// und letzter Punkt (wie in der PWA), ohne Punkte leitet der Kern sie aus der Form ab.
#[derive(Debug, Clone, PartialEq)]
pub struct StrokeInput {
    pub id: String,
    pub tool: String,
    pub color: String,
    pub size: f64,
    pub points: Vec<f32>,
    pub shape: Option<Shape>,
}

/// Bild, wie es eine App schickt; `blob_id` ist der Inhalts-Hash der Bilddaten.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageInput {
    pub id: String,
    pub blob_id: Option<String>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub ocr: Option<String>,
}

/// Textfeld, wie es eine App schickt.
#[derive(Debug, Clone, PartialEq)]
pub struct TextInput {
    pub id: String,
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: Option<f64>,
    pub h: Option<f64>,
    pub color: Option<String>,
    pub size: Option<f64>,
}

/// Anfangs- und Endpunkt einer Form (die PWA speichert diese beiden als `pts` des Strichs).
pub fn shape_ends(shape: &Shape) -> [[f64; 2]; 2] {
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

/// Strich aus der Eingabe; `existing` liefert die Felder, die die App nicht kennt (`Set`).
pub fn build_stroke(existing: Option<&Stroke>, s: &StrokeInput) -> Result<Stroke, EditError> {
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
            let ends = shape_ends(shape);
            finite(&ends.concat(), "Form")?;
            // `pts` einer Form = Anfang und Ende des Zugs (PWA). Nur zwei Punkte sind das; mehr ist der
            // abgetastete Umriss (bei Rechteck und Ellipse fallen dessen Enden zusammen).
            let unchanged = existing.is_some_and(|e| e.shape.as_ref() == Some(shape) && e.pts.len() >= 2);
            stroke.pts = match pts.as_slice() {
                [a, b] => vec![*a, *b],
                _ if unchanged => std::mem::take(&mut stroke.pts),
                _ => ends.iter().map(|[x, y]| Point::new(*x, *y, 1.0)).collect(),
            };
            stroke.shape = Some(shape.clone());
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

/// Bild aus der Eingabe; ohne Bilddaten (weder neuer Hash noch alte Daten) nicht erlaubt.
pub fn build_image(existing: Option<&Image>, im: &ImageInput) -> Result<Image, EditError> {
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

/// Textfeld aus der Eingabe; Schriftgröße, wenn angegeben, positiv.
pub fn build_text(existing: Option<&TextBox>, t: &TextInput) -> Result<TextBox, EditError> {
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

//! Hefte (Handschrift): Seiten lesen und mit dem Stift ändern. Jede Änderung ist ein `heftOps`-Event
//! mit den Operationen des Kerns (`s+`, `s-`, `pg+` …), wie die PWA sie schreibt; Striche haben
//! stabile IDs, damit zwei Geräte dieselben Striche als dieselben erkennen.
//!
//! Koordinaten sind Seitenkoordinaten (Breite [`PAGE_W`], Höhe je Seite: `HeftPageData::height`). Punkte wandern als flache
//! Liste `[x, y, druck, x, y, druck, …]`, damit große Seiten schnell über die Grenze kommen.

use impala_heft::{HeftDoc, HeftOp, HeftPage, Image, Item, ItemKind, PAGE_W, Paper, Shape, Stroke, Tool};
use serde_json::{Value, json};

use crate::heft_build::build_stroke;
use crate::heft_items::HeftEdit;
use crate::{CoreError, ImpalaCore, Inner, LAST_HEFT_PAGE, invalid, rule};

mod api;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftStroke {
    pub id: String,
    /// `pen`, `marker` (halbtransparent, dreifache Breite) oder `shape` (erkannte Form).
    pub tool: String,
    /// CSS-Farbe, z. B. `#1f2937`.
    pub color: String,
    pub size: f64,
    /// `[x, y, druck, …]`; bei Formen der Umriss (Druck 1). Beim Schreiben zählen bei Formen nur
    /// erster und letzter Punkt (wie in der PWA); ohne Punkte leitet der Kern sie aus der Form ab.
    pub points: Vec<f32>,
    /// Erkannte oder gezeichnete Form; dann ist `tool` immer `shape`.
    pub shape: Option<HeftShape>,
}

/// Geometrie einer Form (Seitenkoordinaten), wie sie im Strich gespeichert wird.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum HeftShape {
    Line {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
    },
    Rect {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
    },
    Triangle {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        x3: f64,
        y3: f64,
    },
    /// Schaft (x1,y1)-(x2,y2); h1 und h2 sind die Enden der Pfeilspitze.
    Arrow {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        h1x: f64,
        h1y: f64,
        h2x: f64,
        h2y: f64,
    },
    Ellipse {
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
    },
    /// Nur Altbestände; neue Kreise sind Ellipsen.
    Circle {
        cx: f64,
        cy: f64,
        r: f64,
    },
}

impl HeftShape {
    /// `None` für Formen, die diese Version nicht kennt (sie bleiben im Heft erhalten und werden über die Punkte gezeigt).
    pub(crate) fn from_core(s: &Shape) -> Option<Self> {
        Some(match *s {
            Shape::Line { x1, y1, x2, y2 } => HeftShape::Line { x1, y1, x2, y2 },
            Shape::Rect { x1, y1, x2, y2 } => HeftShape::Rect { x1, y1, x2, y2 },
            Shape::Triangle { x1, y1, x2, y2, x3, y3 } => HeftShape::Triangle { x1, y1, x2, y2, x3, y3 },
            Shape::Arrow { x1, y1, x2, y2, h1x, h1y, h2x, h2y } => {
                HeftShape::Arrow { x1, y1, x2, y2, h1x, h1y, h2x, h2y }
            }
            Shape::Ellipse { cx, cy, rx, ry } => HeftShape::Ellipse { cx, cy, rx, ry },
            Shape::Circle { cx, cy, r } => HeftShape::Circle { cx, cy, r },
            Shape::Other(_) => return None,
        })
    }

    pub(crate) fn to_core(&self) -> Shape {
        match *self {
            HeftShape::Line { x1, y1, x2, y2 } => Shape::Line { x1, y1, x2, y2 },
            HeftShape::Rect { x1, y1, x2, y2 } => Shape::Rect { x1, y1, x2, y2 },
            HeftShape::Triangle { x1, y1, x2, y2, x3, y3 } => Shape::Triangle { x1, y1, x2, y2, x3, y3 },
            HeftShape::Arrow { x1, y1, x2, y2, h1x, h1y, h2x, h2y } => {
                Shape::Arrow { x1, y1, x2, y2, h1x, h1y, h2x, h2y }
            }
            HeftShape::Ellipse { cx, cy, rx, ry } => Shape::Ellipse { cx, cy, rx, ry },
            HeftShape::Circle { cx, cy, r } => Shape::Circle { cx, cy, r },
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftImage {
    pub id: String,
    /// Inhalts-Hash der Bilddaten (`heftBlob`, nicht `ImpalaCore::file`); `None` bei Altbildern, die
    /// die Daten noch im Bild tragen. Die Bytes liefert `heft_image_data`.
    pub blob_id: Option<String>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Erkannter Text eines Scans (von der Plattform geliefert).
    pub ocr: Option<String>,
    /// Seitenhintergrund (PDF-Seite, Arbeitsblatt): steht vorn in `images`, wird mitgezeichnet,
    /// ist aber kein Element – nicht antippen, greifen oder ändern. Neue Seite damit: `heft_add_background_page`.
    #[uniffi(default = false)]
    pub background: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftText {
    pub id: String,
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: Option<f64>,
    pub h: Option<f64>,
    pub color: Option<String>,
    pub size: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftPageData {
    pub id: String,
    /// `lined`, `grid`, `dots` oder `blank`.
    pub paper: String,
    pub width: f64,
    pub height: f64,
    pub strokes: Vec<HeftStroke>,
    pub images: Vec<HeftImage>,
    pub texts: Vec<HeftText>,
    /// Erkannter Handschrift-Text.
    pub ocr_text: String,
    /// Wer den Text erkannt hat (`pwa`, `android`, `apple`; leer: ältere Texte).
    pub ocr_src: String,
    /// Fingerabdruck der Seite beim Erkennen.
    pub ocr_key: String,
    /// Aktueller Fingerabdruck der Seite (`impala_heft::ocr::content_key`).
    pub content_key: String,
}

pub(crate) fn paper_name(p: &Paper) -> String {
    serde_json::to_value(p).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_else(|| "lined".into())
}

pub(crate) fn stroke_data(s: &Stroke) -> HeftStroke {
    let points = match s.shape.as_ref().and_then(impala_heft::geometry::shape_outline) {
        Some(outline) => outline.iter().flat_map(|[x, y]| [*x as f32, *y as f32, 1.0]).collect(),
        None => s
            .pts
            .iter()
            .flat_map(|p| [p.x as f32, p.y as f32, p.p.filter(|p| !p.is_nan()).unwrap_or(0.5) as f32])
            .collect(),
    };
    HeftStroke {
        id: s.id.clone(),
        tool: s.tool.as_ref().map_or("pen", Tool::as_str).to_owned(),
        color: s.color.clone().unwrap_or_else(|| "#1f2937".into()),
        size: s.size.filter(|s| *s > 0.0).unwrap_or(3.0),
        points,
        shape: s.shape.as_ref().and_then(HeftShape::from_core),
    }
}

pub(crate) fn image_data(i: &Image) -> HeftImage {
    HeftImage {
        id: i.id.clone(),
        blob_id: i.r#ref.clone().filter(|r| !r.is_empty()),
        x: i.x.unwrap_or(0.0),
        y: i.y.unwrap_or(0.0),
        w: i.w.unwrap_or(0.0),
        h: i.h.unwrap_or(0.0),
        ocr: i.ocr.clone().filter(|o| !o.is_empty()),
        background: false,
    }
}

pub(crate) fn page_data(pg: &HeftPage) -> HeftPageData {
    HeftPageData {
        id: pg.id.clone(),
        paper: paper_name(&pg.paper),
        width: PAGE_W,
        height: pg.page_height(),
        strokes: pg.strokes.iter().map(stroke_data).collect(),
        images: pg
            .background
            .iter()
            .map(|b| HeftImage { background: true, ..image_data(b) })
            .chain(pg.images.iter().map(image_data))
            .collect(),
        texts: pg
            .texts
            .iter()
            .map(|t| HeftText {
                id: t.id.clone(),
                text: t.text.clone().unwrap_or_default(),
                x: t.x.unwrap_or(0.0),
                y: t.y.unwrap_or(0.0),
                w: t.w,
                h: t.h,
                color: t.color.clone(),
                size: t.size,
            })
            .collect(),
        ocr_text: pg.ocr_text.clone(),
        ocr_src: pg.ocr_src.clone(),
        ocr_key: pg.ocr_key.clone(),
        content_key: impala_heft::ocr::content_key(pg),
    }
}

impl Inner {
    pub(crate) fn heft(&self, page_id: &str) -> Result<&HeftDoc, CoreError> {
        self.model.state().hefte.get(page_id).ok_or_else(|| invalid(format!("Kein Heft {page_id}")))
    }

    pub(crate) fn heft_page(&self, page_id: &str, heft_page_id: &str) -> Result<&HeftPage, CoreError> {
        self.heft(page_id)?
            .pages
            .iter()
            .find(|p| p.id == heft_page_id)
            .ok_or_else(|| invalid(format!("Keine Heftseite {heft_page_id}")))
    }

    pub(crate) fn heft_ops(&mut self, page_id: &str, ops: Vec<HeftOp>) -> Result<(), CoreError> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = self.clock.now();
        let probe = crate::changes::probe_event("heftOps", &now, &id, &json!({ "pageId": page_id }));
        let seq = self.model.dispatch_heft_ops(&mut self.storage, page_id, ops, &id, &now)?;
        self.note_as(&probe, false, false);
        if let Some((_, tx)) = &self.sync_tx {
            let _ = tx.send(crate::sync::Cmd::Local(json!({
                "id": id,
                "t": now,
                "type": "heftOps",
                "seq": seq,
                "payload": { "pageId": page_id }
            })));
        }
        Ok(())
    }
}

/// Papiername der PWA (`lined`, `grid`, `dots`, `blank`); anderes lehnt der Kern ab.
pub(crate) fn parse_paper(name: &str) -> Result<Paper, CoreError> {
    match name {
        "lined" | "grid" | "dots" | "blank" => Ok(Paper::parse(Some(&Value::from(name)))),
        other => Err(invalid(format!("Unbekanntes Papier {other}"))),
    }
}

fn new_page_op(at: Option<u32>, paper: Option<String>) -> Result<(String, HeftOp), CoreError> {
    let id = uuid::Uuid::new_v4().to_string();
    let paper = Some(parse_paper(paper.as_deref().unwrap_or("lined"))?);
    Ok((id.clone(), HeftOp::PageAdd { at: at.map(f64::from), page: id, paper, height: None }))
}

#[cfg(test)]
mod tests;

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

#[uniffi::export]
impl ImpalaCore {
    /// Neues Heft mit einer linierten Seite; liefert die Seiten-ID (wie eine Notiz im Seitenbaum).
    pub fn create_heft(
        &self,
        title: String,
        parent_id: Option<String>,
        workspace_id: Option<String>,
    ) -> Result<String, CoreError> {
        let id = self.create_page_of_kind(title, String::new(), parent_id, workspace_id, Some("heft"))?;
        let (_, op) = new_page_op(Some(0), None)?;
        self.lock().heft_ops(&id, vec![op])?;
        Ok(id)
    }

    /// IDs der Heftseiten in Reihenfolge (leer, wenn `page_id` kein Heft ist).
    pub fn heft_page_ids(&self, page_id: String) -> Vec<String> {
        let inner = self.lock();
        inner.heft(&page_id).map(|d| d.pages.iter().map(|p| p.id.clone()).collect()).unwrap_or_default()
    }

    /// Höhe jeder Seite in derselben Reihenfolge wie `heft_page_ids` (Breite immer 1000, A4 = 1414):
    /// fürs Layout, ohne jede Seite einzeln zu lesen.
    pub fn heft_page_heights(&self, page_id: String) -> Vec<f64> {
        let inner = self.lock();
        inner.heft(&page_id).map(|d| d.pages.iter().map(HeftPage::page_height).collect()).unwrap_or_default()
    }

    /// Eine Heftseite zum Zeichnen.
    pub fn heft_page(&self, page_id: String, heft_page_id: String) -> Result<HeftPageData, CoreError> {
        Ok(page_data(self.lock().heft_page(&page_id, &heft_page_id)?))
    }

    /// Neue Seite an Position `at` (`None`: hinten); liefert ihre ID.
    pub fn heft_add_page(&self, page_id: String, at: Option<u32>, paper: Option<String>) -> Result<String, CoreError> {
        let mut inner = self.lock();
        inner.heft(&page_id)?;
        let (id, op) = new_page_op(at, paper)?;
        inner.heft_ops(&page_id, vec![op])?;
        Ok(id)
    }

    /// Seite löschen; die letzte Seite bleibt (ein Heft ohne Seiten ließe sich nicht öffnen).
    pub fn heft_remove_page(&self, page_id: String, heft_page_id: String) -> Result<(), CoreError> {
        let mut inner = self.lock();
        inner.heft_page(&page_id, &heft_page_id)?;
        if !impala_heft::pages::can_delete_pages(inner.heft(&page_id)?.pages.len(), 1) {
            return Err(rule("last_heft_page", LAST_HEFT_PAGE));
        }
        inner.heft_ops(&page_id, vec![HeftOp::PageRemove { page: heft_page_id }])
    }

    /// Gesammelte Strich-Änderungen einer Heftseite als *ein* `heftOps`-Event (wie `scheduleSave` in
    /// heft.js der PWA: 350 ms Ruhe, dann ein Event statt eines je Strich). Erst `remove`, dann `add`;
    /// neue Striche bringen ihre ID mit (die App vergibt sie, damit der Stift nicht auf den Kern wartet).
    /// Liefert die Umkehr fürs Rückgängig (leer, wenn nichts zu tun war).
    pub fn heft_commit_strokes(
        &self,
        page_id: String,
        heft_page_id: String,
        add: Vec<HeftStroke>,
        remove: Vec<String>,
    ) -> Result<HeftEdit, CoreError> {
        let ids: Vec<String> = add.iter().map(|s| s.id.clone()).collect();
        let mut ops = Vec::with_capacity(add.len() + 1);
        if !remove.is_empty() {
            ops.push(HeftOp::Remove { page: heft_page_id.clone(), kind: ItemKind::Stroke, ids: remove });
        }
        for s in &add {
            ops.push(HeftOp::Add { page: heft_page_id.clone(), item: Item::Stroke(build_stroke(None, s)?) });
        }
        let mut inner = self.lock();
        inner.heft_page(&page_id, &heft_page_id)?;
        inner.heft_edit(&page_id, ops, ids)
    }

    /// Striche unter dem Radierer (Kreis um `x`/`y`), oberster zuerst.
    pub fn heft_strokes_at(
        &self,
        page_id: String,
        heft_page_id: String,
        x: f64,
        y: f64,
        radius: f64,
    ) -> Result<Vec<String>, CoreError> {
        let inner = self.lock();
        let pg = inner.heft_page(&page_id, &heft_page_id)?;
        Ok(pg.strokes.iter().rev().filter(|s| s.hit_at(x, y, radius)).map(|s| s.id.clone()).collect())
    }
}

#[cfg(test)]
impl ImpalaCore {
    /// Testhilfe: fertigen Strich speichern (`points`: `[x, y, druck, …]`); liefert seine ID.
    pub(crate) fn heft_add_stroke(
        &self,
        page_id: String,
        heft_page_id: String,
        tool: String,
        color: String,
        size: f64,
        points: Vec<f32>,
    ) -> Result<String, CoreError> {
        let data = HeftStroke { id: uuid::Uuid::new_v4().to_string(), tool, color, size, points, shape: None };
        let stroke = build_stroke(None, &data)?;
        let mut inner = self.lock();
        inner.heft_page(&page_id, &heft_page_id)?;
        inner.heft_ops(&page_id, vec![HeftOp::Add { page: heft_page_id, item: Item::Stroke(stroke) }])?;
        Ok(data.id)
    }

    /// Testhilfe: Striche entfernen.
    pub(crate) fn heft_remove_strokes(
        &self,
        page_id: String,
        heft_page_id: String,
        ids: Vec<String>,
    ) -> Result<(), CoreError> {
        if ids.is_empty() {
            return Ok(());
        }
        let mut inner = self.lock();
        inner.heft_page(&page_id, &heft_page_id)?;
        inner.heft_ops(&page_id, vec![HeftOp::Remove { page: heft_page_id, kind: ItemKind::Stroke, ids }])
    }
}

#[cfg(test)]
mod tests {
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
}

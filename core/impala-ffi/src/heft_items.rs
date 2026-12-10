//! Hefte bearbeiten: Striche, Formen, Bilder, Textfelder und Seiten. Jede Methode schreibt EIN
//! `heftOps`-Event (eine Geste = ein Event) und liefert ein [`HeftEdit`] mit den neuen IDs und
//! der Umkehr, die die App auf ihren Undo-Stapel legt (siehe `impala_heft::undo`).
//!
//! Bilder sind keine `ImpalaCore::file`-Blobs: Die PWA legt den Inhalt als dataURL in einem
//! `heftBlob`-Event ab (`{ hash, data }`, `hash = blob_id(dataURL)`); das Bild-Element trägt nur
//! den Hash als `ref`. Hier genauso, damit beide Seiten dieselben Hefte sehen.

use impala_heft::{BBox, HeftOp, Point, fit_stroke_shape};
use serde_json::Value;

use crate::heft::{HeftImage, HeftShape, HeftStroke, HeftText};
use crate::heft_build::*;
use crate::{CoreError, ImpalaCore, Inner, invalid};

/// Ergebnis einer Lasso-Auswahl (Striche, Bilder und Textfelder einer Seite samt Rahmen).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftLassoSelection {
    pub stroke_ids: Vec<String>,
    pub image_ids: Vec<String>,
    pub text_ids: Vec<String>,
    pub bounds: Option<HeftRect>,
}

/// Eine einzelne Änderung an einem Heft. Mehrere davon gehen als ein Event hinein
/// ([`ImpalaCore::heft_apply`]). `page` ist immer die Heftseite, nicht das Heft.
///
/// `Set*` ersetzt die bekannten Felder des Elements durch die des Datensatzes; unbekannte Felder
/// (z. B. `opacity` eines Strichs) bleiben erhalten.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum HeftChange {
    AddStroke {
        page: String,
        stroke: HeftStroke,
    },
    SetStroke {
        page: String,
        stroke: HeftStroke,
    },
    RemoveStrokes {
        page: String,
        ids: Vec<String>,
    },
    AddImage {
        page: String,
        image: HeftImage,
    },
    SetImage {
        page: String,
        image: HeftImage,
    },
    RemoveImages {
        page: String,
        ids: Vec<String>,
    },
    AddText {
        page: String,
        text: HeftText,
    },
    SetText {
        page: String,
        text: HeftText,
    },
    RemoveTexts {
        page: String,
        ids: Vec<String>,
    },
    /// Neue Seite `page` an Position `at` (`None`: hinten).
    AddPage {
        at: Option<u32>,
        page: String,
        paper: Option<String>,
    },
    RemovePage {
        page: String,
    },
    /// Neue Reihenfolge aller Seiten-IDs.
    SetPageOrder {
        order: Vec<String>,
    },
    /// `lined`, `grid`, `dots` oder `blank`.
    SetPaper {
        page: String,
        paper: String,
    },
    /// Erkannter Handschrift-Text der Seite (die Erkennung selbst macht die Plattform).
    SetPageText {
        page: String,
        text: String,
    },
}

/// Ergebnis einer Änderung.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftEdit {
    /// IDs der neu angelegten Elemente bzw. Seiten (in Eingabereihenfolge).
    pub ids: Vec<String>,
    /// Umkehr als JSON-Operationen für [`ImpalaCore::heft_apply_ops`]; `[]`, wenn nichts zu tun war.
    /// Deren Ergebnis ist wiederum die Umkehr (Wiederholen).
    pub undo: String,
}

/// Eine Heftseite, die auf dieser Plattform (`src`) noch erkannt oder aufgewertet werden sollte.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftOcrJob {
    pub page_id: String,
    pub heft_page_id: String,
    pub content_key: String,
    /// Bild-ID des Seitenhintergrunds, dessen Text noch fehlt: mitlesen (`heft_image_data`) und als
    /// `background_text` an `heft_record_ocr` geben. `None`: nur die Handschrift.
    pub background_id: Option<String>,
}

/// Rechteck in Seitenkoordinaten.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftRect {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl From<BBox> for HeftRect {
    fn from(b: BBox) -> Self {
        HeftRect { min_x: b.min_x, min_y: b.min_y, max_x: b.max_x, max_y: b.max_y }
    }
}

/// Bilddaten eines Heft-Bilds.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftImageData {
    pub bytes: Vec<u8>,
    pub mime: String,
}

/// Erkennt in gehaltenen Stiftpunkten (`[x, y, druck, …]`) eine Form (Linie, Rechteck, Dreieck,
/// Pfeil, Ellipse). `None`: zu kurz oder keine Form. Ändert nichts; zum Speichern
/// `HeftChange::AddStroke` mit der Form oder [`ImpalaCore::heft_add_shape`].
#[uniffi::export]
pub fn heft_fit_shape(points: Vec<f32>) -> Option<HeftShape> {
    if !points.len().is_multiple_of(3) {
        return None;
    }
    let pts: Vec<Point> = points
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[x, y, p]| Point::new(f64::from(x), f64::from(y), f64::from(p)))
        .collect();
    fit_stroke_shape(&pts).as_ref().and_then(HeftShape::from_core)
}

/// Umriss einer Form als `[x, y, …]` zum Zeichnen der Vorschau.
#[uniffi::export]
pub fn heft_shape_outline(shape: HeftShape) -> Vec<f32> {
    impala_heft::geometry::shape_outline(&shape.to_core())
        .unwrap_or_default()
        .iter()
        .flat_map(|[x, y]| [*x as f32, *y as f32])
        .collect()
}

/// Neue ID für Striche, Bilder, Textfelder und Seiten (vorab, damit die App ihre Umkehr kennt).
#[uniffi::export]
pub fn heft_new_id() -> String {
    new_id()
}

#[uniffi::export]
impl ImpalaCore {
    /// Mehrere Änderungen als EIN Event (eine Geste). Liefert neue IDs und die Umkehr.
    pub fn heft_apply(&self, page_id: String, changes: Vec<HeftChange>) -> Result<HeftEdit, CoreError> {
        let ids = Inner::added_ids(&changes);
        let mut inner = self.lock();
        let ops = inner.change_ops(&page_id, changes)?;
        inner.heft_edit(&page_id, ops, ids)
    }

    /// Beim Öffnen eines Hefts: seitenfüllende Bilder älterer Importe (PDF-Seite, Scan) werden zum
    /// Seitenhintergrund. `true`, wenn sich etwas geändert hat.
    pub fn heft_adopt_backgrounds(&self, page_id: String) -> Result<bool, CoreError> {
        let mut inner = self.lock();
        let ops = impala_heft::background::adopt_background_ops(inner.heft(&page_id)?);
        if ops.is_empty() {
            return Ok(false);
        }
        inner.heft_ops(&page_id, ops)?;
        Ok(true)
    }

    /// Operationen im Wire-Format (`HeftEdit::undo`) anwenden: Rückgängig bzw. Wiederholen.
    /// Das Ergebnis enthält wieder die Umkehr.
    pub fn heft_apply_ops(&self, page_id: String, ops_json: String) -> Result<HeftEdit, CoreError> {
        let value: Value = serde_json::from_str(&ops_json).map_err(|e| invalid(format!("Operationen: {e}")))?;
        let ops = impala_heft::parse_ops(value);
        if ops.iter().any(|op| matches!(op, HeftOp::Other(_))) {
            return Err(invalid("Unbekannte Heft-Operation"));
        }
        self.lock().heft_edit(&page_id, ops, Vec::new())
    }

    // ---------- Striche und Formen ----------

    /// Striche ersetzen (`s=`), z. B. nach Umfärben oder Verschieben in der App.
    pub fn heft_set_strokes(
        &self,
        page_id: String,
        heft_page_id: String,
        strokes: Vec<HeftStroke>,
    ) -> Result<HeftEdit, CoreError> {
        let changes = strokes.into_iter().map(|stroke| HeftChange::SetStroke { page: heft_page_id.clone(), stroke });
        self.heft_apply(page_id, changes.collect())
    }

    /// Form als Strich speichern (Werkzeug `shape`, Punkte aus der Form abgeleitet).
    pub fn heft_add_shape(
        &self,
        page_id: String,
        heft_page_id: String,
        color: String,
        size: f64,
        shape: HeftShape,
    ) -> Result<HeftEdit, CoreError> {
        let stroke =
            HeftStroke { id: new_id(), tool: "shape".into(), color, size, points: Vec::new(), shape: Some(shape) };
        self.heft_apply(page_id, vec![HeftChange::AddStroke { page: heft_page_id, stroke }])
    }

    /// Striche um `dx`/`dy` verschieben (Lasso).
    pub fn heft_move_strokes(
        &self,
        page_id: String,
        heft_page_id: String,
        ids: Vec<String>,
        dx: f64,
        dy: f64,
    ) -> Result<HeftEdit, CoreError> {
        finite(&[dx, dy], "Verschiebung")?;
        self.lock().stroke_edit(&page_id, &heft_page_id, &ids, |s| s.translate(dx, dy))
    }

    /// Farbe und/oder Dicke der Striche ändern (`None`: unverändert).
    pub fn heft_style_strokes(
        &self,
        page_id: String,
        heft_page_id: String,
        ids: Vec<String>,
        color: Option<String>,
        size: Option<f64>,
    ) -> Result<HeftEdit, CoreError> {
        if size.is_some_and(|s| !s.is_finite() || s <= 0.0) {
            return Err(invalid("Dicke muss positiv sein"));
        }
        self.lock().stroke_edit(&page_id, &heft_page_id, &ids, |s| {
            if let Some(c) = &color {
                s.color = Some(c.clone());
            }
            if let Some(size) = size {
                s.size = Some(size);
                s.refresh_bounds();
            }
        })
    }

    // ---------- Textfelder ----------

    /// Neues Textfeld; die ID steht in `HeftEdit::ids`. `w` begrenzt die Zeilenbreite (`None`: frei).
    #[allow(clippy::too_many_arguments)]
    pub fn heft_add_text(
        &self,
        page_id: String,
        heft_page_id: String,
        text: String,
        x: f64,
        y: f64,
        w: Option<f64>,
        color: Option<String>,
        size: Option<f64>,
    ) -> Result<HeftEdit, CoreError> {
        let text = HeftText { id: new_id(), text, x, y, w, h: None, color, size };
        self.heft_apply(page_id, vec![HeftChange::AddText { page: heft_page_id, text }])
    }

    /// Textfeld ersetzen (Text, Position, Breite, Farbe, Schriftgröße).
    pub fn heft_set_text(&self, page_id: String, heft_page_id: String, text: HeftText) -> Result<HeftEdit, CoreError> {
        self.heft_apply(page_id, vec![HeftChange::SetText { page: heft_page_id, text }])
    }

    pub fn heft_remove_texts(
        &self,
        page_id: String,
        heft_page_id: String,
        ids: Vec<String>,
    ) -> Result<HeftEdit, CoreError> {
        self.heft_apply(page_id, vec![HeftChange::RemoveTexts { page: heft_page_id, ids }])
    }

    // ---------- Seiten ----------

    /// Seite `heft_page_id` an Position `to` schieben.
    pub fn heft_move_page(&self, page_id: String, heft_page_id: String, to: u32) -> Result<HeftEdit, CoreError> {
        let mut inner = self.lock();
        let mut order: Vec<String> = inner.heft(&page_id)?.pages.iter().map(|p| p.id.clone()).collect();
        let from = order
            .iter()
            .position(|p| *p == heft_page_id)
            .ok_or_else(|| invalid(format!("Keine Heftseite {heft_page_id}")))?;
        if from == to as usize {
            return inner.heft_edit(&page_id, Vec::new(), Vec::new());
        }
        if !impala_heft::pages::move_page(&mut order, from, to as usize) {
            return Err(invalid("Zielposition außerhalb des Hefts"));
        }
        let ops = inner.change_ops(&page_id, vec![HeftChange::SetPageOrder { order }])?;
        inner.heft_edit(&page_id, ops, Vec::new())
    }

    /// Papier wechseln: `lined`, `grid`, `dots` oder `blank`.
    pub fn heft_set_paper(&self, page_id: String, heft_page_id: String, paper: String) -> Result<HeftEdit, CoreError> {
        self.heft_apply(page_id, vec![HeftChange::SetPaper { page: heft_page_id, paper }])
    }

    /// Erkannten Handschrift-Text der Seite speichern (macht die Seite durchsuchbar).
    pub fn heft_set_page_text(
        &self,
        page_id: String,
        heft_page_id: String,
        text: String,
    ) -> Result<HeftEdit, CoreError> {
        self.heft_apply(page_id, vec![HeftChange::SetPageText { page: heft_page_id, text }])
    }

    /// Speichert das Ergebnis der Handschrift-Erkennung (`stroke_text`) der Plattform `src`
    /// (`pwa`, `android`, `apple`) unter Beachtung der Rangfolge und hängt den Text der Scan-Bilder
    /// an (`compose_page_text`). `expected_key`: Fingerabdruck beim Start der Erkennung (`None`:
    /// ungeprüft). Liefert `true`, wenn der Text geschrieben wurde.
    pub fn heft_record_ocr(
        &self,
        page_id: String,
        heft_page_id: String,
        stroke_text: String,
        background_text: Option<String>,
        src: String,
        expected_key: Option<String>,
    ) -> Result<bool, CoreError> {
        let mut inner = self.lock();
        let pg = inner.heft_page(&page_id, &heft_page_id)?;
        let ops =
            impala_heft::ocr::record_ops(pg, &stroke_text, background_text.as_deref(), &src, expected_key.as_deref());
        if ops.is_empty() {
            return Ok(false);
        }
        inner.heft_ops(&page_id, ops)?;
        Ok(true)
    }

    /// Alle Heftseiten (nicht im Papierkorb), die für die Plattform `src` (`pwa`, `android`,
    /// `apple`) noch erkannt oder aufgewertet werden sollten.
    pub fn heft_ocr_jobs(&self, src: String) -> Vec<HeftOcrJob> {
        let inner = self.lock();
        let state = inner.model.state();
        let mut out = Vec::new();
        for (page_id, doc) in state.hefte.iter() {
            if state.pages.get(page_id).is_some_and(|p| p.is_trashed()) {
                continue;
            }
            for pg in &doc.pages {
                let background = impala_heft::ocr::background_needs_text(pg);
                if background || impala_heft::ocr::needs_ocr(pg, &src) {
                    out.push(HeftOcrJob {
                        page_id: page_id.clone(),
                        heft_page_id: pg.id.clone(),
                        content_key: impala_heft::ocr::content_key(pg),
                        background_id: pg.background.as_ref().filter(|_| background).map(|b| b.id.clone()),
                    });
                }
            }
        }
        out
    }
}

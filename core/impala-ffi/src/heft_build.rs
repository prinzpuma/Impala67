//! Heft-Änderungen an der Grenze: UniFFI-Datensätze in die Eingaben von `impala_heft::edit`
//! übersetzen, Fehler in `CoreError`, Operationen schreiben samt Umkehr. Prüfen und Bauen tut der
//! Kern (`impala_heft::edit`); die Methoden stehen in `heft_items.rs`.

use impala_heft::HeftOp;
use impala_heft::edit::{self, Change, EditError, ImageInput, StrokeInput, TextInput};
use impala_heft::undo::inverse;

use crate::heft::{HeftImage, HeftStroke, HeftText};
use crate::heft_items::*;
use crate::view::StateReads;
use crate::{CoreError, Inner, LAST_HEFT_PAGE, invalid, rule};

/// Regelverstoß beim Heft → Fehler an der Grenze (Texte wie bisher).
pub(crate) fn edit_error(e: EditError) -> CoreError {
    match e {
        EditError::Invalid(message) => invalid(message),
        EditError::LastPage => rule("last_heft_page", LAST_HEFT_PAGE),
    }
}

impl HeftStroke {
    pub(crate) fn input(self) -> StrokeInput {
        let HeftStroke { id, tool, color, size, points, shape } = self;
        StrokeInput { id, tool, color, size, points, shape: shape.map(|s| s.to_core()) }
    }
}

impl HeftImage {
    pub(crate) fn input(self) -> ImageInput {
        let HeftImage { id, blob_id, x, y, w, h, ocr, background: _ } = self;
        ImageInput { id, blob_id, x, y, w, h, ocr }
    }
}

impl HeftText {
    pub(crate) fn input(self) -> TextInput {
        let HeftText { id, text, x, y, w, h, color, size } = self;
        TextInput { id, text, x, y, w, h, color, size }
    }
}

impl HeftChange {
    pub(crate) fn into_core(self) -> Change {
        match self {
            HeftChange::AddStroke { page, stroke } => Change::AddStroke { page, stroke: stroke.input() },
            HeftChange::SetStroke { page, stroke } => Change::SetStroke { page, stroke: stroke.input() },
            HeftChange::RemoveStrokes { page, ids } => Change::RemoveStrokes { page, ids },
            HeftChange::AddImage { page, image } => Change::AddImage { page, image: image.input() },
            HeftChange::SetImage { page, image } => Change::SetImage { page, image: image.input() },
            HeftChange::RemoveImages { page, ids } => Change::RemoveImages { page, ids },
            HeftChange::AddText { page, text } => Change::AddText { page, text: text.input() },
            HeftChange::SetText { page, text } => Change::SetText { page, text: text.input() },
            HeftChange::RemoveTexts { page, ids } => Change::RemoveTexts { page, ids },
            HeftChange::AddPage { at, page, paper } => Change::AddPage { at, page, paper },
            HeftChange::RemovePage { page } => Change::RemovePage { page },
            HeftChange::SetPageOrder { order } => Change::SetPageOrder { order },
            HeftChange::SetPaper { page, paper } => Change::SetPaper { page, paper },
            HeftChange::SetPageText { page, text } => Change::SetPageText { page, text },
        }
    }
}

impl From<HeftSelection> for edit::Selection {
    fn from(s: HeftSelection) -> Self {
        edit::Selection { strokes: s.strokes, images: s.images, texts: s.texts }
    }
}

impl From<edit::Selection> for HeftSelection {
    fn from(s: edit::Selection) -> Self {
        HeftSelection { strokes: s.strokes, images: s.images, texts: s.texts }
    }
}

pub(crate) fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

impl Inner {
    /// Änderungen am Heft `page_id` prüfen und in Operationen übersetzen.
    pub(crate) fn change_ops(&self, page_id: &str, changes: Vec<Change>) -> Result<Vec<HeftOp>, CoreError> {
        edit::change_ops(self.heft(page_id)?, changes).map_err(edit_error)
    }

    /// Ein Event schreiben, die Umkehr berechnen und sie im zentralen Undo-Stapel ablegen.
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
        let inv = inverse(doc, &ops);
        let undo = serde_json::to_string(&inv).map_err(|e| invalid(e.to_string()))?;
        self.heft_ops(page_id, ops)?;
        if !inv.is_empty() {
            self.heft_undo.entry(page_id.to_owned()).or_default().record_inverse(inv);
        }
        Ok(HeftEdit { ids, undo })
    }

    /// Mehrere bereits berechnete Umkehr-Schritte einzeln im Undo-Stapel ablegen (z. B. je Strich
    /// trotz gebündeltem `heftOps`-Event).
    pub(crate) fn heft_record_inverses(&mut self, page_id: &str, inverses: Vec<Vec<HeftOp>>) {
        let stack = self.heft_undo.entry(page_id.to_owned()).or_default();
        for inv in inverses {
            stack.record_inverse(inv);
        }
    }
}

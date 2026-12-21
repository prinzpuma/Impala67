//! Lasso-Auswahl im Heft: auswählen, verschieben, skalieren, drehen, duplizieren und löschen. Jede
//! Methode schreibt EIN `heftOps`-Event und liefert die Umkehr ([`HeftEdit`]); prüfen und bauen
//! tut `impala_heft::edit`.

use impala_heft::edit;
use impala_heft::lasso::LassoTransformOp;

use crate::heft_build::*;
use crate::heft_items::*;
use crate::view::StateReads;
use crate::{CoreError, ImpalaCore};

impl ImpalaCore {
    fn transform_lasso(
        &self,
        page_id: &str,
        heft_page_id: &str,
        selection: HeftSelection,
        op: LassoTransformOp,
    ) -> Result<HeftEdit, CoreError> {
        let mut inner = self.lock();
        let pg = inner.heft_page(page_id, heft_page_id)?;
        let ops = edit::transform(pg, &selection.into(), op).map_err(edit_error)?;
        inner.heft_edit(page_id, ops, Vec::new())
    }
}

#[uniffi::export]
impl ImpalaCore {
    /// Striche, Bilder und Textfelder, die das Lasso (`polygon`: `[x, y, …]`) umschließt.
    pub fn heft_select_lasso(
        &self,
        page_id: String,
        heft_page_id: String,
        polygon: Vec<f32>,
    ) -> Result<HeftLassoSelection, CoreError> {
        let poly: Vec<[f64; 2]> =
            polygon.as_chunks::<2>().0.iter().map(|&[x, y]| [f64::from(x), f64::from(y)]).collect();
        let inner = self.read();
        let (selection, bounds) = edit::select(inner.heft_page(&page_id, &heft_page_id)?, &poly);
        Ok(HeftLassoSelection { selection: selection.into(), bounds: bounds.map(HeftRect::from) })
    }

    /// Gemeinsame Grenzen einer gemischten Lasso-Auswahl (Striche + Bilder + Textfelder).
    pub fn heft_lasso_bounds(
        &self,
        page_id: String,
        heft_page_id: String,
        selection: HeftSelection,
    ) -> Result<Option<HeftRect>, CoreError> {
        let inner = self.read();
        let pg = inner.heft_page(&page_id, &heft_page_id)?;
        Ok(edit::bounds(pg, &selection.into()).map(HeftRect::from))
    }

    /// Gemischte Lasso-Auswahl in einem Undo-Schritt verschieben.
    pub fn heft_move_lasso(
        &self,
        page_id: String,
        heft_page_id: String,
        selection: HeftSelection,
        dx: f64,
        dy: f64,
    ) -> Result<HeftEdit, CoreError> {
        self.transform_lasso(&page_id, &heft_page_id, selection, LassoTransformOp::Move { dx, dy })
    }

    /// Gemischte Lasso-Auswahl in einem Undo-Schritt skalieren.
    pub fn heft_scale_lasso(
        &self,
        page_id: String,
        heft_page_id: String,
        selection: HeftSelection,
        ax: f64,
        ay: f64,
        factor: f64,
    ) -> Result<HeftEdit, CoreError> {
        self.transform_lasso(&page_id, &heft_page_id, selection, LassoTransformOp::Scale { ax, ay, factor })
    }

    /// Gemischte Lasso-Auswahl in einem Undo-Schritt um `(cx, cy)` drehen (`angle` in Radiant).
    pub fn heft_rotate_lasso(
        &self,
        page_id: String,
        heft_page_id: String,
        selection: HeftSelection,
        cx: f64,
        cy: f64,
        angle: f64,
    ) -> Result<HeftEdit, CoreError> {
        self.transform_lasso(&page_id, &heft_page_id, selection, LassoTransformOp::Rotate { cx, cy, angle })
    }

    /// Gemischte Lasso-Auswahl 28 Einheiten versetzt duplizieren; liefert die neue Auswahl + Grenzen.
    pub fn heft_duplicate_lasso(
        &self,
        page_id: String,
        heft_page_id: String,
        selection: HeftSelection,
    ) -> Result<HeftLassoSelection, CoreError> {
        let mut inner = self.lock();
        let pg = inner.heft_page(&page_id, &heft_page_id)?;
        let (ops, copy, bounds) = edit::duplicate(pg, &selection.into(), &mut new_id);
        inner.heft_edit(&page_id, ops, Vec::new())?;
        Ok(HeftLassoSelection { selection: copy.into(), bounds: bounds.map(HeftRect::from) })
    }

    /// Gemischte Lasso-Auswahl in einem Undo-Schritt löschen.
    pub fn heft_delete_lasso(
        &self,
        page_id: String,
        heft_page_id: String,
        selection: HeftSelection,
    ) -> Result<HeftEdit, CoreError> {
        let mut inner = self.lock();
        inner.heft_page(&page_id, &heft_page_id)?;
        inner.heft_edit(&page_id, edit::delete(&heft_page_id, selection.into()), Vec::new())
    }

    /// Gemischte Lasso-Auswahl (Striche, Bilder, Textfelder) in die Kern-Zwischenablage kopieren.
    pub fn heft_copy_lasso(
        &self,
        page_id: String,
        heft_page_id: String,
        selection: HeftSelection,
    ) -> Result<bool, CoreError> {
        let mut inner = self.lock();
        let pg = inner.heft_page(&page_id, &heft_page_id)?;
        let Some(clip) = edit::copy_selection(pg, &selection.into()) else {
            return Ok(false);
        };
        inner.heft_clipboard = Some(clip);
        Ok(true)
    }

    /// Gemischte Lasso-Auswahl zuerst vollständig kopieren und dann in einem Undo-Schritt löschen.
    pub fn heft_cut_lasso(
        &self,
        page_id: String,
        heft_page_id: String,
        selection: HeftSelection,
    ) -> Result<bool, CoreError> {
        let mut inner = self.lock();
        let sel: edit::Selection = selection.into();
        let pg = inner.heft_page(&page_id, &heft_page_id)?;
        let Some(clip) = edit::copy_selection(pg, &sel) else {
            return Ok(false);
        };
        inner.heft_edit(&page_id, edit::delete(&heft_page_id, sel), Vec::new())?;
        inner.heft_clipboard = Some(clip);
        Ok(true)
    }

    /// Inhalt der Zwischenablage auf eine Zielseite einfügen (ein Undo-Schritt).
    pub fn heft_paste_lasso(
        &self,
        page_id: String,
        heft_page_id: String,
        cx: Option<f64>,
        cy: Option<f64>,
    ) -> Result<Option<HeftLassoSelection>, CoreError> {
        let mut inner = self.lock();
        let Some(clip) = inner.heft_clipboard.clone() else {
            return Ok(None);
        };
        let page_h = inner.heft_page(&page_id, &heft_page_id)?.page_height();
        let center = cx.zip(cy).map(|(x, y)| [x, y]);
        let (ops, pasted, bounds) = edit::paste_clipboard(&heft_page_id, page_h, &clip, center, &mut new_id);
        if ops.is_empty() {
            return Ok(None);
        }
        inner.heft_edit(&page_id, ops, Vec::new())?;
        Ok(Some(HeftLassoSelection { selection: pasted.into(), bounds: bounds.map(HeftRect::from) }))
    }

    /// Liegt etwas in der gemeinsamen Heft-Zwischenablage?
    pub fn heft_has_clipboard(&self) -> bool {
        self.lock().heft_clipboard.is_some()
    }

    /// Farbe aller gewählten Striche und Textfelder ändern (IDs bleiben erhalten, ein Undo-Schritt).
    pub fn heft_recolor_lasso(
        &self,
        page_id: String,
        heft_page_id: String,
        selection: HeftSelection,
        color: String,
    ) -> Result<HeftEdit, CoreError> {
        let mut inner = self.lock();
        let pg = inner.heft_page(&page_id, &heft_page_id)?;
        let ops = edit::recolor_selection(pg, &selection.into(), &color).map_err(edit_error)?;
        inner.heft_edit(&page_id, ops, Vec::new())
    }
}

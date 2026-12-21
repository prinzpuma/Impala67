//! Exportierte Heft-Methoden: Seiten lesen, anlegen, verschieben, löschen.

use super::*;
use crate::view::StateReads;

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
        let op = edit::page_add_op(Some(0), new_id(), None).map_err(edit_error)?;
        self.lock().heft_ops(&id, vec![op])?;
        Ok(id)
    }

    /// IDs der Heftseiten in Reihenfolge (leer, wenn `page_id` kein Heft ist).
    pub fn heft_page_ids(&self, page_id: String) -> Vec<String> {
        let inner = self.read();
        inner.heft(&page_id).map(|d| d.pages.iter().map(|p| p.id.clone()).collect()).unwrap_or_default()
    }

    /// Höhe jeder Seite in derselben Reihenfolge wie `heft_page_ids` (Breite immer 1000, A4 = 1414):
    /// fürs Layout, ohne jede Seite einzeln zu lesen.
    pub fn heft_page_heights(&self, page_id: String) -> Vec<f64> {
        let inner = self.read();
        inner.heft(&page_id).map(|d| d.pages.iter().map(|p| p.page_height()).collect()).unwrap_or_default()
    }

    /// Eine Heftseite zum Zeichnen.
    pub fn heft_page(&self, page_id: String, heft_page_id: String) -> Result<HeftPageData, CoreError> {
        Ok(page_data(self.read().heft_page(&page_id, &heft_page_id)?))
    }

    /// Neue Seite an Position `at` (`None`: hinten); liefert ihre ID.
    pub fn heft_add_page(&self, page_id: String, at: Option<u32>, paper: Option<String>) -> Result<String, CoreError> {
        let mut inner = self.lock();
        inner.heft(&page_id)?;
        let id = new_id();
        let op = edit::page_add_op(at, id.clone(), paper.as_deref()).map_err(edit_error)?;
        inner.heft_edit(&page_id, vec![op], vec![id.clone()])?;
        Ok(id)
    }

    /// Seite löschen; die letzte Seite bleibt (ein Heft ohne Seiten ließe sich nicht öffnen).
    pub fn heft_remove_page(&self, page_id: String, heft_page_id: String) -> Result<(), CoreError> {
        let mut inner = self.lock();
        let ops = edit::remove_page_ops(inner.heft(&page_id)?, &heft_page_id).map_err(edit_error)?;
        inner.heft_edit(&page_id, ops, Vec::new())?;
        Ok(())
    }

    /// Gesammelte Strich-Änderungen einer Heftseite als *ein* `heftOps`-Event (wie `scheduleSave` in
    /// heft.js der PWA: 350 ms Ruhe, dann ein Event statt eines je Strich). Erst `remove`, dann `add`;
    /// neue Striche bringen ihre ID mit (die App vergibt sie, damit der Stift nicht auf den Kern wartet).
    /// Im Undo-Stapel wird jeder hinzugefügte Strich als eigener Schritt abgelegt (Entfernen = 1 Schritt),
    /// sodass Rückgängig trotz Batching strichweise arbeitet.
    pub fn heft_commit_strokes(
        &self,
        page_id: String,
        heft_page_id: String,
        add: Vec<HeftStroke>,
        remove: Vec<String>,
    ) -> Result<HeftEdit, CoreError> {
        let ids: Vec<String> = add.iter().map(|s| s.id.clone()).collect();
        let mut changes = vec![Change::RemoveStrokes { page: heft_page_id.clone(), ids: remove }];
        changes.extend(add.into_iter().map(|s| Change::AddStroke { page: heft_page_id.clone(), stroke: s.input() }));
        let mut inner = self.lock();
        let ops = inner.change_ops(&page_id, changes)?;
        let doc = inner.heft(&page_id)?;
        if ops.is_empty() {
            return Ok(HeftEdit { ids, undo: "[]".into() });
        }
        let full_inv = impala_heft::undo::inverse(doc, &ops);
        let undo = serde_json::to_string(&full_inv).map_err(|e| crate::invalid(e.to_string()))?;
        let has_remove = ops.iter().any(|op| matches!(op, HeftOp::Remove { .. }));
        // Nur bei reinem Strich-Batching (kein Remove) jeden *neuen* Strich als eigenen Undo-Schritt
        // ablegen; bei Radier-/Lasso-Kombis (Remove + Add) bleibt alles ein atomarer Schritt.
        let per_step = if has_remove {
            vec![full_inv]
        } else {
            let pg = doc.page(&heft_page_id);
            ops.iter()
                .filter_map(|op| match op {
                    HeftOp::Add { page, item }
                        if !item.id().is_empty()
                            && !pg.is_some_and(|p| p.strokes.iter().any(|s| s.id == item.id())) =>
                    {
                        Some(vec![HeftOp::Remove {
                            page: page.clone(),
                            kind: item.kind(),
                            ids: vec![item.id().to_owned()],
                        }])
                    }
                    _ => None,
                })
                .collect()
        };
        inner.heft_ops(&page_id, ops)?;
        inner.heft_record_inverses(&page_id, per_step);
        Ok(HeftEdit { ids, undo })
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
        let inner = self.read();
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
        let stroke = edit::build_stroke(None, &data.clone().input()).map_err(edit_error)?;
        let mut inner = self.lock();
        inner.heft_page(&page_id, &heft_page_id)?;
        inner.heft_ops(&page_id, vec![HeftOp::Add { page: heft_page_id, item: impala_heft::Item::Stroke(stroke) }])?;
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
        inner.heft_ops(&page_id, vec![HeftOp::Remove { page: heft_page_id, kind: impala_heft::ItemKind::Stroke, ids }])
    }
}

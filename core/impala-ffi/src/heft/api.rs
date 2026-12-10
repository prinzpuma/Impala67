//! Exportierte Heft-Methoden: Seiten lesen, anlegen, verschieben, löschen.

use super::*;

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

//! Verlauf eines Hefts (heft-storage.js `encodeDoc`, heft.js `restoreDoc`): Die App sichert Stände
//! lokal (bewusst nicht synchronisiert) und spielt einen davon als gewöhnliches `heftOps`-Event mit
//! dem Unterschied zum aktuellen Stand zurück – das synchronisiert von allein und ist umkehrbar.

use impala_heft::{HeftDoc, Shadow, diff_document};
use serde_json::{Value, json};

use crate::heft::{HeftPageData, page_data};
use crate::heft_items::HeftEdit;
use crate::view::StateReads;
use crate::{CoreError, ImpalaCore, invalid};

/// Stand des Rückgängig-/Wiederholen-Stapels eines Hefts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct HeftUndoState {
    pub can_undo: bool,
    pub can_redo: bool,
}

/// Ergebnis von [`ImpalaCore::heft_undo`] bzw. [`ImpalaCore::heft_redo`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HeftUndoResult {
    pub changed: bool,
    pub structural: bool,
    pub touched_pages: Vec<String>,
    pub can_undo: bool,
    pub can_redo: bool,
}

#[uniffi::export]
impl ImpalaCore {
    /// Einen Schritt im Heft rückgängig machen (ein atomares `heftOps`-Event).
    pub fn heft_undo(&self, page_id: String) -> Result<HeftUndoResult, CoreError> {
        self.heft_step_undo(&page_id, false)
    }

    /// Einen zurückgenommenen Schritt im Heft wiederholen (ein atomares `heftOps`-Event).
    pub fn heft_redo(&self, page_id: String) -> Result<HeftUndoResult, CoreError> {
        self.heft_step_undo(&page_id, true)
    }

    /// Aktueller Zustand von Rückgängig/Wiederholen für ein Heft.
    pub fn heft_undo_state(&self, page_id: String) -> HeftUndoState {
        let inner = self.lock();
        inner
            .heft_undo
            .get(&page_id)
            .map(|s| HeftUndoState { can_undo: s.can_undo(), can_redo: s.can_redo() })
            .unwrap_or(HeftUndoState { can_undo: false, can_redo: false })
    }

    /// Rückgängig-/Wiederholen-Stapel eines Hefts leeren (z. B. beim Schließen).
    pub fn heft_clear_undo(&self, page_id: String) {
        let mut inner = self.lock();
        inner.heft_undo.remove(&page_id);
    }

    /// Aktueller Stand eines Hefts als `{ v: 2, pages }` (wie `encodeDoc` der PWA).
    pub fn heft_snapshot(&self, page_id: String) -> Result<String, CoreError> {
        let inner = self.read();
        let doc = inner.heft(&page_id)?;
        serde_json::to_string(&json!({ "v": 2, "pages": doc.pages })).map_err(|e| invalid(e.to_string()))
    }

    /// Gesicherten Stand wiederherstellen: EIN Event mit dem Unterschied, dazu die Umkehr.
    pub fn heft_restore(&self, page_id: String, snapshot: String) -> Result<HeftEdit, CoreError> {
        let value: Value = serde_json::from_str(&snapshot).map_err(|e| invalid(format!("Stand: {e}")))?;
        let target = HeftDoc::from_value(value);
        if target.pages.is_empty() {
            return Err(invalid("Stand ohne Seiten"));
        }
        let mut inner = self.lock();
        let (ops, _) = diff_document(Some(&Shadow::of(inner.heft(&page_id)?)), &target);
        inner.heft_edit(&page_id, ops, Vec::new())
    }
}

impl ImpalaCore {
    fn heft_step_undo(&self, page_id: &str, is_redo: bool) -> Result<HeftUndoResult, CoreError> {
        let mut inner = self.lock();
        let doc = inner.heft(page_id)?.clone();
        let ops = inner.heft_undo.get(page_id).and_then(|s| s.peek(is_redo)).map(<[_]>::to_vec);
        let Some(ops) = ops else {
            let state = inner
                .heft_undo
                .get(page_id)
                .map(|s| (s.can_undo(), s.can_redo()))
                .unwrap_or((false, false));
            return Ok(HeftUndoResult {
                changed: false,
                structural: false,
                touched_pages: Vec::new(),
                can_undo: state.0,
                can_redo: state.1,
            });
        };
        let counter = impala_heft::undo::inverse(&doc, &ops);
        let step = impala_heft::undo::describe_step(ops);
        // Erst anwenden, dann den Stapel umschalten – bei einem Fehler geht kein Schritt verloren.
        inner.heft_ops(page_id, step.ops)?;
        if let Some(stack) = inner.heft_undo.get_mut(page_id) {
            stack.commit_step(is_redo, counter);
        }
        let state = inner
            .heft_undo
            .get(page_id)
            .map(|s| (s.can_undo(), s.can_redo()))
            .unwrap_or((false, false));
        Ok(HeftUndoResult {
            changed: true,
            structural: step.structural,
            touched_pages: step.touched_pages,
            can_undo: state.0,
            can_redo: state.1,
        })
    }
}

/// Erste Seite eines gesicherten Stands (Vorschaubild im Verlauf); `None` bei leerem oder kaputtem Stand.
#[uniffi::export]
pub fn heft_snapshot_first_page(snapshot: String) -> Option<HeftPageData> {
    let value: Value = serde_json::from_str(&snapshot).ok()?;
    HeftDoc::from_value(value).pages.first().map(|p| page_data(p))
}

#[cfg(test)]
mod tests {
    use crate::ImpalaCore;
    use crate::heft::HeftStroke;
    use crate::heft_items::HeftChange;

    #[test]
    fn stand_sichern_und_wiederherstellen() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let heft = core.create_heft("Test".into(), None, None).unwrap();
        let page = core.heft_page_ids(heft.clone())[0].clone();
        let stroke = HeftStroke {
            id: "a".into(),
            tool: "pen".into(),
            color: "#000".into(),
            size: 3.0,
            points: vec![10.0, 10.0, 0.5, 60.0, 30.0, 0.5],
            shape: None,
        };
        core.heft_apply(heft.clone(), vec![HeftChange::AddStroke { page: page.clone(), stroke }]).unwrap();
        let snap = core.heft_snapshot(heft.clone()).unwrap();
        assert_eq!(super::heft_snapshot_first_page(snap.clone()).unwrap().strokes.len(), 1);

        // Danach: Strich weg, zweite Seite dazu.
        core.heft_remove_strokes(heft.clone(), page.clone(), vec!["a".into()]).unwrap();
        core.heft_add_page(heft.clone(), None, None).unwrap();
        assert_eq!(core.heft_page_ids(heft.clone()).len(), 2);

        let edit = core.heft_restore(heft.clone(), snap).unwrap();
        assert_eq!(core.heft_page_ids(heft.clone()), std::slice::from_ref(&page));
        assert_eq!(core.heft_page(heft.clone(), page.clone()).unwrap().strokes.len(), 1);

        // Die Umkehr bringt den Stand vor dem Wiederherstellen zurück.
        core.heft_apply_ops(heft.clone(), edit.undo).unwrap();
        assert_eq!(core.heft_page_ids(heft.clone()).len(), 2);
        assert!(core.heft_page(heft.clone(), page).unwrap().strokes.is_empty());
    }

    #[test]
    fn zentraler_undo_stapel_strichweise_und_seitenweise() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let heft = core.create_heft("UndoTest".into(), None, None).unwrap();
        let p1 = core.heft_page_ids(heft.clone())[0].clone();
        assert!(!core.heft_undo_state(heft.clone()).can_undo);

        // Zwei Striche in EINEM Batch-Commit müssen als ZWEI Undo-Schritte gespeichert werden.
        let s1 = HeftStroke {
            id: "s1".into(),
            tool: "pen".into(),
            color: "#000".into(),
            size: 3.0,
            points: vec![10.0, 10.0, 0.5, 50.0, 50.0, 0.5],
            shape: None,
        };
        let s2 = HeftStroke { id: "s2".into(), ..s1.clone() };
        core.heft_commit_strokes(heft.clone(), p1.clone(), vec![s1, s2], Vec::new()).unwrap();
        assert_eq!(core.heft_page(heft.clone(), p1.clone()).unwrap().strokes.len(), 2);
        assert!(core.heft_undo_state(heft.clone()).can_undo);

        let u1 = core.heft_undo(heft.clone()).unwrap();
        assert!(u1.changed && !u1.structural && u1.can_undo && u1.can_redo);
        assert_eq!(u1.touched_pages, vec![p1.clone()]);
        assert_eq!(core.heft_page(heft.clone(), p1.clone()).unwrap().strokes.len(), 1);

        let u2 = core.heft_undo(heft.clone()).unwrap();
        assert!(u2.changed && !u2.can_undo && u2.can_redo);
        assert!(core.heft_page(heft.clone(), p1.clone()).unwrap().strokes.is_empty());

        let r1 = core.heft_redo(heft.clone()).unwrap();
        assert!(r1.changed && r1.can_undo && r1.can_redo);
        assert_eq!(core.heft_page(heft.clone(), p1.clone()).unwrap().strokes.len(), 1);

        // Duplizieren über Lasso zeichnet automatisch Undo auf.
        let sel = crate::heft_items::HeftSelection {
            strokes: vec!["s1".into()],
            images: Vec::new(),
            texts: Vec::new(),
        };
        core.heft_duplicate_lasso(heft.clone(), p1.clone(), sel).unwrap();
        assert_eq!(core.heft_page(heft.clone(), p1.clone()).unwrap().strokes.len(), 2);
        assert!(!core.heft_undo_state(heft.clone()).can_redo);
        core.heft_undo(heft.clone()).unwrap();
        assert_eq!(core.heft_page(heft.clone(), p1.clone()).unwrap().strokes.len(), 1);

        // Zwei Seiten hinzufügen und in einem atomaren Schritt löschen → 1 Undo holt beide zurück.
        let p2 = core.heft_add_page(heft.clone(), None, None).unwrap();
        let p3 = core.heft_add_page(heft.clone(), None, None).unwrap();
        assert_eq!(core.heft_page_ids(heft.clone()).len(), 3);
        core.heft_apply(
            heft.clone(),
            vec![HeftChange::RemovePage { page: p2 }, HeftChange::RemovePage { page: p3 }],
        )
        .unwrap();
        assert_eq!(core.heft_page_ids(heft.clone()).len(), 1);
        let up = core.heft_undo(heft.clone()).unwrap();
        assert!(up.changed && up.structural);
        assert_eq!(core.heft_page_ids(heft.clone()).len(), 3);
    }
}

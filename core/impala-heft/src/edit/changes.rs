//! Allgemeine Heft-Änderungen ([`Change`]) → `heftOps`, mit Seitenregeln.

use std::collections::HashSet;

use serde_json::Value;

use super::{EditError, ImageInput, StrokeInput, TextInput, build_image, build_stroke, build_text, invalid, page};
use crate::doc::{HeftDoc, Paper};
use crate::ops::{HeftOp, Item, ItemKind};

/// Eine Änderung an einem Heft; `page` ist die Heftseite.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    AddStroke {
        page: String,
        stroke: StrokeInput,
    },
    SetStroke {
        page: String,
        stroke: StrokeInput,
    },
    RemoveStrokes {
        page: String,
        ids: Vec<String>,
    },
    AddImage {
        page: String,
        image: ImageInput,
    },
    SetImage {
        page: String,
        image: ImageInput,
    },
    RemoveImages {
        page: String,
        ids: Vec<String>,
    },
    AddText {
        page: String,
        text: TextInput,
    },
    SetText {
        page: String,
        text: TextInput,
    },
    RemoveTexts {
        page: String,
        ids: Vec<String>,
    },
    /// Neue Seite an Stelle `at` (`None`: hinten); Papier ohne Angabe `lined`.
    AddPage {
        at: Option<u32>,
        page: String,
        paper: Option<String>,
    },
    RemovePage {
        page: String,
    },
    /// Neue Reihenfolge; genau die Seiten des Hefts.
    SetPageOrder {
        order: Vec<String>,
    },
    SetPaper {
        page: String,
        paper: String,
    },
    /// Erkannten bzw. eingegebenen Seitentext setzen (für die Suche).
    SetPageText {
        page: String,
        text: String,
    },
}

/// Papiername der PWA (`lined`, `grid`, `dots`, `blank`); anderes ist nicht erlaubt.
pub fn parse_paper(name: &str) -> Result<Paper, EditError> {
    match name {
        "lined" | "grid" | "dots" | "blank" => Ok(Paper::parse(Some(&Value::from(name)))),
        other => Err(invalid(format!("Unbekanntes Papier {other}"))),
    }
}

/// `Remove` für die IDs; keine IDs: keine Operation.
pub fn remove_op(page: String, kind: ItemKind, ids: Vec<String>) -> Option<HeftOp> {
    (!ids.is_empty()).then_some(HeftOp::Remove { page, kind, ids })
}

/// Neue Seite `id` an Stelle `at` (`None`: hinten), Papier ohne Angabe `lined`.
pub fn page_add_op(at: Option<u32>, id: String, paper: Option<&str>) -> Result<HeftOp, EditError> {
    if id.is_empty() {
        return Err(invalid("Seite ohne ID"));
    }
    let paper = Some(parse_paper(paper.unwrap_or("lined"))?);
    Ok(HeftOp::PageAdd { at: at.map(f64::from), page: id, paper, height: None })
}

/// Eine Änderung prüfen und in eine Operation übersetzen (`None`: nichts zu tun).
pub fn change_op(doc: &HeftDoc, change: Change) -> Result<Option<HeftOp>, EditError> {
    let add = |page: String, item: Item| Some(HeftOp::Add { page, item });
    let set = |page: String, item: Item| Some(HeftOp::Set { page, item });
    Ok(match change {
        Change::AddStroke { page: p, stroke } => {
            page(doc, &p)?;
            add(p, Item::Stroke(build_stroke(None, &stroke)?))
        }
        Change::SetStroke { page: p, stroke } => {
            let old = page(doc, &p)?.stroke(&stroke.id);
            set(p, Item::Stroke(build_stroke(old, &stroke)?))
        }
        Change::RemoveStrokes { page: p, ids } => {
            page(doc, &p)?;
            remove_op(p, ItemKind::Stroke, ids)
        }
        Change::AddImage { page: p, image } => {
            page(doc, &p)?;
            add(p, Item::Image(build_image(None, &image)?))
        }
        Change::SetImage { page: p, image } => {
            let old = page(doc, &p)?.images.iter().find(|i| i.id == image.id);
            set(p, Item::Image(build_image(old, &image)?))
        }
        Change::RemoveImages { page: p, ids } => {
            page(doc, &p)?;
            remove_op(p, ItemKind::Image, ids)
        }
        Change::AddText { page: p, text } => {
            page(doc, &p)?;
            add(p, Item::Text(build_text(None, &text)?))
        }
        Change::SetText { page: p, text } => {
            let old = page(doc, &p)?.texts.iter().find(|t| t.id == text.id);
            set(p, Item::Text(build_text(old, &text)?))
        }
        Change::RemoveTexts { page: p, ids } => {
            page(doc, &p)?;
            remove_op(p, ItemKind::Text, ids)
        }
        Change::AddPage { at, page: p, paper } => Some(page_add_op(at, p, paper.as_deref())?),
        Change::RemovePage { page: p } => {
            page(doc, &p)?;
            if !crate::pages::can_delete_pages(doc.pages.len(), 1) {
                return Err(EditError::LastPage);
            }
            Some(HeftOp::PageRemove { page: p })
        }
        Change::SetPageOrder { order } => {
            let known: HashSet<&str> = doc.pages.iter().map(|p| p.id.as_str()).collect();
            let given: HashSet<&str> = order.iter().map(String::as_str).collect();
            if known != given || order.len() != known.len() {
                return Err(invalid("Die Reihenfolge muss genau die Seiten des Hefts enthalten"));
            }
            Some(HeftOp::PageOrder { order })
        }
        Change::SetPaper { page: p, paper } => {
            page(doc, &p)?;
            Some(HeftOp::PagePaper { page: p, paper: parse_paper(&paper)? })
        }
        Change::SetPageText { page: p, text } => {
            let key = crate::ocr::content_key(page(doc, &p)?);
            Some(HeftOp::Ocr { page: p, text, src: String::new(), key })
        }
    })
}

/// Alle Änderungen prüfen und übersetzen. Zusammen darf keine Heftseite übrig bleiben ohne Seite:
/// Seiten, die im selben Schritt entstehen und wieder gehen, zählen nicht.
pub fn change_ops(doc: &HeftDoc, changes: Vec<Change>) -> Result<Vec<HeftOp>, EditError> {
    let mut ops = Vec::with_capacity(changes.len());
    let mut added: HashSet<String> = HashSet::new();
    let mut removed: HashSet<String> = HashSet::new();
    for change in changes {
        let Some(op) = change_op(doc, change)? else { continue };
        match &op {
            HeftOp::PageAdd { page, .. } => {
                removed.remove(page);
                added.insert(page.clone());
            }
            HeftOp::PageRemove { page } if !added.remove(page) => {
                removed.insert(page.clone());
            }
            _ => {}
        }
        ops.push(op);
    }
    if !removed.is_empty() && !crate::pages::can_delete_pages(doc.pages.len() + added.len(), removed.len()) {
        return Err(EditError::LastPage);
    }
    Ok(ops)
}

/// Seite `page` an Stelle `to` schieben; schon dort: nichts zu tun.
pub fn move_page_ops(doc: &HeftDoc, page_id: &str, to: u32) -> Result<Vec<HeftOp>, EditError> {
    let mut order: Vec<String> = doc.pages.iter().map(|p| p.id.clone()).collect();
    let from = order.iter().position(|p| p == page_id).ok_or_else(|| invalid(format!("Keine Heftseite {page_id}")))?;
    if from == to as usize {
        return Ok(Vec::new());
    }
    if !crate::pages::move_page(&mut order, from, to as usize) {
        return Err(invalid("Zielposition außerhalb des Hefts"));
    }
    change_ops(doc, vec![Change::SetPageOrder { order }])
}

/// Seite `page` allein löschen; die letzte Seite bleibt (ein Heft ohne Seiten ließe sich nicht öffnen).
pub fn remove_page_ops(doc: &HeftDoc, page_id: &str) -> Result<Vec<HeftOp>, EditError> {
    change_ops(doc, vec![Change::RemovePage { page: page_id.to_owned() }])
}

/// IDs der Elemente und Seiten, die die Änderungen neu anlegen (in Reihenfolge).
pub fn added_ids(changes: &[Change]) -> Vec<String> {
    changes
        .iter()
        .filter_map(|c| match c {
            Change::AddStroke { stroke, .. } => Some(stroke.id.clone()),
            Change::AddImage { image, .. } => Some(image.id.clone()),
            Change::AddText { text, .. } => Some(text.id.clone()),
            Change::AddPage { page, .. } => Some(page.clone()),
            _ => None,
        })
        .collect()
}

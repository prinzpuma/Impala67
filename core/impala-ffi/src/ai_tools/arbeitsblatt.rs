//! `create_worksheet`: Arbeitsblatt setzen (`impala_heft::worksheet`), Seiten über die Plattform
//! zeichnen und als feste Seitenhintergründe in ein neues oder bestehendes Heft legen
//! (wie `web/worksheet.js`).

use impala_heft::HeftOp;
use impala_heft::doc::HeftPage;
use impala_heft::edit::background_page_ops;
use impala_heft::worksheet::{WorksheetPage, render_worksheet};
use impala_heft::worksheet_page::{RENDER_H, RENDER_W, raster_page};
use impala_model::command::heft_blob;

use super::*;
use crate::view::StateReads;

type Out = Result<(Value, Option<Value>), String>;

fn text_at<'a>(a: &'a Value, key: &str) -> Option<&'a str> {
    a.get(key).and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty())
}

/// Leere Seite eines neuen Hefts: Das Arbeitsblatt ersetzt sie.
fn is_blank(p: &HeftPage) -> bool {
    p.background.is_none() && p.strokes.is_empty() && p.texts.is_empty() && p.images.is_empty()
}

impl Env<'_> {
    /// Bestehendes Heft (ID oder exakter Titel) → (ID, Titel).
    fn find_heft(&self, key: &str) -> Result<(String, String), String> {
        let inner = guard(self.core);
        let pages = &inner.state().pages;
        if let Some(p) = pages.get(key).filter(|p| !p.is_trashed()) {
            return if p.is_heft() {
                Ok((key.to_owned(), p.title().to_owned()))
            } else {
                Err(format!("„{}“ ist kein Heft.", p.title()))
            };
        }
        let low = key.to_lowercase();
        let mut hits =
            pages.values().filter(|p| !p.is_trashed() && p.is_heft() && p.title().trim().to_lowercase() == low);
        match (hits.next(), hits.next()) {
            (Some(p), None) => Ok((p.id().to_owned(), p.title().to_owned())),
            (None, _) => Err(format!("Heft „{key}“ nicht gefunden.")),
            _ => Err(format!("Mehrere Hefte heißen „{key}“ — bitte eindeutige ID angeben.")),
        }
    }

    /// Neues Heft über dasselbe Werkzeug wie jede andere neue Seite: gleiche Prüfungen (Ordner, Duplikate).
    fn create_heft(&self, title: &str, parent: Option<&str>, dry_run: bool) -> Out {
        let mut page = json!({ "title": title, "heft": true });
        if let Some(p) = parent {
            page["parent"] = Value::from(p);
        }
        let args = json!({ "pages": [page], "dry_run": dry_run });
        let (out, undo) = impala_tools::run_flat(&mut guard(self.core).session, &self.ctx(), "create_pages", &args)
            .ok_or("Heft konnte nicht angelegt werden.")?;
        match out.get("error").and_then(Value::as_str) {
            Some(e) => Err(e.to_owned()),
            None => Ok((out, undo)),
        }
    }

    /// Eine Seite zeichnen lassen → Data-URL.
    fn draw(&self, page: &WorksheetPage) -> Result<String, String> {
        if self.http.as_ref().is_some_and(|h| h.cancel.is_cancelled()) {
            return Err("Abgebrochen.".into());
        }
        self.platform
            .and_then(|p| p.run_page(raster_page(&page.svg)))
            .filter(|data| data.starts_with("data:image/"))
            .ok_or_else(|| "Die Seiten des Arbeitsblatts konnten nicht gezeichnet werden.".into())
    }

    pub(super) fn create_worksheet(&self, a: &Value) -> Out {
        let sheet = render_worksheet(a)?;
        let (parent, target) = (text_at(a, "parent"), text_at(a, "heft"));
        let found = target.map(|t| self.find_heft(t)).transpose()?;
        if a.get("dry_run") == Some(&Value::Bool(true)) {
            if found.is_none() {
                self.create_heft(&sheet.title, parent, true)?;
            }
            let out = json!({
                "ok": true, "dryRun": true, "title": sheet.title, "subject": sheet.subject,
                "totalPoints": sheet.total_points, "pageCount": sheet.pages.len(),
            });
            return Ok((out, None));
        }
        // Erst zeichnen, dann anlegen: Scheitert ein Bild, bleibt kein halbes Heft zurück.
        let images = sheet.pages.iter().map(|p| self.draw(p)).collect::<Result<Vec<_>, _>>()?;

        let is_new = found.is_none();
        let (id, title, mut undo) = match found {
            Some((id, title)) => (id, title, json!({})),
            None => {
                let (out, undo) = self.create_heft(&sheet.title, parent, false)?;
                let id = out["results"][0]["id"].as_str().ok_or("Heft konnte nicht angelegt werden.")?.to_owned();
                (id, sheet.title.clone(), undo.unwrap_or_else(|| json!({})))
            }
        };

        let mut inner = guard(self.core);
        // Ein noch nie geöffnetes Heft hat kein Dokument; es entsteht mit der ersten Operation.
        let exists = inner.heft(&id).is_ok();
        let doc = inner.heft(&id).cloned().unwrap_or_default();
        let before = serde_json::to_value(&doc).map_err(|e| e.to_string())?;
        let count = doc.pages.len();
        let starter = doc.pages.first().filter(|p| count == 1 && is_blank(p)).map(|p| p.id.clone());
        let mut ops: Vec<HeftOp> = Vec::new();
        for (i, (page, data)) in sheet.pages.iter().zip(&images).enumerate() {
            let hash = impala_heft::doc::blob_id(data);
            let blob = heft_blob(&inner.model, &hash, data);
            inner.run_events(blob).map_err(|e| e.to_string())?;
            let size = (f64::from(RENDER_W), f64::from(RENDER_H));
            let at = Some((count + i) as u32);
            ops.extend(background_page_ops(at, &new_id(), new_id(), hash, size, Some(page.ocr_text.clone())));
        }
        let replaced = usize::from(starter.is_some());
        ops.extend(starter.map(|page| HeftOp::PageRemove { page }));
        if exists { inner.heft_edit(&id, ops, Vec::new()).map(drop) } else { inner.heft_ops(&id, ops) }
            .map_err(|e| e.to_string())?;
        inner.session.note_tools();

        // Mit dem Heftinhalt im Änderungs-Satz verweigert „Rückgängig“, sobald auf dem Blatt geschrieben wurde.
        let after = inner.heft(&id).map(serde_json::to_value).map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let before = if is_new { Value::Null } else { before };
        undo["heftDocs"] = json!([{ "id": id, "before": before, "after": after }]);

        let out = json!({
            "ok": true, "id": id, "title": title, "heft": true,
            "pagesAdded": sheet.pages.len(), "pageCount": count + sheet.pages.len() - replaced,
            "totalPoints": sheet.total_points, "open_page": title,
        });
        Ok((out, Some(undo)))
    }
}

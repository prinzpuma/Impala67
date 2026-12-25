//! Speichern aus einem offenen Editor: Der schreibt immer den ganzen Seitentext und kennt fremde
//! Änderungen, die seit seinem Ausgangsstand ankamen, womöglich noch nicht.

use serde_json::json;

use super::{Command, Out, PageCommand, Rule};
use crate::js;
use crate::merge::{Merge3, merge3};
use crate::types::State;

/// Titel und/oder Text aus dem Editor (`None` = unverändert).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageSave {
    pub id: String,
    pub title: Option<String>,
    pub content: Option<String>,
    /// Stand, von dem der Editor ausging: zuletzt geladen, übernommen oder selbst gespeichert.
    pub base: String,
    /// ID der Konfliktkopie, falls eine nötig wird.
    pub copy_id: String,
}

impl PageSave {
    /// Events in Schreibreihenfolge. Fremde Änderungen seit `base` werden zusammengeführt; bei
    /// Überlappung gilt der Text des Editors, der fremde Stand bleibt als Konfliktkopie erhalten.
    pub fn events(&self, state: &State) -> Result<Vec<Out>, Rule> {
        let page = state.pages.get(&self.id).ok_or_else(|| Rule::not_found("page", &self.id))?;
        let stored = page.content();
        let mut out = Vec::new();
        let mut content = self.content.clone();
        if let Some(mine) = &mut content {
            match merge3(&self.base, mine, stored) {
                Merge3::Merged { text, .. } => *mine = text,
                // Ein geleerter fremder Stand ist keine Kopie wert.
                Merge3::Conflict if js::trim(stored).is_empty() => {}
                Merge3::Conflict => out.push((
                    "pageCreate",
                    json!({
                        "id": self.copy_id,
                        "title": conflict_copy_title(page.title(), page.updated()),
                        "content": stored,
                        "parentId": page.parent(),
                        "workspaceId": page.workspace(),
                    }),
                )),
            }
        }
        let content = content.filter(|c| c != stored);
        let edit = PageCommand::Edit { id: self.id.clone(), title: self.title.clone(), content };
        out.extend(edit.event(state)?);
        Ok(out)
    }
}

/// Titel der Kopie, die den unterlegenen Stand einer Seite aufbewahrt.
pub(crate) fn conflict_copy_title(title: &str, time: &str) -> String {
    format!("⚠ Konflikt: {title} — Stand {}", js::head16(time, 16).replacen('T', " ", 1))
}

//! Kleine Seiten-Eigenschaften (Favorit, Vorlage, Symbol, Cover, Schlagwörter) als typisierte
//! Methoden. Die Payloads baut `impala_model::command` (dieselben Felder wie die PWA in
//! `web/app.js`, `web/app-click-pages.js`); die Hülle führt den Befehl nur aus.

use impala_model::command::PageCommand;
use serde_json::Value;

use crate::{CoreError, ImpalaCore};

#[uniffi::export]
impl ImpalaCore {
    pub fn set_page_favorite(&self, id: String, favorite: bool) -> Result<(), CoreError> {
        self.run_command(PageCommand::SetFavorite { id, favorite })
    }

    /// Seite als Vorlage markieren bzw. die Markierung entfernen.
    pub fn set_page_template(&self, id: String, is_template: bool) -> Result<(), CoreError> {
        self.run_command(PageCommand::SetTemplate { id, is_template })
    }

    /// Symbol setzen; `None` oder leer entfernt es.
    pub fn set_page_icon(&self, id: String, icon: Option<String>) -> Result<(), CoreError> {
        self.run_command(PageCommand::SetIcon { id, icon })
    }

    /// Farb- bzw. Muster-Cover (`None`: keins). Ein eigenes Cover-Bild entfällt dabei.
    pub fn set_page_cover(&self, id: String, cover: Option<String>) -> Result<(), CoreError> {
        self.run_command(PageCommand::SetCover { id, cover })
    }

    /// Symbol und Schlagwörter einer Vorlage übernehmen (ein Event). Ohne Symbol bleibt das alte.
    pub fn apply_template_look(&self, id: String, icon: Option<String>, tags: Vec<String>) -> Result<(), CoreError> {
        self.run_command(PageCommand::ApplyTemplateLook { id, icon, tags })
    }

    /// Notiz als druckbares HTML-Dokument (PDF-Export) mit Formeln, Diagrammen und Bildern; `None` ohne Seite.
    /// Bilder lädt es von `media_base` + ID (prozentkodiert), `math_head`/`diagram_head` sind die Kopfzeilen für
    /// KaTeX und Mermaid. Wann gedruckt werden kann, meldet es über `Impala.ready()` (Android) bzw. den
    /// Nachrichtenkanal `ready` (iPad).
    // funktion: editor.teilen-pdf
    pub fn page_print_html(
        &self,
        id: String,
        media_base: String,
        math_head: String,
        diagram_head: String,
    ) -> Option<String> {
        let (heading, content, hefte) = {
            let inner = self.lock();
            let pages = &inner.model.state().pages;
            let page = pages.get(&id)?;
            let heading = impala_model::icon::plain_heading(
                page.get("icon").as_ref().and_then(Value::as_str).unwrap_or_default(),
                page.title.as_deref().unwrap_or_default(),
            );
            let content = page.content.clone().unwrap_or_default();
            // Nur Titel eingebetteter Hefte mitnehmen; der Rest läuft ohne Kern-Sperre.
            let hefte: Vec<(String, String)> = pages
                .iter()
                .filter(|(heft, _)| content.contains(&format!(":::heft {heft}")))
                .map(|(heft, page)| (heft.clone(), page.title.clone().unwrap_or_default()))
                .collect();
            (heading, content, hefte)
        };
        let heft_title = |heft: &str| hefte.iter().find(|(id, _)| id == heft).map(|(_, title)| title.clone());
        let options = impala_markdown::PrintOptions {
            heading: &heading,
            media_base: Some(&media_base),
            math_head: &math_head,
            diagram_head: &diagram_head,
            heft_title: &heft_title,
        };
        Some(impala_markdown::print_document(&content, &options))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn seiten_eigenschaften_wie_pwa() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let id = core.create_page("A".into(), "".into(), None, None).unwrap();
        core.set_page_favorite(id.clone(), true).unwrap();
        core.set_page_template(id.clone(), true).unwrap();
        core.set_page_icon(id.clone(), Some("⭐".into())).unwrap();
        core.set_cover_image(id.clone(), vec![1, 2, 3], "image/png".into(), "c.png".into()).unwrap();
        core.set_page_cover(id.clone(), Some("blau".into())).unwrap();
        {
            let inner = core.lock();
            let page = inner.model.state().pages.get(&id).unwrap();
            assert_eq!(page.get("favorite"), Some(Value::Bool(true)));
            assert_eq!(page.get("isTemplate"), Some(Value::Bool(true)));
            assert_eq!(page.get("icon"), Some(json!("⭐")));
            assert_eq!(page.get("cover"), Some(json!("blau")));
            assert!(page.get("coverImg").is_none_or(|v| v.is_null()), "eigenes Bild entfällt");
        }
        let print = core.page_print_html(id.clone(), "x/".into(), String::new(), String::new()).unwrap();
        assert!(print.contains("<h1 class=\"title\">⭐ A</h1>"));
        core.set_page_icon(id.clone(), None).unwrap();
        core.apply_template_look(id.clone(), None, vec!["x".into()]).unwrap();
        let inner = core.lock();
        let page = inner.model.state().pages.get(&id).unwrap();
        assert!(page.get("icon").is_none_or(|v| v.is_null()));
        assert_eq!(page.get("tags"), Some(json!(["x"])));
        drop(inner);
        let err = core.set_page_favorite("fehlt".into(), true).unwrap_err();
        assert!(matches!(err, CoreError::NotFound { .. }));
    }
}

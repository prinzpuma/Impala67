//! Kleine Seiten-Eigenschaften (Favorit, Vorlage, Symbol, Cover, Schlagwörter) als typisierte
//! Methoden. Die Payloads baut `impala_model::command` (dieselben Felder wie die PWA in
//! `web/app.js`, `web/app-click-pages.js`); die Hülle führt den Befehl nur aus.

use impala_model::command::{Command, Rule};
use serde_json::Value;

use crate::{CoreError, ImpalaCore, Inner, invalid, not_found};

impl Inner {
    /// Befehl prüfen und sein Event bauen, ohne es zu schreiben (`None`: ändert nichts).
    pub(crate) fn command_event(&self, cmd: &Command) -> Result<Option<(&'static str, Value)>, CoreError> {
        cmd.event(self.model.state()).map_err(|rule| match rule {
            Rule::PageNotFound(id) => not_found("page", &id),
            Rule::IntoOwnSubtree => invalid("Seite kann nicht in ihren eigenen Teilbaum."),
        })
    }

    /// Befehl prüfen und sein Event schreiben (keins, wenn sich nichts ändert).
    pub(crate) fn run_command(&mut self, cmd: Command) -> Result<(), CoreError> {
        if let Some((kind, payload)) = self.command_event(&cmd)? {
            self.dispatch(kind, payload)?;
        }
        Ok(())
    }
}

impl ImpalaCore {
    pub(crate) fn run_command(&self, cmd: Command) -> Result<(), CoreError> {
        self.lock().run_command(cmd)
    }
}

#[uniffi::export]
impl ImpalaCore {
    pub fn set_page_favorite(&self, id: String, favorite: bool) -> Result<(), CoreError> {
        self.run_command(Command::PageSetFavorite { id, favorite })
    }

    /// Seite als Vorlage markieren bzw. die Markierung entfernen.
    pub fn set_page_template(&self, id: String, is_template: bool) -> Result<(), CoreError> {
        self.run_command(Command::PageSetTemplate { id, is_template })
    }

    /// Symbol setzen; `None` oder leer entfernt es.
    pub fn set_page_icon(&self, id: String, icon: Option<String>) -> Result<(), CoreError> {
        self.run_command(Command::PageSetIcon { id, icon })
    }

    /// Farb- bzw. Muster-Cover (`None`: keins). Ein eigenes Cover-Bild entfällt dabei.
    pub fn set_page_cover(&self, id: String, cover: Option<String>) -> Result<(), CoreError> {
        self.run_command(Command::PageSetCover { id, cover })
    }

    /// Symbol und Schlagwörter einer Vorlage übernehmen (ein Event). Ohne Symbol bleibt das alte.
    pub fn apply_template_look(&self, id: String, icon: Option<String>, tags: Vec<String>) -> Result<(), CoreError> {
        self.run_command(Command::PageApplyTemplateLook { id, icon, tags })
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

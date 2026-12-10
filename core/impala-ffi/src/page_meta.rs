//! Kleine Seiten-Eigenschaften (Favorit, Vorlage, Symbol, Cover, Schlagwörter) als typisierte
//! Methoden. Sie schreiben `pageUpdate` mit denselben Feldern wie die PWA (`web/app.js`,
//! `web/app-click-pages.js`); die Apps bauen dafür kein JSON mehr.

use serde_json::{Map, Value, json};

use crate::{CoreError, ImpalaCore, not_found};

impl ImpalaCore {
    fn patch_page(&self, id: &str, patch: Map<String, Value>) -> Result<(), CoreError> {
        let mut inner = self.lock();
        if !inner.model.state().pages.contains_key(id) {
            return Err(not_found("page", id));
        }
        inner.dispatch("pageUpdate", json!({ "id": id, "patch": patch }))?;
        Ok(())
    }
}

fn one(key: &str, value: Value) -> Map<String, Value> {
    Map::from_iter([(key.to_owned(), value)])
}

#[uniffi::export]
impl ImpalaCore {
    pub fn set_page_favorite(&self, id: String, favorite: bool) -> Result<(), CoreError> {
        self.patch_page(&id, one("favorite", favorite.into()))
    }

    /// Seite als Vorlage markieren bzw. die Markierung entfernen.
    pub fn set_page_template(&self, id: String, is_template: bool) -> Result<(), CoreError> {
        self.patch_page(&id, one("isTemplate", is_template.into()))
    }

    /// Symbol setzen; `None` oder leer entfernt es.
    pub fn set_page_icon(&self, id: String, icon: Option<String>) -> Result<(), CoreError> {
        self.patch_page(&id, one("icon", icon.filter(|i| !i.is_empty()).into()))
    }

    /// Farb- bzw. Muster-Cover (`None`: keins). Ein eigenes Cover-Bild entfällt dabei.
    pub fn set_page_cover(&self, id: String, cover: Option<String>) -> Result<(), CoreError> {
        let cover = cover.filter(|c| !c.is_empty());
        self.patch_page(&id, Map::from_iter([("cover".to_owned(), cover.into()), ("coverImg".to_owned(), Value::Null)]))
    }

    /// Symbol und Schlagwörter einer Vorlage übernehmen (ein Event). Ohne Symbol bleibt das alte.
    pub fn apply_template_look(&self, id: String, icon: Option<String>, tags: Vec<String>) -> Result<(), CoreError> {
        let mut patch = one("tags", tags.into());
        if let Some(icon) = icon.filter(|i| !i.is_empty()) {
            patch.insert("icon".into(), icon.into());
        }
        self.patch_page(&id, patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

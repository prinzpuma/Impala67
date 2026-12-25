//! Fächer der Seiten (`impala-fach`): erkanntes Fach, festlegen und Katalog – wie der Fach-Dialog der PWA.

use impala_model::command::{PageCommand, truthy_text};

use crate::{CoreError, ImpalaCore};

/// Fach einer Seite für Menü und Dialog.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PageSubject {
    /// Wirksames Fach (festgelegt, geerbt oder erkannt).
    pub name: String,
    /// Herkunft wie in der PWA (`manual`, `inherited`, `title`, `children`, `fallback` …).
    pub source: String,
    /// Festgelegter Wert der Seite selbst in Anzeigeform (`FACH.clean`); `None` = automatisch.
    pub chosen: Option<String>,
    /// Was die Erkennung ohne festgelegten Wert ergäbe („Automatisch (erkannt: …)“).
    pub automatic: String,
}

/// Die echten Fächer der Auswahl (ohne „Übersicht“ und „Sonstiges“).
#[uniffi::export]
pub fn known_subjects() -> Vec<String> {
    impala_fach::known_subjects().into_iter().map(str::to_owned).collect()
}

/// „Übersicht“ (Sammelseite) für die Auswahl.
#[uniffi::export]
pub fn overview_subject() -> String {
    impala_fach::OVERVIEW_SUBJECT.to_owned()
}

/// „Sonstiges“ für die Auswahl.
#[uniffi::export]
pub fn default_subject() -> String {
    impala_fach::DEFAULT_SUBJECT.to_owned()
}

#[uniffi::export]
impl ImpalaCore {
    /// Fach einer Seite samt festgelegtem Wert und automatischer Erkennung; `None` = unbekannte Seite.
    pub fn page_subject(&self, id: String) -> Option<PageSubject> {
        let inner = self.read();
        let state = inner.model.state();
        let own = truthy_text(state.pages.get(&id)?.extra.get("subject"));
        let effective = state.page_subject(&id, false);
        let chosen = own.map(|s| impala_fach::clean(&s).to_owned());
        let automatic = state.page_subject(&id, true).name.to_owned();
        Some(PageSubject {
            name: effective.name.to_owned(),
            source: effective.source.as_str().to_owned(),
            chosen,
            automatic,
        })
    }

    /// Themen-Vorschläge der Einstellungen („+ Mathematik“, `subjectsOf` in web/fach.js): bis zu acht erkannte
    /// Fächer der aktiven Seiten, neueste zuerst, ohne die schon eingetragenen (`topics`, mit Komma getrennt).
    pub fn topic_suggestions(&self, topics: String) -> Vec<String> {
        let own: Vec<String> = topics.split([',', ';', '\n']).map(|t| t.trim().to_lowercase()).collect();
        let known = impala_fach::known_subjects();
        let inner = self.read();
        let state = inner.model.state();
        let pages = ModelPages(state);
        let mut newest = state.active_pages();
        newest.sort_by(|a, b| b.updated().cmp(a.updated()));
        let mut out: Vec<String> = Vec::new();
        for page in newest {
            let name = impala_fach::page_subject(&pages, &facts(page)).name;
            if known.contains(&name) && !out.iter().any(|s| s == name) && !own.contains(&name.to_lowercase()) {
                out.push(name.to_owned());
                if out.len() == 8 {
                    break;
                }
            }
        }
        out
    }

    /// Fach festlegen (gilt auch für Unterseiten) oder mit `None` zurück auf automatisch.
    /// Gleicher Wert wie bisher: kein Event.
    pub fn set_page_subject(&self, id: String, subject: Option<String>) -> Result<(), CoreError> {
        self.run_command(PageCommand::SetSubject { id, subject })
    }
}

#[cfg(test)]
mod tests {
    use crate::ImpalaCore;

    #[test]
    fn fach_festlegen_vererben_und_zuruecksetzen() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let root = core.create_page("Ordner".into(), String::new(), None, None).unwrap();
        let child = core.create_page("Analysis".into(), String::new(), Some(root.clone()), None).unwrap();
        let auto = core.page_subject(child.clone()).unwrap();
        assert_eq!((auto.name.as_str(), auto.source.as_str(), auto.chosen), ("Mathematik", "title", None));

        core.set_page_subject(root.clone(), Some("Physik".into())).unwrap();
        let inherited = core.page_subject(child.clone()).unwrap();
        assert_eq!((inherited.name.as_str(), inherited.source.as_str()), ("Physik", "inherited"));
        assert_eq!(inherited.automatic, "Physik");
        let own = core.page_subject(root.clone()).unwrap();
        assert_eq!((own.chosen.as_deref(), own.source.as_str()), (Some("Physik"), "manual"));
        assert_eq!(own.automatic, "Sonstiges");

        core.set_page_subject(root.clone(), None).unwrap();
        assert_eq!(core.page_subject(child).unwrap().name, "Mathematik");
        assert_eq!(core.page_subject(root).unwrap().chosen, None);
        assert_eq!(core.topic_suggestions(String::new()), ["Mathematik"]);
        assert!(core.topic_suggestions("Physik, mathematik".into()).is_empty());
    }
}

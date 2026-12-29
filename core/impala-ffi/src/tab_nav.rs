//! Offene Tabs und Zurück/Vor für die nativen Apps (`impala_model::tab_nav`).

use std::sync::{Arc, Mutex};

use impala_model::tab_nav::{self, Exists};

use crate::ImpalaCore;

/// Möglicher Schritt zurück oder vor: Platz im Verlauf (für [`TabNav::jump`]) und Ziel.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TabStep {
    pub place: u32,
    pub entry: String,
}

/// Was die Oberfläche zeigt. Ziele sind `home`, `chat:<id>`, `view:<name>` (Ansicht ohne Tab), `step:<name>`
/// (Zwischenschritt im Verlauf des Tabs) oder eine Seiten-ID.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TabState {
    pub tabs: Vec<String>,
    /// Markierter Tab, `None` auf der Startseite und in Ansichten ohne Tab.
    pub active: Option<String>,
    pub current: String,
    /// Schritte zurück, der nächste zuerst; der letzte ist immer die Startseite.
    pub back: Vec<TabStep>,
    pub forward: Vec<TabStep>,
}

/// Tabs mit je eigenem Verlauf wie im Browser. Jeder Aufruf liefert, was danach zu zeigen ist; gespeichert wird
/// mit [`ImpalaCore::set_ui_tabs`].
#[derive(uniffi::Object)]
pub struct TabNav {
    core: Arc<ImpalaCore>,
    nav: Mutex<tab_nav::TabNav>,
}

impl TabNav {
    fn run(&self, f: impl FnOnce(&mut tab_nav::TabNav, Exists)) -> TabState {
        let view = self.core.read();
        let state = view.model.state();
        let exists: Exists = &|entry| tab_nav::exists_in(state, entry);
        let mut nav = self.nav.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut nav, exists);
        let steps = |forward| {
            let list = nav.steps(forward, exists).into_iter();
            list.map(|(place, entry)| TabStep { place: place as u32, entry: entry.to_owned() }).collect()
        };
        TabState {
            tabs: nav.tabs().to_vec(),
            active: nav.active_tab().map(str::to_owned),
            current: nav.current().to_owned(),
            back: steps(false),
            forward: steps(true),
        }
    }
}

#[uniffi::export]
impl TabNav {
    #[uniffi::constructor]
    pub fn new(core: Arc<ImpalaCore>) -> Arc<Self> {
        Arc::new(TabNav { core, nav: Mutex::default() })
    }

    /// Start: gespeicherte Tabs holen und den aktiven zeigen. `shown` = stattdessen dieser Verlauf (Start in der
    /// Bibliothek, vom System beendete App), sonst leer.
    pub fn restore(&self, shown: Vec<String>) -> TabState {
        let ui = self.core.ui_tabs();
        self.run(|n, exists| n.restore(&ui.tabs, ui.active_tab_id.as_deref(), &shown, exists))
    }

    /// Gespeicherte Tabs eines anderen Geräts übernehmen; was hier offen ist, bleibt offen.
    pub fn adopt(&self) -> TabState {
        let ui = self.core.ui_tabs();
        self.run(|n, exists| n.adopt(&ui.tabs, exists))
    }

    /// Nach Änderungen: Tabs gelöschter Seiten und Chats schließen, Zurück/Vor neu bestimmen.
    pub fn refresh(&self) -> TabState {
        self.run(|n, exists| n.close_missing(exists))
    }

    /// Navigation zu einem Ziel (Link, Suche, Seitenleiste).
    pub fn open(&self, entry: String) -> TabState {
        self.run(|n, _| {
            n.open(&entry);
        })
    }

    pub fn open_new_tab(&self, entry: String) -> TabState {
        self.run(|n, _| {
            n.open_new_tab(&entry);
        })
    }

    /// Auf einen Tab getippt.
    pub fn open_tab(&self, tab: String) -> TabState {
        self.run(|n, _| n.open_tab(&tab))
    }

    pub fn go_home(&self) -> TabState {
        self.run(|n, _| n.go_home())
    }

    /// Tab schließen; war er sichtbar, rückt der Nachbar nach.
    pub fn close(&self, tab: String) -> TabState {
        self.run(|n, _| n.close(&tab))
    }

    /// Tab an den Platz eines anderen ziehen.
    pub fn move_tab(&self, tab: String, to: String) -> TabState {
        self.run(|n, _| n.move_tab(&tab, &to))
    }

    pub fn back(&self) -> TabState {
        self.run(|n, exists| {
            n.step(false, exists);
        })
    }

    pub fn forward(&self) -> TabState {
        self.run(|n, exists| {
            n.step(true, exists);
        })
    }

    /// Zu einem Eintrag aus [`TabState::back`] oder [`TabState::forward`] springen.
    pub fn jump(&self, place: u32) -> TabState {
        self.run(|n, _| {
            n.jump(place as usize);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn papierkorb_schliesst_den_tab() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let page = |t: &str| core.create_page(t.into(), "".into(), None, None).unwrap();
        let (a, b) = (page("A"), page("B"));
        let nav = TabNav::new(core.clone());
        nav.open(a.clone());
        let v = nav.open(b.clone());
        assert_eq!((v.tabs, v.current, v.back.len()), (vec![b.clone()], b.clone(), 2));
        core.trash_page(a).unwrap();
        assert_eq!(nav.refresh().back.len(), 1);
        core.set_ui_tabs(vec![b.clone()], Some(b.clone())).unwrap();
        let again = TabNav::new(core.clone());
        assert_eq!(again.restore(vec![]).active, Some(b.clone()));
        core.trash_page(b).unwrap();
        assert_eq!(again.refresh().current, "home");
    }
}

//! Offene Tabs und Zurück/Vor, gemeinsam für PWA, Android und iPad.
//!
//! Jeder Tab hat einen eigenen Verlauf wie ein Browser-Tab. Die Startseite ist immer der erste Eintrag, also das
//! feste Ende von „Zurück“. Einträge sind Texte: `home`, `chat:<id>`, `view:<name>` für Ansichten ohne Tab
//! (Bibliothek, Karteikarten …), `step:<name>` für Zwischenschritte im selben Verlauf, alles andere ist eine
//! Seiten-ID. Die App zeigt [`TabNav::current`] an und speichert [`TabNav::tabs`]; ob es eine Seite oder einen
//! Chat noch gibt, sagt ihr `exists`.

use std::collections::{HashMap, HashSet};

use crate::types::State;

pub const HOME: &str = "home";
/// So viele Tabs bleiben offen; der älteste weicht.
pub const MAX_TABS: usize = 12;
const MAX_HISTORY: usize = 40;

/// Gibt es diese Seite bzw. diesen Chat (`chat:<id>`) noch, außerhalb des Papierkorbs?
pub type Exists<'a> = &'a dyn Fn(&str) -> bool;

/// [`Exists`] nach dem Datenbestand.
pub fn exists_in(state: &State, entry: &str) -> bool {
    match entry.strip_prefix("chat:") {
        Some(chat) => state.chat_sessions.get(chat).is_some_and(|c| !c.is_deleted()),
        None => state.pages.get(entry).is_some_and(|p| !p.is_trashed()),
    }
}

/// Verlauf; `entries[0]` ist immer [`HOME`], `index` zeigt immer auf einen Eintrag.
#[derive(Debug, Clone, PartialEq)]
struct History {
    entries: Vec<String>,
    index: usize,
}

impl Default for History {
    fn default() -> Self {
        History { entries: vec![HOME.to_owned()], index: 0 }
    }
}

impl History {
    fn of(first: &str) -> Self {
        let mut h = History::default();
        h.push(first);
        h
    }

    fn current(&self) -> &str {
        self.entries.get(self.index).map_or(HOME, String::as_str)
    }

    /// Weiter zu `entry`; „Vor“ ist danach leer. `false`: Dort stehen wir schon.
    fn push(&mut self, entry: &str) -> bool {
        if self.current() == entry {
            return false;
        }
        self.entries.truncate(self.index + 1);
        self.entries.push(entry.to_owned());
        if self.entries.len() > MAX_HISTORY {
            self.entries.remove(1);
        }
        self.index = self.entries.len() - 1;
        true
    }

    /// Zu `entry` zurückfinden, wenn es im Verlauf steht, sonst anhängen (`true`).
    fn find_or_push(&mut self, entry: &str) -> bool {
        if self.current() == entry {
            return false;
        }
        match self.entries.iter().rposition(|e| e == entry) {
            Some(i) => {
                self.index = i;
                false
            }
            None => self.push(entry),
        }
    }

    /// Der Weg bis hierher, ohne „Vor“.
    fn so_far(&self) -> History {
        History { entries: self.entries[..=self.index].to_vec(), index: self.index }
    }
}

fn is_chat(entry: &str) -> bool {
    entry.starts_with("chat:")
}

/// Gehört zu diesem Ziel ein Tab (Seite oder Chat)?
fn is_tab(entry: &str) -> bool {
    entry != HOME && !entry.starts_with("view:") && !entry.starts_with("step:")
}

#[derive(Debug, Clone, Default)]
pub struct TabNav {
    tabs: Vec<String>,
    histories: HashMap<String, History>,
    /// Verlauf außerhalb der Tabs (Startseite, Bibliothek …).
    outside: History,
    /// Tab, dessen Verlauf gerade gilt; `None` = `outside`. Er bleibt es auch, wenn „Zurück“ in ihm bis zur
    /// Startseite führte: Von dort geht es mit „Vor“ zurück.
    slot: Option<String>,
    /// Chats, die es schon gab. Ein neuer, noch leerer Chat fehlt im Datenbestand und ist trotzdem kein gelöschter.
    known_chats: HashSet<String>,
}

impl TabNav {
    pub fn tabs(&self) -> &[String] {
        &self.tabs
    }

    /// Was gerade angezeigt wird.
    pub fn current(&self) -> &str {
        self.history().current()
    }

    /// Markierter Tab; `None` auf der Startseite und in Ansichten ohne Tab.
    pub fn active_tab(&self) -> Option<&str> {
        Some(self.current()).filter(|e| is_tab(e))
    }

    fn history(&self) -> &History {
        self.slot.as_ref().and_then(|s| self.histories.get(s)).unwrap_or(&self.outside)
    }

    fn history_mut(&mut self) -> &mut History {
        match self.slot.as_ref().and_then(|s| self.histories.get_mut(s)) {
            Some(h) => h,
            None => &mut self.outside,
        }
    }

    fn has(&self, tab: &str) -> bool {
        self.tabs.iter().any(|t| t == tab)
    }

    fn position(&self, tab: &str) -> Option<usize> {
        self.tabs.iter().position(|t| t == tab)
    }

    fn append(&mut self, tab: &str) {
        self.tabs.push(tab.to_owned());
        while self.tabs.len() > MAX_TABS {
            let oldest = self.tabs.remove(0);
            self.forget(&oldest);
        }
    }

    /// Verlauf eines geschlossenen Tabs. Zeigte er gerade eine Ansicht ohne Tab, bleibt sie samt Weg dorthin stehen;
    /// führte „Zurück“ in ihm zur Seite eines anderen Tabs, gilt ab jetzt dessen Verlauf.
    fn forget(&mut self, tab: &str) {
        if self.slot.as_deref() == Some(tab) {
            match self.active_tab().map(str::to_owned) {
                Some(shown) if shown != tab && self.has(&shown) => self.open_tab(&shown),
                Some(_) => (self.outside, self.slot) = (History::default(), None),
                None => (self.outside, self.slot) = (self.history().so_far(), None),
            }
        }
        self.histories.remove(tab);
    }

    /// Navigation zu einem Ziel (Link, Suche, Seitenleiste). Eine Seite ersetzt den Inhalt des aktiven Tabs; ist sie
    /// schon offen, wechselt die App dorthin. `true`: Es kam ein neuer Schritt in den Verlauf.
    pub fn open(&mut self, entry: &str) -> bool {
        if entry == HOME {
            self.go_home();
            return false;
        }
        if is_tab(entry) {
            return self.open_page(entry, false);
        }
        if entry.starts_with("view:") && self.slot.is_some() && self.current() != entry {
            // Aus einem Tab heraus beginnt ein neuer Weg ab der Startseite, der Tab bleibt unberührt.
            (self.outside, self.slot) = (History::of(entry), None);
            return true;
        }
        self.history_mut().push(entry)
    }

    /// „In neuem Tab öffnen“.
    pub fn open_new_tab(&mut self, entry: &str) -> bool {
        if is_tab(entry) { self.open_page(entry, true) } else { self.open(entry) }
    }

    fn open_page(&mut self, entry: &str, new_tab: bool) -> bool {
        let from = self.history().so_far();
        let view = Some(from.current()).filter(|e| *e != HOME && !is_tab(e));
        let step = if self.has(entry) {
            let h = self.histories.entry(entry.to_owned()).or_insert_with(|| History::of(entry));
            match view {
                // Aus der Bibliothek zu einem offenen Tab: „Zurück“ führt wieder in die Bibliothek.
                Some(view) => {
                    let after_view = h.index > 0 && h.entries[h.index - 1] == view;
                    if h.current() == entry && !after_view {
                        h.index = h.index.saturating_sub(1);
                    }
                    if h.current() == entry {
                        false
                    } else {
                        h.push(view);
                        h.push(entry)
                    }
                }
                None => h.find_or_push(entry),
            }
        } else if let Some(i) = self.active_tab().and_then(|t| self.position(t)).filter(|_| !new_tab) {
            let old = std::mem::replace(&mut self.tabs[i], entry.to_owned());
            let mut h = self.histories.remove(&old).unwrap_or_default();
            h.push(entry);
            self.histories.insert(entry.to_owned(), h);
            true
        } else {
            let mut h = if view.is_some() && !new_tab { from.clone() } else { History::default() };
            h.push(entry);
            self.append(entry);
            self.histories.insert(entry.to_owned(), h);
            true
        };
        self.slot = Some(entry.to_owned());
        step
    }

    /// Auf einen Tab getippt: Er zeigt wieder seine Seite, auch wenn „Zurück“ ihn zuletzt auf die Startseite führte.
    pub fn open_tab(&mut self, tab: &str) {
        if !self.has(tab) {
            self.append(tab);
        }
        self.histories.entry(tab.to_owned()).or_insert_with(|| History::of(tab)).find_or_push(tab);
        self.slot = Some(tab.to_owned());
    }

    pub fn go_home(&mut self) {
        (self.outside, self.slot) = (History::default(), None);
    }

    /// Tab schließen; war er sichtbar, rückt der Nachbar nach, sonst die Startseite.
    pub fn close(&mut self, tab: &str) {
        let Some(i) = self.position(tab) else { return };
        let visible = self.active_tab() == Some(tab);
        self.tabs.remove(i);
        self.forget(tab);
        if visible {
            match self.tabs.get(i).or(self.tabs.last()).cloned() {
                Some(next) => self.open_tab(&next),
                None => self.go_home(),
            }
        }
    }

    /// Tab an den Platz eines anderen ziehen.
    pub fn move_tab(&mut self, tab: &str, to: &str) {
        if let (Some(from), Some(to)) = (self.position(tab), self.position(to)) {
            let moved = self.tabs.remove(from);
            self.tabs.insert(to, moved);
        }
    }

    // ---- Zurück und Vor ----

    /// Mögliche Schritte, der nächste zuerst: Platz im Verlauf (für [`TabNav::jump`]) und Eintrag. Gelöschtes fehlt,
    /// und was dadurch zweimal hintereinander stünde (A → gelöscht → A), auch: Der Schritt täte sonst nichts.
    pub fn steps(&self, forward: bool, exists: Exists) -> Vec<(usize, &str)> {
        let h = self.history();
        let mut last = h.current();
        let places: Vec<usize> =
            if forward { (h.index + 1..h.entries.len()).collect() } else { (0..h.index).rev().collect() };
        places
            .into_iter()
            .filter_map(|i| {
                let entry = h.entries[i].as_str();
                let shown = entry != last && (!is_tab(entry) || exists(entry));
                shown.then(|| {
                    last = entry;
                    (i, entry)
                })
            })
            .collect()
    }

    /// Einen Schritt zurück bzw. vor; `false`: Da ist nichts.
    pub fn step(&mut self, forward: bool, exists: Exists) -> bool {
        let next = self.steps(forward, exists).first().map(|s| s.0);
        next.is_some_and(|i| self.jump(i))
    }

    /// Zu einem Platz im Verlauf springen; der Tab zeigt dann diese Seite.
    pub fn jump(&mut self, place: usize) -> bool {
        let h = self.history_mut();
        let Some(entry) = h.entries.get(place).cloned() else { return false };
        h.index = place;
        if is_tab(&entry) && !self.has(&entry) {
            match self.slot.take().and_then(|s| Some((self.position(&s)?, s))) {
                Some((i, slot)) => {
                    if let Some(h) = self.histories.remove(&slot) {
                        self.histories.insert(entry.clone(), h);
                    }
                    self.tabs[i].clone_from(&entry);
                    self.slot = Some(entry);
                }
                None => self.append(&entry),
            }
        }
        true
    }

    // ---- Speichern, andere Geräte, Gelöschtes ----

    /// Start: gespeicherte Tabs übernehmen und den aktiven (sonst den letzten) zeigen. `shown`: stattdessen dieser
    /// Verlauf ab der Startseite (Start in der Bibliothek, vom System beendete App); leer oder nur `home` = keiner.
    pub fn restore(&mut self, tabs: &[String], active: Option<&str>, shown: &[String], exists: Exists) {
        let tabs: Vec<String> = tabs.iter().filter(|t| is_tab(t) && exists(t)).cloned().collect();
        let tabs = tabs[tabs.len().saturating_sub(MAX_TABS)..].to_vec();
        *self =
            TabNav { known_chats: tabs.iter().filter(|t| is_chat(t)).cloned().collect(), tabs, ..Default::default() };
        let mut history = History::default();
        shown.iter().filter(|e| !e.is_empty() && (!is_tab(e) || is_chat(e) || exists(e))).for_each(|e| {
            history.push(e);
        });
        let entry = history.current().to_owned();
        if entry == HOME {
            if let Some(tab) = active.filter(|a| self.has(a)).map(str::to_owned).or(self.tabs.last().cloned()) {
                self.open_tab(&tab);
            }
        } else if is_tab(&entry) {
            if !self.has(&entry) {
                self.append(&entry);
            }
            self.histories.insert(entry.clone(), history);
            self.slot = Some(entry);
        } else {
            self.outside = history;
        }
    }

    /// Die Tab-Liste hat sich außerhalb geändert.
    pub fn set_tabs(&mut self, tabs: Vec<String>) {
        let before = std::mem::replace(&mut self.tabs, tabs);
        for gone in before.iter().filter(|t| !self.tabs.contains(t)).cloned().collect::<Vec<_>>() {
            self.forget(&gone);
        }
    }

    /// Tabs übernehmen, die ein anderes Gerät gespeichert hat. Was hier gerade offen ist, bleibt offen, ebenso ein
    /// neuer, noch leerer Chat.
    pub fn adopt(&mut self, stored: &[String], exists: Exists) {
        let mut next: Vec<String> = stored.iter().filter(|t| is_tab(t) && exists(t)).cloned().collect();
        for (i, tab) in self.tabs.iter().enumerate().filter(|(_, t)| !stored.contains(t)) {
            let unsaved = is_chat(tab) && !exists(tab) && !self.known_chats.contains(tab);
            if unsaved || (self.active_tab() == Some(tab) && exists(tab)) {
                next.insert(i.min(next.len()), tab.clone());
            }
        }
        self.set_tabs(next);
        self.close_missing(exists);
    }

    /// Tabs schließen, deren Seite oder Chat es nicht mehr gibt.
    pub fn close_missing(&mut self, exists: Exists) {
        for tab in self.tabs.clone() {
            if exists(&tab) {
                if is_chat(&tab) {
                    self.known_chats.insert(tab);
                }
            } else if !is_chat(&tab) || self.known_chats.contains(&tab) {
                self.close(&tab);
            }
        }
    }
}

#[cfg(test)]
#[path = "tab_nav_tests.rs"]
mod tests;

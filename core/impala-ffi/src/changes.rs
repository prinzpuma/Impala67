//! Kern-Sperre und Änderungs-Meldungen an die Oberfläche. Jede angewandte Änderung (eigene wie
//! fremde aus dem Sync) sammelt der Kern als [`Changes`]; beim Freigeben der Sperre – außerhalb
//! von ihr, damit die Plattform im Rückruf gleich wieder lesen darf – geht die Sammlung an den
//! [`ChangeListener`]. An den Zustand kommt man nur über [`guard`]; die rohe Sperre ist privat,
//! damit keine Änderung ungemeldet bleibt.

use std::sync::{Arc, MutexGuard};

use impala_model::{Ids, LogEvent, Touched, touched};

use crate::{ImpalaCore, Inner, Shared, busy};

/// Genommene Kern-Sperre; merkt sich für den Profiler, wer sie hält ([`busy`]).
struct Locked<'a>(MutexGuard<'a, Inner>);

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        busy::released();
    }
}

#[track_caller]
fn lock(shared: &Shared) -> Locked<'_> {
    let site = std::panic::Location::caller();
    // Ein Panic in einem früheren Aufruf lässt den Zustand stehen; weiterarbeiten statt abstürzen.
    let guard = shared.lock().unwrap_or_else(|e| e.into_inner());
    busy::acquired(site);
    Locked(guard)
}

/// Sperre auf den Zustand; meldet beim Freigeben gesammelte Änderungen ([`notify`]).
pub(crate) struct CoreGuard<'a> {
    guard: Option<Locked<'a>>,
    shared: &'a Shared,
}

impl std::ops::Deref for CoreGuard<'_> {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        // `None` nur während `drop`.
        &self.guard.as_ref().expect("Sperre").0
    }
}

impl std::ops::DerefMut for CoreGuard<'_> {
    fn deref_mut(&mut self) -> &mut Inner {
        &mut self.guard.as_mut().expect("Sperre").0
    }
}

impl Drop for CoreGuard<'_> {
    fn drop(&mut self) {
        let pending = self.guard.take().is_some_and(|g| !g.0.pending.is_empty());
        if pending {
            notify(self.shared);
        }
    }
}

/// Die Kern-Sperre (für [`ImpalaCore`] wie für Hintergrund-Abläufe: Sync, Drive, KI, Suche).
#[track_caller]
pub(crate) fn guard(shared: &Shared) -> CoreGuard<'_> {
    CoreGuard { guard: Some(lock(shared)), shared }
}

/// Rückruf der App. Kommt aus dem aufrufenden Thread oder dem Sync-Thread: schnell zurückkehren
/// (z. B. auf den UI-Thread weiterreichen).
#[uniffi::export(with_foreign)]
pub trait ChangeListener: Send + Sync {
    fn on_changed(&self, changes: Changes);
}

/// Was sich seit der letzten Meldung geändert hat. `*_all`: die ganze Sammlung neu lesen.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct Changes {
    /// Zustand neu geladen (Import, sortiertes Neuladen): alles neu lesen.
    pub everything: bool,
    /// Mindestens eine Änderung kam von einem anderen Gerät.
    pub remote: bool,
    pub pages: Vec<String>,
    pub pages_all: bool,
    /// Mehr als der Inhalt einer Seite (Titel, Icon, Ort, Favorit, Archiv, neue oder gelöschte Seite):
    /// Seitenbaum, Tabs und Kopfzeilen neu lesen. Bei reinen Inhaltsänderungen (Notiztext aus dem
    /// Editor, Heft-Striche) `false` – wie `render.js` der PWA, die dann nichts neu zeichnet.
    pub pages_meta: bool,
    pub cards: Vec<String>,
    pub cards_all: bool,
    pub chats: Vec<String>,
    pub chats_all: bool,
    pub decks: bool,
    pub reviews: bool,
    pub grades: bool,
    pub learning_sessions: bool,
    pub home_articles: bool,
    pub settings: bool,
    pub workspaces: bool,
    pub heft_folders: bool,
    /// Offene Tabs oder Aufklapp-Zustand des Seitenbaums ([`ImpalaCore::ui_tabs`], [`ImpalaCore::tree_open`]).
    pub ui: bool,
    /// Geänderte Hefte (Seiten-IDs): offene Heftansicht nachziehen.
    pub hefte: Vec<String>,
    /// Neu eingetroffene Heft-Bilder (Hash): Bilder neu zeichnen.
    pub heft_images: Vec<String>,
    /// Seiten, deren offene Ansicht schließen (Papierkorb, Archiv, endgültig gelöscht).
    pub closed_pages: Vec<String>,
}

fn add_ids(list: &mut Vec<String>, all: &mut bool, ids: Ids) {
    match ids {
        Ids::None => {}
        Ids::All => *all = true,
        Ids::Some(ids) => {
            for id in ids {
                if !list.contains(&id) {
                    list.push(id);
                }
            }
        }
    }
}

fn add_one(list: &mut Vec<String>, id: Option<String>) {
    if let Some(id) = id
        && !list.contains(&id)
    {
        list.push(id);
    }
}

impl Changes {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Changes::default()
    }

    fn add(&mut self, t: Touched, remote: bool, content_only: bool) {
        self.remote |= remote;
        self.pages_meta |= t.pages != Ids::None && !content_only;
        add_ids(&mut self.pages, &mut self.pages_all, t.pages);
        add_ids(&mut self.cards, &mut self.cards_all, t.cards);
        add_ids(&mut self.chats, &mut self.chats_all, t.chat_sessions);
        self.decks |= t.decks;
        self.reviews |= t.reviews;
        self.grades |= t.grades;
        self.learning_sessions |= t.learning_sessions;
        self.home_articles |= t.home_articles;
        self.settings |= t.settings;
        self.workspaces |= t.workspaces;
        self.heft_folders |= t.gn_folders;
        self.ui |= t.tree_open || t.tabs;
        add_one(&mut self.hefte, t.heft);
        add_one(&mut self.heft_images, t.blob);
        for id in t.closed_pages {
            add_one(&mut self.closed_pages, Some(id));
        }
    }
}

impl Inner {
    pub(crate) fn note_as(&mut self, ev: &LogEvent, remote: bool, content_only: bool) {
        let t = touched(ev, self.model.state());
        self.pending.add(t, remote, content_only);
    }

    /// Gespeicherte Fremd-Events in Zeitreihenfolge anwenden und vormerken.
    pub(crate) fn apply_remote(&mut self, mut events: Vec<LogEvent>) {
        impala_model::order::sort_events(&mut events);
        for ev in events {
            // `touched` liest nur diese Felder; so muss kein großes Heft-Bild kopiert werden.
            let probe = probe_event(&ev.kind, &ev.t, &ev.id, &ev.payload);
            let content = content_only(&ev.kind, &ev.payload);
            self.model.apply_remote_one(ev);
            self.note_as(&probe, true, content);
        }
    }

    /// Der ganze Zustand wurde neu geladen.
    pub(crate) fn note_everything(&mut self, remote: bool) {
        self.pending.everything = true;
        self.pending.remote |= remote;
    }
}

/// Probe-Event für [`touched`]: nur die Felder, die es liest (kein großes Heft-Bild).
pub(crate) fn probe_event(kind: &str, t: &str, id: &str, payload: &serde_json::Value) -> LogEvent {
    let mut p = serde_json::Map::new();
    for k in ["id", "pageId", "hash"] {
        if let Some(v) = payload.get(k) {
            p.insert(k.into(), v.clone());
        }
    }
    LogEvent::new(id, t, kind, serde_json::Value::Object(p))
}

/// Ändert `ev` nur den Inhalt einer Seite (Heft-Striche, Notiztext), nichts, was Listen zeigen?
pub(crate) fn content_only(kind: &str, payload: &serde_json::Value) -> bool {
    match kind {
        "heftOps" | "heftSnap" => true,
        "pageUpdate" => payload
            .get("patch")
            .and_then(serde_json::Value::as_object)
            .is_some_and(|p| !p.is_empty() && p.keys().all(|k| k == "content")),
        _ => false,
    }
}

/// Gesammelte Änderungen melden (beim Freigeben von [`CoreGuard`]).
fn notify(shared: &Shared) {
    let (changes, listener) = {
        let mut inner = lock(shared);
        let inner = &mut inner.0;
        if inner.pending.is_empty() {
            return;
        }
        let Some(listener) = inner.listener.clone() else {
            inner.pending = Changes::default();
            return;
        };
        (std::mem::take(&mut inner.pending), listener)
    };
    listener.on_changed(changes);
}

#[uniffi::export]
impl ImpalaCore {
    /// Meldet künftig jede Änderung (ersetzt einen früheren Empfänger; `None` meldet ab).
    pub fn set_change_listener(&self, listener: Option<Arc<dyn ChangeListener>>) {
        let mut inner = self.lock();
        inner.pending = Changes::default();
        inner.listener = listener;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct Recorder(Mutex<Vec<Changes>>);

    impl ChangeListener for Recorder {
        fn on_changed(&self, changes: Changes) {
            self.0.lock().unwrap().push(changes);
        }
    }

    #[test]
    fn meldet_eigene_aenderungen() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let rec = Arc::new(Recorder::default());
        core.set_change_listener(Some(rec.clone()));
        let id = core.create_page("A".into(), "".into(), None, None).unwrap();
        core.update_page(id.clone(), None, Some("Text".into())).unwrap();
        core.update_page(id.clone(), Some("B".into()), None).unwrap();
        core.trash_page(id.clone()).unwrap();
        let got = rec.0.lock().unwrap().clone();
        assert_eq!(got.len(), 4);
        assert_eq!(got[0].pages, std::slice::from_ref(&id));
        assert!(!got[0].remote);
        assert!(got[0].pages_meta);
        // Nur Inhalt: Seite gemeldet, aber nichts für Listen und Kopfzeilen.
        assert_eq!(got[1].pages, std::slice::from_ref(&id));
        assert!(!got[1].pages_meta);
        assert!(got[2].pages_meta);
        assert!(got[3].pages_all);
        assert_eq!(got[3].closed_pages, [id]);
    }

    #[test]
    fn werkzeug_aenderungen_werden_sofort_gemeldet() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let rec = Arc::new(Recorder::default());
        core.set_change_listener(Some(rec.clone()));
        let args = serde_json::json!({ "pages": [{ "title": "Neu", "content": "Text" }] }).to_string();
        let out = core.run_mcp_tool("create_pages".into(), args, 0);
        assert!(!out.contains("\"error\""), "{out}");
        let got = rec.0.lock().unwrap().clone();
        assert!(got.iter().any(|c| c.pages_meta && !c.pages.is_empty()), "{got:?}");
    }

    #[test]
    fn rueckruf_darf_wieder_lesen() {
        struct Reader(Arc<ImpalaCore>, Mutex<usize>);
        impl ChangeListener for Reader {
            fn on_changed(&self, _: Changes) {
                *self.1.lock().unwrap() = self.0.recent_pages(10).len();
            }
        }
        let core = ImpalaCore::open_in_memory().unwrap();
        let reader = Arc::new(Reader(core.clone(), Mutex::new(0)));
        core.set_change_listener(Some(reader.clone()));
        core.create_page("A".into(), "".into(), None, None).unwrap();
        assert_eq!(*reader.1.lock().unwrap(), 1);
        core.set_change_listener(None);
    }
}

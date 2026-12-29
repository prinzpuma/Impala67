//! Kern-Sperre (Lese-/Schreibsperre) und Änderungs-Meldungen an die Oberfläche. Jede angewandte Änderung (eigene wie
//! fremde aus dem Sync) sammelt der Kern als [`Changes`]; beim Freigeben der Sperre – außerhalb
//! von ihr, damit die Plattform im Rückruf gleich wieder lesen darf – geht die Sammlung an den
//! [`ChangeListener`]. An den Zustand kommt man nur über [`guard`]; die rohe Sperre ist privat,
//! damit keine Änderung ungemeldet bleibt.

use std::sync::{Arc, RwLockReadGuard, RwLockWriteGuard};

use crate::view::Core;

use crate::{ImpalaCore, Inner, Shared, busy};

/// Genommene Kern-Sperre (schreibend); merkt sich für den Profiler, wer sie hält ([`busy`]).
struct Locked<'a>(RwLockWriteGuard<'a, Inner>);

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        busy::released();
    }
}

#[track_caller]
fn lock(shared: &Shared) -> Locked<'_> {
    let site = std::panic::Location::caller();
    // Ein Panic in einem früheren Aufruf lässt den Zustand stehen; weiterarbeiten statt abstürzen.
    let guard = shared.lock.write().unwrap_or_else(|e| e.into_inner());
    busy::acquired(site);
    Locked(guard)
}

/// Lesesperre: Mehrere Leser dürfen gleichzeitig, Änderungen warten. Ändert nichts, meldet also
/// auch nichts.
pub(crate) struct ReadGuard<'a>(RwLockReadGuard<'a, Inner>);

impl Drop for ReadGuard<'_> {
    fn drop(&mut self) {
        busy::released();
    }
}

impl std::ops::Deref for ReadGuard<'_> {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

/// Die Kern-Sperre nur zum Lesen.
#[track_caller]
pub(crate) fn read(shared: &Shared) -> ReadGuard<'_> {
    read_core(shared)
}

/// Wie [`read`], für den Kern selbst ([`Core::with_storage`]).
#[track_caller]
pub(crate) fn read_core(core: &Core) -> ReadGuard<'_> {
    let site = std::panic::Location::caller();
    let guard = core.lock.read().unwrap_or_else(|e| e.into_inner());
    busy::acquired(site);
    ReadGuard(guard)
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
        // Erst den neuen Stand veröffentlichen, dann die Sperre freigeben: Wer danach liest – auch
        // der Aufrufer selbst –, sieht die Änderung.
        let pending = self.guard.take().is_some_and(|g| {
            self.shared.publish(&g.0);
            !g.0.pending.is_empty()
        });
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

/// Griff der Abläufe aus `impala-app` (Sync- und Drive-Ablage) auf den Kern: dieselbe Sperre wie
/// [`ImpalaCore`], Änderungen werden beim Freigeben gemeldet.
#[derive(Clone)]
pub(crate) struct CoreHandle(pub(crate) Shared);

pub(crate) struct SessionRead<'a>(ReadGuard<'a>);
pub(crate) struct SessionWrite<'a>(CoreGuard<'a>);

impl std::ops::Deref for SessionRead<'_> {
    type Target = impala_app::Session;
    fn deref(&self) -> &impala_app::Session {
        &self.0.session
    }
}

impl std::ops::Deref for SessionWrite<'_> {
    type Target = impala_app::Session;
    fn deref(&self) -> &impala_app::Session {
        &self.0.session
    }
}

impl std::ops::DerefMut for SessionWrite<'_> {
    fn deref_mut(&mut self) -> &mut impala_app::Session {
        &mut self.0.session
    }
}

impl impala_app::SessionHandle for CoreHandle {
    type Read<'a> = SessionRead<'a>;
    type Write<'a> = SessionWrite<'a>;

    #[track_caller]
    fn read(&self) -> SessionRead<'_> {
        SessionRead(read(&self.0))
    }

    #[track_caller]
    fn write(&self) -> SessionWrite<'_> {
        SessionWrite(guard(&self.0))
    }

    fn with_storage<T>(&self, f: impl FnOnce(&impala_storage::SqliteStorage) -> T) -> T {
        self.0.with_storage(f)
    }

    fn with_state<T>(&self, f: impl FnOnce(&impala_model::State) -> T) -> T {
        f(self.0.view().model.state())
    }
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
    /// Mindestens eine Änderung kam von einem Werkzeug (App-KI, MCP) statt aus der Oberfläche: Ansichten,
    /// die eigene Eingaben selbst zeichnen (Heft), laden dann nach wie bei `remote`.
    pub tools: bool,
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
    /// Neu eingetroffene Dateien (`img:…`, `file:…`): Bilder nachladen, die auf sie warten ([`ImpalaCore::file`]).
    pub files: Vec<String>,
    /// Seiten, deren offene Ansicht schließen (Papierkorb, Archiv, endgültig gelöscht).
    pub closed_pages: Vec<String>,
}

impl From<impala_app::Changes> for Changes {
    fn from(c: impala_app::Changes) -> Self {
        Changes {
            everything: c.everything,
            remote: c.remote,
            tools: c.tools,
            pages: c.pages,
            pages_all: c.pages_all,
            pages_meta: c.pages_meta,
            cards: c.cards,
            cards_all: c.cards_all,
            chats: c.chats,
            chats_all: c.chats_all,
            decks: c.decks,
            reviews: c.reviews,
            grades: c.grades,
            learning_sessions: c.learning_sessions,
            home_articles: c.home_articles,
            settings: c.settings,
            workspaces: c.workspaces,
            heft_folders: c.heft_folders,
            ui: c.ui,
            hefte: c.hefte,
            heft_images: c.heft_images,
            files: c.files,
            closed_pages: c.closed_pages,
        }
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
        let changes = inner.take_changes();
        let Some(listener) = inner.listener.clone() else {
            return;
        };
        (Changes::from(changes), listener)
    };
    listener.on_changed(changes);
}

#[uniffi::export]
impl ImpalaCore {
    /// Meldet künftig jede Änderung (ersetzt einen früheren Empfänger; `None` meldet ab).
    pub fn set_change_listener(&self, listener: Option<Arc<dyn ChangeListener>>) {
        let mut inner = self.lock();
        inner.take_changes();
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
        assert!(!got[0].remote && !got[0].tools);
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
        assert!(got.iter().any(|c| c.pages_meta && c.tools && !c.remote && !c.pages.is_empty()), "{got:?}");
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

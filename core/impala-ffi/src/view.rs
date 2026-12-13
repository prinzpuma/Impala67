//! Lesen ohne Warten: Nach jeder Änderung veröffentlicht der Kern einen Schnappschuss ([`View`]),
//! und alles, was die Oberfläche liest, kommt daraus. Ein langer Schreiber (Sync-Import, Checkpoint,
//! Kompaktierung, Speicher-Kontrolle) hält die Oberfläche so nicht mehr auf – vorher wartete jeder
//! Lesezugriff auf die Kern-Sperre, und ein wartender Schreiber hielt auch alle neuen Leser an.
//!
//! Der Schnappschuss kostet fast nichts: Der Zustand ist geteilt ([`impala_shared::Shared`]) und
//! wird erst beim nächsten Ändern stückweise kopiert. Lesende sehen immer einen ganzen Stand nach
//! einer abgeschlossenen Änderung – auch die eigene: Veröffentlicht wird, bevor die Schreibsperre
//! frei wird, also bevor der ändernde Aufruf zurückkehrt.
//!
//! Was in der Datenbank statt im Zustand liegt (Dateien, Verlauf, vorgemerkte Konflikte), liest
//! [`Core::with_storage`] über eine eigene SQLite-Verbindung (WAL: Lesen blockiert Schreiben nicht).

use std::sync::{Arc, Mutex, MutexGuard, RwLock};

use impala_app::LoadSummary;
use impala_heft::{HeftDoc, HeftPage};
use impala_model::search::{NoteHit, NoteSearch};
use impala_model::{Card, ModelView, State};
use impala_storage::SqliteStorage;
use serde_json::Value;

use crate::{CoreError, Inner, invalid, not_found};

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Kern-Sperre, Schnappschuss und Lese-Verbindung; geteilt von [`crate::ImpalaCore`] und den
/// Hintergrund-Abläufen (Sync, Drive, KI).
pub(crate) struct Core {
    /// Zum Ändern (und für Abläufe, die die Datenbank brauchen: Sync, Drive, Checkpoint).
    pub(crate) lock: RwLock<Inner>,
    /// Neuester veröffentlichter Stand. Die Sperre darum gilt nur für das Austauschen des Zeigers.
    view: Mutex<Arc<View>>,
    /// Eigene Verbindung nur zum Lesen; `None` bei einer Datenbank im Speicher.
    reader: Option<Mutex<SqliteStorage>>,
}

impl Core {
    pub(crate) fn new(inner: Inner, reader: Option<SqliteStorage>) -> Core {
        let view = Mutex::new(Arc::new(View::of(&inner)));
        Core { lock: RwLock::new(inner), view, reader: reader.map(Mutex::new) }
    }

    /// Der neueste Stand; wartet nie auf die Kern-Sperre.
    pub(crate) fn view(&self) -> Arc<View> {
        Arc::clone(&locked(&self.view))
    }

    /// Neuen Stand veröffentlichen. Aufruf unter der Schreibsperre, am Ende jeder Änderung.
    pub(crate) fn publish(&self, inner: &Inner) {
        let next = Arc::new(View::of(inner));
        let old = std::mem::replace(&mut *locked(&self.view), next);
        // Den alten Stand erst außerhalb der kleinen Sperre freigeben.
        drop(old);
    }

    /// Datenbank lesen, ohne auf die Kern-Sperre zu warten (eigene Verbindung). Im Speicher gibt
    /// es keine zweite Verbindung: dann über die Lesesperre.
    pub(crate) fn with_storage<T>(&self, f: impl FnOnce(&SqliteStorage) -> T) -> T {
        match &self.reader {
            Some(reader) => f(&locked(reader)),
            None => f(&crate::changes::read_core(self).storage),
        }
    }
}

/// Ein unveränderlicher Stand zum Lesen.
pub(crate) struct View {
    pub(crate) model: ModelView,
    pub(crate) load: LoadSummary,
    /// Derselbe Such-Index wie in der Sitzung (gleicht sich selbst an den Stand an).
    search: Arc<Mutex<NoteSearch>>,
}

impl View {
    fn of(inner: &Inner) -> View {
        View { model: inner.model.view(), load: inner.load.clone(), search: inner.search_index() }
    }

    pub(crate) fn search(&self, query: &str, include_archived: bool) -> Vec<NoteHit> {
        locked(&self.search).search(&self.model, query, include_archived)
    }

    pub(crate) fn backlinks(&self, id: &str) -> Vec<String> {
        locked(&self.search).backlinks(&self.model, id)
    }
}

/// Lesehilfen, gleich für die Sitzung unter der Sperre ([`Inner`]) und den Schnappschuss ([`View`]).
pub(crate) trait StateReads {
    fn state(&self) -> &State;

    fn heft(&self, page_id: &str) -> Result<&HeftDoc, CoreError> {
        self.state().hefte.get(page_id).ok_or_else(|| invalid(format!("Kein Heft {page_id}")))
    }

    fn heft_page(&self, page_id: &str, heft_page_id: &str) -> Result<&HeftPage, CoreError> {
        self.heft(page_id)?
            .pages
            .iter()
            .find(|p| p.id == heft_page_id)
            .map(|p| &**p)
            .ok_or_else(|| invalid(format!("Keine Heftseite {heft_page_id}")))
    }

    fn card(&self, id: &str) -> Result<&Card, CoreError> {
        self.state().cards.get(id).ok_or_else(|| not_found("card", id))
    }

    /// Gespeicherter, nicht gelöschter Chat als Rohwerte: (Titel, erstellt, geändert, Nachrichten).
    fn chat_raw(&self, id: &str) -> Option<(String, String, String, Vec<Value>)> {
        let c = self.state().chat_sessions.get(id)?;
        if c.is_deleted() {
            return None;
        }
        let messages = match c.get("messages") {
            Some(Value::Array(a)) => a,
            _ => Vec::new(),
        };
        let text = |v: Option<Value>| crate::chats::text_of(v);
        Some((text(c.get("title")), text(c.get("created")), text(c.get("updated")), messages))
    }
}

impl StateReads for Inner {
    fn state(&self) -> &State {
        self.model.state()
    }
}

impl StateReads for View {
    fn state(&self) -> &State {
        self.model.state()
    }
}

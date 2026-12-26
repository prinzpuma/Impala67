//! Sitzung der nativen Apps: eine SQLite-Datei, das Modell daraus, Suche und Uhr. Die Sitzung
//! vergibt Event-IDs und Zeitstempel, schreibt jede eigene Änderung, bevor sie angewandt wird,
//! und sammelt, was sich geändert hat ([`Changes`]). Ohne UniFFI: Die Hülle `impala-ffi` übersetzt
//! nur Typen, die Abläufe lassen sich hier direkt testen.

mod changes;
mod conflicts;
mod drive_store;
mod error;
mod handle;
mod remote;
mod storage_care;
mod sync_store;
#[cfg(test)]
mod tests;
mod tools;

pub use changes::{Changes, content_only, probe_event};
pub use conflicts::open_conflicts;
pub use drive_store::{DriveAdapter, DriveClock};
pub use error::AppError;
pub use handle::SessionHandle;
pub use remote::{RemoteImport, load_aside};
pub use storage_care::storage_check;
pub use sync_store::SyncAdapter;

use impala_heft::HeftOp;
use impala_model::clock::Clock;
use std::sync::{Arc, Mutex};

use impala_model::search::{NoteHit, NoteSearch};
use impala_model::{Dispatched, LoadReport, Model};
use impala_storage::{Error, SqliteStorage, Storage};
use serde_json::{Value, json};

/// Wie der Start verlief (Diagnose).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoadSummary {
    pub event_count: u64,
    pub max_seq: u64,
    /// Nach dem Checkpoint (oder voll) abgespielte Events.
    pub replayed: u64,
    pub checkpoint_used: bool,
    /// Warum der Checkpoint nicht taugte (`missing`, `older-tail` …).
    pub checkpoint_reject: Option<String>,
}

/// Meta-Schlüssel der Geräte-ID (Sync-Client-ID, unterdrückt das eigene Echo).
const DEVICE_ID_KEY: &str = "deviceId";

/// Eine geöffnete Datenbank mit ihrem Zustand.
pub struct Session {
    pub storage: SqliteStorage,
    pub model: Model,
    /// Such-Cache unter eigener kleiner Sperre: Suchen geht auch unter einer Lesesperre der Sitzung
    /// und aus einem Schnappschuss ([`Session::search_index`]).
    search: Arc<Mutex<NoteSearch>>,
    pub clock: Clock,
    pub load: LoadSummary,
    /// Noch nicht gemeldete Änderungen.
    pub pending: Changes,
    /// Seit dem letzten sortierten Neuladen Fremd-Events außer der Reihe übernommen.
    pub remote_imported: bool,
    /// Verbundener Sync (ID, Empfänger): erfährt jedes eigene Event.
    sink: Option<(u64, LocalSink)>,
}

/// Empfänger eigener Events in Log-Form (der verbundene Sync).
pub type LocalSink = Box<dyn Fn(Value) + Send + Sync>;

impl Session {
    /// Öffnet die Sitzung und lädt den Zustand aus Checkpoint und Log.
    pub fn open(storage: SqliteStorage) -> Result<Session, Error> {
        let mut session = Session {
            storage,
            model: Model::new(),
            search: Arc::default(),
            clock: Clock::default(),
            load: LoadSummary::default(),
            pending: Changes::default(),
            remote_imported: false,
            sink: None,
        };
        session.reload()?;
        Ok(session)
    }

    /// Volltextsuche über Titel, Inhalt und Handschrift-Text (frischt den Index bei Bedarf auf).
    pub fn search(&self, query: &str, include_archived: bool) -> Vec<NoteHit> {
        self.search.lock().unwrap_or_else(|e| e.into_inner()).search(&self.model, query, include_archived)
    }

    /// Der Such-Cache selbst, geteilt mit Schnappschüssen: Ein Index, egal von wo gesucht wird.
    pub fn search_index(&self) -> Arc<Mutex<NoteSearch>> {
        Arc::clone(&self.search)
    }

    /// Seiten, die per `[[Titel]]` auf diese verweisen.
    pub fn backlinks(&self, id: &str) -> Vec<String> {
        self.search.lock().unwrap_or_else(|e| e.into_inner()).backlinks(&self.model, id)
    }

    /// Nur im Speicher (Tests, Vorschau).
    pub fn open_in_memory() -> Result<Session, Error> {
        Session::open(SqliteStorage::open_in_memory()?)
    }

    /// Dauerhafte Geräte-ID; beim ersten Aufruf angelegt.
    pub fn device_id(&mut self) -> String {
        if let Ok(Some(id)) = self.storage.meta(DEVICE_ID_KEY) {
            return id;
        }
        let id = uuid::Uuid::new_v4().to_string();
        // Scheitert das Speichern, gilt die ID nur bis zum nächsten Start (Echo-Unterdrückung leidet kurz).
        let _ = self.storage.apply(vec![impala_storage::Write::SetMeta(DEVICE_ID_KEY.into(), Some(id.clone()))]);
        id
    }

    /// Zustand aus Checkpoint und Log (neu) laden.
    pub fn reload(&mut self) -> Result<(), Error> {
        let now = self.clock.now();
        let (model, report) = Model::load(&mut self.storage, &now)?;
        self.replace_model(model, report);
        self.note_everything(false);
        Ok(())
    }

    /// Geladenes Modell einsetzen; liefert das bisherige.
    fn replace_model(&mut self, model: Model, report: LoadReport) -> Model {
        self.clock.observe(&report.max_time);
        let old = std::mem::replace(&mut self.model, model);
        *self.search.lock().unwrap_or_else(|e| e.into_inner()) = NoteSearch::new();
        self.load = LoadSummary {
            event_count: report.count,
            max_seq: report.max_seq,
            replayed: report.replayed as u64,
            checkpoint_used: report.checkpoint_used,
            checkpoint_reject: report.reject_reason.map(str::to_owned),
        };
        old
    }

    /// Eigene Events gehen ab jetzt an `sink` (ersetzt einen früheren Empfänger).
    pub fn connect_sink(&mut self, id: u64, sink: LocalSink) {
        self.sink = Some((id, sink));
    }

    /// Meldet den Empfänger `id` ab (ein neuerer bleibt verbunden).
    pub fn disconnect_sink(&mut self, id: u64) {
        if self.sink.as_ref().is_some_and(|(own, _)| *own == id) {
            self.sink = None;
        }
    }

    /// Eigenes, schon gespeichertes Event an den Sync melden (auch nach dem Einspielen eines Backups).
    pub fn to_sink(&self, event: Value) {
        if let Some((_, sink)) = &self.sink {
            sink(event);
        }
    }

    /// Eigene Änderung: schreiben, anwenden, vormerken, an den Sync geben. Liefert die Event-ID.
    pub fn dispatch(&mut self, kind: &str, payload: Value) -> Result<String, Error> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = self.clock.now();
        // Änderungsmeldung aus den kleinen Feldern; das große Heft-Bild wird nicht kopiert.
        let probe = probe_event(kind, &now, &id, &payload);
        let content = content_only(kind, &payload);
        let Dispatched { id, object } = self.model.dispatch(&mut self.storage, kind, payload, &id, &now)?;
        self.note_as(&probe, false, content);
        self.to_sink(Value::Object(object));
        Ok(id)
    }

    /// Diese Heft-Bilder aus Checkpoint oder Log nachladen (fehlende gelten als unbekannt).
    pub fn hydrate_heft_blobs(&mut self, hashes: &[String]) -> Result<bool, Error> {
        self.model.hydrate_heft_blobs(&self.storage, Some(hashes))
    }

    /// Eigene Heft-Änderung ohne Umweg über JSON. Der Sync bekommt die Kurzform (ohne die
    /// Operationen; `seq` verweist auf das gespeicherte Event).
    pub fn heft_ops(&mut self, page_id: &str, ops: Vec<HeftOp>) -> Result<(), Error> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = self.clock.now();
        let probe = probe_event("heftOps", &now, &id, &json!({ "pageId": page_id }));
        let seq = self.model.dispatch_heft_ops(&mut self.storage, page_id, ops, &id, &now)?;
        self.note_as(&probe, false, false);
        self.to_sink(json!({
            "id": id,
            "t": now,
            "type": "heftOps",
            "seq": seq,
            "payload": { "pageId": page_id }
        }));
        Ok(())
    }
}

/// Die Hülle teilt die Sitzung unter einer Lese-/Schreibsperre zwischen Threads.
const _: fn() = || {
    fn sync<T: Send + Sync>() {}
    sync::<Session>();
};

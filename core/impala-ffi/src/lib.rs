//! UniFFI-Hülle des Kerns für native Apps (Kotlin, Swift, C#). Anders als die WASM-Hülle hält sie
//! Speicher und Zustand selbst: [`ImpalaCore`] öffnet eine SQLite-Datei, lädt das Modell daraus,
//! vergibt Event-IDs und Zeitstempel und schreibt jede Änderung, bevor sie angewandt wird.
//! Die Plattform zeichnet nur und ruft grobe Funktionen; Daten wandern als einfache Datensätze.

mod ai;
mod ai_status;
mod ai_tools;
mod analysis;
mod busy;
mod card_ops;
mod card_transfer;
mod cards;
mod changes;
mod chats;
mod cloze;
mod commands;
mod conflicts;
mod daily;
mod database;
mod decks;
mod drive;
#[cfg(test)]
mod format_golden_tests;
mod graph;
mod heft;
mod heft_build;
mod heft_erase;
mod heft_export;
mod heft_history;
mod heft_images;
mod heft_items;
#[cfg(test)]
mod heft_items_tests;
mod heft_lasso;
mod heft_lasso_edit;
mod heft_library;
#[cfg(test)]
mod heft_workflow_tests;
mod markdown;
mod page_meta;
mod pages;
mod palette;
mod rag;
mod relative_time;
mod scan;
#[cfg(test)]
mod start_workflow_tests;
mod stats;
mod storage_care;
mod study_records;
mod subjects;
mod sync;
#[cfg(test)]
mod sync_workflow_tests;
mod telemetry;
mod ui;
mod zone;

mod views;
mod core_api;
pub use views::*;

use std::fmt;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use impala_model::search::NoteSearch;
use impala_model::{CheckpointSave, Model, Page};
use impala_storage::{ExportOptions, ImportOptions, SqliteStorage, Storage, StorageExt};
use serde_json::{Value, json};

use crate::changes::{ChangeListener, Changes, CoreGuard, guard};
use impala_model::clock::Clock;

uniffi::setup_scaffolding!();

/// Fehler des Kerns. Jede Art trägt `reason`, einen Satz zum Anzeigen; `NotFound` und `Rule`
/// sagen der App zusätzlich, was los ist, ohne den Text zu deuten.
#[derive(Debug, uniffi::Error)]
pub enum CoreError {
    /// Lesen/Schreiben der Datenbank ist fehlgeschlagen (auch: Schema einer neueren App-Version).
    Storage { reason: String },
    /// Ungültige Eingabe der Plattform (kaputtes JSON, falsche Zahl …).
    Invalid { reason: String },
    /// Das Angefragte gibt es nicht (mehr), z. B. auf einem anderen Gerät gelöscht. `what`: `page`,
    /// `card`, `deck`, `chat`, `conflict`, `folder`, `grade`, `learning_session`, `article`.
    NotFound { what: String, id: String, reason: String },
    /// Eine Regel verbietet die Änderung; nichts wurde verändert. `code`: `last_heft_page`,
    /// `conflict_copy_missing`, `conflict_loser_missing`.
    Rule { code: String, reason: String },
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            CoreError::Storage { reason }
            | CoreError::Invalid { reason }
            | CoreError::NotFound { reason, .. }
            | CoreError::Rule { reason, .. } => f.write_str(reason),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<impala_storage::Error> for CoreError {
    fn from(e: impala_storage::Error) -> Self {
        CoreError::Storage { reason: e.to_string() }
    }
}

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::Invalid { reason: message.into() }
}

/// `what` wie in [`CoreError::NotFound`]; der Text bleibt wie bisher („Unbekannte Seite …“).
fn not_found(what: &str, id: &str) -> CoreError {
    let label = match what {
        "page" => "Unbekannte Seite",
        "parent" => "Unbekannte Elternseite",
        "card" => "Unbekannte Karte",
        "grade" => "Unbekannte Note",
        "learning_session" => "Unbekannte Lernsitzung",
        "deck" => "Unbekannter Stapel",
        "chat" => "Unbekannter Chat",
        "conflict" => "Unbekannter Konflikt",
        "folder" => "Unbekannter Ordner",
        "article" => "Unbekannter Artikel",
        _ => "Unbekannt:",
    };
    let what = if what == "parent" { "page" } else { what };
    CoreError::NotFound { what: what.into(), id: id.into(), reason: format!("{label} {id}") }
}

fn rule(code: &str, reason: &str) -> CoreError {
    CoreError::Rule { code: code.into(), reason: reason.into() }
}

const LAST_HEFT_PAGE: &str = "Die letzte Seite eines Hefts lässt sich nicht löschen";

struct Inner {
    storage: SqliteStorage,
    model: Model,
    search: NoteSearch,
    clock: Clock,
    load: LoadInfo,
    /// Verbundener Sync (ID, Befehlskanal): erfährt jedes lokale Event.
    sync_tx: Option<(u64, Sender<sync::Cmd>)>,
    listener: Option<Arc<dyn ChangeListener>>,
    /// Noch nicht gemeldete Änderungen ([`changes::notify`]).
    pending: Changes,
    /// Seit dem letzten [`sync::settle_remote`] Fremd-Events übernommen.
    remote_imported: bool,
}

/// Zustand, den [`ImpalaCore`] und ein [`sync::CloudSync`] teilen.
type Shared = Arc<Mutex<Inner>>;

/// Meta-Schlüssel der Geräte-ID (Sync-Client-ID, unterdrückt das eigene Echo).
const DEVICE_ID_KEY: &str = "deviceId";

impl Inner {
    fn open(storage: SqliteStorage) -> Result<Inner, CoreError> {
        let load =
            LoadInfo { event_count: 0, max_seq: 0, replayed: 0, checkpoint_used: false, checkpoint_reject: None };
        let mut inner = Inner {
            storage,
            model: Model::new(),
            search: NoteSearch::new(),
            clock: Clock::default(),
            load,
            sync_tx: None,
            listener: None,
            pending: Changes::default(),
            remote_imported: false,
        };
        inner.reload()?;
        Ok(inner)
    }

    /// Dauerhafte Geräte-ID; beim ersten Aufruf angelegt.
    fn device_id(&mut self) -> String {
        if let Ok(Some(id)) = self.storage.meta(DEVICE_ID_KEY) {
            return id;
        }
        let id = uuid::Uuid::new_v4().to_string();
        // Scheitert das Speichern, gilt die ID nur bis zum nächsten Start (Echo-Unterdrückung leidet kurz).
        let _ = self.storage.apply(vec![impala_storage::Write::SetMeta(DEVICE_ID_KEY.into(), Some(id.clone()))]);
        id
    }

    /// Zustand aus Checkpoint und Log (neu) laden.
    fn reload(&mut self) -> Result<(), CoreError> {
        let now = self.clock.now();
        let (model, report) = Model::load(&mut self.storage, &now)?;
        self.clock.observe(&report.max_time);
        self.model = model;
        self.search = NoteSearch::new();
        self.load = LoadInfo {
            event_count: report.count,
            max_seq: report.max_seq,
            replayed: report.replayed as u64,
            checkpoint_used: report.checkpoint_used,
            checkpoint_reject: report.reject_reason.map(str::to_owned),
        };
        self.note_everything(false);
        Ok(())
    }

    fn dispatch(&mut self, kind: &str, payload: Value) -> Result<String, CoreError> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = self.clock.now();
        // Änderungsmeldung aus den kleinen Feldern; das große Heft-Bild wird nicht kopiert.
        let probe = changes::probe_event(kind, &now, &id, &payload);
        let content = changes::content_only(kind, &payload);
        let done = self.model.dispatch(&mut self.storage, kind, payload, &id, &now)?;
        self.note_as(&probe, false, content);
        if let Some((_, tx)) = &self.sync_tx {
            let _ = tx.send(sync::Cmd::Local(Value::Object(done.object)));
        }
        Ok(done.id)
    }
}

/// Der Kern einer nativen App: eine Datenbank, ein Zustand. Alle Methoden sind threadsicher
/// (intern serialisiert); lange Aufrufe (Öffnen, Import, Export) gehören in einen Hintergrund-Thread.
#[derive(uniffi::Object)]
pub struct ImpalaCore {
    inner: Shared,
}

impl ImpalaCore {
    fn new(inner: Inner) -> Arc<Self> {
        Arc::new(ImpalaCore { inner: Arc::new(Mutex::new(inner)) })
    }

    #[track_caller]
    fn lock(&self) -> CoreGuard<'_> {
        guard(&self.inner)
    }

    fn shared(&self) -> Shared {
        self.inner.clone()
    }

    /// Beliebiges Event (`kind` wie im Log, `payload_json` als JSON-Text); liefert die Event-ID.
    /// Nur für Rust (Tests, Messungen): Die Apps bekommen für jede Änderung eine eigene Methode.
    pub fn dispatch(&self, kind: String, payload_json: String) -> Result<String, CoreError> {
        let payload = if payload_json.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&payload_json).map_err(|e| invalid(format!("Payload: {e}")))?
        };
        self.lock().dispatch(&kind, payload)
    }

    /// `pageCreate`; `kind`: `Some("heft")` für ein Heft. Ohne `workspace_id` gilt der der
    /// Elternseite, sonst `default`.
    fn create_page_of_kind(
        &self,
        title: String,
        content: String,
        parent_id: Option<String>,
        workspace_id: Option<String>,
        kind: Option<&str>,
    ) -> Result<String, CoreError> {
        let mut inner = self.lock();
        let parent = parent_id.filter(|p| !p.is_empty());
        if let Some(p) = &parent
            && !inner.model.state().pages.contains_key(p)
        {
            return Err(not_found("parent", p));
        }
        let workspace = workspace_id
            .filter(|w| !w.is_empty())
            .or_else(|| {
                parent.as_ref().and_then(|p| inner.model.state().pages.get(p)).map(|p| p.workspace().to_owned())
            })
            .unwrap_or_else(|| "default".to_owned());
        let id = uuid::Uuid::new_v4().to_string();
        let mut payload =
            json!({ "id": id, "title": title, "content": content, "parentId": parent, "workspaceId": workspace });
        if let Some(kind) = kind {
            payload["kind"] = Value::from(kind);
        }
        inner.dispatch("pageCreate", payload)?;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seiten_anlegen_aendern_suchen() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let root = core.create_page("Mathe".into(), "Analysis".into(), None, None).unwrap();
        let child = core.create_page("Integrale".into(), "Riemann-Summe".into(), Some(root.clone()), None).unwrap();
        core.update_page(child.clone(), None, Some("Riemann-Summe und Stammfunktion".into())).unwrap();

        let roots = core.children_of(None, None);
        assert_eq!(roots.iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["Mathe"]);
        let kids = core.children_of(Some(root.clone()), None);
        assert_eq!(kids[0].id, child);
        // Index liefert dieselben Listen wie die Einzelabfrage.
        let index = core.page_children_index();
        let of =
            |parent: Option<&str>| index.iter().find(|l| l.parent_id.as_deref() == parent).map(|l| l.pages.clone());
        assert_eq!(of(None), Some(roots.clone()));
        assert_eq!(of(Some(&root)), Some(kids.clone()));
        assert_eq!(core.ancestors_of(child.clone())[0].id, root);
        let detail = core.page(child.clone()).unwrap();
        assert_eq!(detail.content, "Riemann-Summe und Stammfunktion");
        assert_eq!(detail.summary.kind, PageKind::Note);
        assert_eq!(core.search("stammfunktion".into(), false)[0].page_id, child);

        core.trash_page(child.clone()).unwrap();
        assert!(core.children_of(Some(root), None).is_empty());
        assert_eq!(core.trashed_pages()[0].id, child);
    }

    #[test]
    fn bilder_und_dateien() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let img = core.add_file(vec![1, 2, 3], "image/png".into(), "a.png".into()).unwrap();
        let pdf = core.add_file(vec![4], "application/pdf".into(), "b.pdf".into()).unwrap();
        assert!(img.starts_with("img:") && pdf.starts_with("file:"));
        let f = core.file(img).unwrap().unwrap();
        assert_eq!((f.bytes, f.mime.as_str(), f.name.as_str()), (vec![1, 2, 3], "image/png", "a.png"));
        assert!(core.file("img:fehlt".into()).unwrap().is_none());
        let heft = core.create_heft("H".into(), None, None).unwrap();
        let cover = core.set_cover_image(heft.clone(), vec![9], "image/jpeg".into(), "c.jpg".into()).unwrap();
        assert!(cover.starts_with("cover:"));
        let pg = core.page(heft).unwrap().summary;
        assert_eq!((pg.cover_img.as_deref(), pg.cover.as_str()), (Some(cover.as_str()), ""));
        assert_eq!(core.file(cover).unwrap().unwrap().bytes, [9]);
        assert!(core.set_cover_image("fehlt".into(), vec![1], "image/png".into(), String::new()).is_err());
    }

    #[test]
    fn unbekannte_seiten_und_kaputtes_json() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let err = core.update_page("x".into(), Some("t".into()), None).unwrap_err();
        assert!(matches!(&err, CoreError::NotFound { what, id, .. } if what == "page" && id == "x"));
        assert_eq!(err.to_string(), "Unbekannte Seite x");
        let err = core.create_page("t".into(), "".into(), Some("x".into()), None).unwrap_err();
        assert!(matches!(&err, CoreError::NotFound { what, .. } if what == "page"));
        assert_eq!(err.to_string(), "Unbekannte Elternseite x");
        assert!(matches!(core.dispatch("pageCreate".into(), "{".into()), Err(CoreError::Invalid { .. })));
        assert!(core.page("x".into()).is_none());
    }

    #[test]
    fn datei_neu_oeffnen_und_checkpoint() {
        let dir = std::env::temp_dir().join(format!("impala-ffi-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("impala.db").to_string_lossy().into_owned();
        let id = {
            let core = ImpalaCore::open(path.clone()).unwrap();
            let id = core.create_page("Notiz".into(), "Text".into(), None, None).unwrap();
            assert_eq!(core.save_checkpoint().unwrap(), CheckpointResult::Written);
            assert_eq!(core.save_checkpoint().unwrap(), CheckpointResult::Unchanged);
            core.update_page(id.clone(), Some("Notiz 2".into()), None).unwrap();
            id
        };
        let core = ImpalaCore::open(path).unwrap();
        let info = core.load_info();
        assert!(info.checkpoint_used);
        assert_eq!(info.replayed, 1);
        assert_eq!(core.page(id).unwrap().summary.title, "Notiz 2");
        drop(core);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn export_und_import_zwischen_geraeten() {
        let a = ImpalaCore::open_in_memory().unwrap();
        let id = a.create_page("Von A".into(), "Inhalt".into(), None, None).unwrap();
        let json = a.export_json(true).unwrap();

        let b = ImpalaCore::open_in_memory().unwrap();
        let first = b.import_json(json.clone()).unwrap();
        assert_eq!(first.added, 1);
        assert_eq!(b.page(id.clone()).unwrap().content, "Inhalt");
        assert_eq!(b.import_json(json).unwrap().added, 0);
        // Neue Zeitstempel liegen nach den importierten.
        b.update_page(id.clone(), Some("Auf B".into()), None).unwrap();
        assert_eq!(b.page(id).unwrap().summary.title, "Auf B");
    }
}

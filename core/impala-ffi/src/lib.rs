//! UniFFI-Hülle des Kerns für native Apps (Kotlin, Swift, C#). Anders als die WASM-Hülle hält sie
//! Speicher und Zustand selbst: [`ImpalaCore`] öffnet eine SQLite-Datei, lädt das Modell daraus,
//! vergibt Event-IDs und Zeitstempel und schreibt jede Änderung, bevor sie angewandt wird.
//! Die Plattform zeichnet nur und ruft grobe Funktionen; Daten wandern als einfache Datensätze.

mod ai;
mod ai_changes;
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
mod cover_web;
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
mod heft_object_edit;
mod heft_shape_edit;
#[cfg(test)]
mod heft_workflow_tests;
mod home;
mod icon;
mod markdown;
mod media;
mod page_meta;
mod pages;
mod palette;
mod rag;
mod relative_time;
mod scan;
mod settings;
#[cfg(test)]
mod start_workflow_tests;
mod stats;
mod storage_care;
mod study;
mod study_records;
mod subjects;
mod sync;
#[cfg(test)]
mod sync_workflow_tests;
mod tab_nav;
mod telemetry;
mod trash;
mod ui;
mod zip;
mod zone;

mod core_api;
mod view;
#[cfg(test)]
mod view_tests;
mod views;
pub use heft_items::HeftSelection;
pub use views::*;

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};

use impala_app::Session;
use impala_model::command::NewPage;
use impala_model::learning_totals::DayTotals;
use impala_model::study_log::StudyHints;
use impala_model::{CheckpointSave, Page};
use impala_storage::{ExportOptions, ImportOptions, SqliteStorage, Storage, StorageExt};
use serde_json::{Value, json};

use crate::changes::{ChangeListener, CoreGuard, ReadGuard, guard};
use crate::view::{Core, View};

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

impl From<impala_app::AppError> for CoreError {
    fn from(e: impala_app::AppError) -> Self {
        match e {
            impala_app::AppError::Storage(e) => e.into(),
            impala_app::AppError::Rule(r) => commands::rule_error(r),
            impala_app::AppError::Blocked { code, message } => rule(code, message),
        }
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

/// Die Sitzung ([`Session`] aus `impala-app`) plus der Rückruf der App (nur die Hülle kennt ihn). Felder und Methoden der Sitzung erreicht man direkt (`Deref`).
struct Inner {
    session: Session,
    listener: Option<Arc<dyn ChangeListener>>,
    heft_undo: HashMap<String, impala_heft::undo::UndoStack>,
    heft_clipboard: Option<impala_heft::edit::HeftClipboard>,
}

/// Zustand, den [`ImpalaCore`] und ein [`sync::CloudSync`] teilen: Sperre plus Schnappschuss ([`Core`]).
type Shared = Arc<Core>;

impl std::ops::Deref for Inner {
    type Target = Session;
    fn deref(&self) -> &Session {
        &self.session
    }
}

impl std::ops::DerefMut for Inner {
    fn deref_mut(&mut self) -> &mut Session {
        &mut self.session
    }
}

impl Inner {
    fn open(storage: SqliteStorage) -> Result<Inner, CoreError> {
        Ok(Inner { session: Session::open(storage)?, listener: None, heft_undo: HashMap::new(), heft_clipboard: None })
    }

    fn dispatch(&mut self, kind: &str, payload: Value) -> Result<String, CoreError> {
        Ok(self.session.dispatch(kind, payload)?)
    }
}

/// Der Kern einer nativen App: eine Datenbank, ein Zustand. Alle Methoden sind threadsicher:
/// Ändern nacheinander, Lesen aus dem neuesten Schnappschuss ohne Warten ([`view`]). Lange Aufrufe
/// (Öffnen, Import, Export) gehören trotzdem in einen Hintergrund-Thread.
#[derive(uniffi::Object)]
pub struct ImpalaCore {
    inner: Shared,
    /// Tagessummen der Lernzeit, zwischen den Abfragen gehalten ([`DayTotals`]).
    day_totals: Mutex<DayTotals>,
    /// Hinweise während des Lernens (Ehrlichkeit, Pause), über die Sitzungen hinweg gemerkt.
    study_hints: Mutex<StudyHints>,
}

impl ImpalaCore {
    /// `reader`: zweite Verbindung derselben Datei nur zum Lesen ([`Core::with_storage`]).
    fn new(inner: Inner, reader: Option<SqliteStorage>) -> Arc<Self> {
        Arc::new(ImpalaCore { inner: Arc::new(Core::new(inner, reader)), day_totals: Mutex::default(), study_hints: Mutex::default() })
    }

    #[track_caller]
    fn lock(&self) -> CoreGuard<'_> {
        guard(&self.inner)
    }

    /// Lesen: der neueste Schnappschuss, ohne auf die Kern-Sperre zu warten.
    fn read(&self) -> Arc<View> {
        self.inner.view()
    }

    /// Unter der Lesesperre (nur, wer neben dem Zustand die Datenbank der Sitzung braucht, z. B.
    /// die Checkpoint-Vorbereitung). Für Oberflächen-Abfragen [`Self::read`] nehmen.
    #[track_caller]
    fn read_locked(&self) -> ReadGuard<'_> {
        changes::read(&self.inner)
    }

    /// Datenbank lesen ohne die Kern-Sperre (Dateien, Verlauf, Konflikte).
    fn with_storage<T>(&self, f: impl FnOnce(&SqliteStorage) -> T) -> T {
        self.inner.with_storage(f)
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
        let id = uuid::Uuid::new_v4().to_string();
        let page = NewPage {
            id: id.clone(),
            title,
            content,
            parent: parent_id,
            workspace: workspace_id,
            kind: kind.map(str::to_owned),
        };
        self.run_command(page)?;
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

        let page = core.import_pdf_page("Skript.pdf".into(), vec![7, 7]).unwrap();
        let detail = core.page(page).unwrap();
        assert_eq!(detail.summary.title, "Skript");
        let pdf = detail.summary.pdf_id.unwrap();
        assert!(pdf.starts_with("file:"));
        let f = core.file(pdf).unwrap().unwrap();
        assert_eq!((f.bytes, f.mime.as_str(), f.name.as_str()), (vec![7, 7], "application/pdf", "Skript.pdf"));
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

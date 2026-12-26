//! Exportierte Methoden des Kerns: Laden, Seiten, Suche, Checkpoint, Import/Export.

use super::*;
use impala_model::CheckpointPrep;
use impala_model::command::{NewPdfPage, PageCommand, PageSave};

use crate::commands::rule_error;

/// Datei mit Name, Größe und Typ ablegen (wie `DB.putBlob` der PWA).
pub(crate) fn put_file(inner: &mut Inner, id: &str, bytes: Vec<u8>, mime: &str, name: &str) -> Result<(), CoreError> {
    let meta = json!({ "name": name, "size": bytes.len(), "type": mime });
    let blob = impala_storage::Blob { bytes, meta: Some(meta) };
    inner.storage.apply(vec![impala_storage::Write::PutBlob(id.to_owned(), blob)])?;
    Ok(())
}

#[uniffi::export]
impl ImpalaCore {
    /// Öffnet (oder legt an) die Datenbank unter `db_path` und lädt den Zustand.
    #[uniffi::constructor]
    pub fn open(db_path: String) -> Result<Arc<Self>, CoreError> {
        let inner = Inner::open(SqliteStorage::open(&db_path)?)?;
        // Erst nach dem Öffnen (Schema angelegt bzw. geprüft). Ohne zweite Verbindung geht es auch,
        // nur liest die Oberfläche Dateien dann unter der Kern-Sperre.
        let reader = SqliteStorage::open(&db_path).ok();
        Ok(ImpalaCore::new(inner, reader))
    }

    /// Nur im Speicher (Tests, Vorschau).
    #[uniffi::constructor]
    pub fn open_in_memory() -> Result<Arc<Self>, CoreError> {
        Ok(ImpalaCore::new(Inner::open(SqliteStorage::open_in_memory()?)?, None))
    }

    pub fn load_info(&self) -> LoadInfo {
        let l = self.read().load.clone();
        LoadInfo {
            event_count: l.event_count,
            max_seq: l.max_seq,
            replayed: l.replayed,
            checkpoint_used: l.checkpoint_used,
            checkpoint_reject: l.checkpoint_reject,
        }
    }

    /// Versatz der Geräteuhr gegen einen Server in ms (positiv = Gerät geht vor).
    pub fn set_clock_offset(&self, ms: i64) {
        self.lock().clock.set_offset(ms);
    }

    /// Neue Notiz; liefert ihre ID. Ohne `workspace_id` gilt der der Elternseite, sonst `default`.
    pub fn create_page(
        &self,
        title: String,
        content: String,
        parent_id: Option<String>,
        workspace_id: Option<String>,
    ) -> Result<String, CoreError> {
        self.create_page_of_kind(title, content, parent_id, workspace_id, None)
    }

    /// Titel und/oder Inhalt einer Seite ändern (`None` = unverändert).
    pub fn update_page(&self, id: String, title: Option<String>, content: Option<String>) -> Result<(), CoreError> {
        self.run_command(PageCommand::Edit { id, title, content })
    }

    /// Aus einem offenen Editor speichern. `base`: Stand, von dem er ausging. Fremde Änderungen seither
    /// werden zusammengeführt, bei Überlappung bleiben sie als Konfliktkopie erhalten. `true`: Der
    /// gespeicherte Text weicht vom übergebenen ab, der Editor muss ihn neu lesen.
    pub fn save_page(
        &self,
        id: String,
        title: Option<String>,
        content: Option<String>,
        base: String,
    ) -> Result<bool, CoreError> {
        let mut inner = self.lock();
        let copy_id = uuid::Uuid::new_v4().to_string();
        let save = PageSave { id: id.clone(), title, content: content.clone(), base, copy_id };
        let events = save.events(inner.model.state()).map_err(rule_error)?;
        inner.run_events(events)?;
        let stored = inner.model.state().pages.get(&id).map(|p| p.content());
        Ok(content.is_some_and(|c| stored != Some(c.as_str())))
    }

    /// Seite in den Papierkorb.
    pub fn trash_page(&self, id: String) -> Result<(), CoreError> {
        self.run_command(PageCommand::Trash { id })
    }

    pub fn page(&self, id: String) -> Option<PageDetail> {
        let inner = self.read();
        let state = inner.model.state();
        let pg = state.pages.get(&id)?;
        Some(PageDetail {
            summary: summary(pg),
            content: pg.content().to_owned(),
            trashed: pg.is_trashed(),
            archived: state.is_page_archived(&id),
        })
    }

    /// Sichtbare Unterseiten in Seitenleisten-Reihenfolge; ohne `parent_id` die Wurzeln von `workspace_id`.
    pub fn children_of(&self, parent_id: Option<String>, workspace_id: Option<String>) -> Vec<PageSummary> {
        let inner = self.read();
        summaries(inner.model.state().children_of(parent_id.as_deref(), workspace_id.as_deref(), None))
    }

    /// Alle sichtbaren Kinderlisten auf einmal (je Elternseite und Workspace, Seitenleisten-
    /// Reihenfolge): für Seitenbaum und Bibliothek. Je Knoten [`Self::children_of`] zu rufen
    /// durchsucht jedes Mal alle Seiten, der ganze Baum kostete so quadratisch viel.
    pub fn page_children_index(&self) -> Vec<ChildList> {
        let inner = self.read();
        inner
            .model
            .state()
            .sidebar_children()
            .into_iter()
            .map(|((parent, ws), kids)| ChildList {
                parent_id: (!parent.is_empty()).then(|| parent.to_owned()),
                workspace_id: ws.to_owned(),
                pages: summaries(kids),
            })
            .collect()
    }

    /// Elternkette (Wurzel zuerst) für Brotkrumen.
    pub fn ancestors_of(&self, id: String) -> Vec<PageSummary> {
        summaries(self.read().model.state().ancestors_of(&id))
    }

    /// Alle Seiten außerhalb von Papierkorb und Archiv, zuletzt geänderte zuerst.
    pub fn recent_pages(&self, limit: u32) -> Vec<PageSummary> {
        let inner = self.read();
        inner.model.recent_pages(limit as usize, |_| true).into_iter().map(summary).collect()
    }

    /// Kopfdaten (ohne Inhalt) der Seiten `ids` in dieser Reihenfolge; unbekannte und gelöschte fehlen.
    /// Für die Tab-Leiste: je Änderung nur Titel und Icon statt jeder offenen Seite samt Inhalt.
    pub fn page_summaries(&self, ids: Vec<String>) -> Vec<PageSummary> {
        let inner = self.read();
        let state = inner.model.state();
        ids.iter().filter_map(|id| state.pages.get(id)).filter(|p| !p.is_trashed()).map(summary).collect()
    }

    /// Link-Menü (`[[`, `openLinkMenu` der PWA): höchstens `limit` zuletzt bearbeitete aktive Seiten außer
    /// `exclude`, deren Titel `query` enthält (ohne Groß-/Kleinschreibung).
    pub fn link_candidates(&self, query: String, exclude: String, limit: u32) -> Vec<PageSummary> {
        let inner = self.read();
        let q = query.to_lowercase();
        summaries(inner.model.recent_pages(limit as usize, |p| {
            p.id() != exclude && (q.is_empty() || p.title().to_lowercase().contains(&q))
        }))
    }

    pub fn trashed_pages(&self) -> Vec<PageSummary> {
        summaries(self.read().model.state().trashed_pages())
    }

    pub fn workspaces(&self) -> Vec<WorkspaceInfo> {
        let inner = self.read();
        inner
            .model
            .state()
            .workspaces
            .iter()
            .map(|(id, w)| WorkspaceInfo { id: id.clone(), name: w.name.clone().unwrap_or_default() })
            .collect()
    }

    /// Volltextsuche über Titel, Inhalt und Handschrift-Text.
    pub fn search(&self, query: String, include_archived: bool) -> Vec<SearchHit> {
        let inner = self.read();
        let hits = inner.search(&query, include_archived);
        let pages = &inner.model.state().pages;
        hits.into_iter()
            .map(|h| SearchHit {
                title: pages.get(&h.id).map(|p| p.title().to_owned()).unwrap_or_default(),
                page_id: h.id,
                snippet: h.snippet,
                score: h.score,
            })
            .collect()
    }

    /// Start-Schnappschuss schreiben (beim Wechsel in den Hintergrund oder nach vielen Änderungen).
    /// Verdichtet vorher den Log, wenn fällig (wie `compactLocalIfDue` der PWA nach dem Sync): Das
    /// liest den ganzen Log und hält die Kern-Sperre, gehört also nicht in einen Sync-Durchgang,
    /// während die Oberfläche bedient wird. Fehler beim Verdichten sind harmlos und werden übersprungen.
    pub fn save_checkpoint(&self) -> Result<CheckpointResult, CoreError> {
        if self.with_storage(|st| st.compact_due()).unwrap_or(false) {
            let _ = self.lock().compact_local(false);
        }
        // Lernplan an neue Bewertungen anpassen, wenn fällig: rechnen ohne Sperre.
        let adapted = self.read().model.state().adapt_plan();
        if let Some(event) = adapted {
            self.lock().run_events([event])?;
        }
        // Prüfen und Serialisieren (bei einem großen geänderten Heft der teure Teil) komplett
        // außerhalb der Kern-Sperre: Die Oberfläche liest und schreibt derweil weiter. Geschrieben
        // wird danach exklusiv; hat sich dazwischen etwas geändert, bereitet `commit_checkpoint`
        // neu vor.
        let snapshot = self.read_locked().model.checkpoint_snapshot();
        let prepared = self.with_storage(|st| snapshot.prepare(st))?;
        let saved = match prepared {
            // Zwischen Schnappschuss und Prüfung kam ein eigenes Event dazu: kein fremdes Log, sondern
            // ein überholter Schnappschuss. Dann unter der Sperre neu, wie in `commit_checkpoint`.
            CheckpointPrep::Done(CheckpointSave::Stale) => {
                let mut guard = self.lock();
                let inner = &mut guard.session;
                inner.model.save_checkpoint(&mut inner.storage)?
            }
            CheckpointPrep::Done(result) => result,
            CheckpointPrep::Draft(draft) => {
                let mut guard = self.lock();
                let inner = &mut guard.session;
                inner.model.commit_checkpoint(&mut inner.storage, draft)?
            }
        };
        Ok(match saved {
            CheckpointSave::Written => CheckpointResult::Written,
            CheckpointSave::Unchanged => CheckpointResult::Unchanged,
            CheckpointSave::OutOfOrder => CheckpointResult::OutOfOrder,
            CheckpointSave::Stale => CheckpointResult::Stale,
        })
    }

    /// Bild oder Datei speichern; liefert die ID für den Seiteninhalt (`img:…` für Bilder, sonst
    /// `file:…`, wie im Editor der PWA). Der Sync überträgt sie mit der nächsten Seitenänderung.
    pub fn add_file(&self, bytes: Vec<u8>, mime: String, name: String) -> Result<String, CoreError> {
        let prefix = if mime.starts_with("image/") { "img:" } else { "file:" };
        let id = format!("{prefix}{}", uuid::Uuid::new_v4());
        put_file(&mut self.lock(), &id, bytes, &mime, &name)?;
        Ok(id)
    }

    /// PDF als Notiz-Seite (`PDFS.ingest` der PWA ohne KI): speichert die Datei (`file:…`) und legt
    /// eine Wurzelseite mit `pdfId` und Platzhalter-Zusammenfassung an. Liefert die Seiten-ID.
    pub fn import_pdf_page(&self, name: String, bytes: Vec<u8>) -> Result<String, CoreError> {
        let id = uuid::Uuid::new_v4().to_string();
        let pdf_id = format!("file:{}", uuid::Uuid::new_v4());
        let mut inner = self.lock();
        put_file(&mut inner, &pdf_id, bytes, "application/pdf", &name)?;
        inner.run_command(NewPdfPage { id: id.clone(), file_name: name, pdf_id })?;
        Ok(id)
    }

    /// Eigenes Bild als Cover der Seite bzw. des Hefts (wie `btnLibCoverUpload` in web/library.js):
    /// Blob `cover:…` speichern und `coverImg` setzen; die gewählte Farbe entfällt.
    pub fn set_cover_image(
        &self,
        page_id: String,
        bytes: Vec<u8>,
        mime: String,
        name: String,
    ) -> Result<String, CoreError> {
        let mut inner = self.lock();
        let id = format!("cover:{}", uuid::Uuid::new_v4());
        // Erst prüfen (Seite vorhanden), dann den Blob speichern, dann das Event schreiben.
        let event = inner.command_event(&PageCommand::SetCoverImage { id: page_id, image: id.clone() })?;
        put_file(&mut inner, &id, bytes, &mime, &name)?;
        inner.run_events(event)?;
        Ok(id)
    }

    /// Gespeichertes Bild bzw. Datei (`img:…`, `file:…`); `None`, solange es noch nicht geladen ist.
    pub fn file(&self, id: String) -> Result<Option<FileData>, CoreError> {
        let blob = self.with_storage(|st| st.blob(&id))?;
        Ok(blob.map(|b| {
            let mime = b.mime().to_owned();
            let name = b.meta.as_ref().and_then(|m| m.get("name")).and_then(Value::as_str).unwrap_or("").to_owned();
            FileData { bytes: b.bytes, mime, name }
        }))
    }

    /// Export im Format der PWA (`exportAll`), Geheimnisse entfernt.
    pub fn export_json(&self, include_blobs: bool) -> Result<String, CoreError> {
        let exported_at = self.lock().clock.now();
        let opts = ExportOptions { include_blobs, redact_secrets: true, exported_at };
        // Eigene Verbindung statt Kern-Sperre: Mit allen Dateien dauert das Sekunden, solange stünde jede Eingabe.
        let own = self.with_storage(|st| st.reopen());
        Ok(match own {
            Some(st) => st.export_all(&opts)?,
            None => self.with_storage(|st| st.export_all(&opts))?,
        })
    }

    /// Export der PWA (oder eines anderen Geräts) einspielen; danach ist der Zustand neu geladen.
    pub fn import_json(&self, json: String) -> Result<ImportSummary, CoreError> {
        // Lesen vor der Sperre: Die Oberfläche wartet nur auf Prüfen, Schreiben und Neuladen.
        let data: Value = serde_json::from_str(&json).map_err(|e| invalid(e.to_string()))?;
        drop(json);
        let mut inner = self.lock();
        let prepared = inner.storage.prepare_import(&data, &ImportOptions::default())?;
        let report = inner.storage.commit_import(prepared)?;
        for ev in &report.imported {
            if let Some(t) = ev.get("t").and_then(Value::as_str) {
                inner.clock.observe(t);
            }
        }
        // Neu laden statt einzeln anwenden: Importierte Events können älter sein als vorhandene.
        // Kam kein Event dazu (Sicherung schon eingespielt), bleibt der Zustand, wie er ist.
        if report.added > 0 {
            inner.reload()?;
            // Wie eigene Änderungen hochladen: Verweise auf Dateien alle melden (gleicht die Dateien ab),
            // vom Rest genügt ein Event für den Durchgang.
            let (files, other): (Vec<_>, Vec<_>) = report
                .imported
                .into_iter()
                .map(Value::Object)
                .filter(|ev| !impala_sync::wire::is_ui_state(ev))
                .partition(|ev| !impala_sync::blobs::blob_refs_in_event(ev).is_empty());
            for ev in files.into_iter().chain(other.into_iter().next()) {
                inner.to_sink(ev);
            }
        }
        Ok(ImportSummary {
            added: report.added as u64,
            malformed: report.malformed as u64,
            bad_blobs: report.bad_blobs as u64,
        })
    }

    /// Seiten-Reset (`DB.clearPages`): Seiten- und Heft-Events, Vektoren und Dateien entfernen;
    /// Einstellungen, Chats und Karteikarten bleiben. Ein lokaler Neuanfang, kein Sync-Reset.
    pub fn clear_pages(&self) -> Result<(), CoreError> {
        let mut inner = self.lock();
        inner.mark_drive_log_reset().map_err(|e| CoreError::Storage { reason: e.0 })?;
        inner.storage.clear_pages()?;
        inner.reload()?;
        Ok(())
    }
}

//! Exportierte Methoden des Kerns: Laden, Seiten, Suche, Checkpoint, Import/Export.

use super::*;

#[uniffi::export]
impl ImpalaCore {
    /// Öffnet (oder legt an) die Datenbank unter `db_path` und lädt den Zustand.
    #[uniffi::constructor]
    pub fn open(db_path: String) -> Result<Arc<Self>, CoreError> {
        Ok(ImpalaCore::new(Inner::open(SqliteStorage::open(&db_path)?)?))
    }

    /// Nur im Speicher (Tests, Vorschau).
    #[uniffi::constructor]
    pub fn open_in_memory() -> Result<Arc<Self>, CoreError> {
        Ok(ImpalaCore::new(Inner::open(SqliteStorage::open_in_memory()?)?))
    }

    pub fn load_info(&self) -> LoadInfo {
        self.lock().load.clone()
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
        let mut inner = self.lock();
        if !inner.model.state().pages.contains_key(&id) {
            return Err(not_found("page", &id));
        }
        let mut patch = serde_json::Map::new();
        if let Some(t) = title {
            patch.insert("title".into(), Value::from(t));
        }
        if let Some(c) = content {
            patch.insert("content".into(), Value::from(c));
        }
        if patch.is_empty() {
            return Ok(());
        }
        inner.dispatch("pageUpdate", json!({ "id": id, "patch": patch }))?;
        Ok(())
    }

    /// Seite in den Papierkorb.
    pub fn trash_page(&self, id: String) -> Result<(), CoreError> {
        self.lock().dispatch("pageTrash", json!({ "id": id }))?;
        Ok(())
    }

    pub fn page(&self, id: String) -> Option<PageDetail> {
        let inner = self.lock();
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
        let inner = self.lock();
        summaries(inner.model.state().children_of(parent_id.as_deref(), workspace_id.as_deref(), None))
    }

    /// Alle sichtbaren Kinderlisten auf einmal (je Elternseite und Workspace, Seitenleisten-
    /// Reihenfolge): für Seitenbaum und Bibliothek. Je Knoten [`Self::children_of`] zu rufen
    /// durchsucht jedes Mal alle Seiten, der ganze Baum kostete so quadratisch viel.
    pub fn page_children_index(&self) -> Vec<ChildList> {
        let inner = self.lock();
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
        summaries(self.lock().model.state().ancestors_of(&id))
    }

    /// Alle Seiten außerhalb von Papierkorb und Archiv, zuletzt geänderte zuerst.
    pub fn recent_pages(&self, limit: u32) -> Vec<PageSummary> {
        let inner = self.lock();
        inner
            .model
            .recent_pages(limit as usize, |_| true)
            .into_iter()
            .map(|p| {
                let mut s = summary(p);
                let upd = inner.model.page_updated(p);
                if upd > s.updated.as_str() {
                    s.updated = upd.to_owned();
                }
                s
            })
            .collect()
    }

    /// Kopfdaten (ohne Inhalt) der Seiten `ids` in dieser Reihenfolge; unbekannte und gelöschte fehlen.
    /// Für die Tab-Leiste: je Änderung nur Titel und Icon statt jeder offenen Seite samt Inhalt.
    pub fn page_summaries(&self, ids: Vec<String>) -> Vec<PageSummary> {
        let inner = self.lock();
        let state = inner.model.state();
        ids.iter().filter_map(|id| state.pages.get(id)).filter(|p| !p.is_trashed()).map(summary).collect()
    }

    /// Link-Menü (`[[`, `openLinkMenu` der PWA): höchstens `limit` zuletzt bearbeitete aktive Seiten außer
    /// `exclude`, deren Titel `query` enthält (ohne Groß-/Kleinschreibung).
    pub fn link_candidates(&self, query: String, exclude: String, limit: u32) -> Vec<PageSummary> {
        let inner = self.lock();
        let q = query.to_lowercase();
        summaries(inner.model.recent_pages(limit as usize, |p| {
            p.id() != exclude && (q.is_empty() || p.title().to_lowercase().contains(&q))
        }))
    }

    pub fn trashed_pages(&self) -> Vec<PageSummary> {
        summaries(self.lock().model.state().trashed_pages())
    }

    pub fn workspaces(&self) -> Vec<WorkspaceInfo> {
        let inner = self.lock();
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
        let mut guard = self.lock();
        let inner = &mut *guard;
        let hits = inner.search.search(&inner.model, &query, include_archived);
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
        let mut guard = self.lock();
        let inner = &mut *guard;
        let _ = inner.compact_local(false);
        Ok(match inner.model.save_checkpoint(&mut inner.storage)? {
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
        let meta = json!({ "name": name, "size": bytes.len(), "type": mime });
        let blob = impala_storage::Blob { bytes, meta: Some(meta) };
        self.lock().storage.apply(vec![impala_storage::Write::PutBlob(id.clone(), blob)])?;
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
        if !inner.model.state().pages.contains_key(&page_id) {
            return Err(not_found("page", &page_id));
        }
        let id = format!("cover:{}", uuid::Uuid::new_v4());
        let meta = json!({ "name": name, "size": bytes.len(), "type": mime });
        let blob = impala_storage::Blob { bytes, meta: Some(meta) };
        inner.storage.apply(vec![impala_storage::Write::PutBlob(id.clone(), blob)])?;
        inner.dispatch("pageUpdate", json!({ "id": page_id, "patch": { "coverImg": id, "cover": null } }))?;
        Ok(id)
    }

    /// Gespeichertes Bild bzw. Datei (`img:…`, `file:…`); `None`, solange es noch nicht geladen ist.
    pub fn file(&self, id: String) -> Result<Option<FileData>, CoreError> {
        let blob = self.lock().storage.blob(&id)?;
        Ok(blob.map(|b| {
            let mime = b.mime().to_owned();
            let name = b.meta.as_ref().and_then(|m| m.get("name")).and_then(Value::as_str).unwrap_or("").to_owned();
            FileData { bytes: b.bytes, mime, name }
        }))
    }

    /// Export im Format der PWA (`exportAll`), Geheimnisse entfernt.
    pub fn export_json(&self, include_blobs: bool) -> Result<String, CoreError> {
        let mut inner = self.lock();
        let opts = ExportOptions { include_blobs, redact_secrets: true, exported_at: inner.clock.now() };
        Ok(inner.storage.export_all(&opts)?)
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
        inner.storage.clear_pages()?;
        inner.reload()?;
        Ok(())
    }
}

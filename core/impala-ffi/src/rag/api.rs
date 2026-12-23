//! Exportierte Methoden der semantischen Suche (Suchen, Verwandte, Indexieren).

use super::local_model::model_present;
use super::*;

#[uniffi::export]
impl SemanticSearch {
    /// Index mit Vektoren von der Plattform.
    #[uniffi::constructor]
    pub fn new(core: Arc<ImpalaCore>, embedder: Arc<dyn TextEmbedder>) -> Arc<Self> {
        let (model, provider) = (embedder.model_key(), embedder.provider_id());
        SemanticSearch::start(&core, Box::new(PlatformEmbedder { inner: embedder, model, provider }))
    }

    /// Index mit dem lokalen Modell aus `model_dir` ([`download_local_embedding_model`]). Das Modell
    /// lädt erst beim ersten Einbetten (einige Sekunden) und bleibt bis [`Self::release_idle_model`].
    #[uniffi::constructor]
    pub fn with_local_model(core: Arc<ImpalaCore>, model_dir: String) -> Result<Arc<Self>, SearchFailure> {
        let dir = PathBuf::from(model_dir);
        if !model_present(&dir) {
            return Err(embed_err("Das lokale Modell liegt nicht auf diesem Gerät."));
        }
        let local = Arc::new(LocalEmbedder {
            dir,
            model: Mutex::new(None),
            last_used: Mutex::new(Instant::now()),
            key: vector_model_key(LOCAL_EMBEDDING_MODELS[0].id),
        });
        let search = SemanticSearch {
            core: core.shared(),
            embedder: Box::new(LazyLocal(local.clone())),
            local: Some(local),
            cache: Mutex::new(Cache { index: None, queries: QueryCache::default() }),
            run: Mutex::new(()),
            skipped: Mutex::new(HashMap::new()),
        };
        Ok(Arc::new(search))
    }

    /// Gibt das geladene lokale Modell frei, wenn es seit `idle_secs` nicht gebraucht wurde (laufende
    /// Berechnungen rechnen zu Ende). `true`, wenn freigegeben. Ohne lokales Modell: `false`.
    pub fn release_idle_model(&self, idle_secs: u32) -> bool {
        let Some(local) = &self.local else { return false };
        let idle = local.last_used.lock().unwrap_or_else(|e| e.into_inner()).elapsed();
        if idle < Duration::from_secs(u64::from(idle_secs)) {
            return false;
        }
        local.model.lock().unwrap_or_else(|e| e.into_inner()).take().is_some()
    }

    /// Wie viele Seiten sind neu oder geändert (und damit für `update` offen)?
    pub fn pending_pages(&self) -> Result<u32, SearchFailure> {
        let (stale, orphans) = self.plan()?;
        Ok((stale.len() + orphans.len()) as u32)
    }

    /// Index nachführen: geänderte und neue Seiten einbetten, Einträge gelöschter Seiten entfernen.
    /// `max_pages` > 0 begrenzt den Lauf (Rest: `remaining`); 0 = alles. Ein Lauf zur Zeit.
    pub fn update(&self, max_pages: u32) -> Result<IndexReport, SearchFailure> {
        let _run = self.run.lock().unwrap_or_else(|e| e.into_inner());
        let (stale, orphans) = self.plan()?;
        let mut report = IndexReport { indexed: 0, embedded_chunks: 0, removed: 0, remaining: 0 };
        if !orphans.is_empty() {
            let writes = orphans.iter().map(|k| Write::DeleteVec(k.clone())).collect();
            guard(&self.core).storage.apply(writes).map_err(storage_err)?;
            report.removed += orphans.len() as u32;
            self.mark_dirty();
        }
        let limit = if max_pages == 0 { stale.len() } else { max_pages as usize };
        let mut failed: Vec<(&String, SearchFailure)> = Vec::new();
        for id in stale.iter().take(limit) {
            match self.index_one(id) {
                Ok(Outcome::Indexed(n)) => {
                    report.indexed += 1;
                    report.embedded_chunks += n;
                }
                Ok(Outcome::Removed) => report.removed += 1,
                Ok(Outcome::Unchanged) => {}
                Err(e @ SearchFailure::Storage { .. }) => return Err(e),
                // Wie die PWA (`indexQueued`): eine scheiternde Seite überspringen; zweimal derselbe
                // Fehler ohne Erfolg dazwischen heißt Einrichtung oder Netz – dann aufhören.
                Err(e) => {
                    let repeated =
                        report.indexed == 0 && failed.last().is_some_and(|(_, l)| l.to_string() == e.to_string());
                    failed.push((id, e));
                    if repeated {
                        break;
                    }
                }
            }
        }
        if report.indexed == 0
            && let Some((_, e)) = failed.pop()
        {
            return Err(e);
        }
        if !failed.is_empty() {
            // Das Einbetten geht, nur diese Seiten nicht: bis zu ihrer nächsten Änderung überspringen.
            let view = self.core.view();
            let mut skipped = self.skipped.lock().unwrap_or_else(|e| e.into_inner());
            for (id, _) in failed {
                skipped.insert(id.clone(), stamp_of(&view.model, id));
            }
        }
        report.remaining = stale.len().saturating_sub(limit) as u32;
        Ok(report)
    }

    /// Eine Seite sofort neu indexieren (z. B. nach `store_pdf_text`). `true`, wenn geschrieben.
    pub fn index_page(&self, page_id: String) -> Result<bool, SearchFailure> {
        let _run = self.run.lock().unwrap_or_else(|e| e.into_inner());
        Ok(matches!(self.index_one(&page_id)?, Outcome::Indexed(_)))
    }

    /// Volltext einer PDF (Datei-ID `file:…`) speichern; er fließt beim nächsten Indexieren der Seite ein.
    pub fn store_pdf_text(&self, file_id: String, text: String) -> Result<(), SearchFailure> {
        let blob = Blob { bytes: text.into_bytes(), meta: Some(json!({ "type": "text/plain" })) };
        guard(&self.core)
            .storage
            .apply(vec![Write::PutBlob(format!("pdftext:{file_id}"), blob)])
            .map(drop)
            .map_err(storage_err)
    }

    /// Semantische Suche wie `RAG.search` der PWA (Bedeutung + Wörter, höchstens zwei Abschnitte je Seite).
    pub fn search(&self, query: String, k: u32) -> Result<Vec<SemanticHit>, SearchFailure> {
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        let pages = self.page_meta();
        let mut guard = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let cache = &mut *guard;
        self.built_index(cache)?;
        let index = cache.index.as_ref().ok_or_else(|| storage_err("Index fehlt."))?;
        let hits = impala_search::search(&*self.embedder, &mut cache.queries, index, &pages, &query, k as usize)
            .map_err(embed_err)?;
        Ok(hits
            .into_iter()
            .map(|h| SemanticHit {
                page_id: h.page_id,
                title: h.title,
                snippet: h.snippet,
                score: h.score,
                semantic_score: h.semantic_score,
                lexical_score: h.lexical_score,
                archived: h.archived,
            })
            .collect())
    }

    /// Inhaltlich ähnliche Seiten (ohne Papierkorb/Archiv, ab Ähnlichkeit 0,5).
    pub fn related_pages(&self, page_id: String, k: u32) -> Result<Vec<RelatedPage>, SearchFailure> {
        let pages = self.page_meta();
        let mut guard = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let index = self.built_index(&mut guard)?;
        Ok(impala_search::related(index, &pages, &page_id, k as usize)
            .into_iter()
            .map(|h| RelatedPage { page_id: h.page_id, score: h.score })
            .collect())
    }
}

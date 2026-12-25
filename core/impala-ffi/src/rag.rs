//! Semantische Suche (RAG) für native Apps. Der Index liegt im Kern: Seiten und Heft-Text werden in
//! Abschnitte zerlegt (`impala-search`), die Plattform liefert die Vektoren über [`TextEmbedder`]
//! (z. B. ONNX Runtime Mobile) oder eine Cloud-Quelle aus den Einstellungen. Gespeichert werden sie
//! wie in der PWA im Store `vecs` der Datenbank (`{ updated, model, providerId, chunks: [{ text, vec,
//! norm }] }`): Beim Start rechnet nichts neu, und `update` bettet nur geänderte Seiten ein; Abschnitte
//! mit unverändertem Text behalten ihren Vektor.
//!
//! Das Einbetten läuft ohne Sperre auf den Daten: die App ruft `update`/`search` aus einem
//! Hintergrund-Thread (blockierend).
//!
//! Das lokale Modell (Bekko a8m) rechnet der Kern selbst (`impala-search`, Feature `onnx`); die
//! Plattform gibt nur das Verzeichnis der Modelldateien vor ([`download_local_embedding_model`]).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use impala_model::{ModelView, Page};
use impala_net::UreqClient;
use impala_search::chunk::is_pdf;
use impala_search::embed::LOCAL_EMBEDDING_MODELS;
use impala_search::onnx::OnnxEmbedder;
use impala_search::store::{EMBEDDING_BATCH_SIZE, GRAPH_CARD_PREFIX};
use impala_search::{
    EmbedError, Embedder, HeftPageText, IndexSource, PageMeta, QueryCache, ReindexPlan, VecEntry, VecRecord,
    VectorIndex, chunk, index_text, inline_file_ids, needs_reindex, vector_model_key,
};
use impala_storage::{Blob, Storage, Write};
use serde_json::{Value, json};

use crate::ai::setting_text;
use crate::{ImpalaCore, Shared, guard};

mod api;
mod local_model;
mod types;
pub use embedder::*;
use embedder::{LazyLocal, LocalEmbedder, PlatformEmbedder, embed_err, storage_err};
pub use types::*;

struct Cache {
    /// Index aller Vektoren; `None` = nach Änderungen neu aufzubauen.
    index: Option<VectorIndex>,
    queries: QueryCache,
}

/// Semantischer Index und Suche über die Seiten von [`ImpalaCore`]. Alle Methoden blockieren
/// (Netz bzw. Modell): aus einem Hintergrund-Thread rufen.
#[derive(uniffi::Object)]
pub struct SemanticSearch {
    core: Shared,
    embedder: Box<dyn Embedder + Send + Sync>,
    /// Nur beim lokalen Modell: für [`SemanticSearch::release_idle_model`].
    local: Option<Arc<LocalEmbedder>>,
    cache: Mutex<Cache>,
    /// Ein Indexlauf zur Zeit.
    run: Mutex<()>,
    /// Seiten, deren Einbetten scheiterte, während andere gelangen (Seiten-ID → Stand): bis zur
    /// nächsten Änderung übersprungen, damit sie den Index nicht aufhalten.
    skipped: Mutex<HashMap<String, String>>,
    /// Dateien, die [`SemanticSearch::pdfs_without_text`] seit dem Start schon geprüft hat.
    checked_pdfs: Mutex<HashSet<String>>,
}

enum Outcome {
    Indexed(u32),
    Removed,
    Unchanged,
}

fn pdf_text_key(file_id: &str) -> String {
    format!("pdftext:{file_id}")
}

/// Dateien, deren PDF-Volltext auf diesem Gerät liegt.
fn pdf_text_ids(core: &Shared) -> Result<HashSet<String>, SearchFailure> {
    let keys = core.with_storage(|st| st.blob_keys()).map_err(storage_err)?;
    Ok(keys.iter().filter_map(|k| k.strip_prefix("pdftext:")).map(str::to_owned).collect())
}

fn pdf_id_of(pg: &Page) -> Option<String> {
    pg.get("pdfId").and_then(|v| v.as_str().map(str::to_owned)).filter(|s| !s.is_empty())
}

fn pdf_text(core: &Shared, file_id: &str) -> Option<String> {
    let blob = core.with_storage(|st| st.blob(&pdf_text_key(file_id))).ok()??;
    Some(String::from_utf8_lossy(&blob.bytes).into_owned())
}

/// Gesamttext einer Seite (Titel, Inhalt, PDF-Volltexte, Handschrift) und ihr Stand.
fn source_of(core: &Shared, id: &str) -> Option<(String, String)> {
    let view = core.view();
    let state = view.model.state();
    // Vor dem Lesen der Texte: Kommt einer dazwischen an, gilt der Eintrag danach als veraltet.
    let texts = pdf_text_ids(core).ok()?;
    let pg = state.pages.get(id).filter(|p| !p.is_trashed())?;
    let pdf_id = pdf_id_of(pg);
    let inline: Vec<String> =
        inline_file_ids(pg.content(), pdf_id.as_deref()).iter().filter_map(|f| pdf_text(core, f)).collect();
    let heft_pages: Vec<HeftPageText> = state
        .hefte
        .get(id)
        .map(|d| {
            d.pages
                .iter()
                .map(|p| HeftPageText {
                    texts: p.texts.iter().filter_map(|t| t.text.clone()).collect(),
                    ocr_text: Some(p.ocr_text.clone()).filter(|t| !t.is_empty()),
                })
                .collect()
        })
        .unwrap_or_default();
    let text = index_text(&IndexSource {
        title: pg.title().to_owned(),
        content: pg.content().to_owned(),
        pdf_text: pdf_id.and_then(|f| pdf_text(core, &f)),
        inline_pdf_texts: inline,
        heft_pages,
        heft_meta_ocr: None,
    });
    Some((text, stamp_of(&view.model, id, &texts)))
}

/// Stand einer Seite für die Veraltet-Prüfung. Zählt mit, wie viele ihrer PDFs schon Volltext haben:
/// Der kommt oft erst nach der Seite an (Sync, Auslesen im Hintergrund).
fn stamp_of(model: &ModelView, id: &str, texts: &HashSet<String>) -> String {
    let Some(pg) = model.state().pages.get(id) else { return String::new() };
    let own = pdf_id_of(pg);
    let inline = inline_file_ids(pg.content(), own.as_deref());
    match inline.iter().chain(&own).filter(|f| texts.contains(*f)).count() {
        0 => pg.index_stamp(),
        n => format!("{}|{n}", pg.index_stamp()),
    }
}

fn record_of(v: Value) -> Option<VecRecord> {
    page_record(serde_json::from_value(v).ok()?)
}

fn page_record(entry: VecEntry) -> Option<VecRecord> {
    match entry {
        VecEntry::Page(r) => Some(r),
        VecEntry::Card(_) => None,
    }
}

/// Eintrag ohne Vektoren, nur zur Veraltet-Prüfung.
fn header_of(v: &Value) -> VecRecord {
    let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    VecRecord { updated: text("updated"), model: text("model"), provider_id: text("providerId"), chunks: vec![] }
}

impl SemanticSearch {
    pub(crate) fn start(core: &ImpalaCore, embedder: Box<dyn Embedder + Send + Sync>) -> Arc<Self> {
        Arc::new(SemanticSearch {
            core: core.shared(),
            embedder,
            local: None,
            cache: Mutex::new(Cache { index: None, queries: QueryCache::default() }),
            run: Mutex::new(()),
            skipped: Mutex::new(HashMap::new()),
            checked_pdfs: Mutex::default(),
        })
    }

    fn lacks_pdf_text(&self, file_id: &str) -> Result<bool, SearchFailure> {
        let blob = self.core.with_storage(|st| st.blob(&pdf_text_key(file_id))).map_err(storage_err)?;
        let Some(blob) = blob else { return Ok(true) };
        if blob.meta.as_ref().is_some_and(|m| m.get("pages").is_some()) {
            return Ok(false);
        }
        let text = String::from_utf8_lossy(&blob.bytes);
        Ok(text.contains("[Seite 40]") && !text.contains("[Seite 41]"))
    }

    fn mark_dirty(&self) {
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).index = None;
    }

    /// Seite einlesen → einbetten (ohne Sperre) → speichern, wenn sie sich nicht inzwischen änderte.
    fn index_one(&self, id: &str) -> Result<Outcome, SearchFailure> {
        let ident = self.embedder.identity();
        let previous = self.core.with_storage(|st| st.vec(id)).map_err(storage_err)?;
        let source = source_of(&self.core, id);
        let chunks = source.as_ref().map(|(text, _)| chunk(text)).unwrap_or_default();
        let Some((_, stamp)) = source.filter(|_| !chunks.is_empty()) else {
            if previous.is_none() {
                // Kein Text, kein Eintrag: bis zur nächsten Änderung überspringen. Sonst blieb die Seite für
                // immer offen; genug davon füllten jeden Lauf, und spätere Seiten kamen nie dran.
                let stamp = stamp_of(&self.core.view().model, id, &pdf_text_ids(&self.core)?);
                self.skipped.lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_owned(), stamp);
                return Ok(Outcome::Unchanged);
            }
            guard(&self.core).storage.apply(vec![Write::DeleteVec(id.to_owned())]).map_err(storage_err)?;
            self.mark_dirty();
            return Ok(Outcome::Removed);
        };
        let previous = previous.and_then(record_of);
        let mut plan = ReindexPlan::new(chunks, previous.as_ref(), &ident);
        let missing = plan.missing();
        for batch in missing.chunks(EMBEDDING_BATCH_SIZE) {
            let texts: Vec<&str> = batch.iter().map(|&i| plan.chunks[i].as_str()).collect();
            let vectors = self.embedder.embed(&texts).map_err(embed_err)?;
            plan.fill(batch, vectors).map_err(embed_err)?;
        }
        let record = plan.finish(&stamp, &ident).map_err(embed_err)?.ok_or_else(|| embed_err("Kein Text."))?;
        // Kompakte Zahlen (kürzeste f32-Schreibweise) statt der langen f64-Form von `to_value`.
        let value: Value =
            serde_json::from_str(&serde_json::to_string(&record).map_err(storage_err)?).map_err(storage_err)?;
        let texts = pdf_text_ids(&self.core)?;
        let mut inner = guard(&self.core);
        if stamp_of(&inner.model.view(), id, &texts) != stamp {
            return Ok(Outcome::Unchanged); // inzwischen geändert: der nächste Lauf holt es nach
        }
        inner.storage.apply(vec![Write::PutVec(id.to_owned(), value)]).map_err(storage_err)?;
        drop(inner);
        self.mark_dirty();
        Ok(Outcome::Indexed(missing.len() as u32))
    }

    /// Veraltete Seiten und Einträge ohne Seite.
    fn plan(&self) -> Result<(Vec<String>, Vec<String>), SearchFailure> {
        let ident = self.embedder.identity();
        // Schnappschuss und Lese-Verbindung statt Kern-Sperre: Auch nur die Kopfdaten zu lesen geht durch
        // alle gespeicherten Vektoren.
        let stored: HashMap<String, Value> =
            self.core.with_storage(|st| st.vec_headers()).map_err(storage_err)?.into_iter().collect();
        let view = self.core.view();
        let state = view.model.state();
        let texts = pdf_text_ids(&self.core)?;
        let skipped = self.skipped.lock().unwrap_or_else(|e| e.into_inner());
        let mut stale = Vec::new();
        for pg in state.pages.values().filter(|p| !p.is_trashed()) {
            let rec = stored.get(pg.id()).map(header_of);
            let stamp = stamp_of(&view.model, pg.id(), &texts);
            if needs_reindex(&stamp, rec.as_ref(), &ident) && skipped.get(pg.id()) != Some(&stamp) {
                stale.push(pg.id().to_owned());
            }
        }
        let orphans = stored
            .keys()
            .filter(|k| {
                !k.starts_with(GRAPH_CARD_PREFIX) && !state.pages.get(k.as_str()).is_some_and(|p| !p.is_trashed())
            })
            .cloned()
            .collect();
        Ok((stale, orphans))
    }

    fn page_meta(&self) -> HashMap<String, PageMeta> {
        let view = self.core.view();
        let state = view.model.state();
        state
            .pages
            .iter()
            .map(|(id, p)| {
                let meta = PageMeta {
                    title: p.title().to_owned(),
                    trashed: p.is_trashed(),
                    archived: state.is_page_archived(id),
                };
                (id.clone(), meta)
            })
            .collect()
    }

    fn built_index<'a>(&self, cache: &'a mut Cache) -> Result<&'a VectorIndex, SearchFailure> {
        if cache.index.is_none() {
            // Rohtext über die Lese-Verbindung, geparst wird danach: Der ganze Index sind viele MB Zahlen,
            // unter der Kern-Sperre stand solange jedes Speichern.
            let stored = self.core.with_storage(|st| st.vecs_json()).map_err(storage_err)?;
            let records: Vec<(String, VecRecord)> = stored
                .into_iter()
                .filter(|(k, _)| !k.starts_with(GRAPH_CARD_PREFIX))
                .filter_map(|(k, v)| Some((k, page_record(serde_json::from_str(&v).ok()?)?)))
                .collect();
            let ident = self.embedder.identity();
            cache.index = Some(VectorIndex::build(records.iter().map(|(k, r)| (k.as_str(), r)), &ident));
        }
        cache.index.as_ref().ok_or_else(|| storage_err("Index fehlt."))
    }
}

mod embedder;
#[cfg(test)]
mod tests;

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

use std::collections::HashMap;
use std::fs;
use std::io::{BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use impala_net::UreqClient;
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
use crate::{ImpalaCore, Inner, Shared, guard};

mod local_model;
mod types;
mod api;
pub use types::*;

/// Fehler der semantischen Suche.
#[derive(Debug, uniffi::Error)]
pub enum SearchFailure {
    /// Das Einbetten ist gescheitert (Modell, Netz, unvollständige Antwort).
    Embedding {
        reason: String,
    },
    Storage {
        reason: String,
    },
}

impl std::fmt::Display for SearchFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            SearchFailure::Embedding { reason: message } | SearchFailure::Storage { reason: message } => {
                f.write_str(message)
            }
        }
    }
}

impl std::error::Error for SearchFailure {}

fn storage_err(e: impl std::fmt::Display) -> SearchFailure {
    SearchFailure::Storage { reason: e.to_string() }
}

fn embed_err(e: impl std::fmt::Display) -> SearchFailure {
    SearchFailure::Embedding { reason: e.to_string() }
}

/// Fehler im Rückruf der Plattform.
#[derive(Debug, uniffi::Error)]
pub enum EmbedFailure {
    Failed { reason: String },
}

impl std::fmt::Display for EmbedFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let EmbedFailure::Failed { reason: message } = self;
        f.write_str(message)
    }
}

impl std::error::Error for EmbedFailure {}

impl From<uniffi::UnexpectedUniFFICallbackError> for EmbedFailure {
    fn from(e: uniffi::UnexpectedUniFFICallbackError) -> Self {
        EmbedFailure::Failed { reason: e.reason }
    }
}

/// Texte zu Vektoren: von der Plattform geliefert (ONNX Runtime Mobile, Core ML …). Wird vom
/// Hintergrund-Thread der Suche aufgerufen; kleine Stapel (höchstens 4 Texte).
#[uniffi::export(with_foreign)]
pub trait TextEmbedder: Send + Sync {
    /// Kennung der Vektoren (Modell + Stand), z. B. `embedding_model_key("local:bekko-a8m")`. Nur
    /// Vektoren gleicher Kennung und Quelle sind vergleichbar; ändert sie sich, wird neu indexiert.
    fn model_key(&self) -> String;
    /// Quelle der Vektoren, z. B. `local`.
    fn provider_id(&self) -> String;
    /// Ein normierter Vektor je Text, in derselben Reihenfolge. Anfragen und Abschnitte ohne Präfix.
    fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>, EmbedFailure>;
}

struct PlatformEmbedder {
    inner: Arc<dyn TextEmbedder>,
    model: String,
    provider: String,
}

impl Embedder for PlatformEmbedder {
    fn model_key(&self) -> &str {
        &self.model
    }
    fn provider_id(&self) -> &str {
        &self.provider
    }
    fn dim(&self) -> usize {
        0
    }
    fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbedError> {
        self.inner
            .embed(texts.iter().map(|t| (*t).to_owned()).collect())
            .map_err(|e| EmbedError::Inference(e.to_string()))
    }
}

/// Lokales Modell, das erst beim ersten Einbetten lädt und sich über [`SemanticSearch::release_idle_model`]
/// wieder freigeben lässt: Es belegt einige hundert MB, gebraucht wird es aber nur beim Indexieren und
/// für Suchanfragen („Verwandt“ rechnet mit den gespeicherten Vektoren).
struct LocalEmbedder {
    dir: PathBuf,
    model: Mutex<Option<Arc<OnnxEmbedder>>>,
    last_used: Mutex<Instant>,
    key: String,
}

impl LocalEmbedder {
    fn loaded(&self) -> Result<Arc<OnnxEmbedder>, EmbedError> {
        let mut model = self.model.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = model.as_ref() {
            return Ok(m.clone());
        }
        let m = Arc::new(OnnxEmbedder::load(&self.dir, &LOCAL_EMBEDDING_MODELS[0])?);
        *model = Some(m.clone());
        Ok(m)
    }

    fn touch(&self) {
        *self.last_used.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
    }
}

/// Teilt den [`LocalEmbedder`] zwischen Suche ([`Embedder`]) und Freigabe.
struct LazyLocal(Arc<LocalEmbedder>);

impl Embedder for LazyLocal {
    fn model_key(&self) -> &str {
        &self.0.key
    }
    fn provider_id(&self) -> &str {
        LOCAL_EMBEDDING_MODELS[0].provider_id
    }
    fn dim(&self) -> usize {
        LOCAL_EMBEDDING_MODELS[0].dim
    }
    fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbedError> {
        self.0.touch();
        let out = self.0.loaded()?.embed(texts);
        self.0.touch();
        out
    }
}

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
}

enum Outcome {
    Indexed(u32),
    Removed,
    Unchanged,
}

fn pdf_text(inner: &Inner, file_id: &str) -> Option<String> {
    let blob = inner.storage.blob(&format!("pdftext:{file_id}")).ok()??;
    Some(String::from_utf8_lossy(&blob.bytes).into_owned())
}

/// Gesamttext einer Seite (Titel, Inhalt, PDF-Volltexte, Handschrift) und ihr Stand.
fn source_of(inner: &Inner, id: &str) -> Option<(String, String)> {
    let state = inner.model.state();
    let pg = state.pages.get(id).filter(|p| !p.is_trashed())?;
    let pdf_id = match pg.get("pdfId") {
        Some(Value::String(s)) if !s.is_empty() => Some(s),
        _ => None,
    };
    let inline: Vec<String> =
        inline_file_ids(pg.content(), pdf_id.as_deref()).iter().filter_map(|f| pdf_text(inner, f)).collect();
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
        pdf_text: pdf_id.and_then(|f| pdf_text(inner, &f)),
        inline_pdf_texts: inline,
        heft_pages,
        heft_meta_ocr: None,
    });
    Some((text, stamp_of(inner, id)))
}

/// Stand einer Seite für die Veraltet-Prüfung: bei Heften der Zeitpunkt des letzten Heft-Events.
fn stamp_of(inner: &Inner, id: &str) -> String {
    let Some(pg) = inner.model.state().pages.get(id) else { return String::new() };
    if pg.is_heft()
        && let Some(meta) = inner.model.heft_meta(id)
        && !meta.updated.is_empty()
    {
        return meta.updated;
    }
    pg.updated().to_owned()
}

fn record_of(v: Value) -> Option<VecRecord> {
    match serde_json::from_value::<VecEntry>(v).ok()? {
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
        })
    }

    fn mark_dirty(&self) {
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).index = None;
    }

    /// Seite einlesen → einbetten (ohne Sperre) → speichern, wenn sie sich nicht inzwischen änderte.
    fn index_one(&self, id: &str) -> Result<Outcome, SearchFailure> {
        let ident = self.embedder.identity();
        let (source, previous) = {
            let inner = guard(&self.core);
            let previous = inner.storage.vec(id).map_err(storage_err)?;
            (source_of(&inner, id), previous)
        };
        let chunks = source.as_ref().map(|(text, _)| chunk(text)).unwrap_or_default();
        let Some((_, stamp)) = source.filter(|_| !chunks.is_empty()) else {
            if previous.is_none() {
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
        let mut inner = guard(&self.core);
        if stamp_of(&inner, id) != stamp {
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
        let inner = guard(&self.core);
        // Nur die Kopfdaten: Die Vektoren aller Seiten zu parsen hielte die Sperre unnötig lange.
        let stored: HashMap<String, Value> = inner.storage.vec_headers().map_err(storage_err)?.into_iter().collect();
        let state = inner.model.state();
        let skipped = self.skipped.lock().unwrap_or_else(|e| e.into_inner());
        let mut stale = Vec::new();
        for pg in state.pages.values().filter(|p| !p.is_trashed()) {
            let rec = stored.get(pg.id()).map(header_of);
            let stamp = stamp_of(&inner, pg.id());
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
        let inner = guard(&self.core);
        let state = inner.model.state();
        let pages: Vec<(String, PageMeta)> = state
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
            .collect();
        drop(inner);
        pages.into_iter().collect()
    }

    fn built_index<'a>(&self, cache: &'a mut Cache) -> Result<&'a VectorIndex, SearchFailure> {
        if cache.index.is_none() {
            let stored = guard(&self.core).storage.vecs().map_err(storage_err)?;
            // Die Sperre gilt nur fürs Lesen; geparst wird danach, ohne jeden Eintrag zu kopieren.
            let records: Vec<(String, VecRecord)> = stored
                .into_iter()
                .filter(|(k, _)| !k.starts_with(GRAPH_CARD_PREFIX))
                .filter_map(|(k, v)| Some((k, record_of(v)?)))
                .collect();
            let ident = self.embedder.identity();
            cache.index = Some(VectorIndex::build(records.iter().map(|(k, r)| (k.as_str(), r)), &ident));
        }
        cache.index.as_ref().ok_or_else(|| storage_err("Index fehlt."))
    }
}

#[cfg(test)]
mod tests;

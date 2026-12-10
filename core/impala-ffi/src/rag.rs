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

/// Kennung für gespeicherte Vektoren des Modells (`vectorModelKey` der PWA, z. B. `…#r2`).
#[uniffi::export]
pub fn embedding_model_key(model: String) -> String {
    vector_model_key(&model)
}

/// Modelldateien wie bei Hugging Face (siehe `impala_search::onnx`); das große Modell zuletzt.
const LOCAL_MODEL_FILES: [&str; 2] = ["tokenizer.json", "onnx/model.onnx"];

/// Das lokale Embedding-Modell auf diesem Gerät.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LocalEmbeddingModel {
    /// Kennung für die Einstellung `embedModel` (Quelle `local`).
    pub id: String,
    /// Ungefähre Downloadgröße.
    pub size_mb: u32,
    /// Alle Dateien liegen im Verzeichnis.
    pub downloaded: bool,
}

/// Wie die Einstellungen die Vektoren beziehen.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum EmbeddingSetup {
    /// Kein lokales Embedding-Modell gewählt: keine semantische Suche.
    Off,
    /// Lokales Modell; `downloaded` = Dateien liegen im Modellverzeichnis.
    Local { downloaded: bool },
}

fn model_present(dir: &Path) -> bool {
    LOCAL_MODEL_FILES.iter().all(|f| dir.join(f).is_file())
}

/// Stand des lokalen Modells im Verzeichnis `model_dir`.
#[uniffi::export]
pub fn local_embedding_model(model_dir: String) -> LocalEmbeddingModel {
    let m = &LOCAL_EMBEDDING_MODELS[0];
    LocalEmbeddingModel { id: m.id.to_owned(), size_mb: m.size_mb, downloaded: model_present(Path::new(&model_dir)) }
}

/// Lokal oder aus – laut `embedModel`/`embedProviderId`.
#[uniffi::export]
pub fn embedding_setup(core: Arc<ImpalaCore>, model_dir: String) -> EmbeddingSetup {
    let shared = core.shared();
    let inner = guard(&shared);
    let (model, provider_id) = (setting_text(&inner, "embedModel"), setting_text(&inner, "embedProviderId"));
    if !model.is_empty() && (provider_id == "local" || model.starts_with("local:")) {
        EmbeddingSetup::Local { downloaded: model_present(Path::new(&model_dir)) }
    } else {
        EmbeddingSetup::Off
    }
}

/// Fortschritt des Modell-Downloads.
#[uniffi::export(with_foreign)]
pub trait DownloadListener: Send + Sync {
    /// Datei `file` (ab 0) von `files`: `done` von `total` Bytes (0 = unbekannt). `false` bricht ab.
    fn on_progress(&self, file: u32, files: u32, done: u64, total: u64) -> bool;
}

/// Lädt das lokale Modell von Hugging Face nach `model_dir` (blockierend, Hintergrund-Thread).
/// Vorhandene Dateien bleiben; halbe Downloads (`*.part`) werden verworfen.
#[uniffi::export]
pub fn download_local_embedding_model(
    model_dir: String,
    listener: Arc<dyn DownloadListener>,
) -> Result<(), SearchFailure> {
    let hf_id = LOCAL_EMBEDDING_MODELS[0].hf_id;
    // Ohne Grenze für den Körper hinge ein abgerissener Download (Mobilfunk) für immer.
    let http = UreqClient::with_body_timeout(Duration::from_secs(30), Duration::from_secs(60 * 60));
    let files = LOCAL_MODEL_FILES.len() as u32;
    for (i, file) in LOCAL_MODEL_FILES.iter().enumerate() {
        let path = Path::new(&model_dir).join(file);
        if path.is_file() {
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(storage_err)?;
        }
        let part = PathBuf::from(format!("{}.part", path.display()));
        let url = format!("https://huggingface.co/{hf_id}/resolve/main/{file}");
        let result = (|| {
            let mut out = BufWriter::new(fs::File::create(&part).map_err(storage_err)?);
            http.download(&url, &mut out, &mut |done, total| listener.on_progress(i as u32, files, done, total))
                .map_err(embed_err)?;
            out.flush().map_err(storage_err)?;
            drop(out);
            fs::rename(&part, &path).map_err(storage_err)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&part);
        }
        result?;
    }
    Ok(())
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

/// Trefferliste der semantischen Suche (Werte auf drei Stellen gerundet).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SemanticHit {
    pub page_id: String,
    pub title: String,
    pub snippet: String,
    /// Gesamtwertung 0…1 (Mischung aus Bedeutung und Wortübereinstimmung).
    pub score: f64,
    pub semantic_score: f64,
    pub lexical_score: f64,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RelatedPage {
    pub page_id: String,
    pub score: f32,
}

/// Ergebnis von [`SemanticSearch::update`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct IndexReport {
    /// Neu geschriebene Seiten.
    pub indexed: u32,
    /// Davon wirklich neu eingebettete Abschnitte (der Rest kam aus dem Speicher).
    pub embedded_chunks: u32,
    /// Entfernte Einträge (gelöschte Seiten, Seiten ohne Text).
    pub removed: u32,
    /// Noch veraltete Seiten (bei begrenztem Lauf).
    pub remaining: u32,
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
            let inner = guard(&self.core);
            let mut skipped = self.skipped.lock().unwrap_or_else(|e| e.into_inner());
            for (id, _) in failed {
                skipped.insert(id.clone(), stamp_of(&inner, id));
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

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Wortsack-Embedder: eine Dimension je Schlüsselwort.
    pub(crate) struct Bag {
        pub words: Vec<&'static str>,
        pub calls: AtomicUsize,
    }

    impl Bag {
        pub fn new() -> Arc<Bag> {
            Arc::new(Bag { words: vec!["katze", "integral", "hund", "wetter"], calls: AtomicUsize::new(0) })
        }
    }

    impl TextEmbedder for Bag {
        fn model_key(&self) -> String {
            "test-bag".into()
        }
        fn provider_id(&self) -> String {
            "test".into()
        }
        fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>, EmbedFailure> {
            self.calls.fetch_add(texts.len(), Ordering::Relaxed);
            Ok(texts
                .iter()
                .map(|t| {
                    let lower = t.to_lowercase();
                    let mut v: Vec<f32> = self.words.iter().map(|w| lower.matches(w).count() as f32).collect();
                    v.push(0.01);
                    v
                })
                .collect())
        }
    }

    #[test]
    fn index_nachfuehren_und_suchen() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let katze = core
            .create_page("Haustiere".into(), "Die Katze schläft. Eine Katze jagt Mäuse.".into(), None, None)
            .unwrap();
        let mathe = core
            .create_page("Analysis".into(), "Das Integral einer Funktion ist die Fläche.".into(), None, None)
            .unwrap();
        let bag = Bag::new();
        let search = SemanticSearch::new(core.clone(), bag.clone());

        assert_eq!(search.pending_pages().unwrap(), 2);
        let r = search.update(0).unwrap();
        assert_eq!((r.indexed, r.remaining), (2, 0));
        assert_eq!(search.pending_pages().unwrap(), 0);

        let hits = search.search("Wie groß ist das Integral?".into(), 3).unwrap();
        assert_eq!(hits[0].page_id, mathe);
        let hits = search.search("katze".into(), 3).unwrap();
        assert_eq!(hits[0].page_id, katze);

        // Nur geänderte Seiten werden neu eingebettet; unveränderte Abschnitte behalten den Vektor.
        let calls = bag.calls.load(Ordering::Relaxed);
        core.update_page(
            katze.clone(),
            None,
            Some("Die Katze schläft. Eine Katze jagt Mäuse.\n\nDer Hund bellt.".into()),
        )
        .unwrap();
        assert_eq!(search.pending_pages().unwrap(), 1);
        let r = search.update(0).unwrap();
        assert_eq!(r.indexed, 1);
        assert!(bag.calls.load(Ordering::Relaxed) > calls);
        assert_eq!(search.search("hund".into(), 3).unwrap()[0].page_id, katze);

        // Gelöschte Seiten fallen aus dem Index; ein Neustart (neues Objekt) rechnet nichts neu.
        core.trash_page(mathe).unwrap();
        let r = search.update(0).unwrap();
        assert_eq!(r.removed, 1);
        assert!(search.search("integral".into(), 3).unwrap().iter().all(|h| h.title != "Analysis"));
        let again = SemanticSearch::new(core, bag.clone());
        let calls = bag.calls.load(Ordering::Relaxed);
        assert_eq!(again.update(0).unwrap().indexed, 0);
        assert_eq!(bag.calls.load(Ordering::Relaxed), calls);
        assert_eq!(again.search("katze".into(), 3).unwrap()[0].title, "Haustiere");
    }

    /// Scheitert an Texten mit „kaputt“ (seitenbezogen) bzw. an allem, wenn `offline`.
    struct Picky {
        offline: bool,
    }

    impl TextEmbedder for Picky {
        fn model_key(&self) -> String {
            "test-picky".into()
        }
        fn provider_id(&self) -> String {
            "test".into()
        }
        fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>, EmbedFailure> {
            if self.offline {
                return Err(EmbedFailure::Failed { reason: "offline".into() });
            }
            match texts.iter().find(|t| t.contains("kaputt")) {
                Some(t) => Err(EmbedFailure::Failed { reason: format!("abgelehnt: {}", t.len()) }),
                None => Ok(texts.iter().map(|_| vec![1.0, 0.01]).collect()),
            }
        }
    }

    #[test]
    fn scheiternde_seite_haelt_den_index_nicht_auf() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let bad = core.create_page("A".into(), "kaputt".into(), None, None).unwrap();
        for i in 0..3 {
            core.create_page(format!("Seite {i}"), "Text".into(), None, None).unwrap();
        }
        let search = SemanticSearch::new(core.clone(), Arc::new(Picky { offline: false }));
        let r = search.update(0).unwrap();
        assert_eq!(r.indexed, 3);
        // Bis zur nächsten Änderung übersprungen; danach wieder versucht.
        assert_eq!(search.pending_pages().unwrap(), 0);
        core.update_page(bad, None, Some("jetzt gut".into())).unwrap();
        assert_eq!(search.update(0).unwrap().indexed, 1);

        // Scheitert alles gleich (Netz, Einrichtung): Fehler und nichts gemerkt.
        core.create_page("B".into(), "Neu".into(), None, None).unwrap();
        core.create_page("C".into(), "Neu".into(), None, None).unwrap();
        let offline = SemanticSearch::new(core, Arc::new(Picky { offline: true }));
        assert!(offline.update(0).is_err());
        assert!(offline.pending_pages().unwrap() >= 2);
    }

    #[test]
    fn heft_text_wird_indexiert() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let heft = core.create_heft("Skizzen".into(), None, None).unwrap();
        let bag = Bag::new();
        let search = SemanticSearch::new(core, bag);
        let r = search.update(0).unwrap();
        // Nur der Titel („Skizzen“) – trotzdem ein Eintrag.
        assert_eq!(r.indexed, 1);
        assert_eq!(search.search("skizzen".into(), 1).unwrap()[0].page_id, heft);
    }
}

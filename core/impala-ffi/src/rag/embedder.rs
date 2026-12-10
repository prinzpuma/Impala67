//! Fehlerarten und Einbetter der semantischen Suche: Vektoren von der Plattform oder vom lokalen Modell.

use super::*;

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

pub(super) fn storage_err(e: impl std::fmt::Display) -> SearchFailure {
    SearchFailure::Storage { reason: e.to_string() }
}

pub(super) fn embed_err(e: impl std::fmt::Display) -> SearchFailure {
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

pub(super) struct PlatformEmbedder {
    pub(super) inner: Arc<dyn TextEmbedder>,
    pub(super) model: String,
    pub(super) provider: String,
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
pub(super) struct LocalEmbedder {
    pub(super) dir: PathBuf,
    pub(super) model: Mutex<Option<Arc<OnnxEmbedder>>>,
    pub(super) last_used: Mutex<Instant>,
    pub(super) key: String,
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
pub(super) struct LazyLocal(pub(super) Arc<LocalEmbedder>);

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

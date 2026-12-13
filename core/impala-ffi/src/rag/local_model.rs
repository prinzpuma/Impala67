//! Lokales Embedding-Modell: Dateien, Einrichtung, Download.

use super::*;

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

pub(super) fn model_present(dir: &Path) -> bool {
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
    let (model, provider_id) = (setting_text(&*inner, "embedModel"), setting_text(&*inner, "embedProviderId"));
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

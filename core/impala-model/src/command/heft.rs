//! Bilddaten der Hefte (`heftBlob`): die dataURL unter ihrem Inhalts-Hash, wie die PWA sie ablegt.

use serde_json::json;

use super::Out;
use crate::model::Model;

/// `heftBlob` für die Bilddaten; kennt das Modell sie schon (auch nur im Checkpoint), entfällt das
/// Event – ein zweites, mehrere MB großes wäre überflüssig.
pub fn heft_blob(model: &Model, hash: &str, data: &str) -> Option<Out> {
    (!model.has_heft_blob(hash)).then(|| ("heftBlob", json!({ "hash": hash, "data": data })))
}

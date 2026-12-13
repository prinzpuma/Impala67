//! Cover-Bilder aus Wikipedia und Wikimedia Commons (`impala_ai::bilder`, wie `cover-search.js` der
//! PWA): Suche, Übernehmen eines Treffers und das Bild fürs KI-Werkzeug `set_cover` mit `image`.
//! Netz und Speichern laufen hier; die Apps zeigen nur die Treffer an. Blockiert (Netz) – die Apps
//! rufen es im Hintergrund auf.

use impala_net::{HttpClient, UreqClient, block_on};
use serde_json::Value;

use crate::core_api::put_file;
use crate::{CoreError, ImpalaCore, Shared, guard, invalid};

/// Ein Treffer der Bildsuche: `thumb` für die Auswahl, `full` zum Übernehmen.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CoverImageHit {
    pub file: String,
    pub thumb: String,
    pub full: String,
    pub width: u32,
    pub height: u32,
    /// „Wikipedia: Artikel“ bzw. „Wikimedia Commons“.
    pub source: String,
    /// Urheber · Lizenz (nur Commons), sonst leer.
    pub credit: String,
}

fn hit_of(v: &Value) -> CoverImageHit {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_owned();
    let n = |k: &str| v[k].as_u64().unwrap_or(0) as u32;
    CoverImageHit {
        file: s("file"),
        thumb: s("thumb"),
        full: s("full"),
        width: n("width"),
        height: n("height"),
        source: s("source"),
        credit: s("credit"),
    }
}

/// Bestes Bild zum Motiv laden und als Cover-Blob ablegen → `cover:…` (KI-Werkzeug `set_cover`).
pub(crate) async fn save_best(core: &Shared, http: &impl HttpClient, query: &str) -> Result<String, String> {
    let (img, bytes, mime) = impala_ai::bilder::best(http, query).await?;
    let id = format!("cover:{}", uuid::Uuid::new_v4());
    put_file(&mut guard(core), &id, bytes, &mime, img["file"].as_str().unwrap_or("Cover"))
        .map_err(|e| e.to_string())?;
    Ok(id)
}

#[uniffi::export]
impl ImpalaCore {
    /// Startbegriff der Bildsuche aus dem Seitentitel (ohne Kapitelnummern und Klammerzusätze).
    pub fn cover_search_start(&self, title: String) -> String {
        impala_ai::bilder::start_query(&title)
    }

    /// Freie Cover-Bilder zum Suchbegriff, Artikelbilder zuerst. Fehler (kein Netz, keine Treffer)
    /// als verständlicher Text in `Invalid`.
    pub fn cover_image_search(&self, query: String) -> Result<Vec<CoverImageHit>, CoreError> {
        let out = block_on(impala_ai::bilder::run(&UreqClient::default(), &serde_json::json!({ "query": query })));
        match out["images"].as_array() {
            Some(list) => Ok(list.iter().map(hit_of).collect()),
            None => Err(invalid(out["error"].as_str().unwrap_or("Keine Bilder gefunden."))),
        }
    }

    /// Vorschaubild eines Treffers (`thumb`) für die Auswahl; `None`, wenn es nicht lädt.
    pub fn cover_thumb(&self, url: String) -> Option<Vec<u8>> {
        block_on(impala_ai::bilder::download(&UreqClient::default(), &url)).ok().map(|(bytes, _)| bytes)
    }

    /// Treffer übernehmen: Bild (`full`) herunterladen und als Cover der Seite bzw. des Hefts
    /// speichern (wie [`ImpalaCore::set_cover_image`]); danach offline verfügbar und synchronisiert.
    pub fn set_cover_from_web(&self, page_id: String, hit: CoverImageHit) -> Result<String, CoreError> {
        let (bytes, mime) =
            block_on(impala_ai::bilder::download(&UreqClient::default(), &hit.full)).map_err(invalid)?;
        self.set_cover_image(page_id, bytes, mime, hit.file)
    }
}

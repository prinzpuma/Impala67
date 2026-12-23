//! Bilder im Heft: einfügen (als `heftBlob`, wie die PWA), Hintergrundseiten, Rahmen, Text und
//! Bilddaten für die Anzeige.

use impala_heft::edit::{self, Change};
use impala_model::command::heft_blob;

use crate::heft::{HeftImage, image_data};
use crate::heft_build::*;
use crate::heft_items::*;
use crate::view::StateReads;
use crate::{CoreError, ImpalaCore, Inner, invalid};

#[uniffi::export]
impl ImpalaCore {
    // ---------- Bilder ----------

    /// Bild einfügen (`bytes` in einem Format, das die Plattform anzeigen kann, `mime` z. B. `image/jpeg`).
    /// Die Daten werden als `heftBlob` gespeichert, falls der Kern sie noch nicht kennt; liefert die Bild-ID.
    #[allow(clippy::too_many_arguments)]
    pub fn heft_add_image(
        &self,
        page_id: String,
        heft_page_id: String,
        bytes: Vec<u8>,
        mime: String,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    ) -> Result<HeftEdit, CoreError> {
        let (data, hash) = edit::image_data_url(&bytes, &mime, "Bild").map_err(edit_error)?;
        let image_id = new_id();
        let mut inner = self.lock();
        inner.heft_page(&page_id, &heft_page_id)?;
        let image =
            HeftImage { id: image_id.clone(), blob_id: Some(hash.clone()), x, y, w, h, ocr: None, background: false };
        let ops = inner.change_ops(&page_id, vec![Change::AddImage { page: heft_page_id, image: image.input() }])?;
        // Erst das Bild, dann das Element: Fremdgeräte sehen es so nie ohne Daten.
        let blob = heft_blob(&inner.model, &hash, &data);
        inner.run_events(blob)?;
        inner.heft_edit(&page_id, ops, vec![image_id])
    }

    /// Neue Seite an Stelle `at` (`None`: hinten) mit einem Bild von `width`×`height` Pixeln als
    /// Hintergrund (PDF-Seite, Scan, Arbeitsblatt): Die Seite übernimmt das Format des Bildes
    /// (`impala_heft::background::background_fit`), `ocr` ist eingebetteter Text für die Suche.
    /// Liefert die Seiten-ID.
    #[allow(clippy::too_many_arguments)]
    pub fn heft_add_background_page(
        &self,
        page_id: String,
        at: Option<u32>,
        bytes: Vec<u8>,
        mime: String,
        width: f64,
        height: f64,
        ocr: Option<String>,
    ) -> Result<String, CoreError> {
        let (data, hash) = edit::image_data_url(&bytes, &mime, "Hintergrund").map_err(edit_error)?;
        let id = new_id();
        let ops = edit::background_page_ops(at, &id, new_id(), hash.clone(), (width, height), ocr);
        let mut inner = self.lock();
        inner.heft(&page_id)?;
        let blob = heft_blob(&inner.model, &hash, &data);
        inner.run_events(blob)?;
        inner.heft_edit(&page_id, ops, vec![id.clone()])?;
        Ok(id)
    }

    /// Bytes und MIME-Typ eines Bilds (lädt es bei Bedarf aus Checkpoint bzw. Log nach; Altbilder mit
    /// `src` ebenso). `None`, solange die Daten fehlen (Fremdgerät hat sie noch nicht geschickt).
    pub fn heft_image_data(
        &self,
        page_id: String,
        heft_page_id: String,
        image_id: String,
    ) -> Result<Option<HeftImageData>, CoreError> {
        let view = self.read();
        let image = view
            .heft_page(&page_id, &heft_page_id)?
            .all_images()
            .find(|i| i.id == image_id)
            .cloned()
            .ok_or_else(|| invalid(format!("Kein Bild {image_id}")))?;
        let data = match image.r#ref.filter(|r| !r.is_empty()) {
            // Meist schon im Speicher; nur zum Nachladen braucht es die Schreibsperre. Sonst wartete jedes
            // Bild einer Seite auf einen laufenden Sync, und Zeichnen hielt umgekehrt das Speichern auf.
            Some(hash) => match view.model.state().hefte.blobs.get(&hash).cloned() {
                Some(data) => Some(data),
                None => {
                    let mut inner = self.lock();
                    inner.hydrate_heft_blobs(std::slice::from_ref(&hash))?;
                    inner.model.state().hefte.blobs.get(&hash).cloned()
                }
            },
            None => image.src,
        };
        Ok(data.and_then(|d| edit::split_data_url(&d)).map(|(mime, bytes)| HeftImageData { bytes, mime }))
    }

    /// Rahmen eines Bilds ändern (Verschieben, Skalieren).
    #[allow(clippy::too_many_arguments)]
    pub fn heft_set_image_frame(
        &self,
        page_id: String,
        heft_page_id: String,
        image_id: String,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    ) -> Result<HeftEdit, CoreError> {
        let mut inner = self.lock();
        let mut image = inner.image_record(&page_id, &heft_page_id, &image_id)?;
        (image.x, image.y, image.w, image.h) = (x, y, w, h);
        let ops = inner.change_ops(&page_id, vec![Change::SetImage { page: heft_page_id, image: image.input() }])?;
        inner.heft_edit(&page_id, ops, Vec::new())
    }

    /// Erkannten Text eines Scans speichern (leer: löschen).
    pub fn heft_set_image_text(
        &self,
        page_id: String,
        heft_page_id: String,
        image_id: String,
        text: String,
    ) -> Result<HeftEdit, CoreError> {
        let mut inner = self.lock();
        let mut image = inner.image_record(&page_id, &heft_page_id, &image_id)?;
        image.ocr = Some(text).filter(|t| !t.is_empty());
        let ops = inner.change_ops(&page_id, vec![Change::SetImage { page: heft_page_id, image: image.input() }])?;
        inner.heft_edit(&page_id, ops, Vec::new())
    }

    pub fn heft_remove_images(
        &self,
        page_id: String,
        heft_page_id: String,
        ids: Vec<String>,
    ) -> Result<HeftEdit, CoreError> {
        self.heft_apply(page_id, vec![HeftChange::RemoveImages { page: heft_page_id, ids }])
    }
}

impl Inner {
    /// Bild der Seite als Datensatz (zum Ändern einzelner Felder).
    fn image_record(&self, page_id: &str, heft_page_id: &str, image_id: &str) -> Result<HeftImage, CoreError> {
        let pg = self.heft_page(page_id, heft_page_id)?;
        pg.images
            .iter()
            .find(|i| i.id == image_id)
            .map(image_data)
            .ok_or_else(|| invalid(format!("Kein Bild {image_id}")))
    }
}

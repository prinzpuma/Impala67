//! Bilder im Heft: einfügen (als `heftBlob`, wie die PWA), Hintergrundseiten, Rahmen, Text und
//! Bilddaten für die Anzeige.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use impala_heft::{HeftOp, Image, blob_id};
use serde_json::json;

use crate::heft::{HeftImage, image_data};
use crate::heft_build::*;
use crate::heft_items::*;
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
        if bytes.is_empty() || !mime.starts_with("image/") || mime.contains([';', ',']) {
            return Err(invalid("Bild: Bytes und ein MIME-Typ wie image/png nötig"));
        }
        let data = format!("data:{mime};base64,{}", STANDARD.encode(&bytes));
        let hash = blob_id(&data);
        let image_id = new_id();
        let mut inner = self.lock();
        inner.heft_page(&page_id, &heft_page_id)?;
        let image =
            HeftImage { id: image_id.clone(), blob_id: Some(hash.clone()), x, y, w, h, ocr: None, background: false };
        let ops = inner.change_ops(&page_id, vec![HeftChange::AddImage { page: heft_page_id, image }])?;
        // Erst das Bild, dann das Element: Fremdgeräte sehen es so nie ohne Daten. Ein im Checkpoint
        // schon bekanntes Bild braucht kein zweites (mehrere MB großes) Event.
        if !inner.model.has_heft_blob(&hash) {
            inner.dispatch("heftBlob", json!({ "hash": hash, "data": data }))?;
        }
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
        if bytes.is_empty() || !mime.starts_with("image/") || mime.contains([';', ',']) {
            return Err(invalid("Hintergrund: Bytes und ein MIME-Typ wie image/png nötig"));
        }
        let data = format!("data:{mime};base64,{}", STANDARD.encode(&bytes));
        let hash = blob_id(&data);
        let (page_h, [x, y, w, h]) = impala_heft::background::background_fit(width, height);
        let id = new_id();
        let mut page = impala_heft::HeftPage::empty(id.clone(), impala_heft::Paper::Blank);
        page.height = Some(page_h);
        page.background = Some(Image {
            id: new_id(),
            r#ref: Some(hash.clone()),
            x: Some(x),
            y: Some(y),
            w: Some(w),
            h: Some(h),
            ocr: ocr.map(|o| o.trim().to_owned()).filter(|o| !o.is_empty()),
            ..Default::default()
        });
        let mut ops = vec![HeftOp::PageAdd {
            at: at.map(f64::from),
            page: id.clone(),
            paper: Some(impala_heft::Paper::Blank),
            height: Some(page_h),
        }];
        ops.extend(impala_heft::background::background_ops(&id, false, page.background.clone()));
        let text = impala_heft::compose_page_text("", &page);
        if !text.is_empty() {
            ops.push(HeftOp::Ocr {
                page: id.clone(),
                text,
                src: String::new(),
                key: impala_heft::ocr::content_key(&page),
            });
        }
        let mut inner = self.lock();
        inner.heft(&page_id)?;
        if !inner.model.has_heft_blob(&hash) {
            inner.dispatch("heftBlob", json!({ "hash": hash, "data": data }))?;
        }
        inner.heft_ops(&page_id, ops)?;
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
        let mut guard = self.lock();
        let inner = &mut *guard;
        let image = inner
            .heft_page(&page_id, &heft_page_id)?
            .all_images()
            .find(|i| i.id == image_id)
            .cloned()
            .ok_or_else(|| invalid(format!("Kein Bild {image_id}")))?;
        let data = match image.r#ref.filter(|r| !r.is_empty()) {
            Some(hash) => {
                if !inner.model.state().hefte.blobs.contains_key(&hash) {
                    inner.model.hydrate_heft_blobs(&inner.storage, Some(std::slice::from_ref(&hash)))?;
                }
                inner.model.state().hefte.blobs.get(&hash).cloned()
            }
            None => image.src,
        };
        drop(guard);
        Ok(data.and_then(|d| split_data_url(&d)).map(|(mime, bytes)| HeftImageData { bytes, mime }))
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
        let ops = inner.change_ops(&page_id, vec![HeftChange::SetImage { page: heft_page_id, image }])?;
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
        let ops = inner.change_ops(&page_id, vec![HeftChange::SetImage { page: heft_page_id, image }])?;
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

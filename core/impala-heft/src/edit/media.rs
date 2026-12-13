//! Bilddaten (dataURL) und Seiten mit Hintergrundbild (PDF-Seite, Scan, Arbeitsblatt).

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use super::{EditError, invalid};
use crate::background::{background_fit, background_ops};
use crate::doc::{HeftPage, Image, Paper, blob_id, compose_page_text};
use crate::ops::HeftOp;

/// Bilddaten als dataURL und ihr Inhalts-Hash (`heftBlob`). Nur `image/…` ohne Parameter;
/// `what` leitet die Fehlermeldung ein (`Bild`, `Hintergrund`).
pub fn image_data_url(bytes: &[u8], mime: &str, what: &str) -> Result<(String, String), EditError> {
    if bytes.is_empty() || !mime.starts_with("image/") || mime.contains([';', ',']) {
        return Err(invalid(format!("{what}: Bytes und ein MIME-Typ wie image/png nötig")));
    }
    let data = format!("data:{mime};base64,{}", STANDARD.encode(bytes));
    let hash = blob_id(&data);
    Ok((data, hash))
}

/// dataURL → (MIME, Bytes). Nur Base64 und Prozent-Kodierung, wie `readAsDataURL` sie schreibt.
pub fn split_data_url(url: &str) -> Option<(String, Vec<u8>)> {
    let (head, body) = url.strip_prefix("data:")?.split_once(',')?;
    let mut parts = head.split(';');
    let mime = parts.next().filter(|m| !m.is_empty()).unwrap_or("application/octet-stream").to_owned();
    let bytes = if parts.any(|p| p.eq_ignore_ascii_case("base64")) {
        STANDARD.decode(body.trim()).ok()?
    } else {
        let raw = body.as_bytes();
        let mut out = Vec::with_capacity(raw.len());
        let mut i = 0;
        while i < raw.len() {
            let hex = |b: u8| (b as char).to_digit(16);
            match (raw[i], raw.get(i + 1).and_then(|b| hex(*b)), raw.get(i + 2).and_then(|b| hex(*b))) {
                (b'%', Some(h), Some(l)) => {
                    out.push((h * 16 + l) as u8);
                    i += 3;
                }
                (b, ..) => {
                    out.push(b);
                    i += 1;
                }
            }
        }
        out
    };
    Some((mime, bytes))
}

/// Neue Seite `id` an Stelle `at` (`None`: hinten) mit dem Bild `hash` von `width`×`height` Pixeln
/// als Hintergrund: Die Seite übernimmt das Format des Bildes, `ocr` ist eingebetteter Text für
/// die Suche. `image_id` ist die ID des Hintergrunds.
pub fn background_page_ops(
    at: Option<u32>,
    id: &str,
    image_id: String,
    hash: String,
    (width, height): (f64, f64),
    ocr: Option<String>,
) -> Vec<HeftOp> {
    let (page_h, [x, y, w, h]) = background_fit(width, height);
    let mut page = HeftPage::empty(id, Paper::Blank);
    page.height = Some(page_h);
    page.background = Some(Image {
        id: image_id,
        r#ref: Some(hash),
        x: Some(x),
        y: Some(y),
        w: Some(w),
        h: Some(h),
        ocr: ocr.map(|o| o.trim().to_owned()).filter(|o| !o.is_empty()),
        ..Default::default()
    });
    let mut ops = vec![HeftOp::PageAdd {
        at: at.map(f64::from),
        page: id.to_owned(),
        paper: Some(Paper::Blank),
        height: Some(page_h),
    }];
    ops.extend(background_ops(id, false, page.background.clone()));
    let text = compose_page_text("", &page);
    if !text.is_empty() {
        ops.push(HeftOp::Ocr { page: id.to_owned(), text, src: String::new(), key: crate::ocr::content_key(&page) });
    }
    ops
}

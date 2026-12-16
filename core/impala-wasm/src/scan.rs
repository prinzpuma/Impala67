//! Dokument-Scanner (`impala-scan`) für die PWA: Farbe, S/W, Graustufen, Foto.

use impala_scan::{RgbaImage, ScanMode, apply_scan_mode_pixels};
use wasm_bindgen::prelude::*;

/// Filter auf RGBA-Bildpunkte anwenden; liefert das fertige Bild (gleiche Größe).
#[wasm_bindgen(js_name = scanFilter)]
pub fn scan_filter(rgba: Vec<u8>, width: u32, height: u32, mode: &str) -> Result<Vec<u8>, JsError> {
    let mut pix = RgbaImage::new(width, height, rgba).map_err(JsError::new)?;
    apply_scan_mode_pixels(&mut pix, ScanMode::from_name(mode));
    Ok(pix.data)
}

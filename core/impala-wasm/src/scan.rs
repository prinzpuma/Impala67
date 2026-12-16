//! Dokument-Scanner (`impala-scan`) für die PWA: Blatterkennung, Live-Prüfung, Entzerrung,
//! Filter (Farbe, S/W, Graustufen, Foto), Drehung und Qualitätsprüfung.

use impala_scan::{
    Point, Quad, RgbaImage, Rotation, ScanMode, apply_scan_mode_pixels, detect_quad_pixels, detect_sizes,
    downscale_pixels, lum_stats_pixels, rotate_pixels, scan_quality_pixels, to_gray, warp_pixels,
};
use wasm_bindgen::prelude::*;

fn quad_of(corners: &[f64]) -> Result<Quad, JsError> {
    if corners.len() != 8 {
        return Err(JsError::new("Vier Ecken (8 Koordinaten) erwartet"));
    }
    Ok(Quad([
        Point(corners[0], corners[1]),
        Point(corners[2], corners[3]),
        Point(corners[4], corners[5]),
        Point(corners[6], corners[7]),
    ]))
}

/// Ergebnis eines fertigen Scans aus `scanProcess`: Bildmaße, Qualität als JSON und Rohpixel.
#[wasm_bindgen]
pub struct ScanResult {
    pub width: u32,
    pub height: u32,
    data: Vec<u8>,
    quality_json: String,
}

#[wasm_bindgen]
impl ScanResult {
    #[wasm_bindgen(js_name = takeData)]
    pub fn take_data(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.data)
    }

    #[wasm_bindgen(getter, js_name = qualityJson)]
    pub fn quality_json(&self) -> String {
        self.quality_json.clone()
    }
}

/// Filter auf RGBA-Bildpunkte anwenden; liefert das fertige Bild (gleiche Größe).
#[wasm_bindgen(js_name = scanFilter)]
pub fn scan_filter(rgba: Vec<u8>, width: u32, height: u32, mode: &str) -> Result<Vec<u8>, JsError> {
    let mut pix = RgbaImage::new(width, height, rgba).map_err(JsError::new)?;
    apply_scan_mode_pixels(&mut pix, ScanMode::from_name(mode));
    Ok(pix.data)
}

/// Blattkanten eines (vorverkleinerten) Fotos finden; liefert `[x0, y0, … x3, y3]` in Eingabepixeln.
#[wasm_bindgen(js_name = scanDetect)]
pub fn scan_detect(rgba: Vec<u8>, width: u32, height: u32) -> Result<Vec<f64>, JsError> {
    let pix = RgbaImage::new(width, height, rgba).map_err(JsError::new)?;
    let sizes = detect_sizes(width, height);
    let analysis = downscale_pixels(&pix, sizes.dw, sizes.dh);
    let refine = to_gray(&downscale_pixels(&pix, sizes.gw, sizes.gh));
    let quad = detect_quad_pixels(&analysis, width, height, Some(&refine));
    Ok(quad.0.iter().flat_map(|p| [p.0, p.1]).collect())
}

/// Live-Prüfung eines kleinen Videobilds (~300 px): Ecken + Helligkeit/Kontrast/Schärfe als JSON.
#[wasm_bindgen(js_name = scanLive)]
pub fn scan_live(rgba: Vec<u8>, width: u32, height: u32) -> Result<String, JsError> {
    let pix = RgbaImage::new(width, height, rgba).map_err(JsError::new)?;
    let stats = lum_stats_pixels(&pix, 2);
    let gray = to_gray(&pix);
    let quad = detect_quad_pixels(&pix, width, height, Some(&gray));
    let corners: [[f64; 2]; 4] = quad.0.map(|p| [p.0, p.1]);
    serde_json::to_string(&serde_json::json!({
        "quad": corners,
        "mean": stats.mean,
        "contrast": stats.contrast,
        "sharp": stats.sharp,
    }))
    .map_err(|e| JsError::new(&e.to_string()))
}

/// Kompletter Scan in einem WASM-Aufruf: entzerren, Filter anwenden, drehen, Qualität prüfen.
#[wasm_bindgen(js_name = scanProcess)]
pub fn scan_process(
    rgba: Vec<u8>,
    width: u32,
    height: u32,
    corners: Vec<f64>,
    mode: &str,
    rot: i32,
) -> Result<ScanResult, JsError> {
    let pix = RgbaImage::new(width, height, rgba).map_err(JsError::new)?;
    let mut out = warp_pixels(&pix, &quad_of(&corners)?);
    apply_scan_mode_pixels(&mut out, ScanMode::from_name(mode));
    let out = rotate_pixels(&out, Rotation::from_steps(rot));
    let quality = scan_quality_pixels(&out);
    let quality_json = serde_json::to_string(&quality).map_err(|e| JsError::new(&e.to_string()))?;
    Ok(ScanResult { width: out.width, height: out.height, data: out.data, quality_json })
}

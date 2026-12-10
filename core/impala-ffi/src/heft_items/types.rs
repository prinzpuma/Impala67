//! Datensätze der Heft-Bearbeitung: Auswahl, Änderungen, Ergebnis, OCR-Aufträge, Bilddaten.

use super::*;

/// Gewählte Elemente einer Heftseite (IDs von Strichen, Bildern und Textfeldern).
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct HeftSelection {
    pub strokes: Vec<String>,
    pub images: Vec<String>,
    pub texts: Vec<String>,
}

/// Ergebnis einer Lasso-Auswahl: die gewählten Elemente samt Rahmen.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftLassoSelection {
    pub selection: HeftSelection,
    pub bounds: Option<HeftRect>,
}

/// Eine einzelne Änderung an einem Heft. Mehrere davon gehen als ein Event hinein
/// ([`ImpalaCore::heft_apply`]). `page` ist immer die Heftseite, nicht das Heft.
///
/// `Set*` ersetzt die bekannten Felder des Elements durch die des Datensatzes; unbekannte Felder
/// (z. B. `opacity` eines Strichs) bleiben erhalten.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum HeftChange {
    AddStroke {
        page: String,
        stroke: HeftStroke,
    },
    SetStroke {
        page: String,
        stroke: HeftStroke,
    },
    RemoveStrokes {
        page: String,
        ids: Vec<String>,
    },
    AddImage {
        page: String,
        image: HeftImage,
    },
    SetImage {
        page: String,
        image: HeftImage,
    },
    RemoveImages {
        page: String,
        ids: Vec<String>,
    },
    AddText {
        page: String,
        text: HeftText,
    },
    SetText {
        page: String,
        text: HeftText,
    },
    RemoveTexts {
        page: String,
        ids: Vec<String>,
    },
    /// Neue Seite `page` an Position `at` (`None`: hinten).
    AddPage {
        at: Option<u32>,
        page: String,
        paper: Option<String>,
    },
    RemovePage {
        page: String,
    },
    /// Neue Reihenfolge aller Seiten-IDs.
    SetPageOrder {
        order: Vec<String>,
    },
    /// `lined`, `grid`, `dots` oder `blank`.
    SetPaper {
        page: String,
        paper: String,
    },
    /// Erkannter Handschrift-Text der Seite (die Erkennung selbst macht die Plattform).
    SetPageText {
        page: String,
        text: String,
    },
}

/// Ergebnis einer Änderung.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftEdit {
    /// IDs der neu angelegten Elemente bzw. Seiten (in Eingabereihenfolge).
    pub ids: Vec<String>,
    /// Umkehr als JSON-Operationen für [`ImpalaCore::heft_apply_ops`]; `[]`, wenn nichts zu tun war.
    /// Deren Ergebnis ist wiederum die Umkehr (Wiederholen).
    pub undo: String,
}

/// Eine Heftseite, die auf dieser Plattform (`src`) noch erkannt oder aufgewertet werden sollte.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftOcrJob {
    pub page_id: String,
    pub heft_page_id: String,
    pub content_key: String,
    /// Bild-ID des Seitenhintergrunds, dessen Text noch fehlt: mitlesen (`heft_image_data`) und als
    /// `background_text` an `heft_record_ocr` geben. `None`: nur die Handschrift.
    pub background_id: Option<String>,
}

/// Rechteck in Seitenkoordinaten.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftRect {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl From<BBox> for HeftRect {
    fn from(b: BBox) -> Self {
        HeftRect { min_x: b.min_x, min_y: b.min_y, max_x: b.max_x, max_y: b.max_y }
    }
}

/// Bilddaten eines Heft-Bilds.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftImageData {
    pub bytes: Vec<u8>,
    pub mime: String,
}

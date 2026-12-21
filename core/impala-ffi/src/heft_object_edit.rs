//! Bilder und Textfelder im Heft bearbeiten: Trefferprüfung, Griffe und Seitengrenzen aus
//! `impala_heft::object_edit` (dieselbe Logik wie in PWA und beiden nativen Apps).

use impala_heft::object_edit::{self, ObjFrame, ObjGrip, ObjKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum HeftObjKind {
    Image,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct HeftObjFrame {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl From<HeftObjFrame> for ObjFrame {
    fn from(f: HeftObjFrame) -> Self {
        ObjFrame { x: f.x, y: f.y, w: f.w, h: f.h }
    }
}

impl From<ObjFrame> for HeftObjFrame {
    fn from(f: ObjFrame) -> Self {
        HeftObjFrame { x: f.x, y: f.y, w: f.w, h: f.h }
    }
}

impl From<HeftObjKind> for ObjKind {
    fn from(k: HeftObjKind) -> Self {
        match k {
            HeftObjKind::Image => ObjKind::Image,
            HeftObjKind::Text => ObjKind::Text,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct HeftObjHit {
    pub kind: HeftObjKind,
    pub index: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum HeftObjGrip {
    Move,
    Resize,
    Delete,
}

impl From<HeftObjGrip> for ObjGrip {
    fn from(g: HeftObjGrip) -> Self {
        match g {
            HeftObjGrip::Move => ObjGrip::Move,
            HeftObjGrip::Resize => ObjGrip::Resize,
            HeftObjGrip::Delete => ObjGrip::Delete,
        }
    }
}

/// Oberstes Objekt (Bild/Textfeld) unter `(x, y)` auf einer Seite mit Höhe `page_height`.
#[uniffi::export]
pub fn heft_hit_object(
    images: Vec<HeftObjFrame>,
    image_backgrounds: Vec<bool>,
    texts: Vec<HeftObjFrame>,
    x: f64,
    y: f64,
    page_height: f64,
    tap: bool,
) -> Option<HeftObjHit> {
    let imgs: Vec<(ObjFrame, bool)> =
        images.into_iter().enumerate().map(|(i, f)| (f.into(), image_backgrounds.get(i).copied().unwrap_or(false))).collect();
    let txts: Vec<ObjFrame> = texts.into_iter().map(Into::into).collect();
    object_edit::hit_object(&imgs, &txts, x, y, page_height, tap).map(|(kind, idx)| HeftObjHit {
        kind: match kind {
            ObjKind::Image => HeftObjKind::Image,
            ObjKind::Text => HeftObjKind::Text,
        },
        index: idx as u32,
    })
}

/// Was ein Zeiger bei `(x, y)` am ausgewählten Objekt greift.
#[uniffi::export]
pub fn heft_object_grip(
    frame: HeftObjFrame,
    x: f64,
    y: f64,
    finger: bool,
    allow_delete: bool,
) -> Option<HeftObjGrip> {
    object_edit::object_grip(frame.into(), x, y, finger, allow_delete).map(|g| match g {
        ObjGrip::Move => HeftObjGrip::Move,
        ObjGrip::Resize => HeftObjGrip::Resize,
        ObjGrip::Delete => HeftObjGrip::Delete,
    })
}

/// Neuer Rahmen nach Verschieben oder Skalieren um `(dx, dy)` vom Startrahmen `orig`.
#[uniffi::export]
pub fn heft_drag_object(
    orig: HeftObjFrame,
    kind: HeftObjKind,
    grip: HeftObjGrip,
    dx: f64,
    dy: f64,
    page_height: f64,
) -> HeftObjFrame {
    object_edit::drag_object(orig.into(), kind.into(), grip.into(), dx, dy, page_height).into()
}

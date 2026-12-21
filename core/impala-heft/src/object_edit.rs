//! Bilder und Textfelder im Heft direkt auswählen, verschieben, skalieren und löschen.
//! PWA (WASM), Android und iPad (FFI) leiten nur Zeiger und Rahmen weiter; Trefferprüfung,
//! Griffe und Seitengrenzen gelten damit auf allen drei Plattformen identisch.

use crate::doc::{PAGE_H, PAGE_W};
use crate::geometry::near_point;

/// Art eines Objekts auf der Heftseite (Formen liegen in `shape_edit`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjKind {
    Image,
    Text,
}

/// Achsenparalleler Rahmen eines Bilds oder Textfelds in Seiteneinheiten.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObjFrame {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl ObjFrame {
    pub fn contains(&self, px: f64, py: f64) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

/// Was ein Zeiger an einem ausgewählten Objekt greift.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjGrip {
    Move,
    Resize,
    Delete,
}

/// Ab diesem Flächenanteil einer Seite gilt ein Bild als seitenfüllend (nur per Halten wählbar).
pub const PAGE_SIZED_RATIO: f64 = 0.6;
/// So viel eines Objekts bleibt beim Verschieben auf der Seite greifbar.
pub const KEEP_ON_PAGE: f64 = 20.0;
pub const MIN_IMAGE_W: f64 = 40.0;
pub const MIN_TEXT_W: f64 = 120.0;
const FINGER_TOL: f64 = 22.0;
const PEN_TOL: f64 = 16.0;

fn effective_page_h(page_h: f64) -> f64 {
    if page_h.is_finite() && page_h > 0.0 { page_h } else { PAGE_H }
}

/// Oberstes Objekt unter `(x, y)`: erst Textfelder (von oben nach unten), dann Bilder ohne
/// Seitenhintergrund. Bei `tap == true` werden seitenfüllende Bilder übersprungen.
pub fn hit_object(
    images: &[(ObjFrame, bool)],
    texts: &[ObjFrame],
    x: f64,
    y: f64,
    page_h: f64,
    tap: bool,
) -> Option<(ObjKind, usize)> {
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let page_h = effective_page_h(page_h);
    if let Some((i, _)) = texts.iter().enumerate().rev().find(|(_, f)| f.contains(x, y)) {
        return Some((ObjKind::Text, i));
    }
    let page_area = PAGE_W * page_h * PAGE_SIZED_RATIO;
    images
        .iter()
        .enumerate()
        .rev()
        .find(|(_, (f, bg))| !*bg && f.contains(x, y) && !(tap && f.w * f.h > page_area))
        .map(|(i, _)| (ObjKind::Image, i))
}

/// Was ein Zeiger bei `(x, y)` am ausgewählten Objekt greift (Löschgriff oben rechts,
/// Skaliergriff unten rechts, sonst die Fläche).
pub fn object_grip(frame: ObjFrame, x: f64, y: f64, finger: bool, allow_delete: bool) -> Option<ObjGrip> {
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let tol = if finger { FINGER_TOL } else { PEN_TOL };
    if allow_delete && near_point(&[x, y], frame.x + frame.w, frame.y, tol) {
        return Some(ObjGrip::Delete);
    }
    if near_point(&[x, y], frame.x + frame.w, frame.y + frame.h, tol) {
        return Some(ObjGrip::Resize);
    }
    frame.contains(x, y).then_some(ObjGrip::Move)
}

/// Neuer Rahmen beim Verschieben oder Skalieren um `(dx, dy)` vom Startrahmen `orig`.
pub fn drag_object(orig: ObjFrame, kind: ObjKind, grip: ObjGrip, dx: f64, dy: f64, page_h: f64) -> ObjFrame {
    if !dx.is_finite()
        || !dy.is_finite()
        || !orig.x.is_finite()
        || !orig.y.is_finite()
        || !orig.w.is_finite()
        || !orig.h.is_finite()
    {
        return orig;
    }
    let page_h = effective_page_h(page_h);
    match grip {
        ObjGrip::Delete => orig,
        ObjGrip::Move => {
            let min_x = KEEP_ON_PAGE - orig.w;
            let max_x = PAGE_W - KEEP_ON_PAGE;
            let min_y = KEEP_ON_PAGE - orig.h;
            let max_y = page_h - KEEP_ON_PAGE;
            let (lo_x, hi_x) = if min_x <= max_x { (min_x, max_x) } else { (max_x, max_x) };
            let (lo_y, hi_y) = if min_y <= max_y { (min_y, max_y) } else { (max_y, max_y) };
            ObjFrame {
                x: (orig.x + dx).clamp(lo_x, hi_x),
                y: (orig.y + dy).clamp(lo_y, hi_y),
                w: orig.w,
                h: orig.h,
            }
        }
        ObjGrip::Resize => match kind {
            ObjKind::Image => {
                if orig.h <= 0.0 || orig.w <= 0.0 {
                    return orig;
                }
                let max_w = (PAGE_W - orig.x).max(orig.w.max(MIN_IMAGE_W));
                let w = (orig.w + dx).clamp(MIN_IMAGE_W, max_w);
                let h = w * orig.h / orig.w.max(1.0);
                ObjFrame { x: orig.x, y: orig.y, w, h }
            }
            ObjKind::Text => {
                let max_w = (PAGE_W - orig.x).max(orig.w.max(MIN_TEXT_W));
                let w = (orig.w + dx).clamp(MIN_TEXT_W, max_w);
                ObjFrame { x: orig.x, y: orig.y, w, h: orig.h }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IMG: ObjFrame = ObjFrame { x: 100.0, y: 100.0, w: 200.0, h: 100.0 };
    const TXT: ObjFrame = ObjFrame { x: 150.0, y: 120.0, w: 180.0, h: 60.0 };

    #[test]
    fn text_gewinnt_ueber_bild_und_hintergrund_wird_ignoriert() {
        let bg = ObjFrame { x: 0.0, y: 0.0, w: 1000.0, h: 1414.0 };
        assert_eq!(hit_object(&[(IMG, false), (bg, true)], &[TXT], 180.0, 140.0, 1414.0, true), Some((ObjKind::Text, 0)));
        assert_eq!(hit_object(&[(bg, true)], &[], 500.0, 500.0, 1414.0, false), None);
    }

    #[test]
    fn seitenfuellendes_bild_nutzt_echte_seitenhoehe() {
        let scan = ObjFrame { x: 0.0, y: 0.0, w: 900.0, h: 450.0 };
        // Bei Seitenhöhe 500: 900*450 = 405000 > 1000*500*0.6 = 300000 → Tap überspringt, Halten trifft.
        assert_eq!(hit_object(&[(scan, false)], &[], 200.0, 200.0, 500.0, true), None);
        assert_eq!(hit_object(&[(scan, false)], &[], 200.0, 200.0, 500.0, false), Some((ObjKind::Image, 0)));
        // Bei Seitenhöhe 1414: 405000 < 848400 → Tap trifft.
        assert_eq!(hit_object(&[(scan, false)], &[], 200.0, 200.0, 1414.0, true), Some((ObjKind::Image, 0)));
    }

    #[test]
    fn griffe_und_clamping() {
        assert_eq!(object_grip(IMG, 300.0, 100.0, true, true), Some(ObjGrip::Delete));
        assert_eq!(object_grip(IMG, 300.0, 100.0, true, false), Some(ObjGrip::Move));
        assert_eq!(object_grip(IMG, 305.0, 205.0, false, true), Some(ObjGrip::Resize));
        assert_eq!(object_grip(IMG, 150.0, 150.0, true, true), Some(ObjGrip::Move));
        assert_eq!(object_grip(IMG, 10.0, 10.0, true, true), None);

        let moved = drag_object(IMG, ObjKind::Image, ObjGrip::Move, 5000.0, -5000.0, 600.0);
        assert_eq!((moved.x, moved.y), (980.0, -80.0));

        let resized_img = drag_object(IMG, ObjKind::Image, ObjGrip::Resize, -500.0, 0.0, 600.0);
        assert_eq!((resized_img.w, resized_img.h), (40.0, 20.0));

        let resized_txt = drag_object(TXT, ObjKind::Text, ObjGrip::Resize, -500.0, 0.0, 600.0);
        assert_eq!((resized_txt.w, resized_txt.h), (120.0, 60.0));

        // Keine Panik bei ungültigen/winzigen Grenzen oder Objekt am rechten Rand.
        let edge = ObjFrame { x: 980.0, y: 100.0, w: 200.0, h: 100.0 };
        assert_eq!(drag_object(edge, ObjKind::Image, ObjGrip::Resize, 1.0, 0.0, 600.0).w, 200.0);
        let tiny = ObjFrame { x: 0.0, y: 0.0, w: 10.0, h: 10.0 };
        let _ = drag_object(tiny, ObjKind::Image, ObjGrip::Move, 0.0, 0.0, 10.0);
        let bad = ObjFrame { x: f64::NAN, y: 0.0, w: 100.0, h: 50.0 };
        assert!(drag_object(bad, ObjKind::Image, ObjGrip::Move, 5.0, 5.0, 600.0).x.is_nan());
    }
}

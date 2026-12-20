//! Gezeichnete Formen antippen, ziehen und drehen: Hülle um `impala_heft::shape_edit`. Alles reine
//! Rechnung; gespeichert wird die neue Form über [`crate::ImpalaCore::heft_set_strokes`].
//! `unit`: Seiteneinheiten je Bildschirmpunkt (dp, pt).

use impala_heft::shape_edit::{self, ShapeGrip};

use crate::heft::HeftShape;

/// Form eines Strichs mit seiner Dicke, für [`heft_shape_at`].
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftShapeItem {
    pub shape: HeftShape,
    pub size: f64,
}

/// Was ein Zeiger an der ausgewählten Form greift.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum HeftShapeGrip {
    /// Ganze Form verschieben.
    Body,
    Rotate,
    /// Griff `points[index]` aus [`HeftShapeHandles`].
    Point {
        index: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct HeftSpot {
    pub x: f64,
    pub y: f64,
}

impl From<[f64; 2]> for HeftSpot {
    fn from([x, y]: [f64; 2]) -> Self {
        HeftSpot { x, y }
    }
}

/// Griffe einer ausgewählten Form zum Zeichnen.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftShapeHandles {
    pub points: Vec<HeftSpot>,
    /// Drehgriff; `None` bei Linie und Pfeil.
    pub rotate: Option<HeftSpot>,
    /// Punkt der Form, an dem der Stiel des Drehgriffs beginnt.
    pub stem: Option<HeftSpot>,
    /// Gestrichelter Rahmen als Linienzug; leer, wo die Form selbst reicht.
    pub frame: Vec<HeftSpot>,
}

/// Oberste Form unter einem Tipp: Index in `items` (Zeichenreihenfolge).
#[uniffi::export]
pub fn heft_shape_at(items: Vec<HeftShapeItem>, x: f64, y: f64, unit: f64) -> Option<u32> {
    let shapes: Vec<_> = items.iter().map(|i| (i.shape.to_core(), i.size)).collect();
    shape_edit::shape_at(shapes.iter().map(|(s, size)| (Some(s), *size)), [x, y], unit).map(|i| i as u32)
}

#[uniffi::export]
pub fn heft_shape_handles(shape: HeftShape, unit: f64, page_height: f64) -> Option<HeftShapeHandles> {
    let h = shape_edit::shape_handles(&shape.to_core(), unit, page_height)?;
    Some(HeftShapeHandles {
        points: h.points.into_iter().map(Into::into).collect(),
        rotate: h.rotate.map(|(p, _)| p.into()),
        stem: h.rotate.map(|(_, s)| s.into()),
        frame: h.frame.into_iter().map(Into::into).collect(),
    })
}

/// `pen`: Der Stift greift nur Griffe und Linie, im Inneren schreibt er weiter. `None`: daneben.
#[uniffi::export]
pub fn heft_shape_grip(
    shape: HeftShape,
    x: f64,
    y: f64,
    unit: f64,
    page_height: f64,
    pen: bool,
) -> Option<HeftShapeGrip> {
    shape_edit::shape_grip(&shape.to_core(), [x, y], unit, page_height, pen).map(|g| match g {
        ShapeGrip::Body => HeftShapeGrip::Body,
        ShapeGrip::Rotate => HeftShapeGrip::Rotate,
        ShapeGrip::Point(i) => HeftShapeGrip::Point { index: i as u32 },
    })
}

/// Form nach dem Ziehen eines Griffs von `from` nach `to`, gerechnet von der Form bei Gestenbeginn.
#[uniffi::export]
pub fn heft_drag_shape(
    shape: HeftShape,
    grip: HeftShapeGrip,
    from: HeftSpot,
    to: HeftSpot,
    unit: f64,
    page_height: f64,
) -> HeftShape {
    let grip = match grip {
        HeftShapeGrip::Body => ShapeGrip::Body,
        HeftShapeGrip::Rotate => ShapeGrip::Rotate,
        HeftShapeGrip::Point { index } => ShapeGrip::Point(index as usize),
    };
    let out = shape_edit::drag_shape(&shape.to_core(), grip, [from.x, from.y], [to.x, to.y], unit, page_height);
    HeftShape::from_core(&out).unwrap_or(shape)
}

/// Form, solange der Stift nach dem Erkennen (bei `from`) noch liegt und weiterzieht.
#[uniffi::export]
pub fn heft_pull_held_shape(shape: HeftShape, from: HeftSpot, to: HeftSpot, unit: f64) -> HeftShape {
    let out = shape_edit::pull_held_shape(&shape.to_core(), [from.x, from.y], [to.x, to.y], unit);
    HeftShape::from_core(&out).unwrap_or(shape)
}

/// Um den Ursprung skaliert, gedreht (Radiant) und dann um (`dx`, `dy`) verschoben, z. B. mit dem Lasso.
#[uniffi::export]
pub fn heft_transform_shape(shape: HeftShape, factor: f64, angle: f64, dx: f64, dy: f64) -> HeftShape {
    let out = shape_edit::transform_shape(&shape.to_core(), factor, angle, [dx, dy]);
    HeftShape::from_core(&out).unwrap_or(shape)
}

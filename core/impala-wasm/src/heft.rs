//! Heft-Logik (`impala-heft`) für die PWA: Geometrie, Formerkennung, Radierer, Lasso,
//! Dokument-Diff und PDF-Hülle. Zeichnen und Eingabe bleiben in JS. Striche gehen als JSON
//! derselben Form wie `S.heftDocs` über die Grenze; gesten-lange Zustände (Radierer,
//! Verschieben/Skalieren, Diff-Schatten) bleiben als Objekt im Kern.

use impala_heft::geometry::{StrokeGeometry, shape_pts};
use impala_heft::lasso::{LassoTouch, duplicate_strokes, hit_lasso_handle, is_lasso_body_hit, lasso_handles};
use impala_heft::shape_edit::{self, ShapeGrip};
use impala_heft::{
    BBox, EraseMode, HeftDoc, HeftPage, Image, Paper, Point, Shadow, Shape, Stroke, StrokeEraser, diff_document,
    export, fit_stroke_shape, hit_box, lasso_bounds, near_point, parse_ops, select_strokes_by_lasso,
};
use js_sys::{Float64Array, Function, JSON, Object};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

use crate::js::{from_js, js_message, set, to_js};

fn value(v: &JsValue) -> Result<Value, JsError> {
    from_js(v).map_err(|e| JsError::new(&e))
}

fn stroke(v: &JsValue) -> Result<Stroke, JsError> {
    Stroke::from_value(value(v)?).ok_or_else(|| JsError::new("Strich unlesbar"))
}

fn strokes(v: &JsValue) -> Result<Vec<Stroke>, JsError> {
    Ok(match value(v)? {
        Value::Array(items) => items.into_iter().filter_map(Stroke::from_value).collect(),
        _ => Vec::new(),
    })
}

fn out(v: impl serde::Serialize) -> JsValue {
    to_js(&serde_json::to_value(v).unwrap_or(Value::Null))
}

/// Striche im Binärformat der Gesten (`packStrokes` in web/heft-geometry.js): je Strich `counts[i]`
/// Punkte `[x, y, p]` in `coords` (p NaN: ohne Druck), `sizes[i]` (NaN: fehlt), Grenzen in
/// `bboxes[4i..4i+4]` (NaN: keine), Formen als JSON `{ "Index": shape }`. JSON wäre bei vollen Seiten
/// (tausende Striche) pro Geste zu langsam.
fn unpack(coords: &[f64], counts: &[u32], sizes: &[f64], bboxes: &[f64], shapes: &str) -> Result<Vec<Stroke>, JsError> {
    let total: usize = counts.iter().map(|&c| c as usize).sum();
    if coords.len() != total * 3 || sizes.len() != counts.len() || bboxes.len() != counts.len() * 4 {
        return Err(JsError::new("Strich-Daten passen nicht zusammen"));
    }
    let mut shape_of: std::collections::HashMap<usize, Value> = match serde_json::from_str::<Value>(shapes) {
        Ok(Value::Object(m)) => m.into_iter().filter_map(|(k, v)| Some((k.parse().ok()?, v))).collect(),
        _ => Default::default(),
    };
    let mut at = 0;
    Ok(counts
        .iter()
        .enumerate()
        .map(|(i, &n)| {
            let pts = coords[at * 3..(at + n as usize) * 3]
                .chunks_exact(3)
                .map(|c| Point { x: c[0], y: c[1], p: (!c[2].is_nan()).then_some(c[2]), t: None })
                .collect();
            at += n as usize;
            let b = &bboxes[i * 4..i * 4 + 4];
            let bbox = (!b[0].is_nan()).then_some(BBox { min_x: b[0], min_y: b[1], max_x: b[2], max_y: b[3] });
            let shape = shape_of.remove(&i).and_then(|v| Stroke::from_value(json!({ "shape": v }))?.shape);
            Stroke { pts, size: (!sizes[i].is_nan()).then_some(sizes[i]), bbox, shape, ..Stroke::default() }
        })
        .collect())
}

/// Neue Geometrie im Binärformat: `{ xy, counts, sizes, bboxes, shapes }` – `xy` je Punkt x, y
/// (`counts` Punkte je Strich, wie in der Eingabe), Grenzen wie bei [`unpack`], `shapes` `{ Index: shape }` oder `null`.
fn pack_geometry<'a>(strokes: impl ExactSizeIterator<Item = &'a Stroke> + Clone) -> JsValue {
    let n = strokes.len();
    let total_pts: usize = strokes.clone().map(|s| s.pts.len()).sum();
    let mut xy = Vec::with_capacity(total_pts * 2);
    let mut counts = Vec::with_capacity(n);
    let mut sizes = Vec::with_capacity(n);
    let mut bboxes = Vec::with_capacity(n * 4);
    let mut shapes = serde_json::Map::new();
    for (i, s) in strokes.enumerate() {
        for p in &s.pts {
            xy.push(p.x);
            xy.push(p.y);
        }
        counts.push(s.pts.len() as u32);
        sizes.push(s.size.unwrap_or(f64::NAN));
        bboxes.extend_from_slice(&s.bbox.map_or([f64::NAN; 4], |b| [b.min_x, b.min_y, b.max_x, b.max_y]));
        if let Some(shape) = s.shape.as_ref()
            && let Ok(v) = serde_json::to_value(shape)
        {
            shapes.insert(i.to_string(), v);
        }
    }
    let o = Object::new();
    set(&o, "xy", Float64Array::from(xy.as_slice()));
    set(&o, "counts", js_sys::Uint32Array::from(counts.as_slice()));
    set(&o, "sizes", Float64Array::from(sizes.as_slice()));
    set(&o, "bboxes", Float64Array::from(bboxes.as_slice()));
    set(&o, "shapes", if shapes.is_empty() { JsValue::NULL } else { to_js(&Value::Object(shapes)) });
    o.into()
}

fn polygon(flat: &[f64]) -> Vec<[f64; 2]> {
    flat.chunks_exact(2).map(|p| [p[0], p[1]]).collect()
}

fn bbox_from(v: &JsValue) -> Result<Option<BBox>, JsError> {
    Ok(BBox::from_value(&value(v)?))
}

// ---------- Geometrie ----------

/// Oberstes Element unter dem Punkt (`hitBox`); `frames` flach `[x, y, w, h]` je Element
/// (`h` 0/NaN ⇒ 60). Index oder -1.
#[wasm_bindgen(js_name = heftHitBox)]
pub fn heft_hit_box(frames: &[f64], x: f64, y: f64) -> i32 {
    let some = |v: f64| (!v.is_nan()).then_some(v);
    let items: Vec<Image> = frames
        .chunks_exact(4)
        .map(|f| Image { x: some(f[0]), y: some(f[1]), w: some(f[2]), h: some(f[3]), ..Image::default() })
        .collect();
    hit_box(&items, x, y).map_or(-1, |i| i as i32)
}

#[wasm_bindgen(js_name = heftNearPoint)]
pub fn heft_near_point(px: f64, py: f64, x: f64, y: f64, radius: f64) -> bool {
    near_point(&[px, py], x, y, radius)
}

/// Formerkennung (Linie, Pfeil, Dreieck, Rechteck, Ellipse) aus Stiftpunkten; `null` ohne Form.
#[wasm_bindgen(js_name = heftFitShape)]
pub fn heft_fit_shape(points: &JsValue) -> Result<JsValue, JsError> {
    let s = Stroke::from_value(json!({ "pts": value(points)? })).unwrap_or_default();
    Ok(out(fit_stroke_shape(&s.pts)))
}

/// Grenzen samt Rand (`strokeBounds`), `null` ohne Punkte und Form.
#[wasm_bindgen(js_name = heftStrokeBounds)]
pub fn heft_stroke_bounds(s: &JsValue) -> Result<JsValue, JsError> {
    let mut s = stroke(s)?;
    s.bbox = None;
    Ok(out(s.refresh_bounds()))
}

/// Verschieben/Skalieren einer Auswahl während einer Geste: Die Ausgangsgeometrie bleibt im
/// Kern; jede Bewegung rechnet absolut von ihr aus und liefert die Geometrien aller Striche.
#[wasm_bindgen]
pub struct HeftTransform {
    items: Vec<(Stroke, StrokeGeometry)>,
}

#[wasm_bindgen]
impl HeftTransform {
    /// Auswahl im Binärformat ([`unpack`]).
    #[wasm_bindgen(constructor)]
    pub fn new(
        coords: &[f64],
        counts: &[u32],
        sizes: &[f64],
        bboxes: &[f64],
        shapes: &str,
    ) -> Result<HeftTransform, JsError> {
        let items = unpack(coords, counts, sizes, bboxes, shapes)?
            .into_iter()
            .map(|s| {
                let g = s.geometry();
                (s, g)
            })
            .collect();
        Ok(HeftTransform { items })
    }

    /// Geometrie aller Striche ([`pack_geometry`]) nach Verschieben um (dx, dy) (`moveStrokeFrom`).
    #[wasm_bindgen(js_name = moveBy)]
    pub fn move_by(&mut self, dx: f64, dy: f64) -> JsValue {
        self.items.iter_mut().for_each(|(s, g)| s.move_from(g, dx, dy));
        self.packed()
    }

    fn packed(&self) -> JsValue {
        pack_geometry(self.items.iter().map(|(s, _)| s))
    }

    /// Nach Skalieren um den Anker (`scaleStrokeFrom`); die Dicke wächst mit.
    #[wasm_bindgen(js_name = scaleBy)]
    pub fn scale_by(&mut self, ax: f64, ay: f64, factor: f64) -> JsValue {
        self.items.iter_mut().for_each(|(s, g)| s.scale_from(g, ax, ay, factor));
        self.packed()
    }

    /// Nach Drehen um `(cx, cy)` um `angle` (Radiant).
    #[wasm_bindgen(js_name = rotateBy)]
    pub fn rotate_by(&mut self, cx: f64, cy: f64, angle: f64) -> JsValue {
        self.items.iter_mut().for_each(|(s, g)| s.rotate_from(g, cx, cy, angle));
        self.packed()
    }
}

/// Radierer einer Geste: kennt die Striche der Seite (mit ihren IDs) und schneidet bzw. entfernt sie
/// bei jedem Schritt (`impala_heft::eraser`).
#[wasm_bindgen]
pub struct HeftEraser {
    strokes: Vec<Stroke>,
    eraser: StrokeEraser,
}

#[wasm_bindgen]
impl HeftEraser {
    /// Striche der Seite im Binärformat ([`unpack`]) samt ihren IDs; `mode` `precise` oder `stroke`,
    /// `seed` ein frisches, eindeutiges Präfix für die IDs der Teilstriche.
    #[wasm_bindgen(constructor)]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        coords: &[f64],
        counts: &[u32],
        sizes: &[f64],
        bboxes: &[f64],
        shapes: &str,
        ids: Vec<String>,
        radius: f64,
        mode: &str,
        seed: String,
    ) -> Result<HeftEraser, JsError> {
        let mut strokes = unpack(coords, counts, sizes, bboxes, shapes)?;
        if ids.len() != strokes.len() {
            return Err(JsError::new("IDs passen nicht zu den Strichen"));
        }
        strokes.iter_mut().zip(ids).for_each(|(s, id)| s.id = id);
        Ok(HeftEraser { strokes, eraser: StrokeEraser::with_mode(radius, EraseMode::parse(mode), seed) })
    }

    /// Radiert bis (x, y): `[{ id, pieces: [{ id, pts, bbox }] }]` – jeder getroffene Strich mit seinen
    /// Resten (leer: ganz weg). Teilstriche erben in JS Werkzeug, Farbe und Breite des Originals.
    #[wasm_bindgen(js_name = eraseAt)]
    pub fn erase_at(&mut self, x: f64, y: f64) -> JsValue {
        let changes = self.eraser.erase_at(&mut self.strokes, x, y);
        out(changes
            .iter()
            .map(|c| {
                let pieces: Vec<Value> =
                    c.pieces.iter().map(|p| json!({ "id": p.id, "pts": p.pts, "bbox": p.bbox })).collect();
                json!({ "id": c.removed.id, "pieces": pieces })
            })
            .collect::<Vec<_>>())
    }

    /// Radiert eine letzte kleine Restbewegung (< 35 % Radius) vor dem Abheben nach.
    pub fn finish(&mut self) -> JsValue {
        let changes = self.eraser.finish(&mut self.strokes);
        out(changes
            .iter()
            .map(|c| {
                let pieces: Vec<Value> =
                    c.pieces.iter().map(|p| json!({ "id": p.id, "pts": p.pts, "bbox": p.bbox })).collect();
                json!({ "id": c.removed.id, "pieces": pieces })
            })
            .collect::<Vec<_>>())
    }
}

// ---------- Formen bearbeiten (`impala_heft::shape_edit`) ----------

fn shape(v: &JsValue) -> Result<Shape, JsError> {
    Stroke::from_value(json!({ "shape": value(v)? })).and_then(|s| s.shape).ok_or_else(|| JsError::new("Form unlesbar"))
}

/// Oberste Form unter einem Tipp: Index in `items` (`[{ shape, size }]`, Zeichenreihenfolge) oder -1.
#[wasm_bindgen(js_name = heftShapeAt)]
pub fn heft_shape_at(items: &JsValue, x: f64, y: f64, unit: f64) -> Result<i32, JsError> {
    let items = strokes(items)?;
    let items = items.iter().map(|s| (s.shape.as_ref(), s.size.unwrap_or(0.0)));
    Ok(shape_edit::shape_at(items, [x, y], unit).map_or(-1, |i| i as i32))
}

/// Griffe `{ points: [[x, y]], rotate: [[x, y], [stielX, stielY]] | null, frame: [[x, y]] }` oder `null`.
#[wasm_bindgen(js_name = heftShapeHandles)]
pub fn heft_shape_handles(s: &JsValue, unit: f64, page_h: f64) -> Result<JsValue, JsError> {
    Ok(shape_edit::shape_handles(&shape(s)?, unit, page_h).map_or(JsValue::NULL, |h| {
        to_js(&json!({ "points": h.points, "rotate": h.rotate.map(|(p, stem)| [p, stem]), "frame": h.frame }))
    }))
}

/// Was der Zeiger greift: -1 nichts, 0 ganze Form, 1 Drehgriff, ab 2 der Griff `points[n - 2]`.
#[wasm_bindgen(js_name = heftShapeGrip)]
pub fn heft_shape_grip(s: &JsValue, x: f64, y: f64, unit: f64, page_h: f64, pen: bool) -> Result<i32, JsError> {
    Ok(match shape_edit::shape_grip(&shape(s)?, [x, y], unit, page_h, pen) {
        None => -1,
        Some(ShapeGrip::Body) => 0,
        Some(ShapeGrip::Rotate) => 1,
        Some(ShapeGrip::Point(i)) => i as i32 + 2,
    })
}

/// Form nach dem Ziehen eines Griffs (Nummer wie bei `heftShapeGrip`), gerechnet von `s` aus.
#[wasm_bindgen(js_name = heftDragShape)]
#[allow(clippy::too_many_arguments)]
pub fn heft_drag_shape(
    s: &JsValue,
    grip: i32,
    from_x: f64,
    from_y: f64,
    x: f64,
    y: f64,
    unit: f64,
    page_h: f64,
) -> Result<JsValue, JsError> {
    let grip = match grip {
        0 => ShapeGrip::Body,
        1 => ShapeGrip::Rotate,
        n => ShapeGrip::Point(usize::try_from(n - 2).map_err(|_| JsError::new("Griff unbekannt"))?),
    };
    Ok(out(shape_edit::drag_shape(&shape(s)?, grip, [from_x, from_y], [x, y], unit, page_h)))
}

/// Form, solange der Stift nach dem Erkennen (bei `from`) noch liegt und weiterzieht.
#[wasm_bindgen(js_name = heftPullHeldShape)]
pub fn heft_pull_held_shape(
    s: &JsValue,
    from_x: f64,
    from_y: f64,
    x: f64,
    y: f64,
    unit: f64,
) -> Result<JsValue, JsError> {
    Ok(out(shape_edit::pull_held_shape(&shape(s)?, [from_x, from_y], [x, y], unit)))
}

/// Punkte, die zu einer Form im Strich gespeichert werden (`pts`).
#[wasm_bindgen(js_name = heftShapePts)]
pub fn heft_shape_pts(s: &JsValue) -> Result<JsValue, JsError> {
    Ok(out(shape_pts(&shape(s)?)))
}

// ---------- Objekte (Bilder & Textfelder) ----------

fn obj_frame_from(v: &Value) -> impala_heft::object_edit::ObjFrame {
    impala_heft::object_edit::ObjFrame {
        x: v.get("x").and_then(Value::as_f64).unwrap_or(0.0),
        y: v.get("y").and_then(Value::as_f64).unwrap_or(0.0),
        w: v.get("w").and_then(Value::as_f64).unwrap_or(0.0),
        h: v.get("h").and_then(Value::as_f64).unwrap_or(60.0),
    }
}

/// Oberstes Objekt (Bild/Textfeld) unter `(x, y)` oder `null`.
#[wasm_bindgen(js_name = heftHitObject)]
pub fn heft_hit_object(
    images: &JsValue,
    texts: &JsValue,
    x: f64,
    y: f64,
    page_h: f64,
    tap: bool,
) -> Result<JsValue, JsError> {
    let imgs_v: Value = value(images)?;
    let txts_v: Value = value(texts)?;
    let imgs: Vec<(impala_heft::object_edit::ObjFrame, bool)> = imgs_v
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|v| (obj_frame_from(v), v.get("background").and_then(Value::as_bool).unwrap_or(false)))
                .collect()
        })
        .unwrap_or_default();
    let txts: Vec<impala_heft::object_edit::ObjFrame> =
        txts_v.as_array().map(|arr| arr.iter().map(obj_frame_from).collect()).unwrap_or_default();
    Ok(match impala_heft::object_edit::hit_object(&imgs, &txts, x, y, page_h, tap) {
        Some((kind, index)) => out(&json!({
            "kind": match kind {
                impala_heft::object_edit::ObjKind::Image => "image",
                impala_heft::object_edit::ObjKind::Text => "text",
            },
            "index": index,
        })),
        None => JsValue::NULL,
    })
}

/// Griff an einem ausgewählten Objekt: `"move"`, `"resize"`, `"delete"` oder `null`.
#[wasm_bindgen(js_name = heftObjectGrip)]
pub fn heft_object_grip(
    frame: &JsValue,
    x: f64,
    y: f64,
    finger: bool,
    allow_delete: bool,
) -> Result<JsValue, JsError> {
    let f = obj_frame_from(&value(frame)?);
    Ok(match impala_heft::object_edit::object_grip(f, x, y, finger, allow_delete) {
        Some(impala_heft::object_edit::ObjGrip::Move) => JsValue::from_str("move"),
        Some(impala_heft::object_edit::ObjGrip::Resize) => JsValue::from_str("resize"),
        Some(impala_heft::object_edit::ObjGrip::Delete) => JsValue::from_str("delete"),
        None => JsValue::NULL,
    })
}

/// Neuer Objekt-Rahmen nach Verschieben oder Skalieren um `(dx, dy)`.
#[wasm_bindgen(js_name = heftDragObject)]
pub fn heft_drag_object(
    orig: &JsValue,
    kind: &str,
    grip: &str,
    dx: f64,
    dy: f64,
    page_h: f64,
) -> Result<JsValue, JsError> {
    let f = obj_frame_from(&value(orig)?);
    let k = match kind {
        "text" => impala_heft::object_edit::ObjKind::Text,
        _ => impala_heft::object_edit::ObjKind::Image,
    };
    let g = match grip {
        "resize" => impala_heft::object_edit::ObjGrip::Resize,
        "delete" => impala_heft::object_edit::ObjGrip::Delete,
        _ => impala_heft::object_edit::ObjGrip::Move,
    };
    let out_f = impala_heft::object_edit::drag_object(f, k, g, dx, dy, page_h);
    Ok(out(&json!({ "x": out_f.x, "y": out_f.y, "w": out_f.w, "h": out_f.h })))
}

// ---------- Lasso ----------

/// Gemeinsame Grenzen der Striche (Binärformat, [`unpack`]; ohne Rand), `null` ohne Punkte.
#[wasm_bindgen(js_name = heftLassoBounds)]
pub fn heft_lasso_bounds(
    coords: &[f64],
    counts: &[u32],
    sizes: &[f64],
    bboxes: &[f64],
    shapes: &str,
) -> Result<JsValue, JsError> {
    Ok(out(lasso_bounds(&unpack(coords, counts, sizes, bboxes, shapes)?)))
}

/// Indizes der vom Lasso (`poly` flach) umschlossenen Striche (Binärformat, [`unpack`]).
#[wasm_bindgen(js_name = heftSelectByLasso)]
pub fn heft_select_by_lasso(
    coords: &[f64],
    counts: &[u32],
    sizes: &[f64],
    bboxes: &[f64],
    shapes: &str,
    poly: &[f64],
) -> Result<Vec<u32>, JsError> {
    let all = unpack(coords, counts, sizes, bboxes, shapes)?;
    Ok(select_strokes_by_lasso(&all, &polygon(poly)).into_iter().map(|i| i as u32).collect())
}

/// Was ein Fingertipp im Lasso-Modus bewirkt: `"interact"`, `"dismiss"` oder `"none"`.
#[wasm_bindgen(js_name = heftLassoTouchAction)]
pub fn heft_lasso_touch_action(is_touch: bool, lasso_tool: bool, on_lasso: bool) -> String {
    match impala_heft::lasso::lasso_touch_action(is_touch, lasso_tool, on_lasso) {
        LassoTouch::Interact => "interact",
        LassoTouch::Dismiss => "dismiss",
        LassoTouch::None => "none",
    }
    .into()
}

fn handle_json(h: &impala_heft::lasso::LassoHandle) -> Value {
    json!({ "x": h.x, "y": h.y, "anchor": h.anchor, "name": h.corner.name() })
}

/// Die vier Eckgriffe `{ tl, tr, bl, br }` eines Auswahlrahmens.
#[wasm_bindgen(js_name = heftLassoHandles)]
pub fn heft_lasso_handles(bounds: &JsValue) -> Result<JsValue, JsError> {
    let Some(b) = bbox_from(bounds)? else { return Ok(JsValue::NULL) };
    let map: serde_json::Map<String, Value> =
        lasso_handles(&b).iter().map(|h| (h.corner.name().to_owned(), handle_json(h))).collect();
    Ok(to_js(&Value::Object(map)))
}

/// Getroffener Eckgriff oder `null`.
#[wasm_bindgen(js_name = heftHitLassoHandle)]
pub fn heft_hit_lasso_handle(x: f64, y: f64, bounds: &JsValue, hit_radius: f64) -> Result<JsValue, JsError> {
    let Some(b) = bbox_from(bounds)? else { return Ok(JsValue::NULL) };
    Ok(hit_lasso_handle(x, y, &b, hit_radius).map_or(JsValue::NULL, |h| to_js(&handle_json(&h))))
}

/// Liegt der Punkt im (um `tolerance` erweiterten) Auswahlrahmen?
#[wasm_bindgen(js_name = heftIsLassoBodyHit)]
pub fn heft_is_lasso_body_hit(x: f64, y: f64, bounds: &JsValue, tolerance: f64) -> Result<bool, JsError> {
    Ok(bbox_from(bounds)?.is_some_and(|b| is_lasso_body_hit(x, y, &b, tolerance)))
}

/// Position `{ x, y, cx, cy }` des Drehgriffs über dem Auswahlrahmen.
#[wasm_bindgen(js_name = heftLassoRotateHandle)]
pub fn heft_lasso_rotate_handle(bounds: &JsValue) -> Result<JsValue, JsError> {
    let Some(b) = bbox_from(bounds)? else { return Ok(JsValue::NULL) };
    let [x, y] = impala_heft::lasso::lasso_rotate_handle(&b);
    Ok(to_js(&json!({ "x": x, "y": y, "cx": (b.min_x + b.max_x) / 2.0, "cy": (b.min_y + b.max_y) / 2.0 })))
}

/// Trifft `(x, y)` den Drehgriff des Auswahlrahmens?
#[wasm_bindgen(js_name = heftHitLassoRotateHandle)]
pub fn heft_hit_lasso_rotate_handle(x: f64, y: f64, bounds: &JsValue, hit_radius: f64) -> Result<bool, JsError> {
    Ok(bbox_from(bounds)?.is_some_and(|b| impala_heft::lasso::hit_lasso_rotate_handle(x, y, &b, hit_radius)))
}

/// Indizes der Rechtecke (`rects` flach `[x, y, w, h, …]`), die im Lasso-Polygon liegen.
#[wasm_bindgen(js_name = heftSelectRectsByLasso)]
pub fn heft_select_rects_by_lasso(rects: &[f64], poly: &[f64]) -> Vec<u32> {
    let poly = polygon(poly);
    let Some(poly_box) = impala_heft::lasso::polygon_bounds(&poly) else { return Vec::new() };
    if poly.len() < 3 {
        return Vec::new();
    }
    rects
        .chunks_exact(4)
        .enumerate()
        .filter(|(_, r)| impala_heft::lasso::rect_in_polygon(r[0], r[1], r[2], r[3], &poly, &poly_box))
        .map(|(i, _)| i as u32)
        .collect()
}

/// Kopien der Striche, 28 Einheiten versetzt; `uid` liefert die neuen IDs.
#[wasm_bindgen(js_name = heftDuplicateStrokes)]
pub fn heft_duplicate_strokes(selection: &JsValue, uid: &Function) -> Result<JsValue, JsError> {
    let mut next = || uid.call0(&JsValue::NULL).ok().and_then(|v| v.as_string()).unwrap_or_default();
    Ok(out(duplicate_strokes(&strokes(selection)?, &mut next)))
}

/// Trifft `(x, y)` die Auswahlfläche, den Drehgriff oder einen der 4 Eckgriffe?
#[wasm_bindgen(js_name = heftIsLassoInteractiveHit)]
pub fn heft_is_lasso_interactive_hit(x: f64, y: f64, bounds: &JsValue, finger: bool) -> Result<bool, JsError> {
    Ok(bbox_from(bounds)?.is_some_and(|b| impala_heft::lasso::is_lasso_interactive_hit(x, y, &b, finger)))
}

/// Skalierfaktor beim Ziehen am Griff (0,15…6, begrenzt auf `page_h`).
#[wasm_bindgen(js_name = heftLassoResizeFactor)]
pub fn heft_lasso_resize_factor(
    bounds: &JsValue,
    handle: &JsValue,
    x: f64,
    y: f64,
    start_dist: f64,
    page_h: f64,
) -> Result<f64, JsError> {
    let Some(bb) = bbox_from(bounds)? else { return Ok(1.0) };
    let h: Value = value(handle)?;
    let anchor = [
        h["anchor"][0].as_f64().unwrap_or(0.0),
        h["anchor"][1].as_f64().unwrap_or(0.0),
    ];
    let start = [h["x"].as_f64().unwrap_or(0.0), h["y"].as_f64().unwrap_or(0.0)];
    Ok(impala_heft::lasso::lasso_resize_factor(anchor, start, start_dist, [x, y], &bb, page_h))
}

/// Gemeinsame Grenzen einer gemischten Lasso-Auswahl (Striche + Bilder + Textfelder).
#[wasm_bindgen(js_name = heftLassoSelectionBounds)]
pub fn heft_lasso_selection_bounds(
    s_list: &JsValue,
    i_list: &JsValue,
    t_list: &JsValue,
) -> Result<JsValue, JsError> {
    let ss = strokes(s_list)?;
    let ii: Vec<impala_heft::Image> = value(i_list)?
        .as_array()
        .map(|a| a.iter().filter_map(|x| impala_heft::Image::from_value(x.clone())).collect())
        .unwrap_or_default();
    let tt: Vec<impala_heft::TextBox> = value(t_list)?
        .as_array()
        .map(|a| a.iter().filter_map(|x| impala_heft::TextBox::from_value(x.clone())).collect())
        .unwrap_or_default();
    Ok(out(impala_heft::lasso::lasso_selection_bounds(ss.iter(), ii.iter(), tt.iter())))
}

/// Gemischte Auswahl in ein Zwischenablage-Objekt (`HeftClipboard`) kopieren.
#[wasm_bindgen(js_name = heftCopyLasso)]
pub fn heft_copy_lasso(page: &JsValue, selection: &JsValue) -> Result<JsValue, JsError> {
    let pg = impala_heft::HeftPage::from_value(value(page)?);
    let sel_v: Value = value(selection)?;
    let sel = selection_from_value(&sel_v);
    Ok(match impala_heft::edit::copy_selection(&pg, &sel) {
        Some(clip) => out(&clip.to_value()),
        None => JsValue::NULL,
    })
}

/// Zwischenablage auf eine Zielseite einfügen: `{ ops, selection, bounds }` oder `null`.
#[wasm_bindgen(js_name = heftPasteLasso)]
pub fn heft_paste_lasso(
    page_id: &str,
    page_h: f64,
    clipboard: &JsValue,
    cx: Option<f64>,
    cy: Option<f64>,
    uid: &Function,
) -> Result<JsValue, JsError> {
    let clip = impala_heft::edit::HeftClipboard::from_value(value(clipboard)?)
        .ok_or_else(|| JsError::new("Ungültige Zwischenablage"))?;
    let mut next = || uid.call0(&JsValue::NULL).ok().and_then(|v| v.as_string()).unwrap_or_default();
    let center = cx.zip(cy).map(|(x, y)| [x, y]);
    let (ops, sel, bounds) = impala_heft::edit::paste_clipboard(page_id, page_h, &clip, center, &mut next);
    Ok(out(&json!({
        "ops": ops,
        "selection": { "strokes": sel.strokes, "images": sel.images, "texts": sel.texts },
        "bounds": bounds,
    })))
}

/// Farbe aller gewählten Striche und Textfelder ändern (liefert `Set`-Operationen).
#[wasm_bindgen(js_name = heftRecolorLasso)]
pub fn heft_recolor_lasso(page: &JsValue, selection: &JsValue, color: &str) -> Result<JsValue, JsError> {
    let pg = impala_heft::HeftPage::from_value(value(page)?);
    let sel_v: Value = value(selection)?;
    let sel = selection_from_value(&sel_v);
    let ops = impala_heft::edit::recolor_selection(&pg, &sel, color).map_err(|e| JsError::new(&format!("{e:?}")))?;
    Ok(out(&ops))
}

fn selection_from_value(v: &Value) -> impala_heft::edit::Selection {
    let ids = |key: &str| {
        v.get(key)
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(Value::as_str).map(String::from).collect())
            .unwrap_or_default()
    };
    impala_heft::edit::Selection { strokes: ids("strokes"), images: ids("images"), texts: ids("texts") }
}

// ---------- Dokument ----------

/// Leere Heftseite.
#[wasm_bindgen(js_name = heftEmptyPage)]
pub fn heft_empty_page(id: &str, paper: Option<String>) -> JsValue {
    let paper = Paper::parse(paper.map(Value::String).as_ref());
    out(HeftPage::empty(id, paper))
}

/// Seite für ein Hintergrundbild von `w`×`h` Pixeln: `{ height, x, y, w, h }` (Seitenhöhe und Lage des
/// Bildes; die Seite übernimmt das Format des Bildes).
#[wasm_bindgen(js_name = heftBackgroundFit)]
pub fn heft_background_fit(w: f64, h: f64) -> JsValue {
    let (height, [x, y, iw, ih]) = impala_heft::background::background_fit(w, h);
    out(serde_json::json!({ "height": height, "x": x, "y": y, "w": iw, "h": ih }))
}

/// Fingerabdruck der Striche und Scan-Texte einer Seite.
#[wasm_bindgen(js_name = heftOcrKey)]
pub fn heft_ocr_key(page: &JsValue) -> Result<String, JsError> {
    Ok(impala_heft::ocr::content_key(&HeftPage::from_value(value(page)?)))
}

/// `ocr`-Operation für `page` (oder `null`, wenn veraltet/überflüssig/niedrigerer Rang).
#[wasm_bindgen(js_name = heftOcrOp)]
pub fn heft_ocr_op(
    page: &JsValue,
    stroke_text: &str,
    src: &str,
    expected_key: Option<String>,
) -> Result<JsValue, JsError> {
    let pg = HeftPage::from_value(value(page)?);
    Ok(match impala_heft::ocr::ocr_op(&pg, stroke_text, src, expected_key.as_deref()) {
        Some(op) => out(op),
        None => JsValue::NULL,
    })
}

/// ID eines Bild-Blobs aus seinen Daten (Teil des gespeicherten Formats).
#[wasm_bindgen(js_name = heftBlobId)]
pub fn heft_blob_id(data: &str) -> String {
    impala_heft::blob_id(data)
}

fn doc_from(v: &JsValue) -> Result<HeftDoc, JsError> {
    if v.is_undefined() || v.is_null() {
        return Ok(HeftDoc::default());
    }
    let text = JSON::stringify(v).map_err(|e| JsError::new(&js_message(&e)))?;
    if text.is_undefined() {
        return Ok(HeftDoc::default());
    }
    serde_json::from_str(&String::from(text)).map_err(|e| JsError::new(&e.to_string()))
}

/// Zuletzt veröffentlichter Stand eines Hefts (je Element nur eine Signatur).
#[wasm_bindgen]
pub struct HeftShadow(pub(crate) Shadow);

#[wasm_bindgen]
impl HeftShadow {
    /// Schatten eines Dokuments.
    pub fn of(doc: &JsValue) -> Result<HeftShadow, JsError> {
        Ok(HeftShadow(Shadow::of(&doc_from(doc)?)))
    }

    /// Log-Operationen fortschreiben (gleiche Regeln wie der Reducer).
    #[wasm_bindgen(js_name = applyOps)]
    pub fn apply_ops(&mut self, ops: &JsValue) -> Result<(), JsError> {
        self.0.apply_ops(&parse_ops(value(ops)?));
        Ok(())
    }
}

/// Ergebnis von [`heft_diff`]: Operationen und der Schatten des neuen Stands.
#[wasm_bindgen]
pub struct HeftDiff {
    ops: Value,
    shadow: Option<HeftShadow>,
}

#[wasm_bindgen]
impl HeftDiff {
    #[wasm_bindgen(getter)]
    pub fn ops(&self) -> JsValue {
        to_js(&self.ops)
    }

    /// Den neuen Schatten übernehmen (nur einmal).
    #[wasm_bindgen(js_name = takeShadow)]
    pub fn take_shadow(&mut self) -> Option<HeftShadow> {
        self.shadow.take()
    }
}

fn diff_from(previous: Option<&Shadow>, doc: &JsValue) -> Result<HeftDiff, JsError> {
    let (ops, shadow) = diff_document(previous, &doc_from(doc)?);
    Ok(HeftDiff { ops: serde_json::to_value(ops).unwrap_or(Value::Null), shadow: Some(HeftShadow(shadow)) })
}

#[wasm_bindgen]
impl HeftShadow {
    /// Operationen, die diesen Stand in `doc` überführen.
    pub fn diff(&self, doc: &JsValue) -> Result<HeftDiff, JsError> {
        diff_from(Some(&self.0), doc)
    }

    /// Wie `diff`, aber nur `doc.pages` (die geänderten Seiten) werden verglichen; die übrigen
    /// Seiten aus `order` gelten als unverändert. `undefined`, wenn eine Seite fehlt.
    #[wasm_bindgen(js_name = diffPages)]
    pub fn diff_pages(&self, order: Vec<String>, doc: &JsValue) -> Result<Option<HeftDiff>, JsError> {
        let changed = doc_from(doc)?;
        Ok(impala_heft::diff_pages(&self.0, &order, &changed.pages).map(|(ops, shadow)| HeftDiff {
            ops: serde_json::to_value(ops).unwrap_or(Value::Null),
            shadow: Some(HeftShadow(shadow)),
        }))
    }
}

/// Operationen, die ein leeres Heft in `doc` überführen.
#[wasm_bindgen(js_name = heftDiffFromEmpty)]
pub fn heft_diff_from_empty(doc: &JsValue) -> Result<HeftDiff, JsError> {
    diff_from(None, doc)
}

// ---------- Rückgängig ----------

/// Operationen, die `ops` auf `doc` zurücknehmen (`impala_heft::undo`). `doc` braucht nur die
/// berührten Seiten (bei Seiten-Operationen alle).
#[wasm_bindgen(js_name = heftInverse)]
pub fn heft_inverse(doc: &JsValue, ops: &JsValue) -> Result<JsValue, JsError> {
    let doc = doc_from(doc)?;
    Ok(out(impala_heft::undo::inverse(&doc, &parse_ops(value(ops)?))))
}

/// `ops` auf `doc` anwenden wie der Reducer (ohne `rev`); liefert die neuen Seiten für die
/// Oberfläche (`PageView`, ohne den Update-Hinweis für ältere Apps).
#[wasm_bindgen(js_name = heftApplyOps)]
pub fn heft_apply_ops(doc: &JsValue, ops: &JsValue) -> Result<JsValue, JsError> {
    let mut doc = doc_from(doc)?;
    for op in parse_ops(value(ops)?) {
        doc.apply_op(op);
    }
    let pages: Vec<_> = doc.pages.iter().map(|p| impala_heft::doc::PageView(p)).collect();
    Ok(out(&pages))
}

/// Rückgängig-/Wiederholen-Stapel eines Hefts (wie `impala-ffi` für Android/iPad).
#[wasm_bindgen]
pub struct HeftUndoStack {
    inner: impala_heft::undo::UndoStack,
}

#[wasm_bindgen]
impl HeftUndoStack {
    #[wasm_bindgen(constructor)]
    pub fn new(limit: Option<usize>) -> Self {
        Self {
            inner: impala_heft::undo::UndoStack::new(limit.unwrap_or(impala_heft::undo::DEFAULT_UNDO_LIMIT)),
        }
    }

    /// Zeichnet `ops` gegen den Stand `doc_before` auf; `true`, wenn ein Schritt gespeichert wurde.
    pub fn record(&mut self, doc_before: &JsValue, ops: &JsValue) -> Result<bool, JsError> {
        let doc = doc_from(doc_before)?;
        Ok(self.inner.record(&doc, &parse_ops(value(ops)?)))
    }

    /// Zeichnet bereits berechnete Umkehr-Operationen auf.
    #[wasm_bindgen(js_name = recordInverse)]
    pub fn record_inverse(&mut self, inv: &JsValue) -> Result<bool, JsError> {
        Ok(self.inner.record_inverse(parse_ops(value(inv)?)))
    }

    /// Vorschau auf die nächsten Operationen (`undo`/`redo`) ohne Dokument-Kopie.
    pub fn peek(&self, is_redo: bool) -> JsValue {
        match self.inner.peek(is_redo) {
            Some(ops) => out(ops),
            None => JsValue::NULL,
        }
    }

    /// Nächsten Rückgängig-Schritt (`{ ops, structural, touchedPages }`) oder `null`.
    pub fn undo(&mut self, doc: &JsValue) -> Result<JsValue, JsError> {
        self.step(doc, false)
    }

    /// Nächsten Wiederholen-Schritt (`{ ops, structural, touchedPages }`) oder `null`.
    pub fn redo(&mut self, doc: &JsValue) -> Result<JsValue, JsError> {
        self.step(doc, true)
    }

    fn step(&mut self, doc: &JsValue, is_redo: bool) -> Result<JsValue, JsError> {
        let doc = doc_from(doc)?;
        match self.inner.step(&doc, is_redo) {
            Some(s) => Ok(out(&serde_json::json!({
                "ops": s.ops,
                "structural": s.structural,
                "touchedPages": s.touched_pages,
            }))),
            None => Ok(JsValue::NULL),
        }
    }

    #[wasm_bindgen(js_name = canUndo)]
    pub fn can_undo(&self) -> bool {
        self.inner.can_undo()
    }

    #[wasm_bindgen(js_name = canRedo)]
    pub fn can_redo(&self) -> bool {
        self.inner.can_redo()
    }

    pub fn clear(&mut self) {
        self.inner.clear();
    }
}

// ---------- Export und Seiten ----------

/// Dateiname für Exporte aus dem Seitentitel.
#[wasm_bindgen(js_name = heftExportName)]
pub fn heft_export_name(title: Option<String>) -> String {
    export::export_file_name(title.as_deref())
}

/// Sicherer Dateiname (ohne Endung) für jeden Export: Seiten, PDFs, Medien.
#[wasm_bindgen(js_name = safeFileName)]
pub fn safe_file_name(title: Option<String>, fallback: String) -> String {
    export::safe_file_name(title.as_deref(), &fallback)
}

/// PDF aus JPEG-Seitenbildern (A4, zentriert). `jpegs` hintereinander, `lengths`/`widths`/`heights` je Seite.
#[wasm_bindgen(js_name = heftBuildPdf)]
pub fn heft_build_pdf(jpegs: &[u8], lengths: &[u32], widths: &[u32], heights: &[u32]) -> Result<Vec<u8>, JsError> {
    if lengths.len() != widths.len() || lengths.len() != heights.len() {
        return Err(JsError::new("Seitenangaben passen nicht zusammen"));
    }
    let mut at = 0usize;
    let mut pages = Vec::with_capacity(lengths.len());
    for i in 0..lengths.len() {
        let end = at + lengths[i] as usize;
        let jpeg = jpegs.get(at..end).ok_or_else(|| JsError::new("Seitenbilder zu kurz"))?;
        pages.push(export::PdfPage { jpeg, width: widths[i], height: heights[i] });
        at = end;
    }
    Ok(export::build_pdf(&pages))
}

/// Neue Seitenreihenfolge nach Verschieben von `from` nach `to` (Indizes), `undefined` wenn ungültig.
#[wasm_bindgen(js_name = heftMovePage)]
pub fn heft_move_page(len: usize, from: usize, to: usize) -> Option<Vec<u32>> {
    let mut order: Vec<u32> = (0..len as u32).collect();
    impala_heft::pages::move_page(&mut order, from, to).then_some(order)
}

/// Einfügeposition (`start`, `before`, `after`, sonst Ende).
#[wasm_bindgen(js_name = heftInsertAt)]
pub fn heft_insert_at(position: &str, current: usize, len: usize) -> usize {
    use impala_heft::pages::InsertPosition;
    let p = match position {
        "start" => InsertPosition::Start,
        "before" => InsertPosition::Before,
        "after" => InsertPosition::After,
        _ => InsertPosition::End,
    };
    impala_heft::pages::insert_at(p, current, len)
}

#[wasm_bindgen(js_name = heftCanDeletePages)]
pub fn heft_can_delete_pages(total: usize, selected: usize) -> bool {
    impala_heft::pages::can_delete_pages(total, selected)
}

/// Arbeitsblatt-Bausteine in DIN-A4-SVG-Seiten (`1000 × 1414`) und Klartext (`ocrText`) umsetzen.
#[wasm_bindgen(js_name = heftRenderWorksheet)]
pub fn heft_render_worksheet(spec: &JsValue) -> Result<JsValue, JsError> {
    let input = value(spec)?;
    let rendered = impala_heft::worksheet::render_worksheet(&input).map_err(|e| JsError::new(&e))?;
    Ok(to_js(&rendered.to_json()))
}

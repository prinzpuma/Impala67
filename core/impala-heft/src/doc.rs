//! Das Heft-Dokument: Seiten mit Strichen, Bildern und Textfeldern.
//!
//! Das JSON ist dasselbe wie in der JS-App (`S.heftDocs[pageId]`, `heftOps`, `heftSnap`).
//! Gelesen wird nachsichtig: Fehlende Felder bekommen die Vorgaben des Reducers, Felder mit
//! fremdem Typ und unbekannte Felder bleiben unverändert erhalten und werden mitgeschrieben.

use std::borrow::Cow;
use std::fmt;

use serde::de::value::{MapAccessDeserializer, SeqAccessDeserializer};
use serde::de::{Deserialize, DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::ser::{Serialize, SerializeMap, SerializeSeq, Serializer};
use serde_json::{Map, Value};

use impala_shared::Shared;

use crate::json::{Fields, JsNum, ObjWriter, id_str, js_len, js_trim, num, radix36, string};

/// Seitenmaße in Weltkoordinaten (`PAGE_W`/`PAGE_H` in `heft-document-core.js`).
pub const PAGE_W: f64 = 1000.0;
pub const PAGE_H: f64 = 1414.0;

/// Kleinste und größte Seitenhöhe (Breite [`PAGE_W`]): flaches Querformat bis doppelt A4.
pub const MIN_PAGE_H: f64 = 400.0;
pub const MAX_PAGE_H: f64 = 2828.0;

/// Ein Stiftpunkt `[x, y, druck]`, in Altständen auch `[x, y]` oder `[x, y, druck, zeit]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    /// Druck 0…1; `None`: fehlt, `NaN`: `null` im JSON.
    pub p: Option<f64>,
    /// Zeitstempel (nur Altstände).
    pub t: Option<f64>,
}

impl Point {
    pub const fn new(x: f64, y: f64, p: f64) -> Self {
        Point { x, y, p: Some(p), t: None }
    }
    pub const fn xy(x: f64, y: f64) -> Self {
        Point { x, y, p: None, t: None }
    }
    /// Liest `[x, y, …]`; `null` (aus `NaN`) bleibt `NaN`. Keine Liste: kein Punkt.
    fn from_value(v: &Value) -> Option<Self> {
        let a = v.as_array()?;
        // Vorhanden, aber keine Zahl (`null`): NaN – so bleibt die Stelle beim Schreiben erhalten.
        let at = |i: usize| a.get(i).map(|v| v.as_f64().unwrap_or(f64::NAN));
        Some(Point { x: at(0).unwrap_or(f64::NAN), y: at(1).unwrap_or(f64::NAN), p: at(2), t: at(3) })
    }
}

impl Serialize for Point {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let n = if self.t.is_some() {
            4
        } else if self.p.is_some() {
            3
        } else {
            2
        };
        let mut seq = s.serialize_seq(Some(n))?;
        seq.serialize_element(&JsNum(self.x))?;
        seq.serialize_element(&JsNum(self.y))?;
        if n >= 3 {
            seq.serialize_element(&self.p.map(JsNum))?;
        }
        if let Some(t) = self.t {
            seq.serialize_element(&JsNum(t))?;
        }
        seq.end()
    }
}

/// Achsenparalleles Rechteck (`{ minX, minY, maxX, maxY }`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BBox {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl BBox {
    /// Liest `{ minX, minY, maxX, maxY }`; fehlt eine Zahl: `None`.
    pub fn from_value(v: &Value) -> Option<Self> {
        let f = |k: &str| v.get(k).and_then(Value::as_f64);
        Some(BBox { min_x: f("minX")?, min_y: f("minY")?, max_x: f("maxX")?, max_y: f("maxY")? })
    }
    /// Überschneiden sich zwei Rechtecke (Ränder zählen mit)?
    pub fn intersects(&self, o: &BBox) -> bool {
        self.min_x <= o.max_x && self.max_x >= o.min_x && self.min_y <= o.max_y && self.max_y >= o.min_y
    }
    pub fn translate(&mut self, dx: f64, dy: f64) {
        self.min_x += dx;
        self.max_x += dx;
        self.min_y += dy;
        self.max_y += dy;
    }
}

impl Serialize for BBox {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(4))?;
        m.serialize_entry("minX", &JsNum(self.min_x))?;
        m.serialize_entry("minY", &JsNum(self.min_y))?;
        m.serialize_entry("maxX", &JsNum(self.max_x))?;
        m.serialize_entry("maxY", &JsNum(self.max_y))?;
        m.end()
    }
}

impl<'de> Deserialize<'de> for BBox {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        BBox::from_value(&v).ok_or_else(|| serde::de::Error::custom("Ungültige BBox"))
    }
}

/// Werkzeug eines Strichs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tool {
    Pen,
    /// Textmarker (halbtransparent, dreifache Breite).
    Marker,
    /// Erkannte Form (`shape` trägt die Geometrie).
    Shape,
    Other(String),
}

impl Tool {
    pub fn parse(s: &str) -> Self {
        match s {
            "pen" => Tool::Pen,
            "marker" => Tool::Marker,
            "shape" => Tool::Shape,
            other => Tool::Other(other.to_owned()),
        }
    }
    fn from_owned(s: String) -> Self {
        match s.as_str() {
            "pen" => Tool::Pen,
            "marker" => Tool::Marker,
            "shape" => Tool::Shape,
            _ => Tool::Other(s),
        }
    }
    pub fn as_str(&self) -> &str {
        match self {
            Tool::Pen => "pen",
            Tool::Marker => "marker",
            Tool::Shape => "shape",
            Tool::Other(s) => s,
        }
    }
}

impl Serialize for Tool {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

/// Erkannte bzw. gezeichnete Form. `Other` hält Formen, die diese Version nicht kennt,
/// unverändert fest (gezeichnet und getroffen wird dann über die Punkte).
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Line {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
    },
    Rect {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        /// Drehung um die Mitte (Radiant). 0 = achsenparallel und wird nicht gespeichert; gedrehte
        /// Formen tragen zusätzlich ihren Umriss in `pts`, damit ältere Apps sie richtig zeigen.
        angle: f64,
    },
    Triangle {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        x3: f64,
        y3: f64,
    },
    /// Pfeil: Schaft (x1,y1)→(x2,y2), Spitzen-Enden h1 und h2.
    Arrow {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        h1x: f64,
        h1y: f64,
        h2x: f64,
        h2y: f64,
    },
    Ellipse {
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        /// Drehung um die Mitte (wie bei `Rect`).
        angle: f64,
    },
    /// Nur in Altständen; kennt nur einen Radius.
    Circle {
        cx: f64,
        cy: f64,
        r: f64,
    },
    Other(Map<String, Value>),
}

const LINE: &[&str] = &["x1", "y1", "x2", "y2"];
const TRIANGLE: &[&str] = &["x1", "y1", "x2", "y2", "x3", "y3"];
const ARROW: &[&str] = &["x1", "y1", "x2", "y2", "h1x", "h1y", "h2x", "h2y"];
const ELLIPSE: &[&str] = &["cx", "cy", "rx", "ry"];
const RECT_TURNED: &[&str] = &["x1", "y1", "x2", "y2", "angle"];
const ELLIPSE_TURNED: &[&str] = &["cx", "cy", "rx", "ry", "angle"];
const CIRCLE: &[&str] = &["cx", "cy", "r"];

impl Shape {
    fn keys(kind: &str) -> Option<&'static [&'static str]> {
        Some(match kind {
            "line" | "rect" => LINE,
            "triangle" => TRIANGLE,
            "arrow" => ARROW,
            "ellipse" => ELLIPSE,
            "circle" => CIRCLE,
            _ => return None,
        })
    }

    fn from_owned(v: Value) -> Result<Self, Value> {
        match v {
            Value::Object(m) => Ok(Self::known(&m).unwrap_or(Shape::Other(m))),
            other => Err(other),
        }
    }

    /// Bekannte Form nur, wenn genau ihre Felder als Zahlen vorliegen – sonst ginge beim
    /// Zurückschreiben etwas verloren.
    fn known(m: &Map<String, Value>) -> Option<Self> {
        let kind = m.get("type")?.as_str()?;
        let keys = Self::keys(kind)?;
        let angle = match m.get("angle") {
            Some(v) if matches!(kind, "rect" | "ellipse") => v.as_f64()?,
            Some(_) => return None,
            None => 0.0,
        };
        if m.len() != keys.len() + 1 + usize::from(m.contains_key("angle")) {
            return None;
        }
        let mut v = [0.0; 8];
        for (slot, k) in v.iter_mut().zip(keys) {
            *slot = m.get(*k).and_then(Value::as_f64)?;
        }
        Some(match kind {
            "line" => Shape::Line { x1: v[0], y1: v[1], x2: v[2], y2: v[3] },
            "rect" => Shape::Rect { x1: v[0], y1: v[1], x2: v[2], y2: v[3], angle },
            "triangle" => Shape::Triangle { x1: v[0], y1: v[1], x2: v[2], y2: v[3], x3: v[4], y3: v[5] },
            "arrow" => {
                Shape::Arrow { x1: v[0], y1: v[1], x2: v[2], y2: v[3], h1x: v[4], h1y: v[5], h2x: v[6], h2y: v[7] }
            }
            "ellipse" => Shape::Ellipse { cx: v[0], cy: v[1], rx: v[2], ry: v[3], angle },
            _ => Shape::Circle { cx: v[0], cy: v[1], r: v[2] },
        })
    }

    /// `type` der Form.
    pub fn kind(&self) -> &str {
        match self {
            Shape::Line { .. } => "line",
            Shape::Rect { .. } => "rect",
            Shape::Triangle { .. } => "triangle",
            Shape::Arrow { .. } => "arrow",
            Shape::Ellipse { .. } => "ellipse",
            Shape::Circle { .. } => "circle",
            Shape::Other(m) => m.get("type").and_then(Value::as_str).unwrap_or(""),
        }
    }

    /// Drehung um die Mitte; 0 für Formen, deren Punkte die Lage schon festlegen.
    pub fn angle(&self) -> f64 {
        match *self {
            Shape::Rect { angle, .. } | Shape::Ellipse { angle, .. } => angle,
            _ => 0.0,
        }
    }

    /// Eckpunkte der Polygon-Formen (Linie, Rechteck, Dreieck, Pfeil) in Feldreihenfolge.
    pub fn corner_points_mut(&mut self) -> Vec<(&mut f64, &mut f64)> {
        match self {
            Shape::Line { x1, y1, x2, y2 } | Shape::Rect { x1, y1, x2, y2, .. } => vec![(x1, y1), (x2, y2)],
            Shape::Triangle { x1, y1, x2, y2, x3, y3 } => vec![(x1, y1), (x2, y2), (x3, y3)],
            Shape::Arrow { x1, y1, x2, y2, h1x, h1y, h2x, h2y } => vec![(x1, y1), (x2, y2), (h1x, h1y), (h2x, h2y)],
            _ => Vec::new(),
        }
    }

    pub fn corner_points(&self) -> Vec<[f64; 2]> {
        match *self {
            Shape::Line { x1, y1, x2, y2 } | Shape::Rect { x1, y1, x2, y2, .. } => vec![[x1, y1], [x2, y2]],
            Shape::Triangle { x1, y1, x2, y2, x3, y3 } => vec![[x1, y1], [x2, y2], [x3, y3]],
            Shape::Arrow { x1, y1, x2, y2, h1x, h1y, h2x, h2y } => vec![[x1, y1], [x2, y2], [h1x, h1y], [h2x, h2y]],
            _ => Vec::new(),
        }
    }
}

fn write_shape<S: Serializer>(s: S, kind: &str, keys: &[&str], vals: &[f64]) -> Result<S::Ok, S::Error> {
    let mut m = s.serialize_map(Some(keys.len() + 1))?;
    m.serialize_entry("type", kind)?;
    for (&k, &v) in keys.iter().zip(vals) {
        m.serialize_entry(k, &JsNum(v))?;
    }
    m.end()
}

impl Serialize for Shape {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Shape::Line { x1, y1, x2, y2 } => write_shape(s, "line", LINE, &[*x1, *y1, *x2, *y2]),
            Shape::Rect { x1, y1, x2, y2, angle } if *angle != 0.0 => {
                write_shape(s, "rect", RECT_TURNED, &[*x1, *y1, *x2, *y2, *angle])
            }
            Shape::Rect { x1, y1, x2, y2, .. } => write_shape(s, "rect", LINE, &[*x1, *y1, *x2, *y2]),
            Shape::Triangle { x1, y1, x2, y2, x3, y3 } => {
                write_shape(s, "triangle", TRIANGLE, &[*x1, *y1, *x2, *y2, *x3, *y3])
            }
            Shape::Arrow { x1, y1, x2, y2, h1x, h1y, h2x, h2y } => {
                write_shape(s, "arrow", ARROW, &[*x1, *y1, *x2, *y2, *h1x, *h1y, *h2x, *h2y])
            }
            Shape::Ellipse { cx, cy, rx, ry, angle } if *angle != 0.0 => {
                write_shape(s, "ellipse", ELLIPSE_TURNED, &[*cx, *cy, *rx, *ry, *angle])
            }
            Shape::Ellipse { cx, cy, rx, ry, .. } => write_shape(s, "ellipse", ELLIPSE, &[*cx, *cy, *rx, *ry]),
            Shape::Circle { cx, cy, r } => write_shape(s, "circle", CIRCLE, &[*cx, *cy, *r]),
            Shape::Other(m) => m.serialize(s),
        }
    }
}

/// Verschiebt einen JSON-String ohne Kopie; bei Fremdtypen wie [`crate::json::string`].
fn take_string(v: Value) -> Result<String, Value> {
    match v {
        Value::String(s) => Ok(s),
        other => string(&other).ok_or(other),
    }
}

fn take_tool(v: Value) -> Result<Tool, Value> {
    match v {
        Value::String(s) => Ok(Tool::from_owned(s)),
        other => Err(other),
    }
}

fn points_of(v: Value) -> Result<Vec<Point>, Value> {
    match v {
        Value::Array(a) => Ok(a.iter().filter_map(Point::from_value).collect()),
        other => Err(other),
    }
}

/// Ein Strich (`{ id, tool, color, size, pts, shape?, bbox? }`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stroke {
    pub id: String,
    pub tool: Option<Tool>,
    pub color: Option<String>,
    pub size: Option<f64>,
    pub pts: Vec<Point>,
    pub shape: Option<Shape>,
    /// Zwischengespeicherte Grenzen samt Rand (`strokeBounds`); wird mitgespeichert.
    pub bbox: Option<BBox>,
    /// Unbekannte Felder (z. B. `opacity`) und bekannte mit fremdem Typ.
    pub extra: Map<String, Value>,
}

impl Stroke {
    pub fn from_value(v: Value) -> Option<Self> {
        let mut f = Fields::of(v)?;
        Some(Stroke {
            id: f.take("id", id_str).unwrap_or_default(),
            tool: f.take_owned("tool", take_tool),
            color: f.take_owned("color", take_string),
            size: f.take("size", num),
            pts: f.take_owned("pts", points_of).unwrap_or_default(),
            shape: f.take_owned("shape", Shape::from_owned),
            bbox: f.take("bbox", BBox::from_value),
            extra: f.0,
        })
    }
}

impl Serialize for Stroke {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut w = ObjWriter::new(s.serialize_map(None)?);
        w.id(&self.id)?;
        w.opt("tool", &self.tool)?;
        w.opt("color", &self.color)?;
        w.opt_num("size", self.size)?;
        w.list("pts", &self.pts, &self.extra)?;
        w.opt("shape", &self.shape)?;
        w.opt("bbox", &self.bbox)?;
        w.finish(&self.extra)
    }
}

/// Ein Bild (`{ id, ref, x, y, w, h, ocr? }`); Altstände tragen statt `ref` die Daten in `src`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Image {
    pub id: String,
    /// Inhalts-Hash in `heftBlobs` ([`blob_id`]).
    pub r#ref: Option<String>,
    /// Alt: Bild als dataURL direkt im Objekt.
    pub src: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub w: Option<f64>,
    pub h: Option<f64>,
    /// Erkannter Scan-Text.
    pub ocr: Option<String>,
    pub extra: Map<String, Value>,
}

impl Image {
    /// Hat das Bild Daten (Blob-Referenz oder eingebettete dataURL)?
    pub fn has_source(&self) -> bool {
        self.r#ref.as_deref().is_some_and(|r| !r.is_empty()) || self.src.as_deref().is_some_and(|s| !s.is_empty())
    }

    pub fn from_value(v: Value) -> Option<Self> {
        let mut f = Fields::of(v)?;
        Some(Image {
            id: f.take("id", id_str).unwrap_or_default(),
            r#ref: f.take_owned("ref", take_string),
            src: f.take_owned("src", take_string),
            x: f.take("x", num),
            y: f.take("y", num),
            w: f.take("w", num),
            h: f.take("h", num),
            ocr: f.take_owned("ocr", take_string),
            extra: f.0,
        })
    }
}

impl Serialize for Image {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut w = ObjWriter::new(s.serialize_map(None)?);
        w.id(&self.id)?;
        w.opt("ref", &self.r#ref)?;
        w.opt("src", &self.src)?;
        w.opt_num("x", self.x)?;
        w.opt_num("y", self.y)?;
        w.opt_num("w", self.w)?;
        w.opt_num("h", self.h)?;
        w.opt("ocr", &self.ocr)?;
        w.finish(&self.extra)
    }
}

/// Ein Textfeld (`{ id, x, y, w, h?, text, color?, size? }`). `h` ist abgeleitet (Umbruch
/// mit der Geräteschrift) und zählt nicht als Änderung.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextBox {
    pub id: String,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub w: Option<f64>,
    pub h: Option<f64>,
    pub text: Option<String>,
    pub color: Option<String>,
    pub size: Option<f64>,
    pub extra: Map<String, Value>,
}

impl TextBox {
    pub fn from_value(v: Value) -> Option<Self> {
        let mut f = Fields::of(v)?;
        Some(TextBox {
            id: f.take("id", id_str).unwrap_or_default(),
            x: f.take("x", num),
            y: f.take("y", num),
            w: f.take("w", num),
            h: f.take("h", num),
            text: f.take_owned("text", take_string),
            color: f.take_owned("color", take_string),
            size: f.take("size", num),
            extra: f.0,
        })
    }

    /// Update-Hinweis für ältere Apps ([`bg_note`])?
    pub fn is_bg_note(&self) -> bool {
        self.extra.get("bgNote").is_some_and(truthy)
    }
}

impl Serialize for TextBox {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut w = ObjWriter::new(s.serialize_map(None)?);
        w.id(&self.id)?;
        w.opt_num("x", self.x)?;
        w.opt_num("y", self.y)?;
        w.opt_num("w", self.w)?;
        w.opt_num("h", self.h)?;
        w.opt("text", &self.text)?;
        w.opt("color", &self.color)?;
        w.opt_num("size", self.size)?;
        w.finish(&self.extra)
    }
}

/// Papiervorlage einer Seite.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Paper {
    #[default]
    Lined,
    Grid,
    Dots,
    Blank,
    Other(String),
}

impl Paper {
    fn from_owned(s: String) -> Self {
        match s.as_str() {
            "" | "lined" => Paper::Lined,
            "grid" => Paper::Grid,
            "dots" => Paper::Dots,
            "blank" => Paper::Blank,
            _ => Paper::Other(s),
        }
    }

    /// `paper || "lined"`.
    pub fn parse(v: Option<&Value>) -> Self {
        match v.and_then(Value::as_str) {
            None | Some("" | "lined") => Paper::Lined,
            Some("grid") => Paper::Grid,
            Some("dots") => Paper::Dots,
            Some("blank") => Paper::Blank,
            Some(other) => Paper::Other(other.to_owned()),
        }
    }
    pub fn as_str(&self) -> &str {
        match self {
            Paper::Lined => "lined",
            Paper::Grid => "grid",
            Paper::Dots => "dots",
            Paper::Blank => "blank",
            Paper::Other(s) => s,
        }
    }
}

impl Serialize for Paper {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

/// Eine Heftseite.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HeftPage {
    pub id: String,
    pub paper: Paper,
    /// Seitenhöhe (`h`) bei fester Breite [`PAGE_W`]: folgt dem Format eines Hintergrunds (Querformat,
    /// Letter …). Fehlt: A4 ([`PAGE_H`]). Wird nur beim Anlegen gesetzt (`pg+`).
    pub height: Option<f64>,
    pub strokes: Vec<Stroke>,
    pub images: Vec<Image>,
    pub texts: Vec<TextBox>,
    /// Seitenhintergrund (`bg`): ein Bild (PDF-Seite, Arbeitsblatt) fest unter allem. Kein Element:
    /// nicht auswählbar, verschiebbar oder radierbar; geändert nur über `pgb`.
    pub background: Option<Image>,
    /// Hinweis für ältere Apps, die `bg` nicht kennen ([`bg_note`]). Gespeichert als gewöhnliches
    /// Textfeld in `texts` (dort sehen ältere Apps es), hier ausgeblendet: kein Element, nicht in
    /// [`PageView`]. Jede Seite mit Hintergrund hat ihn.
    pub bg_note: Option<TextBox>,
    /// Handschrift-Erkennung dieser Seite (für die Suche).
    pub ocr_text: String,
    /// Wer den Text erkannt hat (`pwa`, `android`, `apple`; leer: ältere Texte), siehe [`crate::ocr`].
    pub ocr_src: String,
    /// Fingerabdruck der Seite, aus der der Text erkannt wurde ([`crate::ocr::content_key`]).
    pub ocr_key: String,
    pub extra: Map<String, Value>,
}

fn list_of<T>(read: fn(Value) -> Option<T>) -> impl Fn(Value) -> Result<Vec<T>, Value> {
    move |v| match v {
        Value::Array(a) => Ok(a.into_iter().filter_map(read).collect()),
        other => Err(other),
    }
}

fn take_paper(v: Value) -> Result<Paper, Value> {
    match v {
        Value::String(s) if !s.is_empty() => Ok(Paper::from_owned(s)),
        other => Err(other),
    }
}

/// Liest `bg` ohne Klon: prüft vorab auf gültige Bildquelle, sonst bleibt der Wert in `extra`.
fn take_background(v: Value) -> Result<Image, Value> {
    let has_src = v.as_object().is_some_and(|m| {
        ["ref", "src"].into_iter().any(|k| {
            m.get(k).is_some_and(|val| match val {
                Value::String(s) => !s.is_empty(),
                other => string(other).is_some_and(|s| !s.is_empty()),
            })
        })
    });
    if !has_src {
        return Err(v);
    }
    match Image::from_value(v) {
        Some(img) => Ok(img),
        None => unreachable!("v wurde bereits als Objekt geprüft"),
    }
}

impl HeftPage {
    /// Leere Seite (`emptyHeftPage`).
    pub fn empty(id: impl Into<String>, paper: Paper) -> Self {
        HeftPage { id: id.into(), paper, ..Default::default() }
    }

    /// Liest eine Seite wie der Reducer bei `heftSnap`: fehlende Listen sind leer, Einträge,
    /// die keine Objekte sind, fallen weg. Kein Objekt: leere Seite ohne ID.
    pub fn from_value(v: Value) -> Self {
        let Some(mut f) = Fields::of(v) else { return HeftPage::default() };
        let mut page = HeftPage {
            id: f.take("id", id_str).unwrap_or_default(),
            paper: f.take_owned("paper", take_paper).unwrap_or_default(),
            height: f.take("h", page_height),
            strokes: f.take_owned("strokes", list_of(Stroke::from_value)).unwrap_or_default(),
            images: f.take_owned("images", list_of(Image::from_value)).unwrap_or_default(),
            texts: f.take_owned("texts", list_of(TextBox::from_value)).unwrap_or_default(),
            background: f.take_owned("bg", take_background),
            bg_note: None,
            ocr_text: f.take_owned("ocrText", take_string).unwrap_or_default(),
            ocr_src: f.take_owned("ocrSrc", take_string).unwrap_or_default(),
            ocr_key: f.take_owned("ocrKey", take_string).unwrap_or_default(),
            extra: f.0,
        };
        if let Some(i) = page.texts.iter().position(TextBox::is_bg_note) {
            page.bg_note = Some(page.texts.remove(i));
        }
        // Auch eine Ansicht ohne Hinweis ([`PageView`]) wieder eingelesen trägt ihn.
        if page.background.is_some() && page.bg_note.is_none() {
            page.bg_note = Some(bg_note(&page.id));
        }
        page
    }

    pub fn stroke(&self, id: &str) -> Option<&Stroke> {
        self.strokes.iter().find(|s| s.id == id)
    }

    /// Seitenhöhe in Seitenkoordinaten (Breite immer [`PAGE_W`]).
    pub fn page_height(&self) -> f64 {
        self.height.unwrap_or(PAGE_H)
    }

    /// Alle Bilder in Zeichenreihenfolge: erst der Hintergrund, dann die Bild-Elemente.
    pub fn all_images(&self) -> impl Iterator<Item = &Image> {
        self.background.iter().chain(&self.images)
    }

    /// Gespeicherte Form (`note`: mit Update-Hinweis in `texts`) oder Ansicht ([`PageView`]), `strokes`: mit Strichen.
    fn write<S: Serializer>(&self, s: S, note: bool, strokes: bool) -> Result<S::Ok, S::Error> {
        let mut w = ObjWriter::new(s.serialize_map(None)?);
        w.id(&self.id)?;
        w.field("paper", &self.paper)?;
        w.opt_num("h", self.height)?;
        if strokes {
            w.list("strokes", &self.strokes, &self.extra)?;
        }
        w.list("images", &self.images, &self.extra)?;
        if note && let Some(n) = &self.bg_note {
            let mut texts = Vec::with_capacity(self.texts.len() + 1);
            texts.extend(&self.texts);
            texts.push(n);
            w.list("texts", &texts, &self.extra)?;
        } else {
            w.list("texts", &self.texts, &self.extra)?;
        }
        w.opt("bg", &self.background)?;
        w.field("ocrText", &self.ocr_text)?;
        // Nur wenn gesetzt: Hefte ohne Rangfolge-Angaben bleiben unverändert.
        if !self.ocr_src.is_empty() {
            w.field("ocrSrc", &self.ocr_src)?;
        }
        if !self.ocr_key.is_empty() {
            w.field("ocrKey", &self.ocr_key)?;
        }
        w.finish(&self.extra)
    }
}

impl Serialize for HeftPage {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.write(s, true, true)
    }
}

/// Gültige Seitenhöhe (`h`): endlich und in einem Rahmen, den alle Apps zeichnen können.
pub fn page_height(v: &Value) -> Option<f64> {
    v.as_f64().filter(|h| (MIN_PAGE_H..=MAX_PAGE_H).contains(h))
}

/// ID des Update-Hinweises zu einer Seite: fest, damit zwei Geräte ihn nur einmal anlegen.
pub fn bg_note_id(page: &str) -> String {
    format!("bgnote-{page}")
}

/// Textfeld, das ältere Apps (ohne `bg`) statt des Hintergrunds zeigen. Markiert mit `bgNote`,
/// damit neuere Versionen es erkennen und ausblenden.
pub fn bg_note(page: &str) -> TextBox {
    let mut extra = Map::new();
    extra.insert("bgNote".into(), Value::Bool(true));
    TextBox {
        id: bg_note_id(page),
        x: Some(60.0),
        y: Some(60.0),
        w: Some(880.0),
        h: None,
        text: Some("Diese Seite hat ein Arbeitsblatt bzw. eine PDF-Seite als Hintergrund. Deine Impala67-Version kann ihn noch nicht anzeigen – bitte die App aktualisieren.".into()),
        color: Some("#c0392b".into()),
        size: Some(28.0),
        extra,
    }
}

/// Heftseite für die Oberfläche: ohne den Update-Hinweis für ältere Apps ([`HeftPage::bg_note`]).
pub struct PageView<'a>(pub &'a HeftPage);
/// Heft für die Oberfläche: Seiten als [`PageView`].
pub struct DocView<'a>(pub &'a HeftDoc);

impl Serialize for PageView<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.write(s, false, true)
    }
}

/// Heft für die Oberfläche ohne die Striche seiner Seiten.
pub struct HeadsView<'a>(pub &'a HeftDoc);
struct HeadView<'a>(&'a HeftPage);

impl Serialize for HeadView<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.write(s, false, false)
    }
}

impl HeftDoc {
    fn write_view<S: Serializer>(&self, s: S, pages: &[impl Serialize]) -> Result<S::Ok, S::Error> {
        let mut w = ObjWriter::new(s.serialize_map(None)?);
        w.field("v", &JsNum(self.v))?;
        w.field("rev", &self.rev)?;
        w.list("pages", pages, &self.extra)?;
        w.finish(&self.extra)
    }
}

impl Serialize for DocView<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.write_view(s, &self.0.pages.iter().map(|p| PageView(p)).collect::<Vec<_>>())
    }
}

impl Serialize for HeadsView<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.write_view(s, &self.0.pages.iter().map(|p| HeadView(p)).collect::<Vec<_>>())
    }
}

/// Ein Heft (`{ v: 2, rev, pages }`).
#[derive(Debug, Clone, PartialEq)]
pub struct HeftDoc {
    pub v: f64,
    /// Zähler, den jedes angewandte Heft-Event erhöht.
    pub rev: u64,
    /// Seiten einzeln geteilt ([`Shared`]): Eine Änderung kopiert nur die berührte Seite.
    pub pages: Vec<Shared<HeftPage>>,
    pub extra: Map<String, Value>,
}

impl Default for HeftDoc {
    fn default() -> Self {
        HeftDoc { v: 2.0, rev: 0, pages: Vec::new(), extra: Map::new() }
    }
}

fn json_slice<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn with_id(v: &Value, new_id: &mut dyn FnMut() -> String) -> Value {
    let mut m = v.as_object().cloned().unwrap_or_default();
    if !m.get("id").is_some_and(truthy) {
        m.insert("id".into(), Value::String(new_id()));
    }
    Value::Object(m)
}

fn join_non_empty<'a>(items: impl Iterator<Item = &'a str> + Clone) -> String {
    let mut iter = items.filter(|s| !s.is_empty());
    let Some(first) = iter.next() else { return String::new() };
    let cap = first.len() + iter.clone().map(|s| 1 + s.len()).sum::<usize>();
    let mut out = String::with_capacity(cap);
    out.push_str(first);
    for s in iter {
        out.push('\n');
        out.push_str(s);
    }
    out
}

impl HeftDoc {
    /// Liest ein gespeichertes Dokument (Checkpoint, `S.heftDocs`). Kein Objekt: leeres Heft.
    pub fn from_value(v: Value) -> Self {
        let Some(mut f) = Fields::of(v) else { return HeftDoc::default() };
        HeftDoc {
            v: f.take("v", num).unwrap_or(2.0),
            rev: f.take("rev", |v| v.as_f64().filter(|r| *r >= 0.0).map(|r| r as u64)).unwrap_or(0),
            pages: f.take_owned("pages", list_of(|v| Some(Shared::new(HeftPage::from_value(v))))).unwrap_or_default(),
            extra: f.0,
        }
    }

    pub fn page(&self, id: &str) -> Option<&HeftPage> {
        self.pages.iter().find(|p| p.id == id).map(|p| &**p)
    }
    pub fn page_mut(&mut self, id: &str) -> Option<&mut HeftPage> {
        self.pages.iter_mut().find(|p| p.id == id).map(|p| &mut **p)
    }

    /// Durchsuchbarer Text des ganzen Hefts: die `ocrText` aller Seiten, mit `\n` verbunden
    /// (`heftMeta.ocrText` im Reducer).
    pub fn ocr_text(&self) -> String {
        join_non_empty(self.pages.iter().map(|p| p.ocr_text.as_str()))
    }

    /// Grobe Größe in Byte für Anzeigen (`heftBytes`). `blob_len` liefert die Länge eines
    /// referenzierten Bildes (0, wenn unbekannt).
    pub fn byte_estimate(&self, blob_len: impl Fn(&str) -> usize) -> usize {
        let mut n = 0;
        for pg in &self.pages {
            n += pg.strokes.iter().map(|s| 40 + s.pts.len() * 14).sum::<usize>();
            for im in pg.all_images() {
                n += 60
                    + match (im.r#ref.as_deref().filter(|r| !r.is_empty()), im.src.as_deref()) {
                        (Some(r), _) => blob_len(r),
                        (None, Some(src)) => js_len(src),
                        _ => 0,
                    };
            }
            n += pg.texts.iter().map(|t| 60 + t.text.as_deref().map_or(0, js_len)).sum::<usize>();
        }
        n
    }

    /// Altbestand (Blob je Heft, `{ pages }`, oder lose Striche aus dem alten localStorage-Ink)
    /// in ein v2-Dokument überführen (`normalizeDoc`): fehlende IDs bekommen `new_id()`,
    /// Bilder mit eingebetteter dataURL werden zu Referenzen. Liefert zusätzlich die Bilddaten,
    /// die als `heftBlob` (Hash → dataURL) geschrieben werden müssen. Ohne Seiten: `None`.
    pub fn normalize_legacy(v: &Value, new_id: &mut dyn FnMut() -> String) -> Option<(HeftDoc, Vec<(String, String)>)> {
        let raw_pages = json_slice(v, "pages");
        if raw_pages.is_empty() {
            return None;
        }
        let mut blobs = Vec::new();
        let mut pages = Vec::with_capacity(raw_pages.len());
        for pg in raw_pages {
            let id = pg.get("id").filter(|v| truthy(v)).and_then(id_str).unwrap_or_else(&mut *new_id);
            let mut page = HeftPage::empty(id, Paper::parse(pg.get("paper")));
            page.strokes =
                json_slice(pg, "strokes").iter().filter_map(|s| Stroke::from_value(with_id(s, new_id))).collect();
            for im in json_slice(pg, "images") {
                let Some(mut im) = Image::from_value(with_id(im, new_id)) else { continue };
                if im.r#ref.as_deref().is_none_or(str::is_empty)
                    && let Some(src) = im.src.take_if(|s| !s.is_empty())
                {
                    let hash = blob_id(&src);
                    blobs.push((hash.clone(), src));
                    im.r#ref = Some(hash);
                }
                page.images.push(im);
            }
            page.texts =
                json_slice(pg, "texts").iter().filter_map(|t| TextBox::from_value(with_id(t, new_id))).collect();
            page.ocr_text = pg.get("ocrText").and_then(Value::as_str).unwrap_or_default().to_owned();
            pages.push(Shared::new(page));
        }
        Some((HeftDoc { pages, ..Default::default() }, blobs))
    }

    /// Lose Striche des alten localStorage-Inks (`{ strokes }`) als Heft mit einer Seite.
    pub fn from_legacy_ink(v: &Value, new_id: &mut dyn FnMut() -> String) -> Option<(HeftDoc, Vec<(String, String)>)> {
        let strokes = v.get("strokes").and_then(Value::as_array).filter(|a| !a.is_empty())?;
        let mut page = HeftPage::empty(new_id(), Paper::Lined);
        page.strokes = strokes.iter().filter_map(|s| Stroke::from_value(with_id(s, new_id))).collect();
        Some((HeftDoc { pages: vec![Shared::new(page)], ..Default::default() }, Vec::new()))
    }
}

/// JS-Wahrheitswert eines JSON-Werts.
pub(crate) fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

impl Serialize for HeftDoc {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut w = ObjWriter::new(s.serialize_map(None)?);
        w.field("v", &JsNum(self.v))?;
        w.field("rev", &self.rev)?;
        w.list("pages", &self.pages, &self.extra)?;
        w.finish(&self.extra)
    }
}

macro_rules! deserialize_via_value {
    ($($t:ty => $read:expr),* $(,)?) => {$(
        impl<'de> Deserialize<'de> for $t {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let v = Value::deserialize(d)?;
                let read: fn(Value) -> Option<$t> = $read;
                read(v).ok_or_else(|| serde::de::Error::custom(concat!(stringify!($t), ": kein Objekt")))
            }
        }
    )*};
}

deserialize_via_value! {
    Image => Image::from_value,
    TextBox => TextBox::from_value,
}

// ---- Schnelles Einlesen ohne Zwischenwert ----------------------------------------------------
// Ein Heft mit Tausenden Strichen besteht fast nur aus Punkten und Strichen. Hier werden
// Dokument, Seiten, Striche (samt Werkzeug, BBox und Punkten) direkt typisiert gelesen, sodass
// im Normalfall weder Zwischen-`Map`s noch Schlüssel-`String`s allokiert werden – mit genau
// denselben Regeln wie `from_value` (Test `typisiert_wie_from_value`).

/// Borrows JSON-Feldnamen direkt aus dem Eingabe-Slice (ohne Heap-Allokation).
struct Key<'de>(Cow<'de, str>);

impl<'de> Deserialize<'de> for Key<'de> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Key<'de>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("Feldname")
            }
            fn visit_borrowed_str<E>(self, v: &'de str) -> Result<Self::Value, E> {
                Ok(Key(Cow::Borrowed(v)))
            }
            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(Key(Cow::Owned(v.to_owned())))
            }
            fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
                Ok(Key(Cow::Owned(v)))
            }
        }
        d.deserialize_str(V)
    }
}

/// Typisiert gelesener Wert – oder, bei fremdem Typ, der JSON-Wert selbst (bleibt in `extra`).
enum Parsed<T> {
    Ok(T),
    Other(Value),
}

impl<T> Parsed<T> {
    fn into_result(self) -> Result<T, Value> {
        match self {
            Parsed::Ok(v) => Ok(v),
            Parsed::Other(v) => Err(v),
        }
    }
}

macro_rules! visit_ignore {
    ($out:ty, $val:expr; $($kind:ident),+) => {
        $(visit_ignore!(@one $out, $val, $kind);)+
    };
    (@one $out:ty, $val:expr, num) => {
        fn visit_f64<E>(self, _: f64) -> Result<$out, E> { Ok($val) }
        fn visit_i64<E>(self, _: i64) -> Result<$out, E> { Ok($val) }
        fn visit_u64<E>(self, _: u64) -> Result<$out, E> { Ok($val) }
    };
    (@one $out:ty, $val:expr, scalar) => {
        fn visit_bool<E>(self, _: bool) -> Result<$out, E> { Ok($val) }
        fn visit_str<E>(self, _: &str) -> Result<$out, E> { Ok($val) }
        fn visit_unit<E>(self) -> Result<$out, E> { Ok($val) }
        fn visit_none<E>(self) -> Result<$out, E> { Ok($val) }
    };
    (@one $out:ty, $val:expr, seq) => {
        fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<$out, A::Error> {
            while a.next_element::<IgnoredAny>()?.is_some() {}
            Ok($val)
        }
    };
    (@one $out:ty, $val:expr, map) => {
        fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<$out, A::Error> {
            while a.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            Ok($val)
        }
    };
}

macro_rules! visit_other {
    ($t:ty; $($kind:ident),+) => {
        $(visit_other!(@one $t, $kind);)+
    };
    (@one $t:ty, prim) => {
        fn visit_f64<E>(self, v: f64) -> Result<Parsed<$t>, E> { Ok(Parsed::Other(Value::from(v))) }
        fn visit_i64<E>(self, v: i64) -> Result<Parsed<$t>, E> { Ok(Parsed::Other(Value::from(v))) }
        fn visit_u64<E>(self, v: u64) -> Result<Parsed<$t>, E> { Ok(Parsed::Other(Value::from(v))) }
        fn visit_bool<E>(self, v: bool) -> Result<Parsed<$t>, E> { Ok(Parsed::Other(Value::Bool(v))) }
        fn visit_unit<E>(self) -> Result<Parsed<$t>, E> { Ok(Parsed::Other(Value::Null)) }
        fn visit_none<E>(self) -> Result<Parsed<$t>, E> { Ok(Parsed::Other(Value::Null)) }
    };
    (@one $t:ty, str) => {
        fn visit_str<E>(self, v: &str) -> Result<Parsed<$t>, E> { Ok(Parsed::Other(Value::from(v))) }
        fn visit_string<E>(self, v: String) -> Result<Parsed<$t>, E> { Ok(Parsed::Other(Value::String(v))) }
    };
    (@one $t:ty, seq) => {
        fn visit_seq<A: SeqAccess<'de>>(self, a: A) -> Result<Parsed<$t>, A::Error> {
            Ok(Parsed::Other(Value::deserialize(SeqAccessDeserializer::new(a))?))
        }
    };
    (@one $t:ty, map) => {
        fn visit_map<A: MapAccess<'de>>(self, a: A) -> Result<Parsed<$t>, A::Error> {
            Ok(Parsed::Other(Value::deserialize(MapAccessDeserializer::new(a))?))
        }
    };
}

/// Eine Zahl im Punkt; alles andere (auch `null`) wird `NaN`, wie `as_f64().unwrap_or(NaN)`.
struct Coord(f64);

impl<'de> Deserialize<'de> for Coord {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Coord;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("Koordinate")
            }
            fn visit_f64<E>(self, v: f64) -> Result<Coord, E> {
                Ok(Coord(v))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Coord, E> {
                Ok(Coord(v as f64))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Coord, E> {
                Ok(Coord(v as f64))
            }
            visit_ignore!(Coord, Coord(f64::NAN); scalar, seq, map);
        }
        d.deserialize_any(V)
    }
}

/// Ein Element der Punktliste: Liste → Punkt, sonst übersprungen (`filter_map(Point::from_value)`).
struct MaybePoint(Option<Point>);

impl<'de> Deserialize<'de> for MaybePoint {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = MaybePoint;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("Punkt")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<MaybePoint, A::Error> {
                let mut at = [None; 4];
                for slot in &mut at {
                    let Some(Coord(c)) = a.next_element()? else { break };
                    *slot = Some(c);
                }
                if at[3].is_some() {
                    while a.next_element::<IgnoredAny>()?.is_some() {}
                }
                Ok(MaybePoint(Some(Point {
                    x: at[0].unwrap_or(f64::NAN),
                    y: at[1].unwrap_or(f64::NAN),
                    p: at[2],
                    t: at[3],
                })))
            }
            visit_ignore!(MaybePoint, MaybePoint(None); num, scalar, map);
        }
        d.deserialize_any(V)
    }
}

impl<'de> Deserialize<'de> for Parsed<Tool> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Parsed<Tool>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("Werkzeug")
            }
            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(Parsed::Ok(Tool::parse(v)))
            }
            fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
                Ok(Parsed::Ok(Tool::from_owned(v)))
            }
            visit_other!(Tool; prim, seq, map);
        }
        d.deserialize_any(V)
    }
}

impl<'de> Deserialize<'de> for Parsed<BBox> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Parsed<BBox>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("BBox")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
                let mut vals = [None; 4];
                let mut seen: [Option<(&'static str, Value)>; 4] = [None, None, None, None];
                let mut seen_len = 0usize;
                let mut fallback: Option<Map<String, Value>> = None;

                while let Some(Key(k)) = a.next_key()? {
                    let v: Value = a.next_value()?;
                    if let Some(m) = fallback.as_mut() {
                        m.insert(k.into_owned(), v);
                        continue;
                    }
                    let slot = match k.as_ref() {
                        "minX" => Some((0, "minX")),
                        "minY" => Some((1, "minY")),
                        "maxX" => Some((2, "maxX")),
                        "maxY" => Some((3, "maxY")),
                        _ => None,
                    };
                    if let Some((idx, static_k)) = slot
                        && vals[idx].is_none()
                        && let Some(n) = v.as_f64()
                    {
                        vals[idx] = Some(n);
                        seen[seen_len] = Some((static_k, v));
                        seen_len += 1;
                    } else {
                        let mut m = Map::new();
                        for (sk, sv) in seen.iter_mut().take(seen_len).filter_map(Option::take) {
                            m.insert(sk.to_owned(), sv);
                        }
                        m.insert(k.into_owned(), v);
                        fallback = Some(m);
                    }
                }

                if let Some(m) = fallback {
                    let obj = Value::Object(m);
                    return Ok(match BBox::from_value(&obj) {
                        Some(b) => Parsed::Ok(b),
                        None => Parsed::Other(obj),
                    });
                }
                if let [Some(min_x), Some(min_y), Some(max_x), Some(max_y)] = vals {
                    return Ok(Parsed::Ok(BBox { min_x, min_y, max_x, max_y }));
                }
                let mut m = Map::new();
                for (sk, sv) in seen.into_iter().take(seen_len).flatten() {
                    m.insert(sk.to_owned(), sv);
                }
                Ok(Parsed::Other(Value::Object(m)))
            }
            visit_other!(BBox; prim, str, seq);
        }
        d.deserialize_any(V)
    }
}

/// Liest Listenelemente `Elem`; `keep` entscheidet, was davon übernommen wird.
struct ListSeed<Elem, T>(fn(Elem) -> Option<T>);

impl<'de, Elem: Deserialize<'de>, T> Visitor<'de> for ListSeed<Elem, T> {
    type Value = Parsed<Vec<T>>;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Liste")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Parsed<Vec<T>>, A::Error> {
        let mut out = Vec::with_capacity(a.size_hint().unwrap_or(0));
        while let Some(e) = a.next_element::<Elem>()? {
            if let Some(t) = (self.0)(e) {
                out.push(t);
            }
        }
        Ok(Parsed::Ok(out))
    }
    visit_other!(Vec<T>; prim, str, map);
}

impl<'de, Elem: Deserialize<'de>, T> DeserializeSeed<'de> for ListSeed<Elem, T> {
    type Value = Parsed<Vec<T>>;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Parsed<Vec<T>>, D::Error> {
        d.deserialize_any(self)
    }
}

fn set_opt<T>(extra: &mut Map<String, Value>, k: Cow<'_, str>, slot: &mut Option<T>, res: Result<T, Value>) {
    match res {
        Ok(val) => {
            *slot = Some(val);
            if !extra.is_empty() {
                extra.remove(k.as_ref());
            }
        }
        Err(v) => {
            *slot = None;
            extra.insert(k.into_owned(), v);
        }
    }
}

impl<'de> Deserialize<'de> for Parsed<Stroke> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Parsed<Stroke>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("Strich")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
                let mut s = Stroke::default();
                while let Some(Key(k)) = a.next_key()? {
                    match k.as_ref() {
                        "id" => {
                            let v: Value = a.next_value()?;
                            match id_str(&v) {
                                Some(id) => {
                                    s.id = id;
                                    if !s.extra.is_empty() {
                                        s.extra.remove("id");
                                    }
                                }
                                None => {
                                    s.id.clear();
                                    s.extra.insert(k.into_owned(), v);
                                }
                            }
                        }
                        "tool" => set_opt(&mut s.extra, k, &mut s.tool, a.next_value::<Parsed<Tool>>()?.into_result()),
                        "color" => set_opt(&mut s.extra, k, &mut s.color, take_string(a.next_value()?)),
                        "size" => {
                            let v: Value = a.next_value()?;
                            let res = num(&v).ok_or(v);
                            set_opt(&mut s.extra, k, &mut s.size, res);
                        }
                        "pts" => match a.next_value_seed(ListSeed::<MaybePoint, Point>(|p| p.0))? {
                            Parsed::Ok(pts) => {
                                s.pts = pts;
                                if !s.extra.is_empty() {
                                    s.extra.remove("pts");
                                }
                            }
                            Parsed::Other(v) => {
                                s.pts.clear();
                                s.extra.insert(k.into_owned(), v);
                            }
                        },
                        "shape" => set_opt(&mut s.extra, k, &mut s.shape, Shape::from_owned(a.next_value()?)),
                        "bbox" => set_opt(&mut s.extra, k, &mut s.bbox, a.next_value::<Parsed<BBox>>()?.into_result()),
                        _ => {
                            s.extra.insert(k.into_owned(), a.next_value()?);
                        }
                    }
                }
                Ok(Parsed::Ok(s))
            }
            visit_other!(Stroke; prim, str, seq);
        }
        d.deserialize_any(V)
    }
}

/// Übrige Felder eines Objekts und sein typisiert gelesenes Listenfeld (falls es eine Liste war).
type WithList<T> = (Map<String, Value>, Option<Vec<T>>);

/// Liest ein Objekt Feld für Feld; das Listenfeld `list` typisiert über `seed`, alle anderen als
/// `Value`. Ist das Listenfeld keine Liste, bleibt es als gewöhnliches Feld im Objekt.
fn read_with_list<'de, A, E, T>(mut a: A, list: &str, keep: fn(E) -> Option<T>) -> Result<WithList<T>, A::Error>
where
    A: MapAccess<'de>,
    E: Deserialize<'de>,
{
    let mut m = Map::new();
    let mut items = None;
    while let Some(k) = a.next_key::<String>()? {
        if k == list {
            match a.next_value_seed(ListSeed::<E, T>(keep))? {
                // Platzhalter an derselben Stelle: `from_value` entfernt ihn wie die echte Liste, die
                // übrigen Felder landen dadurch in derselben Reihenfolge.
                Parsed::Ok(l) => {
                    items = Some(l);
                    m.insert(k, Value::Array(Vec::new()));
                }
                Parsed::Other(v) => {
                    items = None;
                    m.insert(k, v);
                }
            }
        } else {
            m.insert(k, a.next_value()?);
        }
    }
    Ok((m, items))
}

impl<'de> Deserialize<'de> for Parsed<HeftPage> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Parsed<HeftPage>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("Heftseite")
            }
            fn visit_map<A: MapAccess<'de>>(self, a: A) -> Result<Self::Value, A::Error> {
                let (m, strokes) = read_with_list::<A, Parsed<Stroke>, Stroke>(a, "strokes", |s| match s {
                    Parsed::Ok(s) => Some(s),
                    Parsed::Other(_) => None,
                })?;
                let mut p = HeftPage::from_value(Value::Object(m));
                if let Some(strokes) = strokes {
                    p.strokes = strokes;
                }
                Ok(Parsed::Ok(p))
            }
            visit_other!(HeftPage; prim, str, seq);
        }
        d.deserialize_any(V)
    }
}

impl<'de> Deserialize<'de> for Parsed<HeftDoc> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Parsed<HeftDoc>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("Heft")
            }
            fn visit_map<A: MapAccess<'de>>(self, a: A) -> Result<Self::Value, A::Error> {
                let (m, pages) = read_with_list::<A, Parsed<HeftPage>, HeftPage>(a, "pages", |p| {
                    Some(match p {
                        Parsed::Ok(p) => p,
                        Parsed::Other(v) => HeftPage::from_value(v),
                    })
                })?;
                let mut doc = HeftDoc::from_value(Value::Object(m));
                if let Some(pages) = pages {
                    doc.pages = pages.into_iter().map(Shared::new).collect();
                }
                Ok(Parsed::Ok(doc))
            }
            visit_other!(HeftDoc; prim, str, seq);
        }
        d.deserialize_any(V)
    }
}

impl<'de> Deserialize<'de> for Stroke {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match Parsed::<Stroke>::deserialize(d)? {
            Parsed::Ok(s) => Ok(s),
            Parsed::Other(_) => Err(serde::de::Error::custom("Stroke: kein Objekt")),
        }
    }
}

impl<'de> Deserialize<'de> for HeftPage {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match Parsed::<HeftPage>::deserialize(d)? {
            Parsed::Ok(p) => p,
            Parsed::Other(v) => HeftPage::from_value(v),
        })
    }
}

impl<'de> Deserialize<'de> for HeftDoc {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match Parsed::<HeftDoc>::deserialize(d)? {
            Parsed::Ok(doc) => doc,
            Parsed::Other(v) => HeftDoc::from_value(v),
        })
    }
}

/// Durchsuchbarer Seitentext (`composePageText`): erst die Handschrift-Erkennung, danach
/// der Text aller Scan-Bilder in Reihenfolge, mit Zeilenumbruch verbunden.
pub fn compose_page_text(stroke_text: &str, page: &HeftPage) -> String {
    let parts = std::iter::once(stroke_text)
        .chain(page.background.iter().chain(&page.images).filter_map(|im| im.ocr.as_deref()))
        .map(js_trim);
    join_non_empty(parts)
}

/// Inhalts-ID eines Bildes (`blobId`, FNV-1a und djb2 über die UTF-16-Einheiten).
/// Teil des gespeicherten Formats: darf sich nie ändern.
pub fn blob_id(data: &str) -> String {
    let (mut fnv, mut djb) = (0x811c_9dc5u32, 5381u32);
    let len = if data.is_ascii() {
        for &b in data.as_bytes() {
            let c = u32::from(b);
            fnv = (fnv ^ c).wrapping_mul(0x0100_0193);
            djb = djb.wrapping_mul(33) ^ c;
        }
        data.len() as u64
    } else {
        let mut n = 0u64;
        for code in data.encode_utf16() {
            let c = u32::from(code);
            fnv = (fnv ^ c).wrapping_mul(0x0100_0193);
            djb = djb.wrapping_mul(33) ^ c;
            n += 1;
        }
        n
    };
    format!("b{}-{}{}", radix36(len), radix36(u64::from(fnv)), radix36(u64::from(djb)))
}

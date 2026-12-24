//! Wissensgraph als Landkarte, für PWA, Android und iPad gleich: Fächer (bzw. oberste Seiten) sind
//! Inseln, Themen (bzw. Unterordner) Gebiete darauf, Unterthemen (bzw. Seiten) Orte. Der Kern rechnet
//! Anordnung, Küstenlinien, Wege und Lernstand; die Oberflächen zeichnen nur.
//!
//! Koordinaten: Einheiten entsprechen Bildpunkten bei Zoom 1, y zeigt nach unten.

mod coast;
pub mod edit;
mod layout;
mod links;
mod pages;
mod text;
mod topics;

pub use pages::page_map;
pub use topics::{NATIVE_MODEL, graph_cards, is_stale_native, stored_graph, topic_map};

use serde::Serialize;

/// Art eines Orts; bei Unterthemen der Lernstand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Mögliche Lücke: noch keine Karte.
    Gap,
    /// Karten vorhanden, noch nie gelernt.
    Discover,
    Building,
    /// Fällig oder unter 70 % Erinnerung.
    Fragile,
    Mastered,
    Note,
    Heft,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkKind {
    /// `a` ist Voraussetzung für `b`.
    Prereq,
    /// Verwandte Unterthemen.
    Bridge,
    /// Seite `a` erwähnt den Titel von Seite `b`.
    Mention,
}

/// Insel (`parent` = `None`) oder Gebiet auf einer Insel. Inseln stehen in [`Map::regions`] vor ihren Gebieten.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Region {
    pub id: String,
    /// Leer: Gebiet ohne Beschriftung.
    pub name: String,
    pub parent: Option<u32>,
    /// Fachfarbe 1–8, 0 = neutral.
    pub color: u8,
    /// Durchschnittlicher Lernstand 0–1.
    pub value: f32,
    /// Orte in der Region.
    pub count: u32,
    /// Mitte der Oberkante; die Beschriftung sitzt dort.
    pub label: [f32; 2],
    /// Umriss `x, y, b, h` ohne Küste.
    pub rect: [f32; 4],
    /// Küstenlinien (`x, y, x, y, …`, geschlossen).
    pub outline: Vec<Vec<f32>>,
    /// Tiefenlinien im Wasser um eine Insel, von innen nach außen.
    pub contours: Vec<Vec<f32>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Node {
    /// Unterthema- bzw. Seiten-ID.
    pub id: String,
    pub title: String,
    /// Titel in höchstens zwei Zeilen für die Karte.
    pub lines: Vec<String>,
    pub description: String,
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub kind: Kind,
    /// Index des Gebiets und der Insel in [`Map::regions`].
    pub area: u32,
    pub island: u32,
    /// Durchschnittliche Erinnerung 0–1.
    pub value: f32,
    pub cards: u32,
    pub rated: u32,
    pub due: u32,
    /// Stapel mit den meisten Karten des Unterthemas.
    pub deck: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Edge {
    /// Indizes in [`Map::nodes`].
    pub a: u32,
    pub b: u32,
    pub kind: LinkKind,
    /// Quadratische Kurve `x1, y1, cx, cy, x2, y2` von Rand zu Rand.
    pub path: [f32; 6],
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Map {
    pub regions: Vec<Region>,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// Ausdehnung ab dem Ursprung, samt Wasser am Rand.
    pub size: [f32; 2],
    /// Vorgeschlagener nächster Lernschritt (Index in `nodes`).
    pub next: Option<u32>,
}

/// FNV-1a: gleiche Streuung auf allen Geräten und bei jedem Öffnen.
fn hash(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

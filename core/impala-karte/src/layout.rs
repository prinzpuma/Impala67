//! Anordnung: Orte in versetzten Reihen je Gebiet, Gebiete dicht auf der Insel, Inseln dicht im Meer.
//! Alles ohne Zufall – dieselben Daten ergeben auf jedem Gerät dieselbe Karte.

use std::collections::HashMap;

use impala_sort::SortExt;

use crate::coast::{Field, Shape, round};
use crate::{Edge, LinkKind, Map, Node, Region, hash};

/// Platz je Ort samt zweizeiliger Beschriftung.
const CELL: (f32, f32) = (152.0, 112.0);
/// Beschriftung sitzt unter dem Punkt: Der Punkt liegt darum über der Mitte seiner Zelle.
const DOT_UP: f32 = 18.0;
const AREA_PAD: f32 = 18.0;
const AREA_HEAD: f32 = 42.0;
const AREA_GAP: f32 = 34.0;
const ISLAND_GAP: f32 = 180.0;
/// Platz für den Namen über der Insel.
const ISLAND_HEAD: f32 = 60.0;
/// Angestrebtes Seitenverhältnis von Inseln und Karte.
const ASPECT: f32 = 1.5;
const SEA: f32 = 170.0;
/// Tiefenlinien: Abstand zur Küste.
const DEPTHS: [f32; 2] = [22.0, 52.0];

const COAST: Shape = Shape { round: 90.0, blend: 130.0, margin: 34.0, wave: 15.0 };
const BORDER: Shape = Shape { round: 46.0, blend: 60.0, margin: 5.0, wave: 5.0 };

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn around(rects: &[Rect]) -> Rect {
        let Some(first) = rects.first() else { return Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 } };
        let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x + first.w, first.y + first.h);
        for r in rects {
            x0 = x0.min(r.x);
            y0 = y0.min(r.y);
            x1 = x1.max(r.x + r.w);
            y1 = y1.max(r.y + r.h);
        }
        Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
    }

    fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    fn overlaps(&self, o: &Rect, gap: f32) -> bool {
        self.x < o.x + o.w + gap
            && o.x < self.x + self.w + gap
            && self.y < o.y + o.h + gap
            && o.y < self.y + self.h + gap
    }

    fn moved(self, (dx, dy): (f32, f32)) -> Rect {
        Rect { x: self.x + dx, y: self.y + dy, ..self }
    }

    fn to_array(self) -> [f32; 4] {
        [round(self.x), round(self.y), round(self.w), round(self.h)]
    }
}

pub struct Area {
    pub id: String,
    /// Leer: ohne Beschriftung.
    pub name: String,
    pub value: f32,
    /// Orte in der Reihenfolge des Wegs; `x`/`y`, `area` und `island` setzt die Anordnung.
    pub nodes: Vec<Node>,
}

pub struct Island {
    pub id: String,
    pub name: String,
    pub color: u8,
    pub value: f32,
    pub areas: Vec<Area>,
}

/// Verbindung über Orts-IDs; unbekannte Orte fallen weg.
pub struct Link<'a> {
    pub a: &'a str,
    pub b: &'a str,
    pub kind: LinkKind,
}

pub fn arrange(mut islands: Vec<Island>, links: &[Link]) -> Map {
    islands.retain_mut(|i| {
        i.areas.retain(|a| !a.nodes.is_empty());
        !i.areas.is_empty()
    });
    let mut home: HashMap<String, (usize, usize)> = HashMap::new();
    for (i, island) in islands.iter().enumerate() {
        for (a, area) in island.areas.iter().enumerate() {
            home.extend(area.nodes.iter().map(|n| (n.id.clone(), (i, a))));
        }
    }
    let pairs: Vec<_> = links.iter().filter_map(|l| Some((home.get(l.a)?, home.get(l.b)?))).collect();

    // 1. Orte je Gebiet, 2. Gebiete je Insel, 3. Inseln.
    let mut area_rects: Vec<Vec<Rect>> = Vec::with_capacity(islands.len());
    for (i, island) in islands.iter_mut().enumerate() {
        let sizes: Vec<_> = island.areas.iter_mut().map(place_nodes).collect();
        let near: Vec<_> =
            pairs.iter().filter(|(a, b)| a.0 == i && b.0 == i && a.1 != b.1).map(|(a, b)| (a.1, b.1)).collect();
        area_rects.push(pack(&sizes, AREA_GAP, &near));
    }
    let bounds: Vec<Rect> = area_rects.iter().map(|r| Rect::around(r)).collect();
    let sizes: Vec<_> = bounds.iter().map(|b| (b.w, b.h + ISLAND_HEAD)).collect();
    let near: Vec<_> = pairs.iter().filter(|(a, b)| a.0 != b.0).map(|(a, b)| (a.0, b.0)).collect();
    let slots = pack(&sizes, ISLAND_GAP, &near);
    let world = Rect::around(&slots);

    let mut map = Map { size: [round(world.w + 2.0 * SEA), round(world.h + 2.0 * SEA)], ..Map::default() };
    for (i, island) in islands.into_iter().enumerate() {
        let shift = (slots[i].x - bounds[i].x - world.x + SEA, slots[i].y + ISLAND_HEAD - bounds[i].y - world.y + SEA);
        let rects: Vec<Rect> = area_rects[i].iter().map(|r| r.moved(shift)).collect();
        add_island(&mut map, island, &rects);
    }
    add_edges(&mut map, links);
    map
}

fn add_island(map: &mut Map, mut island: Island, rects: &[Rect]) {
    let index = map.regions.len() as u32;
    for (a, (area, rect)) in island.areas.iter_mut().zip(rects).enumerate() {
        for node in &mut area.nodes {
            node.x = round(node.x + rect.x);
            node.y = round(node.y + rect.y);
            (node.area, node.island) = (index + 1 + a as u32, index);
        }
    }
    // Grenzen und Küste folgen den Orten, nicht den Rechtecken der Anordnung.
    let ground: Vec<Vec<Rect>> = island.areas.iter().zip(rects).map(|(a, r)| ground_of(a, r)).collect();
    let mut land: Vec<Rect> = ground.concat();
    land.extend(rects.iter().map(|r| Rect { x: r.x + r.w * 0.1, y: r.y + r.h * 0.12, w: r.w * 0.8, h: r.h * 0.76 }));
    let field = Field::new(&land, &COAST, DEPTHS[1], hash(&island.id));
    let outline = field.lines(0.0);
    let around = Rect::around(rects);
    map.regions.push(Region {
        label: top_of(&outline, &around),
        id: island.id,
        name: island.name,
        parent: None,
        color: island.color,
        value: island.value,
        count: island.areas.iter().map(|a| a.nodes.len() as u32).sum(),
        rect: around.to_array(),
        outline,
        contours: DEPTHS.iter().flat_map(|d| field.lines(*d)).collect(),
    });
    for ((area, rect), ground) in island.areas.into_iter().zip(rects).zip(ground) {
        map.regions.push(Region {
            label: [round(rect.x + rect.w / 2.0), round(rect.y + 28.0)],
            outline: Field::new(&ground, &BORDER, 0.0, hash(&area.id)).lines(0.0),
            id: area.id,
            name: area.name,
            parent: Some(index),
            color: island.color,
            value: area.value,
            count: area.nodes.len() as u32,
            rect: rect.to_array(),
            contours: Vec::new(),
        });
        map.nodes.extend(area.nodes);
    }
}

/// Fläche um jeden Ort samt Beschriftung und um den Namen des Gebiets.
fn ground_of(area: &Area, rect: &Rect) -> Vec<Rect> {
    let mut out: Vec<Rect> =
        area.nodes.iter().map(|n| Rect { x: n.x - 68.0, y: n.y - 38.0, w: 136.0, h: 100.0 }).collect();
    if !area.name.is_empty() {
        let w = (area.name.chars().count() as f32 * 8.0).clamp(90.0, rect.w - AREA_PAD);
        out.push(Rect { x: rect.x + (rect.w - w) / 2.0, y: rect.y + 10.0, w, h: AREA_HEAD + 20.0 });
    }
    out
}

/// Höchster Punkt der Küste nahe der Inselmitte: Dort sitzt der Name.
fn top_of(outline: &[Vec<f32>], land: &Rect) -> [f32; 2] {
    let mid = land.x + land.w / 2.0;
    let near = (land.w / 4.0).max(60.0);
    let top = outline
        .iter()
        .flat_map(|l| l.as_chunks::<2>().0)
        .filter(|p| (p[0] - mid).abs() < near)
        .map(|p| p[1])
        .fold(land.y - COAST.margin, f32::min);
    [round(mid), round(top)]
}

/// Orte in Schlangenlinie auf versetzten Reihen, die mittleren am längsten; gibt die Größe des Gebiets zurück.
fn place_nodes(area: &mut Area) -> (f32, f32) {
    let n = area.nodes.len();
    let rows = n.div_ceil(((n as f32).sqrt().ceil() as usize).max(1));
    let (base, extra) = (n / rows, n % rows);
    let first_long = (rows - extra) / 2;
    let len = |row: usize| base + usize::from((first_long..first_long + extra).contains(&row));
    let widest = (0..rows).map(len).max().unwrap_or(1);
    let stagger = if (1..rows).any(|r| len(r) == len(r - 1)) { CELL.0 / 4.0 } else { 0.0 };
    let width = widest as f32 * CELL.0 + 2.0 * (AREA_PAD + stagger);
    let head = if area.name.is_empty() { AREA_PAD } else { AREA_HEAD + 12.0 };
    let mut nodes = area.nodes.iter_mut();
    for row in 0..rows {
        let len = len(row);
        let shift = if row % 2 == 0 { -stagger } else { stagger };
        let left = (width - len as f32 * CELL.0) / 2.0 + shift;
        for (i, node) in nodes.by_ref().take(len).enumerate() {
            let col = if row % 2 == 0 { i } else { len - 1 - i };
            let h = hash(&node.id);
            let (jx, jy) = ((h % 17) as f32 - 8.0, (h / 17 % 13) as f32 - 6.0);
            node.x = left + (col as f32 + 0.5) * CELL.0 + jx;
            node.y = head + (row as f32 + 0.5) * CELL.1 - DOT_UP + jy;
        }
    }
    (width, head + rows as f32 * CELL.1 + AREA_PAD)
}

/// Rechtecke dicht um das größte legen, Verbundene (`near`) nah beieinander; Breitformat bevorzugt.
fn pack(sizes: &[(f32, f32)], gap: f32, near: &[(usize, usize)]) -> Vec<Rect> {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_small_by(|&a, &b| (sizes[b].0 * sizes[b].1).total_cmp(&(sizes[a].0 * sizes[a].1)));
    let mut friends: Vec<Vec<usize>> = vec![Vec::new(); sizes.len()];
    for &(a, b) in near {
        if !friends[a].contains(&b) {
            friends[a].push(b);
            friends[b].push(a);
        }
    }
    let mut placed: Vec<Option<Rect>> = vec![None; sizes.len()];
    let mut done: Vec<Rect> = Vec::with_capacity(sizes.len());
    for i in order {
        let (w, h) = sizes[i];
        let middle = done.first().map_or((0.0, 0.0), Rect::center);
        let friends: Vec<(f32, f32)> =
            friends[i].iter().filter_map(|&f| placed[f].as_ref().map(Rect::center)).collect();
        let all = Rect::around(&done);
        // Die Karte soll klein und im Breitformat bleiben; dann zählt die Nähe zur Mitte und zu Verbundenen.
        let cost = |r: &Rect| {
            let whole = Rect::around(&[all, *r]);
            let (x, y) = r.center();
            let pull = friends.iter().map(|f| (x - f.0).hypot(y - f.1)).sum::<f32>() / friends.len().max(1) as f32;
            whole.w.max(whole.h * ASPECT) + 0.25 * (x - middle.0).hypot(y - middle.1) + 0.2 * pull
        };
        let mut best: Option<(f32, Rect)> = None;
        for o in &done {
            let xs = [o.x, o.x + (o.w - w) / 2.0, o.x + o.w - w];
            let ys = [o.y, o.y + (o.h - h) / 2.0, o.y + o.h - h];
            let beside = ys.iter().flat_map(|&y| [(o.x + o.w + gap, y), (o.x - gap - w, y)]);
            let stacked = xs.iter().flat_map(|&x| [(x, o.y + o.h + gap), (x, o.y - gap - h)]);
            for (x, y) in beside.chain(stacked) {
                let r = Rect { x, y, w, h };
                let c = cost(&r);
                if best.as_ref().is_none_or(|(b, _)| c < *b - 0.01) && !done.iter().any(|d| d.overlaps(&r, gap - 0.5)) {
                    best = Some((c, r));
                }
            }
        }
        let rect = best.map_or(Rect { x: 0.0, y: 0.0, w, h }, |(_, r)| r);
        placed[i] = Some(rect);
        done.push(rect);
    }
    placed.into_iter().flatten().collect()
}

fn add_edges(map: &mut Map, links: &[Link]) {
    let index: HashMap<&str, usize> = map.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    map.edges = links
        .iter()
        .filter_map(|l| {
            let (a, b) = (*index.get(l.a)?, *index.get(l.b)?);
            (a != b).then(|| Edge { a: a as u32, b: b as u32, kind: l.kind, path: curve(&map.nodes[a], &map.nodes[b]) })
        })
        .collect();
}

/// Leicht gebogen, von Rand zu Rand.
fn curve(a: &Node, b: &Node) -> [f32; 6] {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = dx.hypot(dy).max(1.0);
    let bend = (len * 0.12).min(60.0) * if dx >= 0.0 { 1.0 } else { -1.0 };
    let (cx, cy) = ((a.x + b.x) / 2.0 + dy / len * bend, (a.y + b.y) / 2.0 - dx / len * bend);
    let edge = |n: &Node| {
        let (ux, uy) = (cx - n.x, cy - n.y);
        let l = ux.hypot(uy).max(1.0);
        let r = (n.r + 5.0).min(len / 2.0);
        (n.x + ux / l * r, n.y + uy / l * r)
    };
    let ((x1, y1), (x2, y2)) = (edge(a), edge(b));
    [x1, y1, cx, cy, x2, y2].map(round)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nichts_ueberlappt() {
        let sizes: Vec<_> =
            (0..60u32).map(|i| (120.0 + (hash(&i.to_string()) % 400) as f32, 90.0 + (i * 37 % 300) as f32)).collect();
        let rects = pack(&sizes, 20.0, &[(0, 5), (3, 5)]);
        assert_eq!(rects.len(), sizes.len());
        for (i, a) in rects.iter().enumerate() {
            assert!(rects[i + 1..].iter().all(|b| !a.overlaps(b, 19.0)));
        }
        let all = Rect::around(&rects);
        assert!(all.w > all.h, "Breitformat");
    }
}

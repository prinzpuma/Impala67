//! Küstenlinien: Abstandsfeld um abgerundete Rechtecke, weich verschmolzen und leicht gewellt,
//! daraus Höhenlinien mit „Marching Squares“.

use std::collections::HashMap;

use crate::layout::Rect;

/// Form einer Küste: Eckenrundung der Rechtecke, Weite der Verschmelzung, Abstand zum Rand, Wellenhöhe.
pub struct Shape {
    pub round: f32,
    pub blend: f32,
    pub margin: f32,
    pub wave: f32,
}

/// Abstandsfeld auf einem Gitter; negativ = Land.
pub struct Field {
    x: f32,
    y: f32,
    cell: f32,
    cols: usize,
    rows: usize,
    values: Vec<f32>,
}

/// Höchstens so viele Gitterpunkte je Feld (große Inseln bekommen gröbere Zellen).
const MAX_POINTS: f32 = 5000.0;

impl Field {
    /// `reach`: weiteste Höhenlinie außerhalb der Küste.
    pub fn new(rects: &[Rect], shape: &Shape, reach: f32, seed: u32) -> Self {
        let b = Rect::around(rects);
        let pad = shape.margin + 1.4 * shape.wave + shape.blend / 2.0 + reach;
        let (w, h) = (b.w + 2.0 * pad, b.h + 2.0 * pad);
        let cell = (w * h / MAX_POINTS).sqrt().max(20.0);
        let (x, y) = (b.x - pad - cell, b.y - pad - cell);
        let (cols, rows) = ((w / cell) as usize + 4, (h / cell) as usize + 4);
        let mut values = Vec::with_capacity(cols * rows);
        for row in 0..rows {
            for col in 0..cols {
                let (px, py) = (x + col as f32 * cell, y + row as f32 * cell);
                let d = rects.iter().fold(f32::MAX, |d, r| {
                    // Was weiter weg liegt als die Verschmelzung reicht, ändert nichts mehr.
                    if apart(r, px, py) >= d + shape.blend {
                        d
                    } else {
                        smooth_min(d, distance(r, shape.round, px, py), shape.blend)
                    }
                }) - shape.margin;
                // Weit weg von jeder Linie zählt nur das Vorzeichen.
                let near = d > -2.0 * shape.wave - cell * 2.0 && d < reach + 2.0 * shape.wave + cell * 2.0;
                let wave = if near {
                    noise(px / 150.0, py / 150.0, seed) + 0.4 * noise(px / 60.0, py / 60.0, seed ^ 7)
                } else {
                    0.0
                };
                values.push(d + shape.wave * wave);
            }
        }
        Self { x, y, cell, cols, rows, values }
    }

    /// Geschlossene Linien im Abstand `level` von der Küste.
    pub fn lines(&self, level: f32) -> Vec<Vec<f32>> {
        // Kante (Spalte, Zeile, senkrecht) → nächste Kante; das Land liegt immer links.
        let mut next: HashMap<(usize, usize, bool), (usize, usize, bool)> = HashMap::new();
        let mut starts = Vec::new();
        let at = |c: usize, r: usize| self.values[r * self.cols + c] - level;
        for r in 0..self.rows - 1 {
            for c in 0..self.cols - 1 {
                let corners = [at(c, r), at(c + 1, r), at(c + 1, r + 1), at(c, r + 1)];
                let case = corners.iter().enumerate().fold(0, |m, (i, v)| if *v < 0.0 { m | 1 << i } else { m });
                let sides = [(c, r, false), (c + 1, r, true), (c, r + 1, false), (c, r, true)];
                for &(from, to) in SEGMENTS[case] {
                    next.insert(sides[from], sides[to]);
                    starts.push(sides[from]);
                }
            }
        }
        let mut out = Vec::new();
        for start in starts {
            let mut line = Vec::new();
            let mut edge = start;
            while let Some(to) = next.remove(&edge) {
                let (c, r, vertical) = edge;
                let (a, b) = (at(c, r), if vertical { at(c, r + 1) } else { at(c + 1, r) });
                let t = if a == b { 0.5 } else { (a / (a - b)).clamp(0.0, 1.0) };
                let (dx, dy) = if vertical { (0.0, t) } else { (t, 0.0) };
                line.push(round(self.x + (c as f32 + dx) * self.cell));
                line.push(round(self.y + (r as f32 + dy) * self.cell));
                edge = to;
            }
            // Nur Land: Löcher laufen andersherum und wären auf der Karte bloß Unruhe.
            if line.len() >= 8 && area(&line) < 0.0 {
                out.push(line);
            }
        }
        out
    }
}

/// Vorzeichenbehaftete Fläche; negativ, wenn das Land innen liegt.
fn area(line: &[f32]) -> f32 {
    let n = line.len();
    (0..n).step_by(2).map(|i| line[i] * line[(i + 3) % n] - line[(i + 2) % n] * line[i + 1]).sum::<f32>() / 2.0
}

/// Je Fall (Bit 0–3: Ecke oben links, oben rechts, unten rechts, unten links ist Land) die Strecken
/// von Seite zu Seite (0 oben, 1 rechts, 2 unten, 3 links).
const SEGMENTS: [&[(usize, usize)]; 16] = [
    &[],
    &[(3, 0)],
    &[(0, 1)],
    &[(3, 1)],
    &[(1, 2)],
    &[(3, 0), (1, 2)],
    &[(0, 2)],
    &[(3, 2)],
    &[(2, 3)],
    &[(2, 0)],
    &[(0, 1), (2, 3)],
    &[(2, 1)],
    &[(1, 3)],
    &[(1, 0)],
    &[(0, 3)],
    &[],
];

/// Eine Nachkommastelle reicht zum Zeichnen und hält die Daten klein.
pub fn round(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}

/// Untere Grenze von [`distance`], ohne Wurzel.
fn apart(r: &Rect, px: f32, py: f32) -> f32 {
    ((px - r.x - r.w / 2.0).abs() - r.w / 2.0).max((py - r.y - r.h / 2.0).abs() - r.h / 2.0)
}

fn distance(r: &Rect, round: f32, px: f32, py: f32) -> f32 {
    let round = round.min(r.w / 2.0).min(r.h / 2.0);
    let dx = (px - r.x - r.w / 2.0).abs() - r.w / 2.0 + round;
    let dy = (py - r.y - r.h / 2.0).abs() - r.h / 2.0 + round;
    let (ox, oy) = (dx.max(0.0), dy.max(0.0));
    (ox * ox + oy * oy).sqrt() + dx.max(dy).min(0.0) - round
}

fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k / 4.0
}

/// Weiches Rauschen zwischen −1 und 1.
fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (ease(x - ix), ease(y - iy));
    let corner = |dx: i32, dy: i32| {
        let mut h = seed ^ (ix as i32 + dx).wrapping_mul(0x27d4_eb2d) as u32;
        h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b) ^ (iy as i32 + dy).wrapping_mul(0x1656_67b1) as u32;
        h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
        (h >> 16) as f32 / 32767.5 - 1.0
    };
    let top = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * fx;
    let bottom = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * fx;
    top + (bottom - top) * fy
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPE: Shape = Shape { round: 30.0, blend: 40.0, margin: 20.0, wave: 0.0 };

    #[test]
    fn ein_rechteck_ergibt_eine_geschlossene_linie() {
        let f = Field::new(&[Rect { x: 0.0, y: 0.0, w: 300.0, h: 200.0 }], &SHAPE, 50.0, 1);
        let lines = f.lines(0.0);
        assert_eq!(lines.len(), 1);
        let a = -area(&lines[0]);
        assert!((70_000.0..340.0 * 240.0).contains(&a), "{a}");
        assert!(-area(&f.lines(50.0)[0]) > a);
    }

    #[test]
    fn nahe_rechtecke_verschmelzen_ferne_nicht() {
        let two = |gap: f32| {
            let r = Rect { x: 0.0, y: 0.0, w: 200.0, h: 200.0 };
            Field::new(&[r, Rect { x: 200.0 + gap, ..r }], &SHAPE, 0.0, 1).lines(0.0).len()
        };
        assert_eq!(two(30.0), 1);
        assert_eq!(two(200.0), 2);
    }
}

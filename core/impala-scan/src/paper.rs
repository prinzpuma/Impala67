//! Papier und Licht eines Scans schätzen: Was wäre an jeder Stelle „weiß“?
//!
//! Das Bild wird in Blöcke geteilt; je Block zählt die Farbe der hellsten 30 % (nicht der Mittelwert –
//! Text zieht ihn in dichten Absätzen nach unten). Daraus entstehen zwei Karten:
//! - [`Blocks::light`] für Farbe/Graustufen: sucht das echte Papier und schätzt daraus das Licht der
//!   ganzen Seite. Farbige Flächen, Fotos und dunkle Seiten gelten **nicht** als Papier und behalten
//!   deshalb ihre Farbe.
//! - [`Blocks::local`] für S/W: jeder Bereich ist sein eigenes Papier. Text auf farbigen Kästen bleibt so lesbar.
//!
//! Die Schwellen sind an 150 echten Fotos mit Sollvorlage abgestimmt (Datensatz RealDAE) und an 150
//! weiteren geprüft: Farbfehler auf farbigen Stellen 25 → 16, insgesamt 7,4 → 5,6 (dE) gegenüber dem
//! früheren Filter, der überall die örtlich hellste Farbe weiß machte.

use crate::types::RgbaImage;

/// Erlaubte Abweichung vom Papierton (r/g bzw. b/g); im Schatten mehr, weil er den Ton verschiebt.
const HUE_TOL: f32 = 0.08;
const HUE_TOL_DARK: f32 = 0.2;
/// Papier im Schatten ist mindestens so hell wie dieser Anteil der geschätzten Lichtfläche.
const SHADOW_MIN: f32 = 0.7;
/// Dunkelste noch als Papier geltende Blöcke, relativ zu den hellsten Bildpunkten.
const FLOOR: f32 = 0.18;
const FLOOR_GROWN: f32 = 0.06;
/// Weniger Papierblöcke (Anteil) oder dunkleres „Papier“ → Seite ohne Papier (dunkle Folie, Foto).
const MIN_SHARE: f32 = 0.3;
const MIN_LUMA: f32 = 0.25;
/// Größter Schritt zum Nachbarblock, über den Papier weiterwächst (Helligkeit als Faktor, Farbton absolut).
const GROW_LUMA: f32 = 0.85;
const GROW_HUE: f32 = 0.035;
/// Sättigung des Papiers: darunter Farbstich der Lampe (wird neutral), darüber farbiges Papier (bleibt).
const TINT: (f32, f32) = (0.3, 0.45);
/// Untergrenze der Lichtkarte, damit fast schwarze Stellen nicht explodieren.
const MIN_LIGHT: f32 = 24.0;

type Rgb = [f32; 3];

#[inline]
pub(crate) fn luma(c: Rgb) -> f32 {
    c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114
}

#[inline]
pub(crate) fn luma_u8(p: &[u8; 4]) -> usize {
    ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8) as usize
}

pub(crate) fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// r/g und b/g: Farbton unabhängig von der Helligkeit.
#[inline]
fn hue(c: Rgb) -> [f32; 2] {
    let g = c[1].max(1.0);
    [c[0] / g, c[2] / g]
}

#[inline]
fn near(a: [f32; 2], b: [f32; 2], tol: f32) -> bool {
    (a[0] - b[0]).abs() < tol && (a[1] - b[1]).abs() < tol
}

pub(crate) struct Blocks {
    pub cols: usize,
    pub rows: usize,
    pub size: usize,
    cells: Vec<Rgb>,
    /// Helligkeit, die nur 1 % der Bildpunkte übertreffen.
    pub top: f32,
}

impl Blocks {
    pub fn of(pix: &RgbaImage) -> Self {
        let (w, h) = (pix.width as usize, pix.height as usize);
        let size = 8.max((w.min(h) as f32 / 40.0).round() as usize);
        let cols = 2.max(w.div_ceil(size));
        let rows = 2.max(h.div_ceil(size));
        let mut cells = Vec::with_capacity(cols * rows);
        let mut all = [0u32; 256];
        let mut bins = [[0u32; 4]; 256]; // [Anzahl, Summe r, g, b] je Helligkeit

        for by in 0..rows {
            for bx in 0..cols {
                bins.fill([0; 4]);
                let mut n = 0u32;
                let (x0, x1) = ((bx * size).min(w), ((bx + 1) * size).min(w));
                for y in ((by * size).min(h)..((by + 1) * size).min(h)).step_by(2) {
                    let row = &pix.data[(y * w + x0) * 4..(y * w + x1) * 4];
                    for px in row.as_chunks::<4>().0.iter().step_by(2) {
                        let b = &mut bins[luma_u8(px)];
                        b[0] += 1;
                        for k in 0..3 {
                            b[k + 1] += px[k] as u32;
                        }
                        n += 1;
                    }
                }
                let target = ((n as f32 * 0.3) as u32).max(1);
                let mut sum = [0u32; 4];
                for b in bins.iter().rev() {
                    for k in 0..4 {
                        sum[k] += b[k];
                    }
                    if sum[0] >= target {
                        break;
                    }
                }
                for (a, b) in all.iter_mut().zip(&bins) {
                    *a += b[0];
                }
                let count = sum[0].max(1) as f32;
                cells.push([1, 2, 3].map(|k| sum[k] as f32 / count));
            }
        }

        let limit = (all.iter().sum::<u32>() / 100).max(1);
        let mut acc = 0;
        let top = all
            .iter()
            .rposition(|&c| {
                acc += c;
                acc >= limit
            })
            .unwrap_or(255);
        Self { cols, rows, size, cells, top: (top as f32).max(32.0) }
    }

    /// Die vier direkten Nachbarn (am Rand der Block selbst).
    #[inline]
    fn sides(&self, i: usize) -> [usize; 4] {
        let (x, y) = (i % self.cols, i / self.cols);
        [
            if x > 0 { i - 1 } else { i },
            if x + 1 < self.cols { i + 1 } else { i },
            if y > 0 { i - self.cols } else { i },
            if y + 1 < self.rows { i + self.cols } else { i },
        ]
    }

    /// Hellster Block der 3×3-Umgebung: Blöcke voller Schrift übernehmen das Papier der Nachbarn.
    fn brightest_near(&self, i: usize, luma: &[f32], ok: impl Fn(usize) -> bool) -> Rgb {
        let (x, y) = (i % self.cols, i / self.cols);
        let mut best = i;
        for j in y.saturating_sub(1)..=(y + 1).min(self.rows - 1) {
            for k in x.saturating_sub(1)..=(x + 1).min(self.cols - 1) {
                let q = j * self.cols + k;
                if ok(q) && luma[q] > luma[best] {
                    best = q;
                }
            }
        }
        self.cells[best]
    }

    fn mean_sides(&self, map: &[Rgb], i: usize) -> Rgb {
        let s = self.sides(i);
        [0, 1, 2].map(|k| (map[s[0]][k] + map[s[1]][k] + map[s[2]][k] + map[s[3]][k]) * 0.25)
    }

    /// Zweimal leicht glätten, damit keine Blockkanten im Scan stehen; danach nie dunkler als [`MIN_LIGHT`].
    fn smoothed(&self, mut map: Vec<Rgb>) -> Vec<Rgb> {
        for _ in 0..2 {
            map = (0..map.len())
                .map(|i| {
                    let m = self.mean_sides(&map, i);
                    [0, 1, 2].map(|k| map[i][k] * 0.2 + m[k] * 0.8)
                })
                .collect();
        }
        for v in map.as_flattened_mut() {
            *v = v.max(MIN_LIGHT);
        }
        map
    }

    /// Karte für S/W: örtlich hellste Farbe, unabhängig vom Farbton.
    pub fn local(&self) -> Vec<Rgb> {
        let l: Vec<f32> = self.cells.iter().map(|&c| luma(c)).collect();
        self.smoothed((0..l.len()).map(|i| self.brightest_near(i, &l, |_| true)).collect())
    }

    /// Häufigster Farbton unter den hellen Blöcken (helle zählen mehr).
    fn paper_hue(&self, l: &[f32]) -> Option<[f32; 2]> {
        const K: usize = 64;
        let bin = |v: f32| ((v / 0.04) as usize).min(K - 1);
        let mut hist = vec![[0.0f32; 3]; K * K]; // [Gewicht, Summe r/g, Summe b/g]
        for (&c, &l) in self.cells.iter().zip(l) {
            if l < self.top * MIN_LUMA {
                continue;
            }
            let t = hue(c);
            let weight = (l / self.top).min(1.2).powi(2);
            let e = &mut hist[bin(t[1]) * K + bin(t[0])];
            for (e, v) in e.iter_mut().zip([1.0, t[0], t[1]]) {
                *e += weight * v;
            }
        }
        let mut best = [0.0f32; 3];
        for y in 1..K - 1 {
            for x in 1..K - 1 {
                if hist[y * K + x][0] == 0.0 {
                    continue;
                }
                let mut s = [0.0f32; 3];
                for j in y - 1..=y + 1 {
                    for e in &hist[j * K + x - 1..=j * K + x + 1] {
                        for k in 0..3 {
                            s[k] += e[k];
                        }
                    }
                }
                if s[0] > best[0] {
                    best = s;
                }
            }
        }
        (best[0] > 0.0).then(|| [best[1] / best[0], best[2] / best[0]])
    }

    /// Lichtkarte für Farbe/Graustufen; `None` = die Seite hat kein erkennbares Papier.
    pub fn light(&self) -> Option<Vec<Rgb>> {
        let n = self.cells.len();
        let l: Vec<f32> = self.cells.iter().map(|&c| luma(c).max(1.0)).collect();
        let tone = self.paper_hue(&l)?;

        let paper_like: Vec<bool> = (0..n)
            .map(|i| {
                let tol = HUE_TOL + HUE_TOL_DARK * (1.0 - l[i] / self.top).clamp(0.0, 1.0);
                l[i] > self.top * FLOOR && near(hue(self.cells[i]), tone, tol)
            })
            .collect();

        // Glatte Lichtfläche an das Papier anpassen. Deutlich dunklere Blöcke (graue Kästen,
        // Schatten) fallen je Runde heraus, bis nur sicheres Papier übrig ist.
        let mut used = paper_like.clone();
        let mut surface = Surface::default();
        for _ in 0..8 {
            surface = Surface::fit((0..n).filter(|&i| used[i]).map(|i| (self.feature(i), l[i].ln())));
            for i in 0..n {
                used[i] = paper_like[i] && l[i].ln() - surface.at(self.feature(i)) > -0.16;
            }
        }
        let count = used.iter().filter(|&&u| u).count();
        let mean = (0..n).filter(|&i| used[i]).map(|i| l[i]).sum::<f32>() / count.max(1) as f32;
        if (count as f32) < n as f32 * MIN_SHARE || mean < self.top * MIN_LUMA {
            return None;
        }

        for i in 0..n {
            used[i] = paper_like[i] && l[i].ln() - surface.at(self.feature(i)) > SHADOW_MIN.ln();
        }
        self.grow(&mut used, &l);

        let scale = luma([tone[0], 1.0, tone[1]]);
        let white = [tone[0] / scale, 1.0 / scale, tone[1] / scale];
        let mut map: Vec<Rgb> = (0..n)
            .map(|i| {
                if used[i] {
                    self.brightest_near(i, &l, |q| used[q])
                } else {
                    let e = surface.at(self.feature(i)).clamp(2.0, 5.6).exp();
                    white.map(|v| v * e)
                }
            })
            .collect();
        // Unter farbigen Flächen das Licht aus dem umgebenden Papier auffüllen
        for _ in 0..60 {
            for i in (0..n).filter(|&i| !used[i]) {
                let m = self.mean_sides(&map, i);
                for k in 0..3 {
                    map[i][k] += 1.6 * (m[k] - map[i][k]);
                }
            }
        }

        // Kräftig gefärbtes Papier behält seine Farbe: nur die Helligkeit herausrechnen
        let (hi, lo) = (white[0].max(white[1]).max(white[2]), white[0].min(white[1]).min(white[2]));
        let keep = smoothstep(TINT.0, TINT.1, 1.0 - lo / hi);
        if keep > 0.0 {
            for c in &mut map {
                let hi = c[0].max(c[1]).max(c[2]);
                *c = c.map(|v| v + (hi - v) * keep);
            }
        }
        Some(self.smoothed(map))
    }

    /// Schatten laufen weich aus, Druckkanten sind scharf: Papier wächst über sanfte Übergänge weiter.
    fn grow(&self, used: &mut [bool], l: &[f32]) {
        let mut todo: Vec<usize> = (0..used.len()).filter(|&i| used[i]).collect();
        while let Some(i) = todo.pop() {
            for q in self.sides(i) {
                if !used[q]
                    && l[q] >= l[i] * GROW_LUMA
                    && l[q] >= self.top * FLOOR_GROWN
                    && near(hue(self.cells[q]), hue(self.cells[i]), GROW_HUE)
                {
                    used[q] = true;
                    todo.push(q);
                }
            }
        }
    }

    fn feature(&self, i: usize) -> [f32; 6] {
        let x = (i % self.cols) as f32 / self.cols as f32 - 0.5;
        let y = (i / self.cols) as f32 / self.rows as f32 - 0.5;
        [1.0, x, y, x * x, x * y, y * y]
    }
}

/// Quadratische Fläche über der Seite (Logarithmus der Helligkeit).
#[derive(Default)]
struct Surface([f32; 6]);

impl Surface {
    fn at(&self, feature: [f32; 6]) -> f32 {
        feature.iter().zip(self.0).map(|(a, b)| a * b).sum()
    }

    /// Kleinste Quadrate; Neigung und Krümmung leicht gedämpft, damit wenig Papier keine wilde Fläche ergibt.
    fn fit(points: impl Iterator<Item = ([f32; 6], f32)>) -> Self {
        let mut a = [[0.0f32; 7]; 6];
        for (t, v) in points {
            for r in 0..6 {
                for c in 0..6 {
                    a[r][c] += t[r] * t[c];
                }
                a[r][6] += t[r] * v;
            }
        }
        for (r, row) in a.iter_mut().enumerate() {
            row[r] += if r == 0 { 1e-3 } else { 0.5 };
        }
        // Gauß-Jordan; die Matrix ist durch die Dämpfung positiv definit, Pivotsuche entfällt
        for c in 0..6 {
            let pivot = a[c];
            for (r, row) in a.iter_mut().enumerate() {
                if r != c {
                    let f = row[c] / pivot[c];
                    for k in c..7 {
                        row[k] -= f * pivot[k];
                    }
                }
            }
        }
        Self(std::array::from_fn(|i| a[i][6] / a[i][i]))
    }
}

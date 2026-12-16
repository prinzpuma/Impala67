//! Papier und Licht eines Scans schätzen: Was wäre an jeder Stelle „weiß“?
//!
//! Arbeitsweise:
//! 1. Das Bild wird auf eine Arbeitskarte (~320 px lange Kante) verkleinert (Box-Mittelwert gegen
//!    Sensorrauschen). Ein morphologisches Schließen (`dilate` → `erode`) löscht alle Schriftstriche,
//!    setzt aber scharfe Schattenkanten wieder genau an ihre echte Position zurück (kein dunkler Saum).
//! 2. Auf einem gröberen Raster (~64 Felder) wird geprüft, ob eine Zelle echten hellen Hintergrund hat
//!    (nicht helle Schrift auf dunklem Grund: dort liegt der Median deutlich unter den hellsten Pixeln).
//!    Daraus entstehen helles Kern-Papier und eine glatte quadratische Lichtfläche.
//! 3. Zusammenhängende Nicht-Kern-Bereiche werden geprüft: Ein echter Schatten auf Papier ist
//!    unbunt oder entlang der Planck-Achse verschoben (kühl oder warm), im Inneren glatt und hat
//!    keine helle Schrift auf dunklem Grund. Fotos, farbige Kästen und dunkle Seiten bleiben erhalten.
//! 4. Unter Nicht-Papier wird das Licht aus dem umgebenden Papier glatt aufgefüllt (Laplace-Relaxation).
//!    Auf Papier (hell und im Schatten) gilt direkt das feine morphologische Schließen.

use crate::types::RgbaImage;

/// Arbeitskarte für das morphologische Schließen (lange Kante in Pixeln).
const WORK_MAX: usize = 256;
/// Grobraster für Papier-Erkennung und Licht-Auffüllung (lange Kante in Zellen).
const COARSE_MAX: usize = 48;

/// Erlaubte Farbton-Abweichung für helles Kern-Papier (r/g bzw. b/g).
const HUE_TOL: f32 = 0.08;
const HUE_TOL_DARK: f32 = 0.14;
/// Dunkelster noch als helles Kern-Papier geltender Block (relativ zu `top`).
const CORE_FLOOR: f32 = 0.22;
/// Mindestanteil helles Kern-Papier bzw. Gesamtpapier inkl. Schatten.
const MIN_CORE_SHARE: f32 = 0.15;
const MIN_TOTAL_SHARE: f32 = 0.30;
const MIN_CORE_LUMA: f32 = 0.35;
/// Schatten auf Papier: Helligkeit relativ zur geschätzten Lichtfläche und zu `top`.
const SHADOW_MIN_RATIO: f32 = 0.08;
const SHADOW_FLOOR: f32 = 0.04;
/// Sättigung des Papiers: darunter Farbstich der Lampe (wird neutral), darüber farbiges Papier (bleibt).
const TINT: (f32, f32) = (0.30, 0.45);
/// Nicht-Planck'scher Farbstich (grün/rosa): Lampen erzeugen das nicht → früher als Papierfarbe erhalten.
const NON_PLANCK_TINT: (f32, f32) = (0.06, 0.14);
/// Untergrenze der Lichtkarte, damit fast schwarze Stellen nicht explodieren.
const MIN_LIGHT: f32 = 16.0;

pub(crate) type Rgb = [f32; 3];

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

/// Prüft, ob ein auf das erwartete Licht normiertes Verhältnis `q = c / expected` wie Papier im
/// Schatten aussieht: unbunt oder entlang der Planck-Achse verschoben (kühl B>=G>=R oder warm
/// R>=G>=B bei gedämpfter Helligkeit), nie kräftig bunt (gelber/blauer/grüner Kasten).
#[inline]
fn is_shadow_ratio(q: Rgb) -> bool {
    let q_max = q[0].max(q[1]).max(q[2]);
    let q_min = q[0].min(q[1]).min(q[2]);
    let q_lum = luma(q);
    if q_lum < SHADOW_MIN_RATIO || q_lum > 1.25 || q_max < 1e-4 {
        return false;
    }
    let sat = (q_max - q_min) / q_max;
    // Unbunter Schatten (in tiefen Schatten erzeugt Sensor-Rauschen etwas mehr Farbstich)
    let neutral_tol = 0.18 + 0.14 * (1.0 - q_lum).clamp(0.0, 1.0);
    if sat <= neutral_tol {
        return true;
    }
    // Kühler Schatten (warmes Direktlicht fehlt, blaueres Umgebungslicht bleibt: R <= G <= B).
    // Nur bei echter Abdunklung (q_lum < 0,72), damit heller blauer Himmel nicht weiß gebleicht wird.
    if q_lum < 0.72 && q[2] >= q[1] * 0.96 && q[1] >= q[0] * 0.94 && sat <= 0.42 {
        return true;
    }
    // Warmer Schatten (kühles Tageslicht fehlt, warmes Raum-/Holzlicht bleibt: R >= G >= B)
    q_lum < 0.82 && q[0] >= q[1] * 0.96 && q[1] >= q[2] * 0.94 && sat <= 0.36
}

/// 1D laufendes Maximum oder Minimum mit Radius `r` in O(n) (monotone Deque).
fn morph_1d(src: &[f32], dst: &mut [f32], r: usize, is_max: bool, dq: &mut Vec<usize>) {
    let n = src.len();
    if n == 0 {
        return;
    }
    dq.clear();
    let mut head = 0usize;
    let push = |idx: usize, dq: &mut Vec<usize>, head: usize| {
        let v = src[idx];
        while dq.len() > head {
            let back = src[*dq.last().unwrap()];
            if if is_max { back <= v } else { back >= v } {
                dq.pop();
            } else {
                break;
            }
        }
        dq.push(idx);
    };
    let init_end = r.min(n - 1);
    for i in 0..=init_end {
        push(i, dq, head);
    }
    for (i, slot) in dst.iter_mut().enumerate().take(n) {
        if i + r < n && i + r > init_end {
            push(i + r, dq, head);
        }
        while head < dq.len() && dq[head] + r < i {
            head += 1;
        }
        *slot = src[dq[head]];
    }
}

/// Separables 2D morphologisches Schließen (`dilate` dann `erode`) für alle 3 Farbkanäle.
fn morph_close_rgb(src: &[Rgb], w: usize, h: usize, r: usize) -> Vec<Rgb> {
    let n = w * h;
    let mut ch = vec![0.0f32; n];
    let mut tmp = vec![0.0f32; n];
    let mut out = vec![[0.0f32; 3]; n];
    let mut col_in = vec![0.0f32; h];
    let mut col_out = vec![0.0f32; h];
    let mut dq = Vec::with_capacity(w.max(h));

    for k in 0..3 {
        for (i, c) in src.iter().enumerate() {
            ch[i] = c[k];
        }
        for is_max in [true, false] {
            for y in 0..h {
                let row = y * w;
                morph_1d(&ch[row..row + w], &mut tmp[row..row + w], r, is_max, &mut dq);
            }
            for x in 0..w {
                for y in 0..h {
                    col_in[y] = tmp[y * w + x];
                }
                morph_1d(&col_in, &mut col_out, r, is_max, &mut dq);
                for y in 0..h {
                    ch[y * w + x] = col_out[y];
                }
            }
        }
        for (i, &v) in ch.iter().enumerate() {
            out[i][k] = v;
        }
    }
    out
}

/// Lichtkarte auf einem feinen Raster `cols × rows` (bilinear über das Bild gespannt).
pub(crate) struct LightMap {
    pub cols: usize,
    pub rows: usize,
    pub map: Vec<Rgb>,
    pub has_paper: bool,
}

pub(crate) struct PaperModel {
    gw: usize,
    gh: usize,
    small: Vec<Rgb>,
    closed: Vec<Rgb>,
    /// Helligkeit, die nur 1 % der Bildpunkte übertreffen.
    pub top: f32,
}

impl PaperModel {
    pub fn of(pix: &RgbaImage) -> Self {
        let (w, h) = (pix.width as usize, pix.height as usize);
        let max_side = w.max(h).max(1);
        let scale = (WORK_MAX as f32 / max_side as f32).min(1.0);
        let gw = ((w as f32 * scale).round() as usize).clamp(4, w.max(4));
        let gh = ((h as f32 * scale).round() as usize).clamp(4, h.max(4));

        let mut small = vec![[0.0f32; 3]; gw * gh];
        let mut all = [0u32; 256];
        let step_y = (h / gh).max(1);
        let step_x = (w / gw).max(1);
        let sample_y = if step_y >= 4 { 2 } else { 1 };
        let sample_x = if step_x >= 4 { 2 } else { 1 };

        for gy in 0..gh {
            let y0 = gy * h / gh;
            let y1 = ((gy + 1) * h / gh).max(y0 + 1).min(h);
            for gx in 0..gw {
                let x0 = gx * w / gw;
                let x1 = ((gx + 1) * w / gw).max(x0 + 1).min(w);
                let mut sum = [0u32; 3];
                let mut count = 0u32;
                let mut y = y0;
                while y < y1 {
                    let row = &pix.data[(y * w + x0) * 4..(y * w + x1) * 4];
                    let chunks = row.as_chunks::<4>().0;
                    let mut x = 0;
                    while x < chunks.len() {
                        let px = &chunks[x];
                        sum[0] += px[0] as u32;
                        sum[1] += px[1] as u32;
                        sum[2] += px[2] as u32;
                        all[luma_u8(px)] += 1;
                        count += 1;
                        x += sample_x;
                    }
                    y += sample_y;
                }
                let inv = 1.0 / count.max(1) as f32;
                small[gy * gw + gx] = [sum[0] as f32 * inv, sum[1] as f32 * inv, sum[2] as f32 * inv];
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

        let r = (gw.min(gh) / 44).clamp(3, 6);
        let closed = morph_close_rgb(&small, gw, gh, r);

        Self { gw, gh, small, closed, top: (top as f32).max(32.0) }
    }

    /// Karte für S/W: direkt das feine morphologische Schließen (kein Schattenkanten-Saum).
    pub fn local(&self) -> LightMap {
        let map = self.closed.iter().map(|c| c.map(|v| v.max(MIN_LIGHT))).collect();
        LightMap { cols: self.gw, rows: self.gh, map, has_paper: true }
    }

    /// Lichtkarte für Farbe/Graustufen; erkennt helles UND beschattetes Papier, bewahrt bunte Flächen & Fotos.
    pub fn light(&self) -> LightMap {
        let fallback = || LightMap {
            cols: 2,
            rows: 2,
            map: vec![[self.top.max(MIN_LIGHT); 3]; 4],
            has_paper: false,
        };

        // 1. Grobraster (~64 Zellen lange Kante): `closed`, `small`-Verteilung (Polarität!) und Rauheit
        let max_g = self.gw.max(self.gh).max(1);
        let cw = ((self.gw * COARSE_MAX) / max_g).clamp(4, self.gw);
        let ch = ((self.gh * COARSE_MAX) / max_g).clamp(4, self.gh);
        let cn = cw * ch;
        let mut cells = vec![[0.0f32; 3]; cn];
        let mut small_luma = vec![0.0f32; cn];
        let mut rough = vec![0.0f32; cn];
        let mut bright_on_dark = vec![false; cn];
        let mut lvals = Vec::with_capacity(64);

        for cy in 0..ch {
            let y0 = cy * self.gh / ch;
            let y1 = ((cy + 1) * self.gh / ch).max(y0 + 1).min(self.gh);
            for cx in 0..cw {
                let x0 = cx * self.gw / cw;
                let x1 = ((cx + 1) * self.gw / cw).max(x0 + 1).min(self.gw);
                let mut sum = [0.0f32; 3];
                let mut s_sum = 0.0f32;
                let mut diff = 0.0f32;
                lvals.clear();
                for y in y0..y1 {
                    let row = y * self.gw;
                    for x in x0..x1 {
                        let c = self.closed[row + x];
                        sum[0] += c[0];
                        sum[1] += c[1];
                        sum[2] += c[2];
                        let sl = luma(self.small[row + x]);
                        s_sum += sl;
                        lvals.push(sl);
                        if x + 1 < x1 {
                            let r = self.closed[row + x + 1];
                            diff += (c[0] - r[0]).abs() + (c[1] - r[1]).abs() + (c[2] - r[2]).abs();
                        }
                        if y + 1 < y1 {
                            let d = self.closed[(y + 1) * self.gw + x];
                            diff += (c[0] - d[0]).abs() + (c[1] - d[1]).abs() + (c[2] - d[2]).abs();
                        }
                    }
                }
                let n = lvals.len().max(1);
                let inv = 1.0 / n as f32;
                let idx = cy * cw + cx;
                cells[idx] = [sum[0] * inv, sum[1] * inv, sum[2] * inv];
                small_luma[idx] = s_sum * inv;
                rough[idx] = diff * inv / 6.0;

                // Polarität prüfen: weiße Schrift auf dunklem Grund hat helle Ausreißer nahe `top`
                // auf deutlich dunklerem Median (dichte schwarze Schrift im Schatten bleibt weit unter `top`).
                let (i10, i50, i95) = (n / 10, n / 2, (n * 95 / 100).min(n - 1));
                let p50 = *lvals.select_nth_unstable_by(i50, |a, b| a.total_cmp(b)).1;
                let p10 = *lvals[..=i50].select_nth_unstable_by(i10, |a, b| a.total_cmp(b)).1;
                let p95 = *lvals[i50..].select_nth_unstable_by(i95 - i50, |a, b| a.total_cmp(b)).1;
                let up = p95 - p50;
                let down = p50 - p10;
                if p95 >= self.top * 0.58 && up > 30.0 && up > down * 1.4 && p95 > p50 * 1.25 {
                    bright_on_dark[idx] = true;
                }
            }
        }

        let l: Vec<f32> = cells.iter().map(|&c| luma(c).max(1.0)).collect();
        let real_bg: Vec<bool> =
            (0..cn).map(|i| !bright_on_dark[i] && small_luma[i] >= l[i] * 0.45).collect();
        let Some(tone) = paper_hue(&cells, &l, &real_bg, self.top) else {
            return fallback();
        };

        // 2. Helles Kern-Papier suchen und glatte quadratische Lichtfläche anpassen
        let core_like: Vec<bool> = (0..cn)
            .map(|i| {
                let tol = HUE_TOL + HUE_TOL_DARK * (1.0 - l[i] / self.top).clamp(0.0, 1.0);
                real_bg[i] && l[i] > self.top * CORE_FLOOR && near(hue(cells[i]), tone, tol)
            })
            .collect();

        let feat = |i: usize| {
            let x = (i % cw) as f32 / cw as f32 - 0.5;
            let y = (i / cw) as f32 / ch as f32 - 0.5;
            [1.0, x, y, x * x, x * y, y * y]
        };

        let mut core = core_like.clone();
        let mut surface = Surface::default();
        for _ in 0..8 {
            surface = Surface::fit((0..cn).filter(|&i| core[i]).map(|i| (feat(i), l[i].ln())));
            for i in 0..cn {
                core[i] = core_like[i] && l[i].ln() - surface.at(feat(i)) > -0.16;
            }
        }
        let core_count = core.iter().filter(|&&u| u).count();
        let core_mean = (0..cn).filter(|&i| core[i]).map(|i| l[i]).sum::<f32>() / core_count.max(1) as f32;
        if (core_count as f32) < cn as f32 * MIN_CORE_SHARE || core_mean < self.top * MIN_CORE_LUMA {
            return fallback();
        }

        let scale = luma([tone[0], 1.0, tone[1]]);
        let white = [tone[0] / scale, 1.0 / scale, tone[1] / scale];

        // 3. Zusammenhangskomponenten der Nicht-Kern-Zellen prüfen:
        //    Echte Schatten auf Papier sind großflächig unbunt/Planck-verschoben, im Inneren glatt
        //    und enthalten keine helle Schrift auf dunklem Grund.
        let ratio_ok: Vec<bool> = (0..cn)
            .map(|i| {
                let exp_l = surface.at(feat(i)).clamp(2.5, 5.6).exp();
                let exp_c = white.map(|v| (v * exp_l).max(1.0));
                let q = [cells[i][0] / exp_c[0], cells[i][1] / exp_c[1], cells[i][2] / exp_c[2]];
                l[i] >= self.top * SHADOW_FLOOR && is_shadow_ratio(q)
            })
            .collect();

        let mut used = core.clone();
        let mut visited = vec![false; cn];
        let mut comp = Vec::new();
        let mut stack = Vec::new();

        for start in 0..cn {
            if core[start] || visited[start] {
                continue;
            }
            comp.clear();
            stack.clear();
            visited[start] = true;
            stack.push(start);
            while let Some(i) = stack.pop() {
                comp.push(i);
                let (x, y) = (i % cw, i / cw);
                for q in [
                    (x > 0).then(|| i - 1),
                    (x + 1 < cw).then(|| i + 1),
                    (y > 0).then(|| i - cw),
                    (y + 1 < ch).then(|| i + cw),
                ]
                .into_iter()
                .flatten()
                {
                    if !core[q] && !visited[q] {
                        visited[q] = true;
                        stack.push(q);
                    }
                }
            }

            let mut ok_count = 0usize;
            let mut int_rough_sum = 0.0f32;
            let mut int_count = 0usize;
            let mut bg_ok_count = 0usize;
            let mut bod_count = 0usize;
            let mut touches_border = false;

            for &i in &comp {
                if ratio_ok[i] {
                    ok_count += 1;
                }
                if small_luma[i] >= l[i] * 0.40 {
                    bg_ok_count += 1;
                }
                if bright_on_dark[i] {
                    bod_count += 1;
                }
                let (x, y) = (i % cw, i / cw);
                if x == 0 || x + 1 == cw || y == 0 || y + 1 == ch {
                    touches_border = true;
                }
                let touches_core = (x > 0 && core[i - 1])
                    || (x + 1 < cw && core[i + 1])
                    || (y > 0 && core[i - cw])
                    || (y + 1 < ch && core[i + cw]);
                if !touches_core {
                    int_rough_sum += rough[i] / l[i].max(16.0);
                    int_count += 1;
                }
            }

            let size = comp.len() as f32;
            let ok_share = ok_count as f32 / size;
            let bg_share = bg_ok_count as f32 / size;
            let bod_share = bod_count as f32 / size;
            let mean_int_rough = if int_count > 0 { int_rough_sum / int_count as f32 } else { 0.0 };

            let is_border_shadow = touches_border
                && bod_share < 0.08
                && ok_share >= 0.65
                && bg_share >= 0.45
                && mean_int_rough < 0.048;
            let is_inner_shadow = !touches_border
                && bod_share < 0.05
                && ok_share >= 0.90
                && bg_share >= 0.65
                && mean_int_rough < 0.018;
            if is_border_shadow || is_inner_shadow {
                for &i in &comp {
                    if ratio_ok[i] {
                        used[i] = true;
                    }
                }
            }
        }

        let total_count = used.iter().filter(|&&u| u).count();
        if (total_count as f32) < cn as f32 * MIN_TOTAL_SHARE {
            return fallback();
        }

        // 4. Grobe Lichtkarte für Nicht-Papier per Laplace-Relaxation aus dem Papier auffüllen
        let mut coarse_map: Vec<Rgb> = (0..cn)
            .map(|i| {
                if used[i] {
                    cells[i]
                } else {
                    let e = surface.at(feat(i)).clamp(2.5, 5.6).exp();
                    white.map(|v| v * e)
                }
            })
            .collect();

        for _ in 0..60 {
            for i in 0..cn {
                if !used[i] {
                    let (x, y) = (i % cw, i / cw);
                    let a = coarse_map[y * cw + x.saturating_sub(1)];
                    let b = coarse_map[y * cw + (x + 1).min(cw - 1)];
                    let c = coarse_map[y.saturating_sub(1) * cw + x];
                    let d = coarse_map[(y + 1).min(ch - 1) * cw + x];
                    for k in 0..3 {
                        let m = (a[k] + b[k] + c[k] + d[k]) * 0.25;
                        coarse_map[i][k] += 1.6 * (m - coarse_map[i][k]);
                    }
                }
            }
        }

        // 5. Maske leicht weichzeichnen für saubere Übergänge an farbigen Kästen
        let mut mask: Vec<f32> = used.iter().map(|&u| if u { 1.0 } else { 0.0 }).collect();
        for _ in 0..2 {
            let prev = mask.clone();
            for y in 0..ch {
                for x in 0..cw {
                    let i = y * cw + x;
                    let m = (prev[y * cw + x.saturating_sub(1)]
                        + prev[y * cw + (x + 1).min(cw - 1)]
                        + prev[y.saturating_sub(1) * cw + x]
                        + prev[(y + 1).min(ch - 1) * cw + x])
                        * 0.25;
                    mask[i] = prev[i] * 0.5 + m * 0.5;
                }
            }
        }

        // 6. Feine Lichtkarte (gw × gh): auf Papier das exakte Schließen (kein Saum!),
        //    auf farbigen Flächen/Fotos das glatt aufgefüllte Licht.
        let mut fine = vec![[0.0f32; 3]; self.gw * self.gh];
        let sx = cw as f32 / self.gw as f32;
        let sy = ch as f32 / self.gh as f32;
        for y in 0..self.gh {
            let fy = ((y as f32 + 0.5) * sy - 0.5).clamp(0.0, (ch - 1) as f32 - 1e-4);
            let (cy0, dy) = (fy as usize, fy.fract());
            let cy1 = (cy0 + 1).min(ch - 1);
            for x in 0..self.gw {
                let fx = ((x as f32 + 0.5) * sx - 0.5).clamp(0.0, (cw - 1) as f32 - 1e-4);
                let (cx0, dx) = (fx as usize, fx.fract());
                let cx1 = (cx0 + 1).min(cw - 1);
                let (i00, i10, i01, i11) = (cy0 * cw + cx0, cy0 * cw + cx1, cy1 * cw + cx0, cy1 * cw + cx1);
                let w00 = (1.0 - dx) * (1.0 - dy);
                let w10 = dx * (1.0 - dy);
                let w01 = (1.0 - dx) * dy;
                let w11 = dx * dy;

                let inp = [0, 1, 2].map(|k| {
                    coarse_map[i00][k] * w00
                        + coarse_map[i10][k] * w10
                        + coarse_map[i01][k] * w01
                        + coarse_map[i11][k] * w11
                });
                let mut pw = mask[i00] * w00 + mask[i10] * w10 + mask[i01] * w01 + mask[i11] * w11;

                let cl = self.closed[y * self.gw + x];
                if pw > 0.01 {
                    let q = [cl[0] / inp[0].max(1.0), cl[1] / inp[1].max(1.0), cl[2] / inp[2].max(1.0)];
                    if !is_shadow_ratio(q) || luma(cl) < self.top * SHADOW_FLOOR {
                        pw = 0.0;
                    }
                }
                fine[y * self.gw + x] = [0, 1, 2].map(|k| inp[k] + (cl[k] - inp[k]) * pw);
            }
        }

        // 7. Gefärbtes Papier behält seine Farbe: nur die Helligkeit herausrechnen.
        let (hi, lo) = (white[0].max(white[1]).max(white[2]), white[0].min(white[1]).min(white[2]));
        let keep_sat = smoothstep(TINT.0, TINT.1, 1.0 - lo / hi);
        let non_planck = if white[1] > white[0].max(white[2]) {
            (white[1] - white[0].max(white[2])) / hi
        } else if white[1] < white[0].min(white[2]) {
            (white[0].min(white[2]) - white[1]) / hi
        } else {
            0.0
        };
        let keep = keep_sat.max(smoothstep(NON_PLANCK_TINT.0, NON_PLANCK_TINT.1, non_planck));
        if keep > 0.0 {
            for c in &mut fine {
                let hi = c[0].max(c[1]).max(c[2]);
                *c = c.map(|v| v + (hi - v) * keep);
            }
        }

        for v in fine.as_flattened_mut() {
            *v = v.max(MIN_LIGHT);
        }

        LightMap { cols: self.gw, rows: self.gh, map: fine, has_paper: true }
    }
}

/// Häufigster Farbton unter den hellen Blöcken (helle zählen mehr).
fn paper_hue(cells: &[Rgb], l: &[f32], real_bg: &[bool], top: f32) -> Option<[f32; 2]> {
    const K: usize = 64;
    let bin = |v: f32| ((v / 0.04) as usize).min(K - 1);
    let mut hist = vec![[0.0f32; 3]; K * K];
    for ((&c, &l), &ok) in cells.iter().zip(l).zip(real_bg) {
        if !ok || l < top * 0.25 {
            continue;
        }
        let t = hue(c);
        let weight = (l / top).min(1.2).powi(2);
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

/// Quadratische Fläche über der Seite (Logarithmus der Helligkeit).
#[derive(Default)]
struct Surface([f32; 6]);

impl Surface {
    fn at(&self, feature: [f32; 6]) -> f32 {
        feature.iter().zip(self.0).map(|(a, b)| a * b).sum()
    }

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

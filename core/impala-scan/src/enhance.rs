//! Bildaufbereitung des Dokument-Scanners für PWA und native Apps.
//!
//! Farbe / Graustufen / S/W:
//! 1. Licht schätzen (`paper.rs`) und herausdividieren → Schatten, Lichtverlauf und Farbstich
//!    verschwinden, Papier ≈ 1,0.
//! 2. Tonkurve auf die **Helligkeit**, alle drei Kanäle mit demselben Faktor – je Kanal einzeln
//!    würde der Farbton kippen. Neutrale Punkte bekommen die kräftige Kurve (Papier weiß, Schrift
//!    dunkel), farbige eine sanfte.
//! 3. S/W: weiche Schwelle nach Otsu zwischen Tinte und Papier.
//!
//! Gerechnet wird zeilenweise mit drei Zeilen Puffer statt mit Kopien des ganzen Bilds.

use crate::paper::{Blocks, luma, luma_u8, smoothstep};
use crate::types::{RgbaImage, ScanMode};

/// Helligkeitsstufe, die dem Papier (1,0) entspricht; darüber bleibt Reserve bis 1,27.
const ONE: f32 = 200.0;
/// Weißpunkt knapp unter dem Papier: höher bliebe Papierstruktur stehen, tiefer verschwände blasser Bleistift.
const WHITE: f32 = 0.9;
const GAMMA: f32 = 1.15;
const SOFT_GAMMA: f32 = 0.9;
/// Buntheit (größter minus kleinster Kanal), ab der die sanfte Kurve beginnt bzw. ganz gilt.
const CHROMA: (f32, f32) = (0.03, 0.15);
/// Kameras liefern gedruckte Farben zu matt; so stark wird auf farbigen Stellen nachgesättigt.
const SATURATION: f32 = 1.3;

type Lut = [f32; 256];

#[inline]
fn clamp255(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

/// „Foto“: Kontrast über 2 %/98 % der Helligkeit strecken, kanalgleich.
fn enhance_photo(pix: &mut RgbaImage) {
    let px = pix.data.as_chunks_mut::<4>().0;
    let mut hist = [0u32; 256];
    for p in px.iter() {
        hist[luma_u8(p)] += 1;
    }
    let limit = (px.len() as f32 * 0.02) as u32;
    let reach = |acc: &mut u32, c: u32| {
        *acc += c;
        *acc >= limit
    };
    let (mut lo_acc, mut hi_acc) = (0, 0);
    let lo = hist.iter().position(|&c| reach(&mut lo_acc, c)).unwrap_or(0) as f32;
    let hi = hist.iter().rposition(|&c| reach(&mut hi_acc, c)).unwrap_or(255) as f32;

    let span = (hi - lo).max(1.0);
    let lut: [u8; 256] = std::array::from_fn(|v| clamp255((v as f32 - lo) * 255.0 / span));
    for p in px {
        for v in &mut p[..3] {
            *v = lut[*v as usize];
        }
    }
}

/// Teilt Bildzeilen durch das Licht: Papier ≈ 1,0.
struct Normalizer {
    gain: Vec<[f32; 3]>,
    row_gain: Vec<[f32; 3]>,
    cols: usize,
    rows: usize,
    size: usize,
}

impl Normalizer {
    fn new(blocks: &Blocks, light: &[[f32; 3]]) -> Self {
        Self {
            gain: light.iter().map(|c| c.map(|v| 1.0 / v)).collect(),
            row_gain: vec![[0.0; 3]; blocks.cols],
            cols: blocks.cols,
            rows: blocks.rows,
            size: blocks.size,
        }
    }

    /// Zeile `y`: Farben nach `color`, Helligkeit (`ONE` = Papier) nach `lum`.
    fn row(&mut self, y: usize, src: &[u8], color: &mut [[f32; 3]], lum: &mut [u8]) {
        let size = self.size as f32;
        let fy = ((y as f32 + 0.5) / size - 0.5).clamp(0.0, self.rows as f32 - 1.001);
        let (y0, dy) = (fy as usize, fy.fract());
        let (a, b) = self.gain[y0 * self.cols..(y0 + 2) * self.cols].split_at(self.cols);
        for ((g, a), b) in self.row_gain.iter_mut().zip(a).zip(b) {
            *g = [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * dy);
        }

        // Blockweise linear weiterzählen statt je Punkt neu nachzuschlagen. Rand: erster und
        // letzter halber Block haben konstantes Licht.
        let src = src.as_chunks::<4>().0;
        let w = src.len();
        let half = self.size / 2;
        let last = self.cols - 1;
        let mut x = 0;
        let mut block = 0; // 0 = linker Rand, danach Strecke von Blockmitte block-1 nach block
        while x < w {
            let end = if block > last { w } else { (half + block * self.size).min(w) };
            let to = self.row_gain[block.min(last)];
            let from = self.row_gain[block.saturating_sub(1).min(last)];
            let step = [0, 1, 2].map(|k| (to[k] - from[k]) / size);
            let start = x as f32 + 0.5 - (block as f32 - 0.5) * size;
            let mut g = [0, 1, 2].map(|k| from[k] + step[k] * start);
            for ((p, c), l) in src[x..end].iter().zip(&mut color[x..end]).zip(&mut lum[x..end]) {
                *c = [p[0] as f32 * g[0], p[1] as f32 * g[1], p[2] as f32 * g[2]];
                *l = (luma(*c) * ONE) as u8;
                for k in 0..3 {
                    g[k] += step[k];
                }
            }
            x = end;
            block += 1;
        }
    }
}

/// 3×3-Median der Helligkeit: entfernt einzelne dunkle Papierfasern (1–2 Punkte), Striche sind breiter.
fn median_row(rows: &[Vec<u8>; 3], out: &mut [u8]) {
    let sort = |x: usize| {
        let (a, b, c) = (rows[0][x], rows[1][x], rows[2][x]);
        let (a, b) = (a.min(b), a.max(b));
        let (b, c) = (b.min(c), b.max(c));
        [a.min(b), a.max(b), c]
    };
    let mid = |a: u8, b: u8, c: u8| a.min(b).max(a.max(b).min(c));
    let last = out.len() - 1;
    let mut a = sort(0);
    let mut b = a;
    for (x, o) in out.iter_mut().enumerate() {
        let c = sort((x + 1).min(last));
        *o = mid(a[0].max(b[0]).max(c[0]), mid(a[1], b[1], c[1]), a[2].min(b[2]).min(c[2]));
        a = b;
        b = c;
    }
}

fn percentile(hist: &[u32; 256], p: f32) -> f32 {
    let limit = (hist.iter().sum::<u32>() as f32 * p) as u32;
    let mut acc = 0;
    let v = hist.iter().position(|&c| {
        acc += c;
        acc >= limit
    });
    v.unwrap_or(255) as f32 / ONE
}

fn curve(black: f32, white: f32, gamma: f32) -> Lut {
    std::array::from_fn(|v| ((v as f32 / ONE - black) / (white - black)).clamp(0.0, 1.0).powf(gamma))
}

/// Weiche Schwelle nach Otsu auf der Tonkurve, begrenzt, damit fast leere Seiten nicht kippen.
fn threshold_curve(tone: Lut, hist: &[u32; 256]) -> Lut {
    let mut th = [0.0f64; 256];
    for (&t, &count) in tone.iter().zip(hist) {
        th[clamp255(t * 255.0) as usize] += count as f64;
    }
    let total: f64 = th.iter().sum();
    let sum: f64 = th.iter().enumerate().map(|(v, n)| v as f64 * n).sum();
    let (mut s_dark, mut n_dark, mut best, mut split) = (0.0, 0.0, 0.0, 180.0);
    for (v, &n) in th.iter().enumerate() {
        n_dark += n;
        s_dark += v as f64 * n;
        let n_light = total - n_dark;
        if n_dark == 0.0 || n_light <= 0.0 {
            continue;
        }
        let between = n_dark * n_light * (s_dark / n_dark - (sum - s_dark) / n_light).powi(2);
        if between > best {
            best = between;
            split = v as f64;
        }
    }
    let lo = ((split + 12.0).clamp(120.0, 215.0) - 18.0) as f32;
    tone.map(|t| smoothstep(lo, lo + 36.0, t * 255.0))
}

/// Wendet den gewählten Scan-Modus (Farbe, S/W, Graustufen, Foto) auf ein Bild an.
pub fn apply_scan_mode_pixels(pix: &mut RgbaImage, mode: ScanMode) {
    if mode == ScanMode::Photo {
        enhance_photo(pix);
        return;
    }
    let (w, h) = (pix.width as usize, pix.height as usize);
    if w == 0 || h == 0 {
        return;
    }
    let stride = w * 4;

    let blocks = Blocks::of(pix);
    let found = if mode == ScanMode::Bw { Some(blocks.local()) } else { blocks.light() };
    let has_paper = found.is_some();
    // Dunkle Folie oder ganzseitiges Foto: gleichmäßig aufhellen statt Papier zu erfinden
    let light = found.unwrap_or_else(|| vec![[blocks.top; 3]; blocks.cols * blocks.rows]);
    let mut norm = Normalizer::new(&blocks, &light);

    let mut color = [vec![[0.0f32; 3]; w], vec![[0.0f32; 3]; w]];
    let mut lum = [vec![0u8; w], vec![0u8; w], vec![0u8; w]];

    // Tonkurven aus einer Stichprobe (jede 4. Zeile)
    let mut hist = [0u32; 256];
    for y in (0..h).step_by(4) {
        norm.row(y, &pix.data[y * stride..][..stride], &mut color[0], &mut lum[0]);
        for &v in &lum[0] {
            hist[v as usize] += 1;
        }
    }
    let ink = percentile(&hist, 0.01);
    let (hard, soft) = if mode == ScanMode::Bw {
        let paper = percentile(&hist, 0.5).max(0.1);
        let tone = curve(ink.min(paper * 0.6) * 0.85, paper * 0.92, 1.5);
        (threshold_curve(tone, &hist), [0.0; 256])
    } else {
        let black = (ink * 0.6).min(0.45);
        let soft_black = black * 0.8;
        let hard = if has_paper { curve(black, WHITE, GAMMA) } else { curve(black, 1.0, SOFT_GAMMA) };
        let soft =
            std::array::from_fn(|v| ((v as f32 / ONE - soft_black) / (1.0 - soft_black)).max(0.0).powf(SOFT_GAMMA));
        (hard, soft)
    };
    // Je Punkt nur nachschlagen: Anteil der sanften Kurve nach Buntheit, Kehrwert der Helligkeit
    let blend: Lut = std::array::from_fn(|v| smoothstep(CHROMA.0, CHROMA.1, v as f32 / ONE));
    let inverse: Lut = std::array::from_fn(|v| 1.0 / (v as f32 / ONE).max(0.02));

    // Körnung nur bei großen Scans filtern. In kleinen Bildern sind Striche ~1 Punkt breit, der
    // Median würde echte Schrift löschen.
    let denoise = w.min(h) >= 1000;
    let mut smooth = vec![0u8; w];

    norm.row(0, &pix.data[..stride], &mut color[0], &mut lum[1]);
    lum[0] = lum[1].clone();
    for y in 0..h {
        if y + 1 < h {
            norm.row(y + 1, &pix.data[(y + 1) * stride..][..stride], &mut color[1], &mut lum[2]);
        } else {
            lum[2] = lum[1].clone();
        }
        if denoise {
            median_row(&lum, &mut smooth);
        } else {
            smooth.copy_from_slice(&lum[1]);
        }

        let out = pix.data[y * stride..][..stride].as_chunks_mut::<4>().0;
        if mode == ScanMode::Bw {
            for (px, &m) in out.iter_mut().zip(&smooth) {
                px[..3].fill(clamp255(hard[m as usize] * 255.0));
            }
        } else {
            for (((px, c), &m), &l) in out.iter_mut().zip(&color[0]).zip(&smooth).zip(&lum[1]) {
                let chroma = c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
                let share = blend[(chroma * ONE) as u8 as usize];
                let tone = hard[m as usize];
                // Der größte Teil jeder Seite: leeres Papier
                if share == 0.0 && tone >= 1.0 {
                    px[..3].fill(255);
                    continue;
                }
                let value = tone + (soft[m as usize] - tone) * share;
                if mode == ScanMode::Gray {
                    px[..3].fill((value * 255.0 + 0.5) as u8);
                    continue;
                }
                let base = l as f32 / ONE;
                let gain = value * inverse[l as usize] * 255.0;
                let sat = 1.0 + (SATURATION - 1.0) * share;
                for k in 0..3 {
                    px[k] = ((base + (c[k] - base) * sat) * gain + 0.5) as u8;
                }
            }
        }
        color.swap(0, 1);
        lum.rotate_left(1);
    }
}

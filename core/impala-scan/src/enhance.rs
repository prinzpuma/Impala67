use crate::types::{RgbaImage, ScanMode};

const NB: usize = 1024;
const NMAX: f32 = 1.25;

#[inline]
fn clamp255(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

#[inline]
fn qn(v: f32) -> u16 {
    ((v / NMAX * (NB as f32 - 1.0)) as i32).clamp(0, (NB - 1) as i32) as u16
}

#[inline]
fn luma_u8(r: u8, g: u8, b: u8) -> usize {
    ((r as u32 * 77 + g as u32 * 150 + b as u32 * 29) >> 8) as usize
}

#[inline]
fn sort3(a: u16, b: u16, c: u16) -> [u16; 3] {
    let (a, b) = (a.min(b), a.max(b));
    let (b, c) = (b.min(c), b.max(c));
    let (a, b) = (a.min(b), a.max(b));
    [a, b, c]
}

#[inline]
fn med3(a: u16, b: u16, c: u16) -> u16 {
    a.min(b).max(a.max(b).min(c))
}

#[inline]
fn med9_cols(c0: [u16; 3], c1: [u16; 3], c2: [u16; 3]) -> u16 {
    let lo = c0[0].max(c1[0]).max(c2[0]);
    let mid = med3(c0[1], c1[1], c2[1]);
    let hi = c0[2].min(c1[2]).min(c2[2]);
    med3(lo, mid, hi)
}

#[inline]
fn bilerp_rgb(
    c00: [f32; 3],
    c01: [f32; 3],
    c10: [f32; 3],
    c11: [f32; 3],
    dx: f32,
    dy: f32,
) -> [f32; 3] {
    let inv_dx = 1.0 - dx;
    let inv_dy = 1.0 - dy;
    [0, 1, 2].map(|c| {
        (c00[c] * inv_dx * inv_dy
            + c01[c] * dx * inv_dy
            + c10[c] * inv_dx * dy
            + c11[c] * dx * dy)
            .max(24.0)
    })
}

struct PaperMap {
    cells: Vec<[f32; 3]>,
    bw: usize,
    bh: usize,
    block_size: usize,
}

fn filter3x3(src: &[f32], dst: &mut [f32], bw: usize, bh: usize, use_max: bool) {
    for y in 0..bh {
        let r0 = &src[y.saturating_sub(1) * bw..][..bw];
        let r1 = &src[y * bw..][..bw];
        let r2 = &src[(y + 1).min(bh - 1) * bw..][..bw];
        let out = &mut dst[y * bw..][..bw];

        for (x, slot) in out.iter_mut().enumerate() {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(bw - 1);
            let vals = [
                r0[xm], r0[x], r0[xp], r1[xm], r1[x], r1[xp], r2[xm], r2[x], r2[xp],
            ];
            *slot = if use_max {
                vals.into_iter().fold(0.0f32, f32::max)
            } else {
                vals.into_iter().sum::<f32>() / 9.0
            };
        }
    }
}

fn smooth_channel(src: &mut [f32], buf: &mut [f32], bw: usize, bh: usize) {
    filter3x3(src, buf, bw, bh, true);
    filter3x3(buf, src, bw, bh, false);
    filter3x3(src, buf, bw, bh, false);
    src.copy_from_slice(buf);
}

fn paper_map(pix: &RgbaImage) -> PaperMap {
    let w = pix.width as usize;
    let h = pix.height as usize;
    let d = &pix.data;

    let block_size = 8.max(((w.min(h) as f32 / 40.0).round()) as usize);
    let bw = 2.max(w.div_ceil(block_size));
    let bh = 2.max(h.div_ceil(block_size));
    let len = bw * bh;

    let mut mr = vec![0.0f32; len];
    let mut mg = vec![0.0f32; len];
    let mut mb = vec![0.0f32; len];
    let mut bins = [[0u32; 4]; 256]; // [count, r_sum, g_sum, b_sum]

    for by in 0..bh {
        let y0 = by * block_size;
        let y1 = (y0 + block_size).min(h);
        if y0 >= y1 {
            continue;
        }
        for bx in 0..bw {
            let x0 = bx * block_size;
            let x1 = (x0 + block_size).min(w);
            if x0 >= x1 {
                continue;
            }

            bins.fill([0; 4]);
            let mut n = 0u32;

            for y in (y0..y1).step_by(2) {
                let row = &d[y * w * 4..];
                for px in row[x0 * 4..x1 * 4].as_chunks::<4>().0.iter().step_by(2) {
                    let b = &mut bins[luma_u8(px[0], px[1], px[2])];
                    b[0] += 1;
                    b[1] += px[0] as u32;
                    b[2] += px[1] as u32;
                    b[3] += px[2] as u32;
                    n += 1;
                }
            }

            let target_n = (n as f32 * 0.3) as u32;
            let (mut acc, mut r_sum, mut g_sum, mut b_sum) = (0u32, 0u32, 0u32, 0u32);
            for &[cnt, r, g, b] in bins.iter().rev() {
                acc += cnt;
                r_sum += r;
                g_sum += g;
                b_sum += b;
                if acc >= target_n {
                    break;
                }
            }

            let o = by * bw + bx;
            let count = acc.max(1) as f32;
            mr[o] = r_sum as f32 / count;
            mg[o] = g_sum as f32 / count;
            mb[o] = b_sum as f32 / count;
        }
    }

    let mut scratch = vec![0.0f32; len];
    smooth_channel(&mut mr, &mut scratch, bw, bh);
    smooth_channel(&mut mg, &mut scratch, bw, bh);
    smooth_channel(&mut mb, &mut scratch, bw, bh);

    let cells = (0..len).map(|i| [mr[i], mg[i], mb[i]]).collect();
    PaperMap { cells, bw, bh, block_size }
}

fn enhance_photo(pix: &mut RgbaImage) {
    let px = &mut pix.data;
    let total = px.len() / 4;
    if total == 0 {
        return;
    }

    let mut hist = [0u32; 256];
    for p in px.as_chunks::<4>().0 {
        hist[luma_u8(p[0], p[1], p[2])] += 1;
    }

    let limit = (total as f32 * 0.02) as u32;
    let mut acc = 0u32;
    let lo = hist
        .iter()
        .position(|&c| {
            acc += c;
            acc >= limit
        })
        .unwrap_or(0);

    acc = 0;
    let hi = hist
        .iter()
        .rposition(|&c| {
            acc += c;
            acc >= limit
        })
        .unwrap_or(255);

    let span = (hi as f32 - lo as f32).max(1.0);
    let mut lut = [0u8; 256];
    for (v, item) in lut.iter_mut().enumerate() {
        *item = clamp255((v as f32 - lo as f32) * 255.0 / span);
    }

    for p in px.as_chunks_mut::<4>().0 {
        p[0] = lut[p[0] as usize];
        p[1] = lut[p[1] as usize];
        p[2] = lut[p[2] as usize];
    }
}

fn normalize_pixels(
    pix: &RgbaImage,
    bg: &PaperMap,
    hist: &mut [u32; NB],
    mut on_pixel: impl FnMut(f32, f32, f32, u16),
) {
    let w = pix.width as usize;
    let h = pix.height as usize;
    let b_size = bg.block_size as f32;
    let max_col = (bg.bw as f32 - 1.001).max(0.0);
    let max_row = (bg.bh as f32 - 1.001).max(0.0);

    let col_lut: Vec<(usize, f32)> = (0..w)
        .map(|x| {
            let f = ((x as f32 + 0.5) / b_size - 0.5).clamp(0.0, max_col);
            (f as usize, f - f.floor())
        })
        .collect();

    for (y, row_px) in pix.data.chunks_exact(w * 4).take(h).enumerate() {
        let fy = ((y as f32 + 0.5) / b_size - 0.5).clamp(0.0, max_row);
        let y0 = fy as usize;
        let dy = fy - y0 as f32;
        let r0 = &bg.cells[y0 * bg.bw..];
        let r1 = &bg.cells[(y0 + 1) * bg.bw..];

        for (px, &(x0, dx)) in row_px.as_chunks::<4>().0.iter().zip(&col_lut) {
            let [pr, pg, pb] = bilerp_rgb(r0[x0], r0[x0 + 1], r1[x0], r1[x0 + 1], dx, dy);
            let r = px[0] as f32 / pr;
            let g = px[1] as f32 / pg;
            let b = px[2] as f32 / pb;
            let l = qn(r * 0.299 + g * 0.587 + b * 0.114);
            hist[l as usize] += 1;
            on_pixel(r, g, b, l);
        }
    }
}

fn otsu_threshold(tone: &[f32; NB], hist: &[u32; NB]) -> f64 {
    let mut th = [0.0f64; 256];
    for (&t, &count) in tone.iter().zip(hist) {
        th[clamp255(t * 255.0) as usize] += count as f64;
    }

    let mut sum = 0.0f64;
    let mut tot = 0.0f64;
    for (v, &val) in th.iter().enumerate() {
        sum += v as f64 * val;
        tot += val;
    }

    let mut s_b = 0.0f64;
    let mut w_b = 0.0f64;
    let mut best = 0.0f64;
    let mut thresh = 180.0f64;

    for (v, &val) in th.iter().enumerate() {
        w_b += val;
        if w_b == 0.0 {
            continue;
        }
        let w_f = tot - w_b;
        if w_f == 0.0 {
            break;
        }
        s_b += v as f64 * val;
        let m_b = s_b / w_b;
        let m_f = (sum - s_b) / w_f;
        let between = w_b * w_f * (m_b - m_f) * (m_b - m_f);
        if between > best {
            best = between;
            thresh = v as f64;
        }
    }

    (thresh + 12.0).clamp(120.0, 215.0)
}

fn build_lut(mode: ScanMode, tone: &[f32; NB], hist: &[u32; NB]) -> [u8; NB] {
    let mut lut = [0u8; NB];
    if mode == ScanMode::Bw {
        let thresh = otsu_threshold(tone, hist);
        let lo = (thresh - 18.0) as f32;
        for (dst, &tv) in lut.iter_mut().zip(tone) {
            let t = (tv * 255.0 - lo) / 36.0;
            let s = if t <= 0.0 {
                0.0
            } else if t >= 1.0 {
                1.0
            } else {
                t * t * (3.0 - 2.0 * t)
            };
            *dst = clamp255(s * 255.0);
        }
    } else {
        // Gray
        for (dst, &tv) in lut.iter_mut().zip(tone) {
            *dst = clamp255(tv * 255.0);
        }
    }
    lut
}

fn apply_rgb_median(qrgb: &[[u16; 3]], lut: &[u8; NB], w: usize, h: usize, dst: &mut [u8]) {
    let sort3_rgb = |a: [u16; 3], b: [u16; 3], c: [u16; 3]| {
        [
            sort3(a[0], b[0], c[0]),
            sort3(a[1], b[1], c[1]),
            sort3(a[2], b[2], c[2]),
        ]
    };

    for (y, row_out) in dst.chunks_exact_mut(w * 4).take(h).enumerate() {
        let rm = &qrgb[y.saturating_sub(1) * w..][..w];
        let rc = &qrgb[y * w..][..w];
        let rp = &qrgb[(y + 1).min(h - 1) * w..][..w];

        let mut c0 = sort3_rgb(rm[0], rc[0], rp[0]);
        let mut c1 = c0;
        for (x, px) in row_out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let xp = (x + 1).min(w - 1);
            let c2 = sort3_rgb(rm[xp], rc[xp], rp[xp]);
            px[0] = lut[med9_cols(c0[0], c1[0], c2[0]) as usize];
            px[1] = lut[med9_cols(c0[1], c1[1], c2[1]) as usize];
            px[2] = lut[med9_cols(c0[2], c1[2], c2[2]) as usize];
            c0 = c1;
            c1 = c2;
        }
    }
}

fn apply_luma_median(ql: &[u16], lut: &[u8; NB], w: usize, h: usize, dst: &mut [u8]) {
    for (y, row_out) in dst.chunks_exact_mut(w * 4).take(h).enumerate() {
        let rm = &ql[y.saturating_sub(1) * w..][..w];
        let rc = &ql[y * w..][..w];
        let rp = &ql[(y + 1).min(h - 1) * w..][..w];

        let mut c0 = sort3(rm[0], rc[0], rp[0]);
        let mut c1 = c0;
        for (x, px) in row_out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let xp = (x + 1).min(w - 1);
            let c2 = sort3(rm[xp], rc[xp], rp[xp]);
            let val = lut[med9_cols(c0, c1, c2) as usize];
            px[0] = val;
            px[1] = val;
            px[2] = val;
            c0 = c1;
            c1 = c2;
        }
    }
}

/// Wendet den gewählten Scan-Modus (Farbe, S/W, Graustufen, Foto) auf ein Bild an.
pub fn apply_scan_mode_pixels(pix: &mut RgbaImage, mode: ScanMode) {
    if mode == ScanMode::Photo {
        enhance_photo(pix);
        return;
    }

    let w = pix.width as usize;
    let h = pix.height as usize;
    if w == 0 || h == 0 {
        return;
    }

    let n = w * h;
    let bg = paper_map(pix);
    let denoise = w.min(h) >= 1000;
    let mut hist = [0u32; NB];

    let (qrgb, ql) = if mode == ScanMode::Color {
        let mut qrgb = Vec::with_capacity(n);
        normalize_pixels(pix, &bg, &mut hist, |r, g, b, _| {
            qrgb.push([qn(r), qn(g), qn(b)]);
        });
        (qrgb, Vec::new())
    } else {
        let mut ql = Vec::with_capacity(n);
        normalize_pixels(pix, &bg, &mut hist, |_, _, _, l| {
            ql.push(l);
        });
        (Vec::new(), ql)
    };

    let pct = |p: f32| -> usize {
        let mut acc = 0u32;
        let limit = (n as f32 * p) as u32;
        hist.iter()
            .position(|&count| {
                acc += count;
                acc >= limit
            })
            .unwrap_or(NB - 1)
    };

    let paper = pct(0.5) as f32;
    let ink = (pct(0.01) as f32).min(paper * 0.6);
    let white = paper * 0.92;
    let black = ink * 0.85;
    let span = (white - black).max(1.0);

    let mut tone = [0.0f32; NB];
    for (v, item) in tone.iter_mut().enumerate() {
        let t = (v as f32 - black) / span;
        *item = if t <= 0.0 {
            0.0
        } else if t >= 1.0 {
            1.0
        } else {
            t.powf(1.5)
        };
    }

    let lut = build_lut(mode, &tone, &hist);

    if mode == ScanMode::Color {
        if denoise {
            apply_rgb_median(&qrgb, &lut, w, h, &mut pix.data);
        } else {
            for (px, &[r, g, b]) in pix.data.as_chunks_mut::<4>().0.iter_mut().zip(&qrgb) {
                px[0] = lut[r as usize];
                px[1] = lut[g as usize];
                px[2] = lut[b as usize];
            }
        }
    } else if denoise {
        apply_luma_median(&ql, &lut, w, h, &mut pix.data);
    } else {
        for (px, &l) in pix.data.as_chunks_mut::<4>().0.iter_mut().zip(&ql) {
            let val = lut[l as usize];
            px[0] = val;
            px[1] = val;
            px[2] = val;
        }
    }
}

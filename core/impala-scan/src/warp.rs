use crate::geom::dist2d;
use crate::types::{OUT_MAX_PIXELS, Point, Quad, RgbaImage, SCAN_OUT_MAX_EDGE};

/// Berechnet die Homographie (3×3-Projektionsmatrix mit h8 = 1.0)
/// vom Zielrechteck `[0, 0]..[W, H]` auf das Quellviereck `quad` über ein 8×8-Gleichungssystem mit Gauß-Elimination.
#[allow(clippy::needless_range_loop)]
pub fn homography(quad: &Quad, w: f64, h: f64) -> [f64; 8] {
    let dst = [Point(0.0, 0.0), Point(w, 0.0), Point(w, h), Point(0.0, h)];

    let mut a = [[0.0f64; 8]; 8];
    let mut b = [0.0f64; 8];

    for (i, dst_pt) in dst.iter().enumerate() {
        let x_dst = dst_pt.0;
        let y_dst = dst_pt.1;
        let x_src = quad.0[i].0;
        let y_src = quad.0[i].1;

        let r1 = i * 2;
        a[r1] = [x_dst, y_dst, 1.0, 0.0, 0.0, 0.0, -x_dst * x_src, -y_dst * x_src];
        b[r1] = x_src;

        let r2 = i * 2 + 1;
        a[r2] = [0.0, 0.0, 0.0, x_dst, y_dst, 1.0, -x_dst * y_src, -y_dst * y_src];
        b[r2] = y_src;
    }

    for c in 0..8 {
        let mut piv = c;
        for r in (c + 1)..8 {
            if a[r][c].abs() > a[piv][c].abs() {
                piv = r;
            }
        }
        a.swap(c, piv);
        b.swap(c, piv);

        let pv = if a[c][c].abs() < 1e-9 { 1e-9 } else { a[c][c] };
        for r in (c + 1)..8 {
            let f = a[r][c] / pv;
            for k2 in c..8 {
                a[r][k2] -= f * a[c][k2];
            }
            b[r] -= f * b[c];
        }
    }

    let mut hm = [0.0f64; 8];
    for r in (0..8).rev() {
        let mut s = b[r];
        for k2 in (r + 1)..8 {
            s -= a[r][k2] * hm[k2];
        }
        let denom = if a[r][r].abs() < 1e-9 { 1e-9 } else { a[r][r] };
        hm[r] = s / denom;
    }

    hm
}

/// Schnelle 2×2-Box-Halbierung gegen Aliasing bei großen Smartphone-Fotos (z. B. 12 MP → 1800 px).
fn halve_box(src: &RgbaImage) -> RgbaImage {
    let sw = src.width as usize;
    let sh = src.height as usize;
    let dw = (sw / 2).max(2);
    let dh = (sh / 2).max(2);
    let mut out = vec![0u8; dw * dh * 4];
    let sd = &src.data;
    for y in 0..dh {
        let r0 = (y * 2) * sw * 4;
        let r1 = (y * 2 + 1).min(sh - 1) * sw * 4;
        let dst_row = &mut out[y * dw * 4..(y + 1) * dw * 4];
        for x in 0..dw {
            let c0 = x * 8;
            let c1 = ((x * 2 + 1).min(sw - 1)) * 4;
            let o = x * 4;
            for k in 0..3 {
                let sum = sd[r0 + c0 + k] as u32
                    + sd[r0 + c1 + k] as u32
                    + sd[r1 + c0 + k] as u32
                    + sd[r1 + c1 + k] as u32;
                dst_row[o + k] = ((sum + 2) >> 2) as u8;
            }
            dst_row[o + 3] = 255;
        }
    }
    RgbaImage { width: dw as u32, height: dh as u32, data: out }
}

#[inline(always)]
fn sample_bilinear(sd: &[u8], iw: usize, max_sx: f32, max_sy: f32, sx: f32, sy: f32) -> [f32; 3] {
    let sx = sx.clamp(0.0, max_sx);
    let sy = sy.clamp(0.0, max_sy);
    let x0 = sx as usize;
    let y0 = sy as usize;
    let fx = sx - x0 as f32;
    let fy = sy - y0 as f32;

    let i00 = (y0 * iw + x0) * 4;
    let i10 = i00 + 4;
    let i01 = i00 + iw * 4;
    let i11 = i01 + 4;

    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;

    [
        sd[i00] as f32 * w00 + sd[i10] as f32 * w10 + sd[i01] as f32 * w01 + sd[i11] as f32 * w11,
        sd[i00 + 1] as f32 * w00 + sd[i10 + 1] as f32 * w10 + sd[i01 + 1] as f32 * w01 + sd[i11 + 1] as f32 * w11,
        sd[i00 + 2] as f32 * w00 + sd[i10 + 2] as f32 * w10 + sd[i01 + 2] as f32 * w01 + sd[i11 + 2] as f32 * w11,
    ]
}

/// Perspektivische Entzerrung eines Bildausschnitts.
/// Bei starker Verkleinerung (große Smartphone-Fotos → 1800 px) wird per 2×-Box-Vorfilter bzw.
/// 2×2-Supersampling abgetastet, damit dünne Schrift scharf und ohne Treppen bleibt.
pub fn warp_pixels(src: &RgbaImage, quad: &Quad) -> RgbaImage {
    let w0 = dist2d(quad.0[0], quad.0[1]).max(dist2d(quad.0[3], quad.0[2])).round();
    let h0 = dist2d(quad.0[0], quad.0[3]).max(dist2d(quad.0[1], quad.0[2])).round();

    let edge_scale = (SCAN_OUT_MAX_EDGE as f64 / w0.max(h0).max(1.0)).min(1.0);
    let pixel_scale = ((OUT_MAX_PIXELS as f64 / (w0 * h0).max(1.0)).sqrt()).min(1.0);
    let k = edge_scale.min(pixel_scale);

    let out_w = ((w0 * k).round() as u32).max(8);
    let out_h = ((h0 * k).round() as u32).max(8);

    // Bei Verkleinerungsfaktor >= 1,85 einmal per 2×2-Box halbieren: verhindert Aliasing
    // und reduziert den Cache-Bedarf auf ein Viertel.
    let mut ratio = (w0 / out_w as f64).max(h0 / out_h as f64);
    let halved;
    let (work_src, work_quad) = if ratio >= 1.85 && src.width >= 16 && src.height >= 16 {
        halved = halve_box(src);
        let sx = halved.width as f64 / src.width as f64;
        let sy = halved.height as f64 / src.height as f64;
        ratio *= 0.5;
        let q = Quad(quad.0.map(|p| Point(p.0 * sx, p.1 * sy)));
        (&halved, q)
    } else {
        (src, *quad)
    };

    let iw = work_src.width as usize;
    let ih = work_src.height as usize;
    let sd = &work_src.data;
    let ow = out_w as usize;
    let oh = out_h as usize;

    let mut op = vec![0u8; ow * oh * 4];
    let hm64 = homography(&work_quad, out_w as f64, out_h as f64);
    let hm: [f32; 8] = hm64.map(|v| v as f32);

    let max_sx = (iw as f32 - 2.001).max(0.0);
    let max_sy = (ih as f32 - 2.001).max(0.0);

    if ratio >= 1.28 {
        // 2×2-Supersampling bei mittlerer Verkleinerung (z. B. 3000 px → 1800 px auf Android)
        const OFF: [(f32, f32); 4] = [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)];
        for y in 0..oh {
            let y_f = y as f32;
            let row_out = &mut op[y * ow * 4..(y + 1) * ow * 4];
            for x in 0..ow {
                let x_f = x as f32;
                let mut acc = [0.0f32; 3];
                for &(ox, oy) in &OFF {
                    let xf = x_f + ox;
                    let yf = y_f + oy;
                    let inv_d = 1.0 / (hm[6] * xf + hm[7] * yf + 1.0);
                    let sx = (hm[0] * xf + hm[1] * yf + hm[2]) * inv_d;
                    let sy = (hm[3] * xf + hm[4] * yf + hm[5]) * inv_d;
                    let c = sample_bilinear(sd, iw, max_sx, max_sy, sx, sy);
                    acc[0] += c[0];
                    acc[1] += c[1];
                    acc[2] += c[2];
                }
                let o = x * 4;
                row_out[o] = (acc[0] * 0.25 + 0.5).clamp(0.0, 255.0) as u8;
                row_out[o + 1] = (acc[1] * 0.25 + 0.5).clamp(0.0, 255.0) as u8;
                row_out[o + 2] = (acc[2] * 0.25 + 0.5).clamp(0.0, 255.0) as u8;
                row_out[o + 3] = 255;
            }
        }
    } else {
        // Inkrementelle Projektion in f32 (keine Multiplikationen für x in der inneren Schleife)
        for y in 0..oh {
            let y_f = y as f32;
            let mut nx = hm[1] * y_f + hm[2];
            let mut ny = hm[4] * y_f + hm[5];
            let mut den = hm[7] * y_f + 1.0;
            let row_out = &mut op[y * ow * 4..(y + 1) * ow * 4];
            for x in 0..ow {
                let inv_d = 1.0 / den;
                let c = sample_bilinear(sd, iw, max_sx, max_sy, nx * inv_d, ny * inv_d);
                let o = x * 4;
                row_out[o] = (c[0] + 0.5).clamp(0.0, 255.0) as u8;
                row_out[o + 1] = (c[1] + 0.5).clamp(0.0, 255.0) as u8;
                row_out[o + 2] = (c[2] + 0.5).clamp(0.0, 255.0) as u8;
                row_out[o + 3] = 255;
                nx += hm[0];
                ny += hm[3];
                den += hm[6];
            }
        }
    }

    RgbaImage { width: out_w, height: out_h, data: op }
}

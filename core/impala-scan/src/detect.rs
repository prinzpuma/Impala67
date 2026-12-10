use std::cmp::Ordering;
use std::f64::consts::{FRAC_1_SQRT_2, PI};

use crate::geom::{convex_hull, dist2d, is_convex, order_quad, quad_area};
use crate::types::{DETECT_MAX, DetectSizes, GrayImage, Point, Quad, REFINE_MAX, RgbaImage};

const REFINE_LINE_STEPS: usize = 24;
const REFINE_MIN_HITS: usize = 8;
const REFINE_MIN_GRAD: f64 = 8.0;
const REFINE_MAX_RESID: f64 = 2.0;
const REFINE_MAX_MOVE: f64 = 0.04;
const REFINE_AREA_MIN: f64 = 0.8;
const REFINE_AREA_MAX: f64 = 1.2;

const HOUGH_DEG: usize = 180;
const HOUGH_HALF: usize = 90;
const HOUGH_TOL: i32 = 6;
const HOUGH_PEAKS: usize = 24;
const HOUGH_MIN_FRAC: f64 = 0.12;

const PAR_DEG: f64 = 35.0;
const ADJ_DEG: f64 = 40.0;
const PAIR_KEEP: usize = 40;

const SIDE_SAMPLES: usize = 40;
const SIDE_TOL: i32 = 6;
const SIDE_CONTRAST_OFF: f64 = 6.0;
const EDGE_CANDIDATES: usize = 6;
const SIDE_SUP_MIN: f64 = 0.3;
const EDGE_MIN: f64 = 25.0;

#[inline]
pub fn detect_sizes(w: u32, h: u32) -> DetectSizes {
    let dw = DETECT_MAX.min(w);
    let kk = dw as f64 / w.max(1) as f64;
    let dh = ((h as f64 * kk).round() as u32).max(12);
    let kr = (REFINE_MAX as f64 / (w.max(h).max(1) as f64)).min(1.0);
    DetectSizes {
        dw,
        dh,
        gw: ((w as f64 * kr).round() as u32).max(2),
        gh: ((h as f64 * kr).round() as u32).max(2),
    }
}

pub fn full_quad_pixels(w: u32, h: u32) -> Quad {
    let max_x = w.saturating_sub(1) as f64;
    let max_y = h.saturating_sub(1) as f64;
    Quad([Point(0.0, 0.0), Point(max_x, 0.0), Point(max_x, max_y), Point(0.0, max_y)])
}

pub fn to_gray(pix: &RgbaImage) -> GrayImage {
    let n = pix.width as usize * pix.height as usize;
    let data = pix.data[..n * 4]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| px[0] as f32 * 0.299 + px[1] as f32 * 0.587 + px[2] as f32 * 0.114)
        .collect();
    GrayImage { width: pix.width, height: pix.height, data }
}

#[inline]
fn quad_center(q: &Quad) -> Point {
    Point(
        (q.0[0].0 + q.0[1].0 + q.0[2].0 + q.0[3].0) / 4.0,
        (q.0[0].1 + q.0[1].1 + q.0[2].1 + q.0[3].1) / 4.0,
    )
}

#[inline]
fn inward_normal(a: Point, b: Point, dx: f64, dy: f64, len: f64, cen: Point) -> (f64, f64) {
    let mut nx = -dy / len;
    let mut ny = dx / len;
    if nx * (cen.0 - (a.0 + b.0) / 2.0) + ny * (cen.1 - (a.1 + b.1) / 2.0) < 0.0 {
        nx = -nx;
        ny = -ny;
    }
    (nx, ny)
}

#[inline]
fn sample_gray(g: &[f32], w: usize, h: usize, x: f64, y: f64) -> f64 {
    let xc = x.clamp(0.0, (w - 1) as f64);
    let yc = y.clamp(0.0, (h - 1) as f64);
    let x0 = xc as usize;
    let y0 = yc as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = xc - x0 as f64;
    let fy = yc - y0 as f64;

    let row0 = y0 * w;
    let row1 = y1 * w;
    let v00 = g[row0 + x0] as f64;
    let v10 = g[row0 + x1] as f64;
    let v01 = g[row1 + x0] as f64;
    let v11 = g[row1 + x1] as f64;

    (v00 * (1.0 - fx) + v10 * fx) * (1.0 - fy) + (v01 * (1.0 - fx) + v11 * fx) * fy
}

#[derive(Clone, Copy)]
struct Line {
    c: Point,
    u: Point,
}

fn fit_line(pts: &[Point]) -> Line {
    let inv_n = pts.len() as f64;
    let (mut mx, mut my) = (0.0, 0.0);
    for p in pts {
        mx += p.0;
        my += p.1;
    }
    mx /= inv_n;
    my /= inv_n;

    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    for p in pts {
        let dx = p.0 - mx;
        let dy = p.1 - my;
        sxx += dx * dx;
        syy += dy * dy;
        sxy += dx * dy;
    }

    let th = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    Line { c: Point(mx, my), u: Point(th.cos(), th.sin()) }
}

#[inline]
fn residual(line: Line, p: Point) -> f64 {
    ((p.0 - line.c.0) * (-line.u.1) + (p.1 - line.c.1) * line.u.0).abs()
}

fn fit_edge(pts: &[Point], inliers: &mut Vec<Point>) -> Option<Line> {
    if pts.len() < REFINE_MIN_HITS {
        return None;
    }
    let line = fit_line(pts);
    inliers.clear();
    inliers.extend(pts.iter().copied().filter(|&p| residual(line, p) <= REFINE_MAX_RESID));
    if inliers.len() < REFINE_MIN_HITS {
        return None;
    }
    if inliers.len() == pts.len() { Some(line) } else { Some(fit_line(inliers)) }
}

fn line_through(a: Point, b: Point) -> Line {
    let len = dist2d(a, b);
    let l = if len == 0.0 { 1.0 } else { len };
    Line { c: a, u: Point((b.0 - a.0) / l, (b.1 - a.1) / l) }
}

fn intersect_lines(l1: Line, l2: Line) -> Option<Point> {
    let den = l1.u.0 * l2.u.1 - l1.u.1 * l2.u.0;
    if den.abs() < 1e-6 {
        return None;
    }
    let dx = l2.c.0 - l1.c.0;
    let dy = l2.c.1 - l1.c.1;
    let t = (dx * l2.u.1 - dy * l2.u.0) / den;
    Some(Point(l1.c.0 + t * l1.u.0, l1.c.1 + t * l1.u.1))
}

fn edge_hits(
    gray: &GrayImage,
    (a, b): (Point, Point),
    r: f64,
    cen: Point,
    grads: &mut Vec<(f64, f64)>,
    hits: &mut Vec<Point>,
) {
    hits.clear();
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len = dx.hypot(dy);
    if len < 2.0 {
        return;
    }

    let gw = gray.width as usize;
    let gh = gray.height as usize;
    let g = &gray.data;
    let (nx, ny) = inward_normal(a, b, dx, dy, len, cen);

    let mut pts = [Point(0.0, 0.0); REFINE_LINE_STEPS];
    let mut votes = 0.0;
    for (k, slot) in pts.iter_mut().enumerate() {
        let t = 0.1 + 0.8 * k as f64 / (REFINE_LINE_STEPS - 1) as f64;
        let px = a.0 + dx * t;
        let py = a.1 + dy * t;
        *slot = Point(px, py);
        let diff = sample_gray(g, gw, gh, px + nx * 2.0 * r, py + ny * 2.0 * r)
            - sample_gray(g, gw, gh, px - nx * 2.0 * r, py - ny * 2.0 * r);
        if diff > 0.0 {
            votes += 1.0;
        } else if diff < 0.0 {
            votes -= 1.0;
        }
    }

    let pol = if votes >= 0.0 { 1.0 } else { -1.0 };
    for p in pts {
        grads.clear();
        let mut best = 0.0;
        let mut s = -r;
        while s <= r {
            let qx = p.0 + nx * s;
            let qy = p.1 + ny * s;
            let grad =
                pol * (sample_gray(g, gw, gh, qx + nx, qy + ny) - sample_gray(g, gw, gh, qx - nx, qy - ny)) / 2.0;
            grads.push((s, grad));
            if grad > best {
                best = grad;
            }
            s += 0.5;
        }

        if best < REFINE_MIN_GRAD {
            continue;
        }

        let thresh = best - 1e-6;
        let mut first_s = None;
        let mut last_s = 0.0;
        for &(sv, gv) in grads.iter() {
            if gv >= thresh {
                if first_s.is_none() {
                    first_s = Some(sv);
                }
                last_s = sv;
            }
        }
        if let Some(s0) = first_s {
            let peak_s = (s0 + last_s) / 2.0;
            hits.push(Point(p.0 + nx * peak_s, p.1 + ny * peak_s));
        }
    }
}

pub fn refine_quad_pixels(gray: &GrayImage, quad: &Quad) -> Quad {
    let gw = gray.width as usize;
    let gh = gray.height as usize;

    let diag = dist2d(quad.0[0], quad.0[2]).max(dist2d(quad.0[1], quad.0[3]));
    let r = 6.0f64.max(0.015 * (gw as f64).hypot(gh as f64));
    let cen = quad_center(quad);

    let mut hits = Vec::with_capacity(REFINE_LINE_STEPS);
    let mut inliers = Vec::with_capacity(REFINE_LINE_STEPS);
    let mut grads = Vec::with_capacity((4.0 * r) as usize + 2);

    let lines: [Line; 4] = std::array::from_fn(|e| {
        let a = quad.0[e];
        let b = quad.0[(e + 1) % 4];
        edge_hits(gray, (a, b), r, cen, &mut grads, &mut hits);
        fit_edge(&hits, &mut inliers).unwrap_or_else(|| line_through(a, b))
    });

    let out_quad = Quad(std::array::from_fn(|i| {
        match intersect_lines(lines[(i + 3) % 4], lines[i]) {
            Some(x) if dist2d(x, quad.0[i]) <= REFINE_MAX_MOVE * diag => x,
            _ => quad.0[i],
        }
    }));

    if !is_convex(&out_quad) {
        return *quad;
    }

    let a0 = quad_area(quad);
    let a1 = quad_area(&out_quad);
    if a0 < 1.0 || a1 < a0 * REFINE_AREA_MIN || a1 > a0 * REFINE_AREA_MAX {
        return *quad;
    }

    out_quad
}

fn blur_horiz(src: &[f32], dst: &mut [f32], dw: usize, r: usize) {
    let r_i = r as isize;
    let dw_i = dw as isize;
    let div = (2 * r + 1) as f32;
    let mid_start = r.min(dw);
    let mid_end = dw.saturating_sub(r + 1).max(mid_start);

    for (in_row, out_row) in src.chunks_exact(dw).zip(dst.chunks_exact_mut(dw)) {
        let mut acc = 0.0f32;
        for i in -r_i..=r_i {
            acc += in_row[i.clamp(0, dw_i - 1) as usize];
        }

        for (i, slot) in out_row[..mid_start].iter_mut().enumerate() {
            *slot = acc / div;
            let add_idx = (i as isize + r_i + 1).clamp(0, dw_i - 1) as usize;
            let sub_idx = (i as isize - r_i).clamp(0, dw_i - 1) as usize;
            acc += in_row[add_idx] - in_row[sub_idx];
        }

        if mid_start < mid_end {
            let adds = &in_row[mid_start + r + 1..mid_end + r + 1];
            let subs = &in_row[mid_start - r..mid_end - r];
            for ((slot, &add_v), &sub_v) in out_row[mid_start..mid_end].iter_mut().zip(adds).zip(subs) {
                *slot = acc / div;
                acc += add_v - sub_v;
            }
        }

        for (off, slot) in out_row[mid_end..].iter_mut().enumerate() {
            let i = mid_end + off;
            *slot = acc / div;
            let add_idx = (i as isize + r_i + 1).clamp(0, dw_i - 1) as usize;
            let sub_idx = (i as isize - r_i).clamp(0, dw_i - 1) as usize;
            acc += in_row[add_idx] - in_row[sub_idx];
        }
    }
}

fn blur_vert(src: &[f32], dst: &mut [f32], col_acc: &mut [f32], dw: usize, dh: usize, r: usize) {
    let r_i = r as isize;
    let dh_i = dh as isize;
    let div = (2 * r + 1) as f32;

    col_acc.fill(0.0);
    for y in -r_i..=r_i {
        let idx = y.clamp(0, dh_i - 1) as usize;
        let row = &src[idx * dw..(idx + 1) * dw];
        for (acc, &v) in col_acc.iter_mut().zip(row) {
            *acc += v;
        }
    }

    for (y, out_row) in dst.chunks_exact_mut(dw).enumerate() {
        let add_idx = (y as isize + r_i + 1).clamp(0, dh_i - 1) as usize;
        let sub_idx = (y as isize - r_i).clamp(0, dh_i - 1) as usize;
        let add_row = &src[add_idx * dw..(add_idx + 1) * dw];
        let sub_row = &src[sub_idx * dw..(sub_idx + 1) * dw];
        for (((slot, acc), &add_v), &sub_v) in
            out_row.iter_mut().zip(col_acc.iter_mut()).zip(add_row).zip(sub_row)
        {
            *slot = *acc / div;
            *acc += add_v - sub_v;
        }
    }
}

fn blur_map_into(
    src: &[f32],
    tmp: &mut [f32],
    out: &mut [f32],
    col_acc: &mut [f32],
    dw: usize,
    dh: usize,
    r: usize,
) {
    blur_horiz(src, tmp, dw, r);
    blur_vert(tmp, out, col_acc, dw, dh, r);
}

#[inline]
fn combine5(out: &mut [u8], [s0, s1, s2, s3, s4]: [&[u8]; 5], pick: u8) {
    if pick == 1 {
        for (((((o, &a), &b), &c), &d), &e) in out.iter_mut().zip(s0).zip(s1).zip(s2).zip(s3).zip(s4) {
            *o = a | b | c | d | e;
        }
    } else {
        for (((((o, &a), &b), &c), &d), &e) in out.iter_mut().zip(s0).zip(s1).zip(s2).zip(s3).zip(s4) {
            *o = a & b & c & d & e;
        }
    }
}

fn morph_pass_into(src: &[u8], mid: &mut [u8], out: &mut [u8], dw: usize, dh: usize, pick: u8) {
    let dw_i = dw as isize;
    let dh_i = dh as isize;
    let mid_start = 2.min(dw);
    let mid_end = dw.saturating_sub(2).max(mid_start);

    for (in_row, mid_row) in src.chunks_exact(dw).zip(mid.chunks_exact_mut(dw)) {
        let edge_op = |x: usize| {
            let xi = x as isize;
            let at = |off: isize| in_row[(xi + off).clamp(0, dw_i - 1) as usize];
            if pick == 1 {
                at(-2) | at(-1) | at(0) | at(1) | at(2)
            } else {
                at(-2) & at(-1) & at(0) & at(1) & at(2)
            }
        };

        for (x, slot) in mid_row[..mid_start].iter_mut().enumerate() {
            *slot = edge_op(x);
        }
        if mid_start < mid_end {
            combine5(
                &mut mid_row[mid_start..mid_end],
                [
                    &in_row[0..mid_end - 2],
                    &in_row[1..mid_end - 1],
                    &in_row[2..mid_end],
                    &in_row[3..mid_end + 1],
                    &in_row[4..mid_end + 2],
                ],
                pick,
            );
        }
        for (off, slot) in mid_row[mid_end..].iter_mut().enumerate() {
            *slot = edge_op(mid_end + off);
        }
    }

    let row_at = |y: isize| {
        let idx = y.clamp(0, dh_i - 1) as usize;
        &mid[idx * dw..(idx + 1) * dw]
    };
    for (y, out_row) in out.chunks_exact_mut(dw).enumerate() {
        let yi = y as isize;
        combine5(
            out_row,
            [row_at(yi - 2), row_at(yi - 1), row_at(yi), row_at(yi + 1), row_at(yi + 2)],
            pick,
        );
    }
}

fn clean_mask_in_place(mask: &mut [u8], mid: &mut [u8], tmp: &mut [u8], dw: usize, dh: usize) {
    morph_pass_into(mask, mid, tmp, dw, dh, 1);
    morph_pass_into(tmp, mid, mask, dw, dh, 0);
    morph_pass_into(mask, mid, tmp, dw, dh, 0);
    morph_pass_into(tmp, mid, mask, dw, dh, 1);
}

struct Context {
    dw: usize,
    dh: usize,
    n: usize,
    kk: f64,
    l: Vec<f32>,
    sat: Vec<f32>,
    ca: Vec<f32>,
    cb: Vec<f32>,
    edge: Vec<f32>,
    s: Vec<f32>,
    gx: Vec<f32>,
    gy: Vec<f32>,
    mag: Vec<f32>,
    mean_l: f64,
    border_l: f64,
    border_a: f64,
    border_b: f64,
    edge_thr: f64,
    dir_cos: f64,
}

fn build_context(analysis: &RgbaImage, orig_w: u32) -> Context {
    let dw = analysis.width as usize;
    let dh = analysis.height as usize;
    let n = dw * dh;

    let mut l = vec![0.0f32; n];
    let mut sat = vec![0.0f32; n];
    let mut ca = vec![0.0f32; n];
    let mut cb = vec![0.0f32; n];

    let mut sum_l = 0.0f64;
    let mut border_l = 0.0f64;
    let mut border_a = 0.0f64;
    let mut border_b = 0.0f64;
    let mut border_n = 0usize;

    for y in 0..dh {
        let y_border = y < 3 || y >= dh.saturating_sub(3);
        let row_off = y * dw;
        let pix_row = &analysis.data[row_off * 4..(row_off + dw) * 4];
        let l_row = &mut l[row_off..row_off + dw];
        let sat_row = &mut sat[row_off..row_off + dw];
        let ca_row = &mut ca[row_off..row_off + dw];
        let cb_row = &mut cb[row_off..row_off + dw];

        for (x, px) in pix_row.as_chunks::<4>().0.iter().enumerate() {
            let r = px[0] as f32;
            let g = px[1] as f32;
            let b = px[2] as f32;
            let mx = r.max(g).max(b);
            let mn = r.min(g).min(b);

            let lum = r * 0.299 + g * 0.587 + b * 0.114;
            let a = r - g;
            let c = b - g;

            l_row[x] = lum;
            sat_row[x] = if mx > 0.0 { (mx - mn) / mx } else { 0.0 };
            ca_row[x] = a;
            cb_row[x] = c;
            sum_l += lum as f64;

            if y_border || x < 3 || x >= dw.saturating_sub(3) {
                border_l += lum as f64;
                border_a += a as f64;
                border_b += c as f64;
                border_n += 1;
            }
        }
    }

    let b_count = border_n.max(1) as f64;
    border_l /= b_count;
    border_a /= b_count;
    border_b /= b_count;

    let mut edge = vec![0.0f32; n];
    let mut edge_sum = 0.0f64;
    for y in 1..dh - 1 {
        let prev = &l[(y - 1) * dw..y * dw];
        let curr = &l[y * dw..(y + 1) * dw];
        let next = &l[(y + 1) * dw..(y + 2) * dw];
        let edge_row = &mut edge[y * dw..(y + 1) * dw];
        for x in 1..dw - 1 {
            let val = (curr[x + 1] - curr[x - 1]).abs() + (next[x] - prev[x]).abs();
            edge_row[x] = val;
            edge_sum += val as f64;
        }
    }

    let mut s = vec![0.0f32; n];
    let mut blur_tmp = vec![0.0f32; n];
    let mut col_acc = vec![0.0f32; dw];
    blur_map_into(&l, &mut blur_tmp, &mut s, &mut col_acc, dw, dh, 1);
    blur_horiz(&s, &mut blur_tmp, dw, 1);
    blur_vert(&blur_tmp, &mut s, &mut col_acc, dw, dh, 1);
    drop(blur_tmp);
    drop(col_acc);

    let mut gx = vec![0.0f32; n];
    let mut gy = vec![0.0f32; n];
    let mut mag = vec![0.0f32; n];

    for y in 1..dh - 1 {
        let top = &s[(y - 1) * dw..y * dw];
        let mid = &s[y * dw..(y + 1) * dw];
        let bot = &s[(y + 1) * dw..(y + 2) * dw];
        let gx_row = &mut gx[y * dw..(y + 1) * dw];
        let gy_row = &mut gy[y * dw..(y + 1) * dw];
        let mag_row = &mut mag[y * dw..(y + 1) * dw];

        for x in 1..dw - 1 {
            let gxx = top[x + 1] + 2.0 * mid[x + 1] + bot[x + 1] - top[x - 1] - 2.0 * mid[x - 1] - bot[x - 1];
            let gyy = bot[x - 1] + 2.0 * bot[x] + bot[x + 1] - top[x - 1] - 2.0 * top[x] - top[x + 1];
            gx_row[x] = gxx;
            gy_row[x] = gyy;
            mag_row[x] = (gxx as f64).hypot(gyy as f64) as f32;
        }
    }

    Context {
        dw,
        dh,
        n,
        kk: dw as f64 / orig_w.max(1) as f64,
        l,
        sat,
        ca,
        cb,
        edge,
        s,
        gx,
        gy,
        mag,
        mean_l: sum_l / n as f64,
        border_l,
        border_a,
        border_b,
        edge_thr: 18.0f64.max(edge_sum / n as f64 * 2.35),
        dir_cos: (25.0f64 * PI / 180.0).cos(),
    }
}

#[derive(Clone, Copy)]
struct HoughLine {
    t: usize,
    c: f64,
    s: f64,
    rho: f64,
    score: f64,
}

#[derive(Clone, Copy)]
struct LinePair {
    a: HoughLine,
    b: HoughLine,
    score: f64,
}

#[inline]
fn row_max_peak(row: &[f32]) -> (f32, usize) {
    let mut best = 0.0f32;
    let mut best_r = 0usize;
    for (r, &val) in row.iter().enumerate() {
        if val > best {
            best = val;
            best_r = r;
        }
    }
    (best, best_r)
}

fn hough_lines(ctx: &Context) -> Vec<HoughLine> {
    let dw = ctx.dw;
    let dh = ctx.dh;

    let d_diag = (dw as f64).hypot(dh as f64).ceil() as usize;
    let rw = 2 * d_diag + 1;
    let mut acc = vec![0.0f32; HOUGH_DEG * rw];

    let mut cos_t = [0.0f64; HOUGH_DEG];
    let mut sin_t = [0.0f64; HOUGH_DEG];
    for (t, (c, s)) in cos_t.iter_mut().zip(sin_t.iter_mut()).enumerate() {
        let rad = t as f64 * PI / HOUGH_DEG as f64;
        *c = rad.cos();
        *s = rad.sin();
    }

    let edge_min_f32 = EDGE_MIN as f32;
    for y in 1..dh - 1 {
        let yf = y as f64;
        let row_off = y * dw;
        let mag_row = &ctx.mag[row_off..row_off + dw];
        let gx_row = &ctx.gx[row_off..row_off + dw];
        let gy_row = &ctx.gy[row_off..row_off + dw];

        for x in 1..dw - 1 {
            let m = mag_row[x];
            if m < edge_min_f32 {
                continue;
            }
            let xf = x as f64;
            let wgt = (2.0f64).min(m as f64 / EDGE_MIN) as f32;
            let phi = ((gy_row[x] as f64).atan2(gx_row[x] as f64) * 180.0 / PI).round() as i32;

            for dt in -HOUGH_TOL..=HOUGH_TOL {
                let t = (phi + dt).rem_euclid(HOUGH_DEG as i32) as usize;
                let rho_val = (xf * cos_t[t] + yf * sin_t[t]).round() as isize;
                acc[t * rw + (rho_val + d_diag as isize) as usize] += wgt;
            }
        }
    }

    let mut row_peaks = [(0.0f32, 0usize); HOUGH_DEG];
    for (peak, row) in row_peaks.iter_mut().zip(acc.chunks_exact(rw)) {
        *peak = row_max_peak(row);
    }

    let mut lines = Vec::with_capacity(HOUGH_PEAKS);
    let min_score = HOUGH_MIN_FRAC * (dw.min(dh) as f64);

    for _ in 0..HOUGH_PEAKS {
        let mut best = 0.0f32;
        let mut best_t = None;
        for (t, &(val, _)) in row_peaks.iter().enumerate() {
            if val > best {
                best = val;
                best_t = Some(t);
            }
        }

        let Some(t) = best_t else {
            break;
        };
        if (best as f64) < min_score {
            break;
        }
        let r = row_peaks[t].1;

        lines.push(HoughLine { t, c: cos_t[t], s: sin_t[t], rho: r as f64 - d_diag as f64, score: best as f64 });

        let t_start = t.saturating_sub(5);
        let t_end = (t + 5).min(HOUGH_DEG - 1);
        let r_start = r.saturating_sub(8);
        let r_end = (r + 8).min(rw - 1);
        for (tt, peak) in row_peaks[t_start..=t_end].iter_mut().enumerate() {
            let row = &mut acc[(t_start + tt) * rw..(t_start + tt + 1) * rw];
            row[r_start..=r_end].fill(0.0);
            if peak.0 > 0.0 && (r_start..=r_end).contains(&peak.1) {
                *peak = row_max_peak(row);
            }
        }
    }

    lines
}

#[inline]
fn line_angle_deg(a: &HoughLine, b: &HoughLine) -> f64 {
    let d = a.t.abs_diff(b.t) % HOUGH_DEG;
    d.min(HOUGH_DEG - d) as f64
}

#[inline]
fn line_separation(a: &HoughLine, b: &HoughLine) -> f64 {
    if a.t.abs_diff(b.t) <= HOUGH_HALF { (a.rho - b.rho).abs() } else { (a.rho + b.rho).abs() }
}

#[inline]
fn hough_intersect(a: &HoughLine, b: &HoughLine) -> Option<Point> {
    let det = a.c * b.s - a.s * b.c;
    if det.abs() < 1e-6 {
        return None;
    }
    Some(Point((a.rho * b.s - a.s * b.rho) / det, (a.c * b.rho - a.rho * b.c) / det))
}

fn line_pairs(lines: &[HoughLine], dw: usize, dh: usize) -> Vec<LinePair> {
    let min_sep = 0.08 * (dw.min(dh) as f64);
    let mut pairs = Vec::new();

    for (i, &a) in lines.iter().enumerate() {
        for &b in &lines[i + 1..] {
            if line_angle_deg(&a, &b) <= PAR_DEG && line_separation(&a, &b) >= min_sep {
                pairs.push(LinePair { a, b, score: a.score + b.score });
            }
        }
    }

    pairs.sort_by(|p, q| q.score.partial_cmp(&p.score).unwrap_or(Ordering::Equal));
    pairs.truncate(PAIR_KEEP);
    pairs
}

fn line_quads(ctx: &Context, lines: &[HoughLine]) -> Vec<Quad> {
    let dw = ctx.dw;
    let dh = ctx.dh;
    let pairs = line_pairs(lines, dw, dh);
    let tol = 0.03 * (dw as f64).hypot(dh as f64);
    let max_x = (dw - 1) as f64;
    let max_y = (dh - 1) as f64;

    let mut out = Vec::new();
    for (i, p) in pairs.iter().enumerate() {
        for q in &pairs[i + 1..] {
            if line_angle_deg(&p.a, &q.a) < ADJ_DEG
                || line_angle_deg(&p.a, &q.b) < ADJ_DEG
                || line_angle_deg(&p.b, &q.a) < ADJ_DEG
                || line_angle_deg(&p.b, &q.b) < ADJ_DEG
            {
                continue;
            }

            let (Some(c0), Some(c1), Some(c2), Some(c3)) = (
                hough_intersect(&p.a, &q.a),
                hough_intersect(&p.b, &q.a),
                hough_intersect(&p.b, &q.b),
                hough_intersect(&p.a, &q.b),
            ) else {
                continue;
            };

            let pts = [c0, c1, c2, c3];
            if pts.iter().any(|pt| pt.0 < -tol || pt.1 < -tol || pt.0 > max_x + tol || pt.1 > max_y + tol) {
                continue;
            }

            let quad = Quad(pts.map(|pt| Point(pt.0.clamp(0.0, max_x), pt.1.clamp(0.0, max_y))));
            if is_convex(&quad) {
                out.push(quad);
            }
        }
    }

    out
}

fn quad_from_boundary(boundary: Vec<Point>) -> Option<Quad> {
    let hull = convex_hull(boundary);
    if hull.len() < 4 {
        return None;
    }

    let (mut tl, mut tr, mut br, mut bl) = (hull[0], hull[0], hull[0], hull[0]);
    for &p in &hull {
        if p.0 + p.1 < tl.0 + tl.1 {
            tl = p;
        }
        if p.0 + p.1 > br.0 + br.1 {
            br = p;
        }
        if p.0 - p.1 > tr.0 - tr.1 {
            tr = p;
        }
        if p.0 - p.1 < bl.0 - bl.1 {
            bl = p;
        }
    }

    let mut quad = Quad([tl, tr, br, bl]);
    for _ in 0..10 {
        let mut improved = false;
        for ci in 0..4 {
            let mut best_a = quad_area(&quad);
            let mut best_p = quad.0[ci];
            for &p in &hull {
                let mut q2 = quad;
                q2.0[ci] = p;
                let a2 = quad_area(&q2);
                if a2 > best_a + 0.5 && is_convex(&q2) {
                    best_a = a2;
                    best_p = p;
                }
            }
            if best_p != quad.0[ci] {
                quad.0[ci] = best_p;
                improved = true;
            }
        }
        if !improved {
            break;
        }
    }

    Some(order_quad(quad.0))
}

fn mask_quads(ctx: &Context) -> Vec<Quad> {
    let dw = ctx.dw;
    let dh = ctx.dh;
    let n = ctx.n;

    let blur_r = 5.max((dw as f64 / 70.0).round() as usize);
    let mut blur = vec![0.0f32; n];
    {
        let mut blur_tmp = vec![0.0f32; n];
        let mut col_acc = vec![0.0f32; dw];
        blur_map_into(&ctx.l, &mut blur_tmp, &mut blur, &mut col_acc, dw, dh, blur_r);
    }

    let mut light_mask = vec![0u8; n];
    let mut color_mask = vec![0u8; n];
    let mut tmp = vec![0u8; n];
    let thr_paper = 58.0f64.max(ctx.mean_l * 0.55);

    for i in 0..n {
        let li = ctx.l[i] as f64;
        let sati = ctx.sat[i] as f64;
        let color_delta =
            ((li - ctx.border_l) * 0.75).hypot(ctx.ca[i] as f64 - ctx.border_a).hypot(ctx.cb[i] as f64 - ctx.border_b);

        light_mask[i] = u8::from(li >= thr_paper && sati < 0.48 && li >= blur[i] as f64 * 0.78);
        color_mask[i] = u8::from(li > 32.0 && color_delta > 13.0 && (sati < 0.72 || li > ctx.border_l + 12.0));
        tmp[i] = u8::from(ctx.edge[i] as f64 >= ctx.edge_thr);
    }
    drop(blur);

    let mut mid = vec![0u8; n];
    let mut barrier = vec![0u8; n];
    morph_pass_into(&tmp, &mut mid, &mut barrier, dw, dh, 1);

    let mut outside = vec![0u8; n];
    let mut stack = Vec::with_capacity(dw * 2 + dh * 2);

    #[inline]
    fn seed(outside: &mut [u8], barrier: &[u8], stack: &mut Vec<usize>, i: usize) {
        if outside[i] == 0 && barrier[i] == 0 {
            outside[i] = 1;
            stack.push(i);
        }
    }

    for x in 0..dw {
        seed(&mut outside, &barrier, &mut stack, x);
        seed(&mut outside, &barrier, &mut stack, (dh - 1) * dw + x);
    }
    for y in 1..dh - 1 {
        seed(&mut outside, &barrier, &mut stack, y * dw);
        seed(&mut outside, &barrier, &mut stack, y * dw + dw - 1);
    }

    while let Some(p) = stack.pop() {
        let y = p / dw;
        let x = p - y * dw;
        if x > 0 {
            seed(&mut outside, &barrier, &mut stack, p - 1);
        }
        if x < dw - 1 {
            seed(&mut outside, &barrier, &mut stack, p + 1);
        }
        if y > 0 {
            seed(&mut outside, &barrier, &mut stack, p - dw);
        }
        if y < dh - 1 {
            seed(&mut outside, &barrier, &mut stack, p + dw);
        }
    }

    for (o, &b) in outside.iter_mut().zip(&barrier) {
        *o = u8::from(*o == 0 && b == 0);
    }
    let enclosed_mask = outside;

    let combined_mask: Vec<u8> = light_mask
        .iter()
        .zip(&color_mask)
        .zip(&enclosed_mask)
        .map(|((&lm, &cm), &em)| u8::from(lm + cm + em >= 2))
        .collect();

    let mut masks = [light_mask, color_mask, enclosed_mask, combined_mask];
    for mask in &mut masks {
        clean_mask_in_place(mask, &mut mid, &mut tmp, dw, dh);
    }
    drop(mid);
    drop(tmp);

    barrier.fill(0);
    let mut seen = barrier;
    let nf = n as f64;
    let half_w = dw as f64 / 2.0;
    let half_h = dh as f64 / 2.0;
    let diag = (dw as f64).hypot(dh as f64);
    let mut cands = Vec::new();

    for (mi, mask) in masks.iter().enumerate() {
        let mark = (mi + 1) as u8;
        let bonus = if mi >= 2 { 1.08 } else { 1.0 };

        for s0 in 0..n {
            if mask[s0] == 0 || seen[s0] == mark {
                continue;
            }

            let mut area = 0usize;
            let mut touches = 0usize;
            let mut edge_sum = 0.0f64;
            let mut min_x = dw;
            let mut max_x = 0;
            let mut min_y = dh;
            let mut max_y = 0;
            let mut boundary = Vec::new();

            stack.push(s0);
            seen[s0] = mark;

            while let Some(p) = stack.pop() {
                let py = p / dw;
                let pxx = p - py * dw;
                area += 1;

                min_x = min_x.min(pxx);
                max_x = max_x.max(pxx);
                min_y = min_y.min(py);
                max_y = max_y.max(py);

                let mut bnd = pxx == 0 || py == 0 || pxx >= dw - 1 || py >= dh - 1;
                if bnd {
                    touches += 1;
                }

                let mut visit = |j: usize, bnd: &mut bool| {
                    if mask[j] != 0 {
                        if seen[j] != mark {
                            seen[j] = mark;
                            stack.push(j);
                        }
                    } else {
                        *bnd = true;
                    }
                };

                if pxx > 0 {
                    visit(p - 1, &mut bnd);
                }
                if pxx < dw - 1 {
                    visit(p + 1, &mut bnd);
                }
                if py > 0 {
                    visit(p - dw, &mut bnd);
                }
                if py < dh - 1 {
                    visit(p + dw, &mut bnd);
                }

                if bnd {
                    boundary.push(Point(pxx as f64, py as f64));
                    edge_sum += ctx.edge[p] as f64;
                }
            }

            let area_f = area as f64;
            if area_f < nf * 0.075 || area_f > nf * 0.965 || boundary.len() < 20 {
                continue;
            }

            let bw = (max_x - min_x).max(1) as f64;
            let bh = (max_y - min_y).max(1) as f64;
            let aspect = bw / bh;
            if !(0.24..=4.2).contains(&aspect) {
                continue;
            }

            let fill = (area_f / (bw * bh)).min(1.0);
            let cx2 = (min_x + max_x) as f64 / 2.0;
            let cy2 = (min_y + max_y) as f64 / 2.0;
            let center_penalty = (cx2 - half_w).hypot(cy2 - half_h) / diag;
            let bnd_len = boundary.len() as f64;
            let edge_bonus = (1.8f64).min(edge_sum / (bnd_len * ctx.edge_thr).max(1.0));
            let touch_penalty = 1.0 - (0.72f64).min(touches as f64 / bnd_len.max(1.0) * 2.5);

            let sc = area_f * (0.45 + fill) * (0.8 + edge_bonus) * touch_penalty * (1.0 - center_penalty * 0.35) * bonus;
            cands.push((sc, boundary));
        }
    }

    cands.sort_by(|p, q| q.0.partial_cmp(&p.0).unwrap_or(Ordering::Equal));
    cands.truncate(EDGE_CANDIDATES);
    cands.into_iter().filter_map(|(_, bnd)| quad_from_boundary(bnd)).collect()
}

#[inline]
fn side_hit(ctx: &Context, px: f64, py: f64, nx: f64, ny: f64) -> bool {
    let dw = ctx.dw;
    let x_max = (dw - 1) as isize;
    let y_max = (ctx.dh - 1) as isize;
    let edge_min_f32 = EDGE_MIN as f32;

    for s in -SIDE_TOL..=SIDE_TOL {
        let x = (px + nx * s as f64).round() as isize;
        let y = (py + ny * s as f64).round() as isize;
        if x < 1 || y < 1 || x >= x_max || y >= y_max {
            continue;
        }
        let i = y as usize * dw + x as usize;
        let m = ctx.mag[i];
        if m >= edge_min_f32 {
            let dot = (ctx.gx[i] as f64 * nx + ctx.gy[i] as f64 * ny).abs();
            if dot >= m as f64 * ctx.dir_cos {
                return true;
            }
        }
    }
    false
}

struct QuadScore {
    sc: f64,
    sup: f64,
}

fn score_quad(q: &Quad, ctx: &Context) -> Option<QuadScore> {
    let dw = ctx.dw;
    let dh = ctx.dh;
    let min_side = 0.08 * (dw.min(dh) as f64);

    let mut edges = [(0.0f64, 0.0f64, 0.0f64); 4];
    for (e, slot) in edges.iter_mut().enumerate() {
        let a = q.0[e];
        let b = q.0[(e + 1) % 4];
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        let len = dx.hypot(dy);
        if len < min_side {
            return None;
        }
        *slot = (dx, dy, len);
    }

    for i in 0..4 {
        let (dx_prev, dy_prev, lu) = edges[(i + 3) % 4];
        let (vx, vy, lv) = edges[i];
        let cos_a = ((-dx_prev) * vx + (-dy_prev) * vy) / (lu * lv);
        if cos_a > FRAC_1_SQRT_2 || cos_a < -FRAC_1_SQRT_2 {
            return None;
        }
    }

    let cen = quad_center(q);
    let mut sup_min = 1.0f64;
    let mut sup_sum = 0.0f64;
    let mut con_sum = 0.0f64;
    let mut bright = 0usize;

    for (e, &(dx, dy, len)) in edges.iter().enumerate() {
        let a = q.0[e];
        let b = q.0[(e + 1) % 4];
        let (nx, ny) = inward_normal(a, b, dx, dy, len, cen);
        let nx_off = nx * SIDE_CONTRAST_OFF;
        let ny_off = ny * SIDE_CONTRAST_OFF;

        let mut hits = 0usize;
        let mut diff = 0.0f64;
        for k in 0..SIDE_SAMPLES {
            let t = (k as f64 + 0.5) / SIDE_SAMPLES as f64;
            let px = a.0 + dx * t;
            let py = a.1 + dy * t;
            if side_hit(ctx, px, py, nx, ny) {
                hits += 1;
            }
            diff += sample_gray(&ctx.s, dw, dh, px + nx_off, py + ny_off)
                - sample_gray(&ctx.s, dw, dh, px - nx_off, py - ny_off);
        }

        let sup = hits as f64 / SIDE_SAMPLES as f64;
        let dm = diff / SIDE_SAMPLES as f64;
        sup_min = sup_min.min(sup);
        sup_sum += sup;
        con_sum += dm.abs();
        if dm > 0.0 {
            bright += 1;
        }
    }

    let sup = (sup_min + sup_sum / 4.0) / 2.0;
    let cf = (1.0f64).min(con_sum / 4.0 / 30.0);
    let frac = quad_area(q) / (dw as f64 * dh as f64);
    let area_f = frac.sqrt() * (if frac > 0.92 { 0.5 } else { 1.0 });
    let sc = sup * sup * (0.4 + 0.6 * cf) * (0.85 + 0.15 * bright as f64 / 4.0) * area_f;

    Some(QuadScore { sc, sup })
}

fn finish_quad(quad: Quad, ctx: &Context, w: u32, h: u32, refine: Option<&GrayImage>) -> Option<Quad> {
    let mut q = order_quad(quad.0);
    for p in &mut q.0 {
        p.0 /= ctx.kk;
        p.1 /= ctx.kk;
    }

    if let Some(ref_img) = refine {
        let sx = ref_img.width as f64 / w.max(1) as f64;
        let sy = ref_img.height as f64 / h.max(1) as f64;

        let scaled = Quad(q.0.map(|p| Point(p.0 * sx, p.1 * sy)));
        let res = refine_quad_pixels(ref_img, &scaled);
        q = Quad(res.0.map(|p| Point(p.0 / sx, p.1 / sy)));
    }

    let cen = quad_center(&q);
    let max_x = w.saturating_sub(1) as f64;
    let max_y = h.saturating_sub(1) as f64;

    for p in &mut q.0 {
        p.0 = (cen.0 + (p.0 - cen.0) * 0.99).clamp(0.0, max_x);
        p.1 = (cen.1 + (p.1 - cen.1) * 0.99).clamp(0.0, max_y);
    }

    let area_q = quad_area(&q);
    let total_area = w as f64 * h as f64;
    if area_q < total_area * 0.1 || area_q > total_area * 0.985 || !is_convex(&q) {
        return None;
    }

    let min_dim = (w.min(h) as f64) * 0.12;
    for i in 0..4 {
        if dist2d(q.0[i], q.0[(i + 1) % 4]) < min_dim {
            return None;
        }
    }

    Some(q)
}

/// Dokumenterkennung: Sucht automatisch das Blatt Papier im Analysebild.
/// Liefert das gefundene Viereck in Originalkoordinaten. Bei unsicherer Erkennung
/// wird zuverlässig das Vollbild zurückgegeben.
pub fn detect_quad_pixels(analysis: &RgbaImage, orig_w: u32, orig_h: u32, refine: Option<&GrayImage>) -> Quad {
    let full = full_quad_pixels(orig_w, orig_h);
    if orig_w == 0 || orig_h == 0 {
        return full;
    }

    let ctx = build_context(analysis, orig_w);
    let mut best: Option<(Quad, QuadScore)> = None;

    for quad in line_quads(&ctx, &hough_lines(&ctx)).into_iter().chain(mask_quads(&ctx)) {
        let Some(s) = score_quad(&quad, &ctx) else {
            continue;
        };
        if best.as_ref().is_none_or(|(_, prev)| s.sc > prev.sc) {
            best = Some((quad, s));
        }
    }

    let Some((best_quad, best_score)) = best else {
        return full;
    };
    if best_score.sup < SIDE_SUP_MIN {
        return full;
    }

    finish_quad(best_quad, &ctx, orig_w, orig_h, refine).unwrap_or(full)
}

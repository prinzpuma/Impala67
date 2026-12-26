use std::fmt::Write as _;

use crate::doc::PAGE_W;

use super::layout::{
    ClozeToken, MATCH_LEFT_W, match_left, matrix_col_count, matrix_header, measure_cloze_lines,
    measure_wordbank_rows,
};
use super::math::format_math_cow;
use super::text::{TextStyle, est_width, render_plain_text, render_rich_text, wrap_lines};
use super::types::{
    BODY_FONT, BODY_LH, BORDER_COLOR, Block, CONTENT_W, ColItem, FONT_MONO, FONT_SANS, INDENT_W,
    INDENT_X, INK_DARK, INK_MUTED, MARGIN_X, Palette, SOFT_BG, WritePaper,
};

pub(super) fn render_task_header(svg: &mut String, y: f64, nr: usize, title: &str, points: u32, pal: Palette) {
    let _ =
        write!(svg, r##"<rect x="{MARGIN_X:.1}" y="{y:.1}" width="24" height="24" rx="5" fill="{}"/>"##, pal.primary);
    let _ = write!(
        svg,
        r##"<text x="{:.1}" y="{:.1}" text-anchor="middle" font-family="{FONT_SANS}" font-size="13.5" font-weight="700" fill="#ffffff">{nr}</text>"##,
        MARGIN_X + 12.0,
        y + 17.0
    );
    render_rich_text(svg, INDENT_X, y + 17.5, TextStyle::sans(18.0, INK_DARK, 700), &format_math_cow(title));
    if points > 0 {
        let _ = write!(
            svg,
            r##"<text x="{:.1}" y="{:.1}" text-anchor="end" font-family="{FONT_SANS}" font-size="13.5" font-weight="600" fill="{INK_MUTED}">{points} Pkt</text>"##,
            PAGE_W - MARGIN_X,
            y + 17.0
        );
    }
}

pub(super) fn render_block_svg(svg: &mut String, y: f64, bh: f64, b: &Block, pal: Palette, uid_prefix: &str) {
    match b {
        Block::Merksatz { label, text } => {
            let _ = write!(
                svg,
                r##"<rect x="{MARGIN_X:.1}" y="{y:.1}" width="{CONTENT_W:.1}" height="{bh:.1}" rx="8" fill="{SOFT_BG}"/>"##
            );
            let _ = write!(
                svg,
                r##"<rect x="{MARGIN_X:.1}" y="{y:.1}" width="5" height="{bh:.1}" rx="2.5" fill="{}"/>"##,
                pal.primary
            );
            render_rich_text(
                svg,
                MARGIN_X + 22.0,
                y + 24.0,
                TextStyle::sans(12.0, pal.primary, 700),
                &label.to_uppercase(),
            );
            let mut ty = y + 48.0;
            for line in wrap_lines(text, CONTENT_W - 44.0, 15.5, false) {
                render_rich_text(svg, MARGIN_X + 22.0, ty, TextStyle::sans(15.5, INK_DARK, 400), &line);
                ty += 22.0;
            }
        }
        Block::Rechenbox { nr, title, prompt, points, paper, height, hint, .. } => {
            render_task_header(svg, y, *nr, title, *points, pal);
            let mut cy = y + 46.0;
            for line in wrap_lines(prompt, INDENT_W, BODY_FONT, false) {
                render_rich_text(svg, INDENT_X, cy, TextStyle::sans(BODY_FONT, INK_DARK, 400), &line);
                cy += BODY_LH;
            }
            let box_y = cy - 10.0;
            let box_h = height.px();
            let _ = write!(
                svg,
                r##"<rect x="{INDENT_X:.1}" y="{box_y:.1}" width="{INDENT_W:.1}" height="{box_h:.1}" rx="8" fill=""##
            );
            match paper {
                WritePaper::Grid => {
                    let _ = write!(svg, "url(#{uid_prefix}-grid)");
                }
                WritePaper::Lined => {
                    let _ = write!(svg, "url(#{uid_prefix}-lined)");
                }
                WritePaper::Dots => {
                    let _ = write!(svg, "url(#{uid_prefix}-dots)");
                }
                WritePaper::Blank => svg.push_str("#ffffff"),
            }
            let _ = write!(svg, r##"" stroke="{BORDER_COLOR}" stroke-width="1.2"/>"##);
            if let Some(h) = hint {
                let mut hy = box_y + box_h + 20.0;
                for line in wrap_lines(&format!("Hinweis: {h}"), INDENT_W, 13.5, false) {
                    render_rich_text(svg, INDENT_X, hy, TextStyle::italic(13.5, INK_MUTED), &line);
                    hy += 19.0;
                }
            }
        }
        Block::Lueckentext { nr, title, parts, wordbank, points, .. } => {
            render_task_header(svg, y, *nr, title, *points, pal);
            let mut cy = y + 36.0;
            if !wordbank.is_empty() {
                render_rich_text(svg, INDENT_X, cy + 16.0, TextStyle::sans(13.0, INK_MUTED, 600), "Wortbank:");
                for row in measure_wordbank_rows(wordbank, INDENT_W - 84.0) {
                    let mut wx = INDENT_X + 76.0;
                    for word in row {
                        let pw = est_width(&word, 13.5, false) + 20.0;
                        let _ = write!(
                            svg,
                            r##"<rect x="{wx:.1}" y="{cy:.1}" width="{pw:.1}" height="24" rx="5" fill="{SOFT_BG}" stroke="{BORDER_COLOR}" stroke-width="1"/>"##
                        );
                        render_rich_text(svg, wx + 10.0, cy + 16.5, TextStyle::sans(13.5, INK_DARK, 500), &word);
                        wx += pw + 8.0;
                    }
                    cy += 30.0;
                }
                cy += 8.0;
            }
            let lines = measure_cloze_lines(parts, INDENT_W - 36.0);
            let box_h = 20.0 + (lines.len() as f64) * 34.0 + 12.0;
            let _ = write!(
                svg,
                r##"<rect x="{INDENT_X:.1}" y="{cy:.1}" width="{INDENT_W:.1}" height="{box_h:.1}" rx="8" fill="#ffffff" stroke="{BORDER_COLOR}" stroke-width="1.2"/>"##
            );
            let mut ly = cy + 32.0;
            for line in lines {
                let mut lx = INDENT_X + 18.0;
                for tok in line {
                    match tok {
                        ClozeToken::Word(w) => {
                            render_rich_text(svg, lx, ly, TextStyle::sans(16.0, INK_DARK, 400), &w);
                            lx += est_width(&w, 16.0, false) + 5.5;
                        }
                        ClozeToken::Blank(bnr) => {
                            let _ = write!(
                                svg,
                                r##"<text x="{:.1}" y="{:.1}" font-family="{FONT_SANS}" font-size="11" font-weight="700" fill="{INK_MUTED}">({bnr})</text><line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="{INK_DARK}" stroke-width="1.4"/>"##,
                                lx + 2.0,
                                ly - 2.0,
                                lx + 20.0,
                                ly + 2.0,
                                lx + 98.0,
                                ly + 2.0
                            );
                            lx += 104.0;
                        }
                    }
                }
                ly += 34.0;
            }
        }
        Block::Zuordnung { nr, title, pairs, shuffled_right, points, .. } => {
            render_task_header(svg, y, *nr, title, *points, pal);
            let col_gap = 22.0;
            let left_w = MATCH_LEFT_W;
            let right_x = INDENT_X + left_w + col_gap;
            let right_w = INDENT_W - left_w - col_gap;

            let mut ly = y + 36.0;
            for p in pairs {
                let (lines, lh) = match_left(&p.left);
                let _ = write!(
                    svg,
                    r##"<rect x="{INDENT_X:.1}" y="{ly:.1}" width="{left_w:.1}" height="{lh}" rx="6" fill="{SOFT_BG}" stroke="{BORDER_COLOR}" stroke-width="1"/>"##
                );
                for (li, line) in lines.iter().enumerate() {
                    let line_y = ly + 23.0 + (li as f64) * 19.0;
                    render_rich_text(svg, INDENT_X + 12.0, line_y, TextStyle::sans(14.5, INK_DARK, 600), line);
                }
                let bx = INDENT_X + left_w - 38.0;
                let _ = write!(
                    svg,
                    r##"<rect x="{bx:.1}" y="{:.1}" width="28" height="24" rx="4" fill="#ffffff" stroke="{BORDER_COLOR}" stroke-width="1.2"/>"##,
                    ly + (lh - 24.0) / 2.0
                );
                ly += lh + 8.0;
            }

            let mut ry = y + 36.0;
            for (letter, text) in shuffled_right {
                let wrapped = wrap_lines(text, right_w - 44.0, 14.0, false);
                let rh = 16.0 + (wrapped.len() as f64) * 19.0;
                let _ = write!(
                    svg,
                    r##"<rect x="{right_x:.1}" y="{ry:.1}" width="{right_w:.1}" height="{rh:.1}" rx="6" fill="#ffffff" stroke="{BORDER_COLOR}" stroke-width="1"/><text x="{:.1}" y="{:.1}" font-family="{FONT_SANS}" font-size="13.5" font-weight="700" fill="{}">{letter}</text>"##,
                    right_x + 12.0,
                    ry + 22.0,
                    pal.primary
                );
                let mut ty = ry + 22.0;
                for wl in wrapped {
                    render_rich_text(svg, right_x + 32.0, ty, TextStyle::sans(14.0, INK_DARK, 400), &wl);
                    ty += 19.0;
                }
                ry += rh + 8.0;
            }
        }
        Block::Fehlersuche { nr, title, intro, lines, points } => {
            render_task_header(svg, y, *nr, title, *points, pal);
            let mut cy = y + 40.0;
            if let Some(intro_text) = intro {
                for line in wrap_lines(intro_text, INDENT_W, 15.5, false) {
                    render_rich_text(svg, INDENT_X, cy + 4.0, TextStyle::sans(15.5, INK_DARK, 400), &line);
                    cy += 22.0;
                }
                cy += 6.0;
            }
            let box_h = (lines.len() as f64) * 27.0;
            let _ = write!(
                svg,
                r##"<rect x="{INDENT_X:.1}" y="{cy:.1}" width="{INDENT_W:.1}" height="{box_h:.1}" rx="8" fill="#ffffff" stroke="{BORDER_COLOR}" stroke-width="1.2"/>"##
            );
            for (i, l) in lines.iter().enumerate() {
                let row_y = cy + (i as f64) * 27.0;
                if i > 0 {
                    let _ = write!(
                        svg,
                        r##"<line x1="{INDENT_X:.1}" y1="{row_y:.1}" x2="{:.1}" y2="{row_y:.1}" stroke="#e4e4e7" stroke-width="1"/>"##,
                        INDENT_X + INDENT_W
                    );
                }
                let _ = write!(
                    svg,
                    r##"<text x="{:.1}" y="{:.1}" text-anchor="end" font-family="{FONT_MONO}" font-size="13" fill="{INK_MUTED}">{}</text><line x1="{:.1}" y1="{row_y:.1}" x2="{:.1}" y2="{:.1}" stroke="#e4e4e7" stroke-width="1"/>"##,
                    INDENT_X + 34.0,
                    row_y + 18.5,
                    i + 1,
                    INDENT_X + 44.0,
                    INDENT_X + 44.0,
                    row_y + 27.0
                );
                if l.has_math() {
                    render_rich_text(
                        svg,
                        INDENT_X + 56.0,
                        row_y + 18.5,
                        TextStyle::sans(14.5, INK_DARK, 400),
                        &format_math_cow(&l.code),
                    );
                } else {
                    render_plain_text(svg, INDENT_X + 56.0, row_y + 18.5, TextStyle::mono(13.5, INK_DARK), &l.code);
                }
                let _ = write!(
                    svg,
                    r##"<circle cx="{:.1}" cy="{:.1}" r="5.5" fill="none" stroke="#a1a1aa" stroke-width="1.2"/>"##,
                    INDENT_X + INDENT_W - 18.0,
                    row_y + 13.5
                );
            }
        }
        Block::Matrix { nr, title, headers, rows, points } => {
            render_task_header(svg, y, *nr, title, *points, pal);
            let ty = y + 36.0;
            let col_count = matrix_col_count(headers, rows);
            let col_w = INDENT_W / (col_count as f64);
            let (header_lines, header_h) = matrix_header(headers, col_count);
            let total_h = bh - 40.0;
            let _ = write!(
                svg,
                r##"<rect x="{INDENT_X:.1}" y="{ty:.1}" width="{INDENT_W:.1}" height="{header_h}" rx="6" fill="{SOFT_BG}"/><rect x="{INDENT_X:.1}" y="{ty:.1}" width="{INDENT_W:.1}" height="{total_h:.1}" rx="8" fill="none" stroke="{BORDER_COLOR}" stroke-width="1.2"/>"##
            );
            for (ci, lines) in header_lines.iter().enumerate() {
                let cx = INDENT_X + (ci as f64) * col_w;
                for (li, line) in lines.iter().enumerate() {
                    let line_y = ty + 24.0 + (li as f64) * 21.0;
                    render_rich_text(svg, cx + 12.0, line_y, TextStyle::sans(14.5, INK_DARK, 700), line);
                }
            }
            for ci in 1..col_count {
                let lx = INDENT_X + (ci as f64) * col_w;
                let _ = write!(
                    svg,
                    r##"<line x1="{lx:.1}" y1="{ty:.1}" x2="{lx:.1}" y2="{:.1}" stroke="{BORDER_COLOR}" stroke-width="1"/>"##,
                    ty + total_h
                );
            }
            let mut ry = ty + header_h;
            for r in rows {
                let _ = write!(
                    svg,
                    r##"<line x1="{INDENT_X:.1}" y1="{ry:.1}" x2="{:.1}" y2="{ry:.1}" stroke="{BORDER_COLOR}" stroke-width="1"/>"##,
                    INDENT_X + INDENT_W
                );
                let label_lines = wrap_lines(&r.label, col_w - 22.0, 14.5, false);
                let mut max_lines = label_lines.len();
                let cell_wrapped: Vec<Option<Vec<String>>> = r
                    .cells
                    .iter()
                    .map(|c| {
                        if c.given {
                            let w = wrap_lines(&c.value, col_w - 22.0, 14.5, false);
                            max_lines = max_lines.max(w.len());
                            Some(w)
                        } else {
                            None
                        }
                    })
                    .collect();
                let rh = (max_lines.max(1) as f64) * 21.0 + 22.0;
                for (li, line) in label_lines.into_iter().enumerate() {
                    render_rich_text(
                        svg,
                        INDENT_X + 12.0,
                        ry + 24.0 + (li as f64) * 21.0,
                        TextStyle::sans(14.5, INK_DARK, 600),
                        &line,
                    );
                }
                for (ci, maybe_lines) in cell_wrapped.into_iter().enumerate() {
                    let cx = INDENT_X + ((ci + 1) as f64) * col_w;
                    if let Some(wlines) = maybe_lines {
                        let _ = write!(
                            svg,
                            r##"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" fill="{SOFT_BG}" fill-opacity="0.7"/>"##,
                            cx + 1.0,
                            ry + 1.0,
                            col_w - 2.0,
                            rh - 2.0
                        );
                        for (li, line) in wlines.into_iter().enumerate() {
                            render_rich_text(
                                svg,
                                cx + 12.0,
                                ry + 24.0 + (li as f64) * 21.0,
                                TextStyle::sans(14.5, INK_DARK, 400),
                                &line,
                            );
                        }
                    } else {
                        let line_y = ry + rh - 14.0;
                        let _ = write!(
                            svg,
                            r##"<line x1="{:.1}" y1="{line_y:.1}" x2="{:.1}" y2="{line_y:.1}" stroke="#a1a1aa" stroke-width="1" stroke-dasharray="3 4"/>"##,
                            cx + 12.0,
                            cx + col_w - 12.0
                        );
                    }
                }
                ry += rh;
            }
        }
        Block::TwoCol { left_title, left, right_title, right } => {
            let col_w = (CONTENT_W - 20.0) / 2.0;
            let draw_col = |svg: &mut String, x: f64, title: &str, items: &[ColItem], bg: &str| {
                let _ = write!(
                    svg,
                    r##"<rect x="{x:.1}" y="{y:.1}" width="{col_w:.1}" height="{bh:.1}" rx="8" fill="{bg}" stroke="{BORDER_COLOR}" stroke-width="1.2"/>"##
                );
                render_rich_text(
                    svg,
                    x + 16.0,
                    y + 26.0,
                    TextStyle::sans(12.0, pal.primary, 700),
                    &title.to_uppercase(),
                );
                let mut iy = y + 48.0;
                for it in items {
                    if !it.name.is_empty() {
                        for line in wrap_lines(&it.name, col_w - 32.0, 15.0, false) {
                            render_rich_text(svg, x + 16.0, iy, TextStyle::sans(15.0, INK_DARK, 700), &line);
                            iy += 20.0;
                        }
                    }
                    if !it.body.is_empty() {
                        for line in wrap_lines(&it.body, col_w - 32.0, 13.5, false) {
                            render_rich_text(svg, x + 16.0, iy, TextStyle::sans(13.5, INK_MUTED, 400), &line);
                            iy += 19.0;
                        }
                    }
                    iy += 12.0;
                }
            };
            draw_col(svg, MARGIN_X, left_title, left, SOFT_BG);
            draw_col(svg, MARGIN_X + col_w + 20.0, right_title, right, "#ffffff");
        }
        Block::Kurzcheck { nr, title, items, points } => {
            render_task_header(svg, y, *nr, title, *points, pal);
            let cy = y + 36.0;
            let box_h = bh - 38.0;
            let _ = write!(
                svg,
                r##"<rect x="{INDENT_X:.1}" y="{cy:.1}" width="{INDENT_W:.1}" height="{box_h:.1}" rx="8" fill="#ffffff" stroke="{BORDER_COLOR}" stroke-width="1.2"/>"##
            );
            let text_w = INDENT_W - 140.0;
            let mut iy = cy;
            for (idx, it) in items.iter().enumerate() {
                if idx > 0 {
                    let _ = write!(
                        svg,
                        r##"<line x1="{INDENT_X:.1}" y1="{iy:.1}" x2="{:.1}" y2="{iy:.1}" stroke="#e4e4e7" stroke-width="1"/>"##,
                        INDENT_X + INDENT_W
                    );
                }
                let lines = wrap_lines(&it.q, text_w, 15.0, false);
                let row_h = (lines.len() as f64) * 21.0 + 20.0;
                for (li, line) in lines.into_iter().enumerate() {
                    render_rich_text(
                        svg,
                        INDENT_X + 16.0,
                        iy + 24.0 + (li as f64) * 21.0,
                        TextStyle::sans(15.0, INK_DARK, 400),
                        &line,
                    );
                }
                let rx = INDENT_X + INDENT_W - 108.0;
                let mid_y = iy + row_h / 2.0 - 7.0;
                let _ = write!(
                    svg,
                    r##"<rect x="{rx:.1}" y="{mid_y:.1}" width="15" height="15" rx="3" fill="none" stroke="#71717a" stroke-width="1.3"/><text x="{:.1}" y="{:.1}" font-family="{FONT_SANS}" font-size="13" font-weight="600" fill="{INK_MUTED}">W</text><rect x="{:.1}" y="{mid_y:.1}" width="15" height="15" rx="3" fill="none" stroke="#71717a" stroke-width="1.3"/><text x="{:.1}" y="{:.1}" font-family="{FONT_SANS}" font-size="13" font-weight="600" fill="{INK_MUTED}">F</text>"##,
                    rx + 21.0,
                    mid_y + 12.0,
                    rx + 50.0,
                    rx + 71.0,
                    mid_y + 12.0
                );
                iy += row_h;
            }
        }
    }
}

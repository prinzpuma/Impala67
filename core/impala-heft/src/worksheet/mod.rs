//! Arbeitsblatt-Vorlagen: validiert das Baustein-JSON, bricht auf DIN-A4-Seiten
//! (`1000 × 1414`) um und erzeugt je Seite ein eigenständiges SVG sowie den zugehörigen
//! Klartext (`ocr_text`) für Suche und KI.

mod blocks_svg;
mod layout;
mod math;
mod math_symbols;
mod ocr;
mod parse;
mod text;
mod types;

pub use self::math::format_math_text;
pub use self::parse::parse_worksheet;
pub use self::types::{
    Block, BoxHeight, CheckItem, ClozePart, CodeLine, ColItem, MatrixCell, MatrixRow, Pair,
    Palette, WorksheetOutput, WorksheetPage, WorksheetSpec, WritePaper,
};

use std::fmt::Write as _;

use serde_json::Value;

use crate::doc::{PAGE_H, PAGE_W};

use self::blocks_svg::render_block_svg;
use self::layout::measure_block;
use self::math::format_math_cow;
use self::ocr::{push_block_ocr, solution_entries};
use self::text::{TextStyle, est_width, render_plain_text, render_rich_text, wrap_lines};
use self::types::{
    BLOCK_GAP, BORDER_COLOR, CONTENT_W, FOOTER_Y, INK_DARK, INK_MUTED, MARGIN_X, MAX_Y, PAPER_BG,
    SOFT_BG,
};

fn svg_open(uid_prefix: &str) -> String {
    let mut svg = String::with_capacity(4096);
    let _ = write!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {PAGE_W:.0} {PAGE_H:.0}" width="{PAGE_W:.0}" height="{PAGE_H:.0}"><defs>
<pattern id="{uid_prefix}-grid" width="22" height="22" patternUnits="userSpaceOnUse"><rect width="22" height="22" fill="#ffffff"/><path d="M 22 0 L 0 0 0 22" fill="none" stroke="#cbd5e1" stroke-width="0.9"/></pattern>
<pattern id="{uid_prefix}-lined" width="100" height="30" patternUnits="userSpaceOnUse"><rect width="100" height="30" fill="#ffffff"/><line x1="0" y1="29" x2="100" y2="29" stroke="#cbd5e1" stroke-width="1"/></pattern>
<pattern id="{uid_prefix}-dots" width="20" height="20" patternUnits="userSpaceOnUse"><rect width="20" height="20" fill="#ffffff"/><circle cx="10" cy="10" r="1.2" fill="#94a3b8"/></pattern>
</defs>
<rect width="{PAGE_W:.0}" height="{PAGE_H:.0}" fill="{PAPER_BG}"/>"##
    );
    svg
}

fn render_first_header(svg: &mut String, spec: &WorksheetSpec) -> f64 {
    let pal = spec.palette;
    let subject_up = format_math_cow(&spec.subject).to_uppercase();
    render_rich_text(svg, MARGIN_X, 74.0, TextStyle::sans(12.5, pal.primary, 700), &subject_up);
    let badge_x = MARGIN_X + est_width(&subject_up, 12.5, false) + 18.0;
    let badge_w = est_width(&spec.badge, 12.0, false) + 20.0;
    let _ = write!(
        svg,
        r##"<rect x="{badge_x:.1}" y="57" width="{badge_w:.1}" height="22" rx="5" fill="{SOFT_BG}" stroke="{BORDER_COLOR}" stroke-width="1"/>"##
    );
    render_rich_text(svg, badge_x + 10.0, 72.5, TextStyle::sans(12.0, INK_DARK, 600), &spec.badge);

    let mut ty = 108.0;
    for line in wrap_lines(&spec.title, CONTENT_W - 180.0, 26.0, false) {
        render_rich_text(svg, MARGIN_X, ty, TextStyle::sans(26.0, INK_DARK, 700), &line);
        ty += 32.0;
    }

    let right_x = PAGE_W - MARGIN_X;
    let dur = format!("Richtzeit: {}", spec.duration);
    render_rich_text(svg, right_x - est_width(&dur, 12.5, false), 72.0, TextStyle::sans(12.5, INK_MUTED, 500), &dur);
    if spec.total_points > 0 {
        let score_label = format!("/ {} Pkt", spec.total_points);
        let blank_w = 40.0;
        let box_w = blank_w + 8.0 + est_width(&score_label, 14.0, false) + 24.0;
        let bx = right_x - box_w;
        let _ = write!(
            svg,
            r##"<rect x="{bx:.1}" y="82" width="{box_w:.1}" height="32" rx="6" fill="{SOFT_BG}" stroke="{BORDER_COLOR}" stroke-width="1"/><line x1="{:.1}" y1="105" x2="{:.1}" y2="105" stroke="{INK_DARK}" stroke-width="1.2"/>"##,
            bx + 12.0,
            bx + 12.0 + blank_w
        );
        render_plain_text(svg, bx + 12.0 + blank_w + 8.0, 103.0, TextStyle::sans(14.0, INK_DARK, 600), &score_label);
    }

    let rule_y = ty.max(126.0) + 6.0;
    let _ = write!(
        svg,
        r##"<line x1="{MARGIN_X:.1}" y1="{rule_y:.1}" x2="{right_x:.1}" y2="{rule_y:.1}" stroke="{}" stroke-width="2.5"/>"##,
        pal.primary
    );
    rule_y + 24.0
}

fn render_continuation_header(svg: &mut String, spec: &WorksheetSpec, label: &str) -> f64 {
    render_rich_text(svg, MARGIN_X, 66.0, TextStyle::sans(13.0, INK_MUTED, 600), &format!("{} · {label}", spec.title));
    let _ = write!(
        svg,
        r##"<line x1="{MARGIN_X:.1}" y1="78" x2="{:.1}" y2="78" stroke="{}" stroke-width="1.5"/>"##,
        PAGE_W - MARGIN_X,
        spec.palette.primary
    );
    104.0
}

fn close_svg_with_footer(svg: &mut String, spec: &WorksheetSpec, page_no: usize, total_pages: usize) {
    let _ = write!(
        svg,
        r##"<line x1="{MARGIN_X:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="#e4e4e7" stroke-width="1"/>"##,
        FOOTER_Y - 18.0,
        PAGE_W - MARGIN_X,
        FOOTER_Y - 18.0
    );
    let left = format!("Impala67 · {}", spec.subject);
    let right = format!("Seite {page_no} / {total_pages}");
    render_rich_text(svg, MARGIN_X, FOOTER_Y, TextStyle::sans(12.0, INK_MUTED, 400), &left);
    render_rich_text(
        svg,
        PAGE_W - MARGIN_X - est_width(&right, 12.0, false),
        FOOTER_Y,
        TextStyle::sans(12.0, INK_MUTED, 400),
        &right,
    );
    svg.push_str("</svg>");
}

struct PageDraft {
    svg: String,
    ocr: String,
    is_solution: bool,
}

pub fn render_worksheet(input: &Value) -> Result<WorksheetOutput, String> {
    let spec = parse_worksheet(input)?;

    // 1) Aufgabenblöcke auf Seiten verteilen.
    let mut drafts: Vec<PageDraft> = Vec::new();
    let mut uid = String::from("p1");
    let mut cur_svg = svg_open(&uid);
    let mut cur_ocr = format!("{}\n{}\n", spec.subject, spec.title);
    let mut y = render_first_header(&mut cur_svg, &spec);
    let mut first_on_page = true;

    for block in &spec.blocks {
        let bh = measure_block(block);
        if !first_on_page && y + bh > MAX_Y {
            drafts.push(PageDraft { svg: cur_svg, ocr: cur_ocr, is_solution: false });
            let p_idx = drafts.len() + 1;
            uid = format!("p{p_idx}");
            cur_svg = svg_open(&uid);
            cur_ocr = format!("{} (Seite {p_idx})\n", spec.title);
            y = render_continuation_header(&mut cur_svg, &spec, "Fortsetzung");
        }
        render_block_svg(&mut cur_svg, y, bh, block, spec.palette, &uid);
        push_block_ocr(&mut cur_ocr, block);
        y += bh + BLOCK_GAP;
        first_on_page = false;
    }
    drafts.push(PageDraft { svg: cur_svg, ocr: cur_ocr, is_solution: false });

    // 2) Optionale Lösungsseite(n) hinten anhängen.
    if spec.include_solutions {
        let sols = solution_entries(&spec.blocks);
        if !sols.is_empty() {
            let mut sol_svg = svg_open(&format!("p{}", drafts.len() + 1));
            let mut sol_ocr = format!("Lösungsblatt · {}\n", spec.title);
            let mut sy = render_continuation_header(&mut sol_svg, &spec, "Lösungsblatt");
            let mut first_sol = true;

            for (head, body) in sols {
                let lines = wrap_lines(&body, CONTENT_W - 36.0, 14.5, false);
                let card_h = 36.0 + (lines.len() as f64) * 21.0 + 14.0;
                if !first_sol && sy + card_h > MAX_Y {
                    drafts.push(PageDraft { svg: sol_svg, ocr: sol_ocr, is_solution: true });
                    sol_svg = svg_open(&format!("p{}", drafts.len() + 1));
                    sol_ocr = format!("Lösungsblatt · {} (Forts.)\n", spec.title);
                    sy = render_continuation_header(&mut sol_svg, &spec, "Lösungsblatt");
                }
                let _ = write!(
                    sol_svg,
                    r##"<rect x="{MARGIN_X:.1}" y="{sy:.1}" width="{CONTENT_W:.1}" height="{card_h:.1}" rx="8" fill="{SOFT_BG}" stroke="{BORDER_COLOR}" stroke-width="1"/>"##
                );
                render_rich_text(
                    &mut sol_svg,
                    MARGIN_X + 18.0,
                    sy + 24.0,
                    TextStyle::sans(15.0, spec.palette.primary, 700),
                    &head,
                );
                let mut ly = sy + 46.0;
                for line in lines {
                    render_rich_text(&mut sol_svg, MARGIN_X + 18.0, ly, TextStyle::sans(14.5, INK_DARK, 400), &line);
                    ly += 21.0;
                }
                let _ = writeln!(sol_ocr, "{head}: {body}");
                sy += card_h + 14.0;
                first_sol = false;
            }
            drafts.push(PageDraft { svg: sol_svg, ocr: sol_ocr, is_solution: true });
        }
    }

    let total_pages = drafts.len();
    let pages = drafts
        .into_iter()
        .enumerate()
        .map(|(i, mut d)| {
            close_svg_with_footer(&mut d.svg, &spec, i + 1, total_pages);
            WorksheetPage { svg: d.svg, ocr_text: d.ocr.trim().to_owned(), is_solution: d.is_solution }
        })
        .collect();

    Ok(WorksheetOutput { title: spec.title, subject: spec.subject, total_points: spec.total_points, pages })
}

#[cfg(test)]
mod tests;

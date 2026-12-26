use super::math::{for_each_bold, format_math_cow, format_math_text};
use super::text::{est_width, wrap_lines};
use super::types::{BODY_FONT, BODY_LH, Block, CONTENT_W, ClozePart, ColItem, INDENT_W, MatrixRow};

// ---------------------------------------------------------------------------
// Messung & SVG-Rendering je Baustein

#[derive(Debug, Clone)]
pub(super) enum ClozeToken {
    Word(String),
    Blank(usize),
}

pub(super) fn measure_cloze_lines(parts: &[ClozePart], max_w: f64) -> Vec<Vec<ClozeToken>> {
    let mut lines: Vec<Vec<ClozeToken>> = Vec::new();
    let mut cur: Vec<ClozeToken> = Vec::new();
    let mut cur_w = 0.0;

    let mut push_tok = |tok: ClozeToken| {
        let tw = match &tok {
            ClozeToken::Word(w) => est_width(w, 16.0, false) + 5.0,
            ClozeToken::Blank(_) => 104.0,
        };
        if !cur.is_empty() && cur_w + tw > max_w {
            lines.push(std::mem::take(&mut cur));
            cur.push(tok);
            cur_w = tw;
        } else {
            cur_w += tw;
            cur.push(tok);
        }
    };

    for p in parts {
        match p {
            ClozePart::Text(t) => {
                let clean = format_math_cow(t);
                for_each_bold(&clean, |bold, chunk| {
                    for word in chunk.split_whitespace() {
                        let tok = if bold { format!("**{word}**") } else { word.to_owned() };
                        push_tok(ClozeToken::Word(tok));
                    }
                });
            }
            ClozePart::Blank(nr) => push_tok(ClozeToken::Blank(*nr)),
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(Vec::new());
    }
    lines
}

pub(super) fn measure_wordbank_rows(words: &[String], max_w: f64) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut cur = Vec::new();
    let mut cur_w = 0.0;
    for w in words {
        let clean = format_math_text(w);
        let pill_w = est_width(&clean, 13.5, false) + 22.0;
        if !cur.is_empty() && cur_w + pill_w > max_w {
            rows.push(std::mem::take(&mut cur));
            cur.push(clean);
            cur_w = pill_w + 8.0;
        } else {
            cur_w += pill_w + 8.0;
            cur.push(clean);
        }
    }
    if !cur.is_empty() {
        rows.push(cur);
    }
    rows
}

pub(super) fn matrix_col_count(headers: &[String], rows: &[MatrixRow]) -> usize {
    headers.len().max(rows.iter().map(|r| r.cells.len() + 1).max().unwrap_or(2)).max(2)
}

/// Kopfzeile der Matrix: umbrochene Titel je Spalte und Höhe (einzeilig 38).
pub(super) fn matrix_header(headers: &[String], col_count: usize) -> (Vec<Vec<String>>, f64) {
    let text_w = (INDENT_W / (col_count as f64) - 22.0) * BOLD_FIT;
    let wrapped: Vec<Vec<String>> =
        headers.iter().take(col_count).map(|h| wrap_lines(h, text_w, 14.5, false)).collect();
    let lines = wrapped.iter().map(Vec::len).max().unwrap_or(1).max(1);
    (wrapped, 17.0 + (lines as f64) * 21.0)
}

/// Fette Schrift läuft breiter, als [`est_width`] sie schätzt.
pub(super) const BOLD_FIT: f64 = 0.9;

/// Breite der linken Spalte einer Zuordnung.
pub(super) const MATCH_LEFT_W: f64 = (INDENT_W - 22.0) * 0.46;

/// Begriff links in einer Zuordnung, umbrochen bis vor das Antwortkästchen; dazu die Höhe (einzeilig 36).
pub(super) fn match_left(text: &str) -> (Vec<String>, f64) {
    let lines = wrap_lines(text, (MATCH_LEFT_W - 56.0) * BOLD_FIT, 14.5, false);
    let h = 17.0 + (lines.len() as f64) * 19.0;
    (lines, h)
}

pub(super) fn measure_block(b: &Block) -> f64 {
    match b {
        Block::Merksatz { text, .. } => {
            44.0 + (wrap_lines(text, CONTENT_W - 44.0, 15.5, false).len() as f64) * 22.0 + 16.0
        }
        Block::Rechenbox { prompt, height, hint, .. } => {
            let prompt_h = (wrap_lines(prompt, INDENT_W, BODY_FONT, false).len() as f64) * BODY_LH;
            let hint_h =
                hint.as_deref().map_or(0.0, |h| 10.0 + (wrap_lines(h, INDENT_W, 13.5, false).len() as f64) * 19.0);
            34.0 + prompt_h + 10.0 + height.px() + hint_h
        }
        Block::Lueckentext { parts, wordbank, .. } => {
            let bank_h = if wordbank.is_empty() {
                0.0
            } else {
                (measure_wordbank_rows(wordbank, INDENT_W - 84.0).len() as f64) * 30.0 + 10.0
            };
            let lines = measure_cloze_lines(parts, INDENT_W - 36.0);
            34.0 + bank_h + 24.0 + (lines.len() as f64) * 34.0 + 16.0
        }
        Block::Zuordnung { pairs, shuffled_right, .. } => {
            let left_h: f64 = pairs.iter().map(|p| match_left(&p.left).1 + 8.0).sum();
            let right_col_w = (INDENT_W - 22.0) * 0.52 - 36.0;
            let right_h: f64 = shuffled_right
                .iter()
                .map(|(_, t)| 18.0 + (wrap_lines(t, right_col_w, 14.0, false).len() as f64) * 19.0 + 8.0)
                .sum();
            34.0 + left_h.max(right_h)
        }
        Block::Fehlersuche { intro, lines, .. } => {
            let intro_h =
                intro.as_deref().map_or(0.0, |i| (wrap_lines(i, INDENT_W, 15.5, false).len() as f64) * 22.0 + 10.0);
            34.0 + intro_h + (lines.len() as f64) * 27.0 + 12.0
        }
        Block::Matrix { rows, headers, .. } => {
            let col_count = matrix_col_count(headers, rows);
            let cell_w = (INDENT_W - 20.0) / (col_count as f64) - 18.0;
            let body_h: f64 = rows
                .iter()
                .map(|r| {
                    let mut max_lines = wrap_lines(&r.label, cell_w, 14.5, false).len();
                    for c in r.cells.iter().filter(|c| c.given) {
                        max_lines = max_lines.max(wrap_lines(&c.value, cell_w, 14.5, false).len());
                    }
                    (max_lines.max(1) as f64) * 21.0 + 22.0
                })
                .sum();
            34.0 + matrix_header(headers, col_count).1 + body_h + 6.0
        }
        Block::TwoCol { left, right, .. } => {
            let col_w = (CONTENT_W - 20.0) / 2.0 - 32.0;
            let measure_col = |items: &[ColItem]| -> f64 {
                let mut h = 42.0;
                for it in items {
                    if !it.name.is_empty() {
                        h += (wrap_lines(&it.name, col_w, 15.0, false).len() as f64) * 20.0;
                    }
                    if !it.body.is_empty() {
                        h += (wrap_lines(&it.body, col_w, 13.5, false).len() as f64) * 19.0;
                    }
                    h += 12.0;
                }
                h + 8.0
            };
            measure_col(left).max(measure_col(right))
        }
        Block::Kurzcheck { items, .. } => {
            let text_w = INDENT_W - 140.0;
            let body_h: f64 =
                items.iter().map(|it| (wrap_lines(&it.q, text_w, 15.0, false).len() as f64) * 21.0 + 20.0).sum();
            34.0 + body_h + 4.0
        }
    }
}

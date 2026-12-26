use std::fmt::Write as _;

use super::math::{count_bold_markers, for_each_bold, format_math_cow, take_braced};
use super::types::{FONT_MONO, FONT_SANS};

fn char_width_factor(ch: char, mono: bool) -> f64 {
    if matches!(ch, '\u{0300}'..='\u{036F}' | '\u{20D0}'..='\u{20FF}') {
        return 0.0;
    }
    if mono {
        return 0.60;
    }
    match ch {
        'i' | 'l' | 'I' | '!' | '.' | ',' | ':' | ';' | '|' | '\'' | ' ' => 0.28,
        'f' | 'j' | 'r' | 't' | '(' | ')' | '[' | ']' | '-' => 0.36,
        'm' | 'w' | 'M' | 'W' | 'Ω' | 'Σ' => 0.80,
        'A'..='Z' | 'Ä' | 'Ö' | 'Ü' => 0.66,
        _ => 0.53,
    }
}

/// Zerlegt `^`/`_`-Hoch- und Tiefstellungen rekursiv als Slices ohne Zwischen-Allokationen.
fn visit_scripts<'a>(text: &'a str, shift: f64, scale: f64, f: &mut impl FnMut(&'a str, f64, f64)) {
    let child = scale * if scale < 0.99 { 0.85 } else { 0.74 };
    let bytes = text.as_bytes();
    let mut normal_start = 0usize;
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if (b == b'^' || b == b'_')
            && let Some(next_ch) = text[i + 1..].chars().next()
            && !next_ch.is_whitespace()
        {
            if normal_start < i {
                f(&text[normal_start..i], shift, scale);
            }
            let (inner, next_i) = if next_ch == '{' {
                let start = i + 2;
                match take_braced(&text[start..]) {
                    Some((inside, rem)) => (inside, text.len() - rem.len()),
                    None => (&text[start..], text.len()),
                }
            } else {
                let end = i + 1 + next_ch.len_utf8();
                (&text[i + 1..end], end)
            };
            if !inner.is_empty() {
                let next_shift = if b == b'^' { shift - 0.34 * scale } else { shift + 0.24 * scale };
                visit_scripts(inner, next_shift, child, f);
            }
            i = next_i;
            normal_start = next_i;
            continue;
        }
        i += 1;
    }

    if normal_start < text.len() {
        f(&text[normal_start..], shift, scale);
    }
}

pub(super) fn est_width(text: &str, font_size: f64, mono: bool) -> f64 {
    let mut total = 0.0;
    for_each_bold(text, |_, chunk| {
        visit_scripts(chunk, 0.0, 1.0, &mut |slice, _, scale| {
            for c in slice.chars() {
                total += char_width_factor(c, mono) * font_size * scale;
            }
        });
    });
    total
}

/// Trennt an Leerraum, aber nicht innerhalb von `{…}` (sonst zerfällt `e^{(E-E_F)/k_B T}` über zwei Zeilen).
fn for_each_word<'a>(text: &'a str, mut f: impl FnMut(&'a str)) {
    let mut depth = 0usize;
    let mut start: Option<usize> = None;
    for (i, c) in text.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if c.is_whitespace() && depth == 0 {
            if let Some(st) = start.take() {
                f(&text[st..i]);
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(st) = start {
        f(&text[st..]);
    }
}

pub(super) fn wrap_lines(raw: &str, max_w: f64, font_size: f64, mono: bool) -> Vec<String> {
    let clean = format_math_cow(raw);
    let mut lines = Vec::new();
    for para in clean.split('\n') {
        let trimmed = para.trim();
        if trimmed.is_empty() {
            lines.push(String::new());
            continue;
        }
        let balanced_bold = count_bold_markers(trimmed).is_multiple_of(2);
        let mut cur = String::new();
        let mut cur_markers = 0usize;

        for_each_word(trimmed, |word| {
            let word_markers = if balanced_bold { count_bold_markers(word) } else { 0 };
            if cur.is_empty() {
                cur.push_str(word);
                cur_markers = word_markers;
                return;
            }
            let prev_len = cur.len();
            cur.push(' ');
            cur.push_str(word);
            let next_markers = cur_markers + word_markers;
            let need_close = balanced_bold && !next_markers.is_multiple_of(2);
            if need_close {
                cur.push_str("**");
            }
            let probe_w = est_width(&cur, font_size, mono);
            if need_close {
                cur.truncate(cur.len() - 2);
            }
            if probe_w > max_w {
                cur.truncate(prev_len);
                if balanced_bold && !cur_markers.is_multiple_of(2) {
                    cur.push_str("**");
                    lines.push(std::mem::take(&mut cur));
                    cur.reserve(2 + word.len());
                    cur.push_str("**");
                    cur.push_str(word);
                    cur_markers = 1 + word_markers;
                } else {
                    lines.push(std::mem::take(&mut cur));
                    cur.push_str(word);
                    cur_markers = word_markers;
                }
            } else {
                cur_markers = next_markers;
            }
        });
        if !cur.is_empty() {
            lines.push(cur);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

pub(super) fn push_xml_escaped(out: &mut String, s: &str) {
    let mut last = 0usize;
    for (i, b) in s.bytes().enumerate() {
        let esc = match b {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            b'\'' => "&#39;",
            _ => continue,
        };
        out.push_str(&s[last..i]);
        out.push_str(esc);
        last = i + 1;
    }
    out.push_str(&s[last..]);
}

#[derive(Clone, Copy)]
pub(super) struct TextStyle<'a> {
    size: f64,
    fill: &'a str,
    weight: u16,
    mono: bool,
    italic: bool,
}

impl<'a> TextStyle<'a> {
    pub(super) const fn sans(size: f64, fill: &'a str, weight: u16) -> Self {
        Self { size, fill, weight, mono: false, italic: false }
    }

    pub(super) const fn mono(size: f64, fill: &'a str) -> Self {
        Self { size, fill, weight: 400, mono: true, italic: false }
    }

    pub(super) const fn italic(size: f64, fill: &'a str) -> Self {
        Self { size, fill, weight: 400, mono: false, italic: true }
    }
}

/// `xml:space="preserve"`: Sonst verwerfen Renderer (rsvg) das Leerzeichen am Anfang eines `tspan`
/// nach einer Hoch-/Tiefstellung („n_i für“ → „nifür“).
fn open_text(svg: &mut String, x: f64, y: f64, st: TextStyle<'_>) {
    let TextStyle { size, fill, weight, mono, italic } = st;
    let font = if mono { FONT_MONO } else { FONT_SANS };
    let style_attr = if italic { r##" font-style="italic""## } else { "" };
    let _ = write!(
        svg,
        r##"<text x="{x:.1}" y="{y:.1}" xml:space="preserve" font-family="{font}" font-size="{size:.1}" font-weight="{weight}" fill="{fill}"{style_attr}>"##
    );
}

/// Text ohne Hoch-/Tiefstellung (Code, Unterstriche als Zeichen).
pub(super) fn render_plain_text(svg: &mut String, x: f64, y: f64, st: TextStyle<'_>, text: &str) {
    open_text(svg, x, y, st);
    push_xml_escaped(svg, text);
    svg.push_str("</text>");
}

pub(super) fn render_rich_text(svg: &mut String, x: f64, y: f64, st: TextStyle<'_>, text: &str) {
    open_text(svg, x, y, st);
    let size = st.size;
    let mut cur_shift = 0.0_f64;
    let mut active: Option<(bool, f64, f64)> = None;
    let mut in_tspan = false;

    for_each_bold(text, |bold, chunk| {
        visit_scripts(chunk, 0.0, 1.0, &mut |slice, shift, scale| {
            if let Some((ab, ashift, ascale)) = active
                && ab == bold
                && (ashift - shift).abs() < 1e-6
                && (ascale - scale).abs() < 1e-6
            {
                push_xml_escaped(svg, slice);
                return;
            }
            if in_tspan {
                svg.push_str("</tspan>");
                in_tspan = false;
            }
            let dy = (shift - cur_shift) * size;
            let scaled = (scale - 1.0).abs() > 1e-6;
            let bold_attr = bold && st.weight < 700;
            if dy.abs() >= 0.01 || scaled || bold_attr {
                svg.push_str("<tspan");
                if dy.abs() >= 0.01 {
                    let _ = write!(svg, r##" dy="{dy:.1}""##);
                }
                if scaled {
                    let _ = write!(svg, r##" font-size="{:.1}""##, size * scale);
                }
                if bold_attr {
                    svg.push_str(r##" font-weight="700""##);
                }
                svg.push('>');
                in_tspan = true;
            }
            push_xml_escaped(svg, slice);
            cur_shift = shift;
            active = Some((bold, shift, scale));
        });
    });

    if in_tspan {
        svg.push_str("</tspan>");
    }
    svg.push_str("</text>");
}

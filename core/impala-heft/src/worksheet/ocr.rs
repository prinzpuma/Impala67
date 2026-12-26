use std::borrow::Cow;
use std::fmt::Write as _;

use super::math::{format_math_cow, format_math_text, plain_math_cow};
use super::types::{Block, ClozePart};

pub(super) fn push_block_ocr(ocr: &mut String, b: &Block) {
    match b {
        Block::Merksatz { label, text } => {
            let _ = writeln!(ocr, "{label}: {}", plain_math_cow(text));
        }
        Block::Rechenbox { nr, title, prompt, hint, .. } => {
            let _ = writeln!(ocr, "Aufgabe {nr}: {title}\n{}", plain_math_cow(prompt));
            if let Some(h) = hint {
                let _ = writeln!(ocr, "Hinweis: {}", plain_math_cow(h));
            }
        }
        Block::Lueckentext { nr, title, parts, wordbank, .. } => {
            let _ = writeln!(ocr, "Aufgabe {nr}: {title}");
            if !wordbank.is_empty() {
                let _ = writeln!(ocr, "Wortbank: {}", wordbank.join(", "));
            }
            for p in parts {
                match p {
                    ClozePart::Text(t) => ocr.push_str(&plain_math_cow(t)),
                    ClozePart::Blank(n) => {
                        let _ = write!(ocr, " ({n}) ____ ");
                    }
                }
            }
            ocr.push('\n');
        }
        Block::Zuordnung { nr, title, pairs, shuffled_right, .. } => {
            let _ = writeln!(ocr, "Aufgabe {nr}: {title}");
            for p in pairs {
                let _ = writeln!(ocr, "- {}", plain_math_cow(&p.left));
            }
            for (l, r) in shuffled_right {
                let _ = writeln!(ocr, "{l}: {}", plain_math_cow(r));
            }
        }
        Block::Fehlersuche { nr, title, intro, lines, .. } => {
            let _ = writeln!(ocr, "Aufgabe {nr}: {title}");
            if let Some(i) = intro {
                let _ = writeln!(ocr, "{}", plain_math_cow(i));
            }
            for (i, l) in lines.iter().enumerate() {
                let code = if l.has_math() { plain_math_cow(&l.code) } else { Cow::Borrowed(l.code.as_str()) };
                let _ = writeln!(ocr, "{}: {code}", i + 1);
            }
        }
        Block::Matrix { nr, title, headers, rows, .. } => {
            let _ = writeln!(ocr, "Aufgabe {nr}: {title}");
            if !headers.is_empty() {
                let _ = writeln!(ocr, "{}", headers.join(" | "));
            }
            for r in rows {
                let _ = writeln!(ocr, "{}", r.label);
            }
        }
        Block::TwoCol { left_title, left, right_title, right } => {
            let _ = writeln!(ocr, "{left_title}:");
            for it in left {
                let _ = writeln!(ocr, "{} — {}", plain_math_cow(&it.name), plain_math_cow(&it.body));
            }
            let _ = writeln!(ocr, "{right_title}:");
            for it in right {
                let _ = writeln!(ocr, "{} — {}", plain_math_cow(&it.name), plain_math_cow(&it.body));
            }
        }
        Block::Kurzcheck { nr, title, items, .. } => {
            let _ = writeln!(ocr, "Aufgabe {nr}: {title}");
            for it in items {
                let _ = writeln!(ocr, "- {}", plain_math_cow(&it.q));
            }
        }
    }
}

fn push_sep(buf: &mut String, sep: &str) {
    if !buf.is_empty() {
        buf.push_str(sep);
    }
}

pub(super) fn solution_entries(blocks: &[Block]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for b in blocks {
        match b {
            Block::Rechenbox { nr, title, solution: Some(sol), .. } => {
                out.push((format!("Aufgabe {nr} · {title}"), format_math_text(sol)));
            }
            Block::Lueckentext { nr, title, blanks, .. } => {
                let mut line = String::new();
                for (i, w) in blanks.iter().enumerate() {
                    push_sep(&mut line, "  ·  ");
                    let _ = write!(line, "({}) {}", i + 1, format_math_cow(w));
                }
                out.push((format!("Aufgabe {nr} · {title}"), line));
            }
            Block::Zuordnung { nr, title, answers, .. } => {
                let mut line = String::new();
                for (l, ch) in answers {
                    push_sep(&mut line, "  ·  ");
                    let _ = write!(line, "{} → {ch}", format_math_cow(l));
                }
                out.push((format!("Aufgabe {nr} · {title}"), line));
            }
            Block::Fehlersuche { nr, title, lines, .. } => {
                let mut body = String::new();
                for (i, l) in lines.iter().enumerate() {
                    if let Some(e) = &l.error {
                        push_sep(&mut body, "\n");
                        let _ = write!(body, "Zeile {}: {}", i + 1, format_math_cow(e));
                    }
                }
                if !body.is_empty() {
                    out.push((format!("Aufgabe {nr} · {title}"), body));
                }
            }
            Block::Matrix { nr, title, rows, .. } => {
                let mut body = String::new();
                for r in rows {
                    let mut row_line = String::new();
                    for c in r.cells.iter().filter(|c| !c.given && !c.value.is_empty()) {
                        push_sep(&mut row_line, " | ");
                        row_line.push_str(&format_math_cow(&c.value));
                    }
                    if !row_line.is_empty() {
                        push_sep(&mut body, "\n");
                        let _ = write!(body, "{}: {row_line}", format_math_cow(&r.label));
                    }
                }
                if !body.is_empty() {
                    out.push((format!("Aufgabe {nr} · {title}"), body));
                }
            }
            Block::Kurzcheck { nr, title, items, .. } => {
                let mut body = String::new();
                for (i, it) in items.iter().enumerate() {
                    if let Some(a) = &it.a {
                        push_sep(&mut body, "\n");
                        let _ = write!(body, "{}. {}", i + 1, format_math_cow(a));
                    }
                }
                if !body.is_empty() {
                    out.push((format!("Aufgabe {nr} · {title}"), body));
                }
            }
            _ => {}
        }
    }
    out
}

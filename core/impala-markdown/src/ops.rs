//! Editor-Operationen für Markdown-Blöcke (Shortcuts, Umwandeln, Fortsetzen, Einzug, Nummerierung, Inline-Marker).

use crate::block::{Block, BlockKind, HeadingLevel, ListStyle};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutType {
    H1,
    H2,
    H3,
    Bullet,
    Number,
    Todo { checked: bool },
    Quote,
    Code,
}

pub fn shortcut_type(line: &str) -> Option<(ShortcutType, String)> {
    if let Some(rest) = line.strip_prefix("# ") {
        Some((ShortcutType::H1, rest.to_string()))
    } else if let Some(rest) = line.strip_prefix("## ") {
        Some((ShortcutType::H2, rest.to_string()))
    } else if let Some(rest) = line.strip_prefix("### ") {
        Some((ShortcutType::H3, rest.to_string()))
    } else if line.starts_with("- ") || line.starts_with("* ") || line.starts_with("+ ") {
        Some((ShortcutType::Bullet, line[2..].to_string()))
    } else if line.starts_with("1. ") || line.starts_with("1) ") {
        Some((ShortcutType::Number, line[3..].to_string()))
    } else if let Some(rest) = line.strip_prefix("[] ") {
        Some((ShortcutType::Todo { checked: false }, rest.to_string()))
    } else if let Some(rest) = line.strip_prefix("[ ] ") {
        Some((ShortcutType::Todo { checked: false }, rest.to_string()))
    } else if line.starts_with("[x] ") || line.starts_with("[X] ") {
        Some((ShortcutType::Todo { checked: true }, line[4..].to_string()))
    } else if let Some(rest) = line.strip_prefix("> ") {
        Some((ShortcutType::Quote, rest.to_string()))
    } else {
        line.strip_prefix("```").map(|rest| (ShortcutType::Code, rest.trim().to_string()))
    }
}

pub fn convert_block(block: &Block, target_type: &str) -> Block {
    let text = match &block.kind {
        BlockKind::Paragraph { text } => text.clone(),
        BlockKind::Heading { text, .. } => text.clone(),
        BlockKind::List { text, .. } => text.clone(),
        BlockKind::Quote { text } => text.clone(),
        BlockKind::Code { text, .. } => text.clone(),
        BlockKind::Math { text } => text.clone(),
        BlockKind::Other { text, .. } => text.clone(),
        // Blöcke ohne eigenen Text (Tabelle, Toggle …) geben ihren Klartext ab statt leer zu werden.
        _ => crate::plain_text(block),
    };
    let indent = match &block.kind {
        BlockKind::List { indent, .. } => *indent,
        _ => 0,
    };
    let language = match &block.kind {
        BlockKind::Code { language, .. } => language.clone(),
        _ => "".to_string(),
    };
    // Abgehakt bleibt abgehakt (`keepChecked` in turnInto, web/editor.js).
    let checked = matches!(block.kind, BlockKind::List { style: ListStyle::Todo { checked: true }, .. });

    // Überschriften sind einzeilig (Markdown): Zeilenumbrüche würden beim Laden einen Absatz abspalten.
    let heading_text = || text.replace('\n', " ");
    let kind = match target_type {
        "p" | "paragraph" | "text" => BlockKind::Paragraph { text },
        "h1" => BlockKind::Heading { level: HeadingLevel::H1, text: heading_text() },
        "h2" => BlockKind::Heading { level: HeadingLevel::H2, text: heading_text() },
        "h3" => BlockKind::Heading { level: HeadingLevel::H3, text: heading_text() },
        "bullet" => BlockKind::List { style: ListStyle::Bullet, indent, text },
        "number" => BlockKind::List { style: ListStyle::Number, indent, text },
        "todo" => BlockKind::List { style: ListStyle::Todo { checked }, indent, text },
        "quote" => BlockKind::Quote { text },
        "code" => BlockKind::Code { language, text },
        _ => block.kind.clone(),
    };

    Block { id: block.id.clone(), kind, text_color: block.text_color.clone(), bg_color: block.bg_color.clone() }
}

/// „Umwandeln in“ (`turnInto` der PWA, Blockmenü und Tastenkürzel aller Apps). `target` ist ein
/// JS-Typname. Textblöcke behalten Text, Einzug, Haken und Farben. Nichts geht verloren: Blöcke ohne
/// eigenen Text geben als Textblock ihren Klartext ab (Tabelle → Zellen), Toggle ↔ Callout behalten
/// ihre Kinder, alles andere (Code, Tabelle, Bild …) wird als Ganzes Kind des neuen Toggles/Callouts.
/// Ziele ohne Umwandlung (Tabelle, Spalten …) lassen den Block unverändert. `uid` liefert neue IDs.
pub fn turn_into(block: &Block, target: &str, uid: &mut dyn FnMut() -> String) -> Block {
    if block.type_name() == target {
        return block.clone();
    }
    let own_text = match &block.kind {
        BlockKind::Paragraph { text }
        | BlockKind::Heading { text, .. }
        | BlockKind::List { text, .. }
        | BlockKind::Quote { text }
        | BlockKind::Other { text, .. } => Some(text.clone()),
        _ => None,
    };
    let paragraph = |id: String, text: String| Block::new(id, BlockKind::Paragraph { text });
    let wrapped = |uid: &mut dyn FnMut() -> String| Block { id: uid(), text_color: None, bg_color: None, ..block.clone() };
    let kind = match target {
        "toggle" => {
            let (summary, children) = match (&own_text, &block.kind) {
                (Some(t), _) => (t.clone(), vec![paragraph(uid(), String::new())]),
                (None, BlockKind::Callout { children, .. }) => (String::new(), children.clone()),
                _ => (String::new(), vec![wrapped(uid)]),
            };
            BlockKind::Toggle { summary, open: true, children }
        }
        "callout" => {
            let children = match (&own_text, &block.kind) {
                (Some(t), _) => vec![paragraph(uid(), t.clone())],
                (None, BlockKind::Toggle { summary, children, .. }) => {
                    let head = (!summary.trim().is_empty()).then(|| paragraph(uid(), summary.clone()));
                    let all: Vec<Block> = head.into_iter().chain(children.iter().cloned()).collect();
                    if all.is_empty() { vec![paragraph(uid(), String::new())] } else { all }
                }
                _ => vec![wrapped(uid)],
            };
            BlockKind::Callout { color: "blue".into(), children }
        }
        "code" => {
            let language = match &block.kind {
                BlockKind::Code { language, .. } => language.clone(),
                _ => "javascript".into(),
            };
            BlockKind::Code { language, text: own_text.unwrap_or_else(|| crate::plain_text(block)) }
        }
        "p" | "paragraph" | "text" | "h1" | "h2" | "h3" | "bullet" | "number" | "todo" | "quote" => {
            return convert_block(block, target);
        }
        _ => return block.clone(),
    };
    Block { id: block.id.clone(), kind, text_color: block.text_color.clone(), bg_color: block.bg_color.clone() }
}

/// Neu geparste Blöcke (Änderung von außen: Sync, KI) mit den angezeigten abgleichen: Ein Block, dessen
/// Markdown gleich geblieben ist, wird durch den bisherigen ersetzt (alte IDs samt Kindern, in
/// Reihenfolge). So bleiben Eingabefeld, Fokus und Caret stehen, wenn ein anderer Block geändert wurde.
pub fn keep_ids(old: &[Block], new: Vec<Block>) -> Vec<Block> {
    let mut pool: std::collections::HashMap<String, Vec<&Block>> = std::collections::HashMap::new();
    for b in old.iter().rev() {
        pool.entry(crate::serialize_block(b)).or_default().push(b);
    }
    new.into_iter()
        .map(|b| match pool.get_mut(&crate::serialize_block(&b)).and_then(Vec::pop) {
            Some(same) => same.clone(),
            None => b,
        })
        .collect()
}

pub fn continuation_block(block: &Block, new_id: String) -> Option<(Block, Block)> {
    let next_kind = match &block.kind {
        BlockKind::List { style, indent, .. } => {
            let next_style = match style {
                ListStyle::Todo { .. } => ListStyle::Todo { checked: false },
                other => *other,
            };
            BlockKind::List { style: next_style, indent: *indent, text: String::new() }
        }
        // Zitat, Überschrift usw.: darunter geht es als Absatz weiter (wie Enter in der PWA).
        _ => BlockKind::Paragraph { text: String::new() },
    };
    Some((block.clone(), Block::new(new_id, next_kind)))
}

pub fn indent_block(block: &Block, delta: i32) -> Block {
    let (style, indent, text) = match &block.kind {
        BlockKind::List { style, indent, text } => (*style, *indent, text.clone()),
        _ => return block.clone(),
    };
    let new_indent = ((indent as i32) + delta).clamp(0, 6) as u32;
    Block {
        id: block.id.clone(),
        kind: BlockKind::List { style, indent: new_indent, text },
        text_color: block.text_color.clone(),
        bg_color: block.bg_color.clone(),
    }
}

pub fn list_numbers(blocks: &[Block]) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    let mut counters = [0u32; 8];
    let mut prev_listy = false;

    fn walk(blocks: &[Block], counters: &mut [u32; 8], prev_listy: &mut bool, out: &mut Vec<(String, u32)>) {
        for b in blocks {
            match &b.kind {
                BlockKind::List { style, indent, .. } => {
                    let depth = (*indent as usize).min(7);
                    let is_number = matches!(style, ListStyle::Number);
                    if is_number {
                        if !*prev_listy {
                            counters.fill(0);
                        }
                        counters[depth] += 1;
                        counters[(depth + 1)..8].fill(0);
                        out.push((b.id.clone(), counters[depth]));
                        *prev_listy = true;
                    } else {
                        counters[depth..8].fill(0);
                        *prev_listy = true;
                    }
                }
                _ => {
                    *prev_listy = false;
                    counters.fill(0);
                }
            }
            match &b.kind {
                BlockKind::Callout { children, .. } | BlockKind::Toggle { children, .. } => {
                    walk(children, counters, prev_listy, out);
                    *prev_listy = false;
                    counters.fill(0);
                }
                BlockKind::Columns { columns } => {
                    for col in columns {
                        *prev_listy = false;
                        counters.fill(0);
                        walk(col, counters, prev_listy, out);
                    }
                    *prev_listy = false;
                    counters.fill(0);
                }
                _ => {}
            }
        }
    }

    walk(blocks, &mut counters, &mut prev_listy, &mut out);
    out
}

pub fn wrap_markers(text: &str, start_utf16: u32, end_utf16: u32, before: &str, after: &str) -> (String, u32) {
    let utf16_chars: Vec<u16> = text.encode_utf16().collect();
    let s = (start_utf16 as usize).min(utf16_chars.len());
    let e = (end_utf16 as usize).min(utf16_chars.len()).max(s);

    let pre_u16 = &utf16_chars[..s];
    let mid_u16 = &utf16_chars[s..e];
    let post_u16 = &utf16_chars[e..];

    let pre = String::from_utf16_lossy(pre_u16);
    let mid = String::from_utf16_lossy(mid_u16);
    let post = String::from_utf16_lossy(post_u16);

    let before_u16: Vec<u16> = before.encode_utf16().collect();
    let after_u16: Vec<u16> = after.encode_utf16().collect();

    let mid_is_wrapped = mid.starts_with(before)
        && mid.ends_with(after)
        && mid.chars().count() >= before.chars().count() + after.chars().count()
        && (before != "*"
            || (mid.starts_with("***") && mid.ends_with("***"))
            || (!mid.starts_with("**") && !mid.ends_with("**")));

    let (new_text, new_caret_u16) = if mid.is_empty() {
        let new_s = format!("{}{}{}{}", pre, before, after, post);
        let caret = s + before_u16.len();
        (new_s, caret)
    } else if mid_is_wrapped {
        let inner = &mid[before.len()..mid.len() - after.len()];
        let inner_u16: Vec<u16> = inner.encode_utf16().collect();
        let new_s = format!("{}{}{}", pre, inner, post);
        let caret = s + inner_u16.len();
        (new_s, caret)
    } else if pre.ends_with(before) && post.starts_with(after) && (before != "*" || italic_around(&pre, &post)) {
        let new_pre = &pre[..pre.len() - before.len()];
        let new_post = &post[after.len()..];
        let new_s = format!("{}{}{}", new_pre, mid, new_post);
        let pre_u16_new: Vec<u16> = new_pre.encode_utf16().collect();
        let caret = pre_u16_new.len() + mid_u16.len();
        (new_s, caret)
    } else {
        let new_s = format!("{}{}{}{}{}", pre, before, mid, after, post);
        let caret = s + before_u16.len() + mid_u16.len() + after_u16.len();
        (new_s, caret)
    };

    (new_text, new_caret_u16 as u32)
}

/// Steht die Auswahl in einem Kursiv-Paar? `*` und `***` ja, `**` (nur fett) nein – sonst würde
/// Strg+I in einem fetten Wort ein Sternchen je Seite entfernen und aus Fett Kursiv machen.
fn italic_around(pre: &str, post: &str) -> bool {
    let left = pre.len() - pre.trim_end_matches('*').len();
    let right = post.len() - post.trim_start_matches('*').len();
    left % 2 == 1 && right % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_shortcut_type() {
        assert_eq!(shortcut_type("# Title"), Some((ShortcutType::H1, "Title".to_string())));
        assert_eq!(shortcut_type("- item"), Some((ShortcutType::Bullet, "item".to_string())));
        assert_eq!(shortcut_type("1. first"), Some((ShortcutType::Number, "first".to_string())));
        assert_eq!(shortcut_type("[ ] task"), Some((ShortcutType::Todo { checked: false }, "task".to_string())));
        assert_eq!(shortcut_type("> quote"), Some((ShortcutType::Quote, "quote".to_string())));
        assert_eq!(shortcut_type("```rust"), Some((ShortcutType::Code, "rust".to_string())));
        assert_eq!(shortcut_type("normal"), None);
    }

    #[test]
    fn test_convert_block() {
        let b = Block::new("123".to_string(), BlockKind::Paragraph { text: "Hello".to_string() });
        let conv = convert_block(&b, "h1");
        assert_eq!(conv.id, "123");
        assert!(matches!(conv.kind, BlockKind::Heading { level: HeadingLevel::H1, ref text } if text == "Hello"));
    }

    #[test]
    fn umwandeln_verliert_nichts() {
        let mut n = 0;
        let mut uid = || {
            n += 1;
            format!("n{n}")
        };
        let table = Block::new("t".into(), BlockKind::Table { rows: vec![vec!["a".into(), "b".into()], vec!["1".into(), "2".into()]] });
        let p = turn_into(&table, "p", &mut uid);
        assert!(matches!(p.kind, BlockKind::Paragraph { ref text } if text == "a b\n1 2"));
        let code = Block::new("c".into(), BlockKind::Code { language: "rust".into(), text: "fn x() {}".into() });
        let t = turn_into(&code, "toggle", &mut uid);
        let BlockKind::Toggle { children, .. } = &t.kind else { panic!() };
        assert_eq!(t.id, "c");
        assert!(matches!(&children[0].kind, BlockKind::Code { text, .. } if text == "fn x() {}"));
        let toggle = Block::new(
            "g".into(),
            BlockKind::Toggle { summary: "Titel".into(), open: false, children: vec![code.clone()] },
        );
        let c = turn_into(&toggle, "callout", &mut uid);
        let BlockKind::Callout { children, .. } = &c.kind else { panic!() };
        assert_eq!(children.len(), 2);
        assert!(matches!(&children[1].kind, BlockKind::Code { .. }));
        let h = turn_into(&toggle, "h2", &mut uid);
        assert!(matches!(h.kind, BlockKind::Heading { ref text, .. } if text.starts_with("Titel")));
        let para = Block::new("p".into(), BlockKind::Paragraph { text: "x".into() });
        assert!(matches!(turn_into(&para, "code", &mut uid).kind, BlockKind::Code { ref language, .. } if language == "javascript"));
        assert!(matches!(turn_into(&para, "table", &mut uid).kind, BlockKind::Paragraph { .. }));
    }

    #[test]
    fn unveraenderte_bloecke_behalten_ihre_id() {
        let mut n = 0;
        let mut uid = || {
            n += 1;
            format!("a{n}")
        };
        let old = crate::parse("# T\n\nEins\n\nZwei\n\nEins", &mut uid);
        let mut m = 0;
        let mut uid2 = || {
            m += 1;
            format!("b{m}")
        };
        let new = crate::parse("# T\n\nEins geändert\n\nZwei\n\nEins", &mut uid2);
        let ids: Vec<String> = keep_ids(&old, new).into_iter().map(|b| b.id).collect();
        assert_eq!(ids, ["a1", "b2", "a3", "a2"]);
    }

    #[test]
    fn test_indent_block() {
        let b = Block::new(
            "123".to_string(),
            BlockKind::List { style: ListStyle::Bullet, indent: 1, text: "A".to_string() },
        );
        let indented = indent_block(&b, 2);
        assert!(matches!(indented.kind, BlockKind::List { indent: 3, .. }));
        let clamped = indent_block(&b, 10);
        assert!(matches!(clamped.kind, BlockKind::List { indent: 6, .. }));
    }

    #[test]
    fn test_list_numbers() {
        let blocks = vec![
            Block::new("1".to_string(), BlockKind::List { style: ListStyle::Number, indent: 0, text: "A".to_string() }),
            Block::new("2".to_string(), BlockKind::List { style: ListStyle::Number, indent: 0, text: "B".to_string() }),
        ];
        let nums = list_numbers(&blocks);
        assert_eq!(nums, vec![("1".to_string(), 1), ("2".to_string(), 2)]);
    }

    #[test]
    fn test_wrap_markers() {
        let (text, caret) = wrap_markers("Hello world", 0, 5, "**", "**");
        assert_eq!(text, "**Hello** world");
        assert_eq!(caret, 9);
        // Kursiv in einem fetten Wort: fett + kursiv statt Fett zu verlieren
        assert_eq!(wrap_markers("**Hallo**", 2, 7, "*", "*").0, "***Hallo***");
        assert_eq!(wrap_markers("***Hallo***", 3, 8, "*", "*").0, "**Hallo**");
        assert_eq!(wrap_markers("*Hallo*", 1, 6, "*", "*").0, "Hallo");
        assert_eq!(wrap_markers("***Hallo***", 3, 8, "**", "**").0, "*Hallo*");
    }
}

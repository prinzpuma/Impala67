//! Blöcke → Markdown, wie `serializeBlock`/`serialize` in web/editor-markdown.js.
//! Farben werden (wie im JS) nur bei Text-, Listen-, Zitat- und Callout-Blöcken geschrieben.

use crate::block::{Block, BlockKind, HeadingLevel, ListStyle};
use crate::js::trim;
use crate::parse::{FENCE, bullet_opens, escape_at, list_line_opens, needs_escape, opens_block, quote_opens, starts_block};

/// Ganze Seite: Listen bleiben zusammenhängend, sonst trennt eine Leerzeile.
pub fn serialize(blocks: &[Block]) -> String {
    serialize_all(blocks.iter())
}

pub(crate) fn serialize_all<'a>(blocks: impl Iterator<Item = &'a Block>) -> String {
    let mut out = String::new();
    let mut after_list = None;
    for b in blocks {
        if let Some(after_list) = after_list {
            out.push_str(if after_list && b.is_list() { "\n" } else { "\n\n" });
        }
        write_block(&mut out, b);
        after_list = Some(b.is_list());
    }
    out
}

pub fn serialize_block(b: &Block) -> String {
    let mut out = String::new();
    write_block(&mut out, b);
    out
}

fn color_meta(out: &mut String, b: &Block) {
    let text = b.text_color.as_deref().unwrap_or("");
    let bg = b.bg_color.as_deref().unwrap_or("");
    if text.is_empty() && bg.is_empty() {
        return;
    }
    out.push_str("<!--@c:");
    out.push_str(text);
    if !bg.is_empty() {
        out.push_str(";bg:");
        out.push_str(bg);
    }
    out.push_str("-->\n");
}

/// Jede Zeile mit `prefix` versehen (`split("\n").map(…).join("\n")`).
fn prefixed(out: &mut String, text: &str, prefix: &str) {
    for (k, l) in text.split('\n').enumerate() {
        if k > 0 {
            out.push('\n');
        }
        out.push_str(prefix);
        out.push_str(l);
    }
}

/// Zeile, die parse sonst als Blockanfang läse, mit `\` nach der Einrückung (siehe parse.rs).
fn escaped(out: &mut String, line: &str, opens: &dyn Fn(&str) -> bool) {
    if needs_escape(line, opens) {
        let at = escape_at(line);
        out.push_str(&line[..at]);
        out.push('\\');
        out.push_str(&line[at..]);
    } else {
        out.push_str(line);
    }
}

/// Absatztext: Zeilen am Absatzanfang (auch nach einer Leerzeile) prüft parse wie einen neuen
/// Block, Folgezeilen nur auf Blockgrenzen.
fn paragraph(out: &mut String, text: &str) {
    let mut first = true;
    for (k, l) in text.split('\n').enumerate() {
        if k > 0 {
            out.push('\n');
        }
        escaped(out, l, if first { &opens_block } else { &starts_block });
        first = trim(l).is_empty();
    }
}

/// So viele Backticks, dass keine Codezeile den Zaun schließt (mindestens drei).
fn fence_len(code: &str) -> usize {
    code.split('\n')
        .map(|l| l.len() - l.trim_start_matches('`').len())
        .filter(|&n| n >= FENCE.len())
        .max()
        .map_or(FENCE.len(), |n| n + 1)
}

fn or<'a>(s: &'a str, fallback: &'a str) -> &'a str {
    if s.is_empty() { fallback } else { s }
}

fn write_block(out: &mut String, b: &Block) {
    match &b.kind {
        BlockKind::Paragraph { text } => {
            // Ein leerer Absatz kommt beim Laden nicht zurück: Seine Farbe ginge auf den nächsten Block über.
            if !trim(text).is_empty() {
                color_meta(out, b);
            }
            paragraph(out, text);
        }
        BlockKind::Other { text, .. } => {
            color_meta(out, b);
            out.push_str(text);
        }
        BlockKind::Heading { level, text } => {
            color_meta(out, b);
            out.push_str(match level {
                HeadingLevel::H1 => "# ",
                HeadingLevel::H2 => "## ",
                HeadingLevel::H3 => "### ",
            });
            // Überschriften sind einzeilig: Der Rest käme beim Laden als eigener Block (Absatz, Liste …) zurück.
            out.push_str(&text.replace('\n', " "));
        }
        BlockKind::List { style, indent, text } => {
            color_meta(out, b);
            let ind = "  ".repeat(*indent as usize);
            out.push_str(&ind);
            out.push_str(match style {
                ListStyle::Bullet => "- ",
                ListStyle::Number => "1. ",
                ListStyle::Todo { checked: true } => "- [x] ",
                ListStyle::Todo { checked: false } => "- [ ] ",
            });
            // Zeilenumbrüche als eingerückte Folgezeilen (parse liest sie zurück)
            for (k, l) in text.split('\n').enumerate() {
                if k == 0 {
                    let plain = |_: &str| false;
                    let first: &dyn Fn(&str) -> bool =
                        if matches!(style, ListStyle::Bullet) { &bullet_opens } else { &plain };
                    escaped(out, l, first);
                } else {
                    out.push('\n');
                    out.push_str(&ind);
                    out.push_str("  ");
                    escaped(out, l, &list_line_opens);
                }
            }
        }
        BlockKind::Quote { text } => {
            color_meta(out, b);
            for (k, l) in text.split('\n').enumerate() {
                if k > 0 {
                    out.push('\n');
                }
                out.push_str("> ");
                escaped(out, l, &quote_opens);
            }
        }
        BlockKind::Divider => out.push_str("---"),
        BlockKind::Image { alt, src } => {
            out.push_str("![");
            out.push_str(alt);
            out.push_str("](");
            out.push_str(src);
            out.push(')');
        }
        BlockKind::Heft { heft_id } => {
            out.push_str(":::heft ");
            out.push_str(heft_id);
        }
        BlockKind::File { src, name } => {
            out.push_str(":::file ");
            out.push_str(src);
            if !name.is_empty() {
                out.push(' ');
                out.push_str(name);
            }
        }
        BlockKind::Code { language, text } => {
            let fence = "`".repeat(fence_len(text));
            out.push_str(&fence);
            out.push_str(or(language, "text"));
            out.push('\n');
            out.push_str(text);
            out.push('\n');
            out.push_str(&fence);
        }
        BlockKind::Math { text } => {
            // Ein `$$` im Text (mit eingefügt) schlösse die Formel, und der Rest der Seite geriete in die nächste.
            let (open, close) = if text.contains("$$") && !text.contains("\\]") { ("\\[", "\\]") } else { ("$$", "$$") };
            out.push_str(open);
            out.push('\n');
            out.push_str(text);
            out.push('\n');
            out.push_str(close);
        }
        BlockKind::Table { rows } => {
            for (ri, row) in rows.iter().enumerate() {
                if ri > 0 {
                    out.push('\n');
                }
                out.push_str("| ");
                for (ci, c) in row.iter().enumerate() {
                    if ci > 0 {
                        out.push_str(" | ");
                    }
                    out.push_str(&c.replace('|', "\\|").replace('\n', " "));
                }
                out.push_str(" |");
                if ri == 0 {
                    out.push_str("\n|");
                    out.push_str(&vec![" --- "; row.len()].join("|"));
                    out.push('|');
                }
            }
        }
        BlockKind::Callout { color, children } => {
            color_meta(out, b);
            out.push_str("> [!");
            out.push_str(or(color, "blue"));
            out.push_str("]\n");
            prefixed(out, &serialize(children), "> ");
        }
        BlockKind::Toggle { summary, open, children } => {
            out.push_str(if *open { "<details open>\n<summary>" } else { "<details>\n<summary>" });
            // Der Titel muss in einer Zeile stehen, sonst findet parse <summary> nicht.
            out.push_str(&summary.replace('\n', " "));
            out.push_str("</summary>\n\n");
            out.push_str(&serialize(children));
            out.push_str("\n</details>");
        }
        BlockKind::Columns { columns } => {
            out.push_str(":::columns\n");
            let cols: Vec<String> = columns.iter().map(|c| serialize(c)).collect();
            out.push_str(&cols.join("\n:::split\n"));
            out.push_str("\n:::end");
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::block::{Block, BlockKind, ListStyle};
    use crate::{parse, serialize};

    /// Zeilen, die parse als Blockanfang lesen würde – als Text müssen sie Text bleiben.
    const TRICKY: &[&str] = &[
        "3. Oktober ist Feiertag", "1) eins", "> 5 Leute", "- x", "* x", "+ x", "# x", "### x", "| a |",
        "| a", "---", ":::split", ":::end", ":::columns", ":::heft h1", ":::file f.pdf Name", "$$", "$$ a $$",
        "\\[x\\]", "```", "```js", "<details>", "</details>", "<DETAILS open>", "![a](b)", "<!--@c:red-->",
        "\\- x", "\\\\- x", "\\3. x", "3\\. x", "12\\) x", "3\\\\. x", "7.5 Prozent", "\\ x", "  - eingerückt", "  \\- eingerückt", "[ ] offen", "[x] fertig",
        "[!red] Titel", "\\[!red] Titel", "normaler Text", "a \\ b", "\\", "`code`",
    ];

    fn roundtrip(kind: BlockKind) {
        let block = Block::new("a".into(), kind);
        let md = serialize(std::slice::from_ref(&block));
        let mut n = 0;
        let back = parse(&md, &mut || {
            n += 1;
            format!("b{n}")
        });
        assert_eq!(back.len(), 1, "{md:?} → {back:?}");
        assert_eq!(back[0].kind, block.kind, "{md:?}");
    }

    #[test]
    fn text_der_wie_markdown_aussieht_bleibt_text() {
        let mut seed = 7u32;
        let mut pick = |k: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) as usize % k
        };
        for _ in 0..3000 {
            let lines: Vec<&str> = (0..1 + pick(4)).map(|_| TRICKY[pick(TRICKY.len())]).collect();
            let text = lines.join("\n");
            roundtrip(BlockKind::Paragraph { text: text.clone() });
            roundtrip(BlockKind::Quote { text: text.clone() });
            // Listen: erste Zeile ohne führende Leerzeichen (parse schneidet sie ab)
            let list = text.trim_start().to_owned();
            for style in [ListStyle::Bullet, ListStyle::Number, ListStyle::Todo { checked: true }] {
                roundtrip(BlockKind::List { style, indent: 1, text: list.clone() });
            }
            roundtrip(BlockKind::Code { language: "md".into(), text: text.clone() });
        }
    }

    #[test]
    fn text_hinter_einem_blockende_bleibt() {
        for (md, want) in [
            ("$$x$$ wobei x > 0\nund mehr", "$$\nx\n$$\n\nwobei x > 0\nund mehr"),
            ("$$\nx\n$$ mit $x$", "$$\nx\n$$\n\nmit $x$"),
            ("$$x$$.", "$$\nx.\n$$"),
            ("```js\na\n```Text danach", "```js\na\n```\n\nText danach"),
            (
                "<details><summary>Lösung</summary>42</details>\n\n# Weiter",
                "<details>\n<summary>Lösung</summary>\n\n42\n</details>\n\n# Weiter",
            ),
            (
                "<details><summary>A</summary><details><summary>B</summary>b</details></details> c",
                "<details>\n<summary>A</summary>\n\n<details>\n<summary>B</summary>\n\nb\n</details>\n</details>\n\nc",
            ),
            (
                "<details open>\n<summary>T</summary> eins\n\nzwei</details>\n\ndrei",
                "<details open>\n<summary>T</summary>\n\neins\n\nzwei\n</details>\n\ndrei",
            ),
        ] {
            assert_eq!(crate::normalize(md), want, "{md:?}");
        }
        // Zweites <summary> ist Text, sonst ersetzte es beim nächsten Laden den Titel.
        let toggle = "<details>\n<summary></summary>\n\n<summary>x</summary>\n</details>";
        assert_eq!(crate::normalize(toggle), toggle);
        // In die Formel mit eingefügte `$$`.
        roundtrip(BlockKind::Math { text: "$$x$$".into() });
    }

    #[test]
    fn zahlen_wie_in_commonmark_geschuetzt() {
        let md = serialize(&[Block::new("a".into(), BlockKind::Paragraph { text: "3. Oktober\n> 5".into() })]);
        assert_eq!(md, "3\\. Oktober\n\\> 5");
    }

    #[test]
    fn leerzeile_im_absatz_zeigt_keinen_backslash() {
        let block = Block::new("a".into(), BlockKind::Paragraph { text: "a\n\n| b\n\n- c".into() });
        let md = serialize(&[block]);
        let back = parse(&md, &mut || "x".into());
        let texts: Vec<String> = back.iter().map(crate::plain_text).collect();
        assert_eq!(texts, ["a", "| b", "- c"]);
    }

    #[test]
    fn bild_mit_klammern_und_toggle_titel() {
        roundtrip(BlockKind::Image { alt: "Foto [1]".into(), src: "https://x.org/Datei_(1).jpg".into() });
        roundtrip(BlockKind::Image { alt: "a".into(), src: "a(b".into() });
        let md = serialize(&[Block::new(
            "t".into(),
            BlockKind::Toggle { summary: "zwei\nZeilen".into(), open: false, children: vec![] },
        )]);
        let back = parse(&md, &mut || "x".into());
        assert!(matches!(&back[0].kind, BlockKind::Toggle { summary, .. } if summary == "zwei Zeilen"), "{md:?}");
    }

    #[test]
    fn alter_vierer_zaun_ohne_ende_schliesst_wie_frueher() {
        let back = parse("````js\ncode\n```\n\nText", &mut || "x".into());
        assert!(matches!(&back[0].kind, BlockKind::Code { language, text } if language == "js" && text == "code"));
        assert_eq!(back.len(), 2);
    }
}

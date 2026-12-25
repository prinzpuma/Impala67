//! Notiz als druckbares HTML-Dokument (PDF-Export), gleich für PWA, Android und iPad: dieselben Blöcke
//! wie im Editor, immer hell, mit Formeln, Diagrammen und Bildern. Eingeklappte Toggles stehen offen da.
//!
//! Formeln setzt KaTeX und Diagramme Mermaid; die App gibt die Skript-Zeilen dafür mit. Fehlen sie
//! (offline), bleibt der Quelltext stehen. `window.printReady` (print.js) meldet, wann gedruckt werden kann.

use crate::block::{Block, BlockKind, HeadingLevel, ListStyle};
use crate::inline::{INLINE_COLORS, InlineKind, InlineRun, inline_runs};
use crate::mime::mime_from_name;
use crate::ops::list_numbers;
use crate::parse::parse;
use std::collections::HashMap;
use std::fmt::Write;

const CSS: &str = include_str!("print.css");
const SCRIPT: &str = include_str!("print.js");

/// RGB der Notizfarben im hellen Design, Reihenfolge wie [`INLINE_COLORS`] (tokens.css).
const RGB: [&str; 8] =
    ["120 119 116", "196 85 77", "203 123 55", "194 147 67", "84 129 100", "72 124 165", "138 103 171", "179 84 136"];

/// Was die App zum Drucken beisteuert.
pub struct PrintOptions<'a> {
    /// Überschrift der Seite (Icon und Titel).
    pub heading: &'a str,
    /// Adresse, unter der die App gespeicherte Bilder ausliefert (`<Basis><ID>`). Ohne: Bilder tragen nur
    /// `data-media="<ID>"`, die App setzt die Quelle selbst.
    pub media_base: Option<&'a str>,
    /// Kopfzeilen für KaTeX bzw. Mermaid; sie landen nur bei Bedarf im Dokument.
    pub math_head: &'a str,
    pub diagram_head: &'a str,
    /// Titel eines eingebetteten Hefts.
    pub heft_title: &'a dyn Fn(&str) -> Option<String>,
}

/// Seiteninhalt als vollständiges HTML-Dokument.
pub fn print_document(markdown: &str, options: &PrintOptions) -> String {
    let mut n = 0u32;
    let blocks = parse(markdown, &mut || {
        n += 1;
        n.to_string()
    });
    let mut w = Writer { html: String::new(), numbers: list_numbers(&blocks).into_iter().collect(), options };
    w.blocks(&blocks);
    let body = w.html;
    let mut head = String::new();
    if body.contains(" data-tex=\"") {
        head += options.math_head;
    }
    if body.contains("<div class=\"diagram-source\">") {
        head += options.diagram_head;
    }
    let heading = esc(options.heading);
    format!(
        "<!DOCTYPE html><html lang=\"de\"><head><meta charset=\"utf-8\"><title>{heading}</title>{head}<style>{CSS}{}</style>\
         </head><body><h1 class=\"title\">{heading}</h1>{body}<script>{SCRIPT}</script></body></html>",
        color_css()
    )
}

fn color_css() -> String {
    let mut css = String::new();
    for (name, rgb) in INLINE_COLORS.iter().zip(RGB) {
        _ = writeln!(css, ".c-{name} {{ color: rgb({rgb}) }} .bg-{name} {{ background: rgb({rgb} / .22) }}");
    }
    css
}

/// Farbname, wenn es ihn gibt: Er landet in einem Klassennamen.
fn color(name: Option<&str>) -> Option<&'static str> {
    let name = name?;
    INLINE_COLORS.iter().find(|c| **c == name).copied()
}

struct Writer<'a> {
    html: String,
    numbers: HashMap<String, u32>,
    options: &'a PrintOptions<'a>,
}

impl Writer<'_> {
    fn blocks(&mut self, blocks: &[Block]) {
        for b in blocks {
            let classes: Vec<String> = color(b.text_color.as_deref())
                .map(|c| format!("c-{c}"))
                .into_iter()
                .chain(color(b.bg_color.as_deref()).map(|c| format!("bg-{c}")))
                .collect();
            if classes.is_empty() {
                self.block(b);
            } else {
                _ = write!(self.html, "<div class=\"{}\">", classes.join(" "));
                self.block(b);
                self.html += "</div>";
            }
        }
    }

    fn block(&mut self, b: &Block) {
        match &b.kind {
            BlockKind::Paragraph { text } | BlockKind::Other { text, .. } => self.wrap("p", text),
            BlockKind::Heading { level, text } => {
                let tag = match level {
                    HeadingLevel::H1 => "h1",
                    HeadingLevel::H2 => "h2",
                    HeadingLevel::H3 => "h3",
                };
                self.wrap(tag, text);
            }
            BlockKind::List { style, indent, text } => self.list_item(&b.id, *style, *indent, text),
            BlockKind::Quote { text } => self.wrap("blockquote", text),
            BlockKind::Divider => self.html += "<hr>",
            BlockKind::Image { alt, src } => self.image(src, alt),
            BlockKind::Heft { heft_id } => {
                let title = (self.options.heft_title)(heft_id).filter(|t| !t.trim().is_empty());
                self.note("Heft", title.as_deref().unwrap_or("Unbenannt"));
            }
            BlockKind::File { src, name } => {
                if mime_from_name(name).is_some_and(|m| m.starts_with("image/")) {
                    self.image(src, name);
                } else {
                    self.note("Datei", if name.is_empty() { src } else { name });
                }
            }
            BlockKind::Code { language, text } => self.code(language, text),
            BlockKind::Math { text } => {
                let tex = esc(text.trim());
                _ = write!(self.html, "<div class=\"tex\" data-tex=\"{tex}\">{tex}</div>");
            }
            BlockKind::Table { rows } => self.table(rows),
            BlockKind::Callout { color: name, children } => {
                _ = write!(self.html, "<div class=\"callout bg-{}\">", color(Some(name)).unwrap_or("blue"));
                self.blocks(children);
                self.html += "</div>";
            }
            BlockKind::Toggle { summary, children, .. } => {
                self.html += "<div class=\"toggle\"><div class=\"sum\">▾ ";
                self.inline(summary);
                self.html += "</div><div class=\"body\">";
                self.blocks(children);
                self.html += "</div></div>";
            }
            BlockKind::Columns { columns } => {
                self.html += "<div class=\"cols\">";
                for column in columns {
                    self.html += "<div class=\"col\">";
                    self.blocks(column);
                    self.html += "</div>";
                }
                self.html += "</div>";
            }
        }
    }

    fn wrap(&mut self, tag: &str, text: &str) {
        _ = write!(self.html, "<{tag}>");
        self.inline(text);
        _ = write!(self.html, "</{tag}>");
    }

    fn list_item(&mut self, id: &str, style: ListStyle, indent: u32, text: &str) {
        let done = style == ListStyle::Todo { checked: true };
        let marker = match style {
            ListStyle::Bullet => "•".to_owned(),
            ListStyle::Number => format!("{}.", self.numbers.get(id).unwrap_or(&1)),
            ListStyle::Todo { checked } => format!("<span class=\"box\">{}</span>", if checked { "✓" } else { "" }),
        };
        let (class, pad) = (if done { "li done" } else { "li" }, indent.min(12) * 24);
        _ = write!(
            self.html,
            "<div class=\"{class}\" style=\"padding-left:{pad}px\"><span class=\"m\">{marker}</span>"
        );
        self.html += "<div class=\"t\">";
        self.inline(text);
        self.html += "</div></div>";
    }

    fn table(&mut self, rows: &[Vec<String>]) {
        self.html += "<table>";
        for (i, row) in rows.iter().enumerate() {
            self.html += "<tr>";
            for cell in row {
                self.wrap(if i == 0 { "th" } else { "td" }, cell);
            }
            self.html += "</tr>";
        }
        self.html += "</table>";
    }

    fn code(&mut self, language: &str, text: &str) {
        match language.trim().to_lowercase().as_str() {
            "mermaid" => _ = write!(self.html, "<div class=\"diagram-source\">{}</div>", esc(text)),
            // Als Bild: Skripte und Nachladen im SVG sind damit wirkungslos.
            "svg" if text.trim_start().starts_with("<svg") => {
                let mut svg = text.trim().to_owned();
                if !svg.contains("xmlns=") {
                    svg.insert_str(4, " xmlns=\"http://www.w3.org/2000/svg\"");
                }
                let data = percent_encode(&svg);
                _ = write!(
                    self.html,
                    "<div class=\"diagram\"><img alt=\"\" src=\"data:image/svg+xml;charset=utf-8,{data}\"></div>"
                );
            }
            _ => _ = write!(self.html, "<pre>{}</pre>", esc(text)),
        }
    }

    fn note(&mut self, kind: &str, name: &str) {
        _ = write!(self.html, "<div class=\"file\">{kind}: {}</div>", esc(name));
    }

    fn image(&mut self, src: &str, alt: &str) {
        let lower = src.to_ascii_lowercase();
        let source = if ["img:", "file:", "blob:"].iter().any(|p| lower.starts_with(p)) {
            // Altformat `blob:<uuid>` ist unter der bloßen UUID gespeichert.
            let id = src.strip_prefix("blob:").unwrap_or(src);
            match self.options.media_base {
                Some(base) => format!("src=\"{}\"", esc(&format!("{base}{}", percent_encode(id)))),
                None => format!("data-media=\"{}\"", esc(id)),
            }
        } else if ["https:", "http:", "data:image/"].iter().any(|p| lower.starts_with(p)) {
            format!("src=\"{}\"", esc(src))
        } else {
            return self.note("Bild", if alt.is_empty() { src } else { alt });
        };
        _ = write!(self.html, "<figure><img alt=\"{}\" {source}>", esc(alt));
        if !alt.trim().is_empty() {
            _ = write!(self.html, "<figcaption>{}</figcaption>", esc(alt));
        }
        self.html += "</figure>";
    }

    fn inline(&mut self, text: &str) {
        let units: Vec<u16> = text.encode_utf16().collect();
        for run in inline_runs(text) {
            if run.kind != InlineKind::Marker {
                let part = String::from_utf16_lossy(&units[run.start as usize..run.end as usize]);
                self.run(&run, &esc(&part));
            }
        }
    }

    fn run(&mut self, run: &InlineRun, text: &str) {
        if run.kind == InlineKind::Math {
            _ = write!(self.html, "<span data-tex=\"{text}\">{text}</span>");
            return;
        }
        let st = &run.style;
        let mut tags: Vec<(&str, String)> = Vec::new();
        if let Some(href) = &st.link {
            let lower = href.trim_start().to_ascii_lowercase();
            if ["http:", "https:", "mailto:", "tel:"].iter().any(|p| lower.starts_with(p)) {
                tags.push(("a", format!(" href=\"{}\"", esc(href))));
            } else {
                // Seiten- und Wiki-Links führen nur in der App irgendwohin.
                tags.push(("span", " class=\"link\"".to_owned()));
            }
        }
        for (on, tag) in [(st.bold, "b"), (st.italic, "i"), (st.strike, "s"), (st.underline, "u"), (st.code, "code")] {
            if on {
                tags.push((tag, String::new()));
            }
        }
        if let Some(c) = color(st.color.as_deref()) {
            tags.push(("span", format!(" class=\"c-{c}\"")));
        }
        if let Some(c) = color(st.bg.as_deref()) {
            tags.push(("span", format!(" class=\"hl bg-{c}\"")));
        }
        for (tag, attrs) in &tags {
            _ = write!(self.html, "<{tag}{attrs}>");
        }
        self.html += &text.replace('\n', "<br>");
        for (tag, _) in tags.iter().rev() {
            _ = write!(self.html, "</{tag}>");
        }
    }
}

pub(crate) fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            _ => out.push(c),
        }
    }
    out
}

/// Wie JS `encodeURIComponent`, nur strenger (auch `!'()*`).
pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            _ = write!(out, "%{b:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(md: &str) -> String {
        let doc = document(md, Some("https://x/"));
        let from = doc.find("</h1>").unwrap() + 5;
        doc[from..doc.rfind("<script>").unwrap()].to_owned()
    }

    fn document(md: &str, media_base: Option<&str>) -> String {
        let heft_title = |id: &str| (id == "h1").then(|| "Analysis".to_owned());
        let options = PrintOptions {
            heading: "A & B",
            media_base,
            math_head: "<!--M-->",
            diagram_head: "<!--D-->",
            heft_title: &heft_title,
        };
        print_document(md, &options)
    }

    #[test]
    fn text_and_lists() {
        assert_eq!(body("Hallo **du** <b>\nda"), "<p>Hallo <b>du</b> &lt;b&gt;<br>da</p>");
        assert_eq!(
            body("1. a\n2. b"),
            "<div class=\"li\" style=\"padding-left:0px\"><span class=\"m\">1.</span><div class=\"t\">a</div></div>\
             <div class=\"li\" style=\"padding-left:0px\"><span class=\"m\">2.</span><div class=\"t\">b</div></div>"
        );
        assert!(body("- [x] fertig").contains("li done"));
        assert!(
            body("[[Zelle]] [w](https://a.de/?a&b)")
                .contains("<span class=\"link\">Zelle</span> <a href=\"https://a.de/?a&amp;b\">w</a>")
        );
    }

    #[test]
    fn heads_only_when_needed() {
        let plain = document("$x", None);
        assert!(!plain.contains("<!--M-->") && !plain.contains("<!--D-->"));
        let math = document("Es gilt $a<b$.", None);
        assert!(math.contains("<!--M-->") && math.contains("<span data-tex=\"a&lt;b\">a&lt;b</span>"));
        assert!(document("```mermaid\ngraph TD\n```", None).contains("<!--D-->"));
        assert!(plain.contains("<title>A &amp; B</title>"));
    }

    #[test]
    fn media() {
        assert!(
            body("![Bild](img:a/b)")
                .contains("<img alt=\"Bild\" src=\"https://x/img%3Aa%2Fb\"><figcaption>Bild</figcaption>")
        );
        assert!(document("![](img:a)", None).contains("<img alt=\"\" data-media=\"img:a\">"));
        assert_eq!(body(":::file file:1 Skript.pdf"), "<div class=\"file\">Datei: Skript.pdf</div>");
        assert!(body(":::file file:1 Foto.png").contains("src=\"https://x/file%3A1\""));
        assert_eq!(body(":::heft h1"), "<div class=\"file\">Heft: Analysis</div>");
        assert!(
            body("```svg\n<svg onload=\"x\"/>\n```").contains("src=\"data:image/svg+xml;charset=utf-8,%3Csvg%20xmlns")
        );
    }
}

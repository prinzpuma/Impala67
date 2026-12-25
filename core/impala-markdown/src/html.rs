//! Freies Markdown (Chat, Karteikarten, Verlauf, Tagesartikel) als HTML für die PWA – mit denselben
//! Regeln für Blöcke und Text wie Editor und native Apps.
//!
//! Sicher durch Aufbau: Alles aus dem Text wird maskiert, Tags und Attribute stehen nur hier; Adressen
//! gehen durch [`is_safe_href`]. Formeln bleiben Quelltext zwischen `\(…\)` bzw. `$$…$$` (setzt KaTeX),
//! Code trägt `language-…` (färbt highlight.js, Mermaid zeichnet).

use crate::block::{Block, BlockKind, HeadingLevel, ListStyle};
use crate::card::lay_out;
use crate::inline::{INLINE_COLORS, InlineKind, InlineRun, inline_runs, is_safe_href};
use crate::js::find_ci;
use crate::parse::parse_numbered;
use crate::print::esc;
use std::collections::HashMap;
use std::fmt::Write;

pub fn html(md: &str) -> String {
    let mut w = Writer::default();
    w.markdown(&lay_out(md));
    w.html
}

#[derive(Default)]
struct Writer {
    html: String,
    ids: u32,
    numbers: HashMap<String, u32>,
}

/// Offene Liste: Einrückung und Art.
struct Open {
    indent: u32,
    tag: &'static str,
}

fn color(name: Option<&str>) -> Option<&'static str> {
    let name = name?;
    INLINE_COLORS.iter().find(|c| **c == name).copied()
}

impl Writer {
    fn markdown(&mut self, md: &str) {
        let mut n = self.ids;
        let (blocks, numbers) = parse_numbered(md, &mut || {
            n += 1;
            n.to_string()
        });
        self.ids = n;
        self.numbers.extend(numbers);
        self.blocks(&blocks);
    }

    fn blocks(&mut self, blocks: &[Block]) {
        let mut open: Vec<Open> = Vec::new();
        for b in blocks {
            let class = [("c-", &b.text_color), ("hl-", &b.bg_color)]
                .iter()
                .filter_map(|(prefix, c)| color(c.as_deref()).map(|c| format!("{prefix}{c}")))
                .collect::<Vec<_>>()
                .join(" ");
            if let BlockKind::List { style, indent, text } = &b.kind {
                self.list_item(&mut open, b, *style, *indent, text, &class);
                continue;
            }
            self.close_lists(&mut open, None);
            if class.is_empty() {
                self.block(b);
            } else {
                _ = write!(self.html, "<div class=\"{class}\">");
                self.block(b);
                self.html += "</div>";
            }
        }
        self.close_lists(&mut open, None);
    }

    /// Listen schließen, die tiefer als `keep` stehen (`None`: alle).
    fn close_lists(&mut self, open: &mut Vec<Open>, keep: Option<u32>) {
        while let Some(o) = open.pop_if(|o| keep.is_none_or(|k| o.indent > k)) {
            _ = write!(self.html, "</li></{}>", o.tag);
        }
    }

    fn list_item(&mut self, open: &mut Vec<Open>, b: &Block, style: ListStyle, indent: u32, text: &str, class: &str) {
        let number = self.numbers.get(&b.id).copied();
        let tag = if style == ListStyle::Number { "ol" } else { "ul" };
        self.close_lists(open, Some(indent));
        if let Some(o) = open.pop_if(|o| o.indent == indent && o.tag != tag) {
            _ = write!(self.html, "</li></{}>", o.tag);
        }
        if open.last().is_some_and(|o| o.indent == indent) {
            self.html += "</li>";
        } else {
            match number {
                Some(n) if n != 1 => _ = write!(self.html, "<ol start=\"{n}\">"),
                _ => _ = write!(self.html, "<{tag}>"),
            }
            open.push(Open { indent, tag });
        }
        let todo = matches!(style, ListStyle::Todo { .. });
        let class = [if todo { "md-todo" } else { "" }, class].join(" ");
        match class.trim() {
            "" => self.html += "<li>",
            c => _ = write!(self.html, "<li class=\"{c}\">"),
        }
        if let ListStyle::Todo { checked } = style {
            self.html += if checked { "<input type=\"checkbox\" disabled checked> " } else { "<input type=\"checkbox\" disabled> " };
        }
        self.inline(text);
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
            BlockKind::List { .. } => {} // siehe `blocks`
            // KI-Antworten setzen Listen und Code in Zitate.
            BlockKind::Quote { text } => {
                self.html += "<blockquote>";
                self.markdown(text);
                self.html += "</blockquote>";
            }
            BlockKind::Divider => self.html += "<hr>",
            BlockKind::Image { alt, src } => self.image(src, alt),
            BlockKind::Heft { .. } => self.html += "<p class=\"md-file\">Heft</p>",
            BlockKind::File { src, name } => {
                _ = write!(self.html, "<p class=\"md-file\">Datei: {}</p>", esc(if name.is_empty() { src } else { name }));
            }
            BlockKind::Code { language, text } => {
                // Ohne Sprache schreibt der Parser „text“; dann rät highlight.js wie bisher.
                let lang: String = language.chars().take_while(|c| c.is_alphanumeric() || "+-#_.".contains(*c)).collect();
                match lang.as_str() {
                    "" | "text" => self.html += "<pre><code>",
                    l => _ = write!(self.html, "<pre><code class=\"language-{l}\">"),
                }
                _ = write!(self.html, "{}\n</code></pre>", esc(text));
            }
            BlockKind::Math { text } => _ = write!(self.html, "<p>$${}$$</p>", esc(text)),
            BlockKind::Table { rows } => self.table(rows),
            BlockKind::Callout { color: name, children } => {
                _ = write!(self.html, "<div class=\"md-callout blk-callout-{}\">", color(Some(name)).unwrap_or("blue"));
                self.blocks(children);
                self.html += "</div>";
            }
            BlockKind::Toggle { summary, open, children } => {
                self.html += if *open { "<details open><summary>" } else { "<details><summary>" };
                self.inline(summary);
                self.html += "</summary>";
                self.blocks(children);
                self.html += "</details>";
            }
            BlockKind::Columns { columns } => {
                self.html += "<div class=\"md-cols\">";
                for column in columns {
                    self.html += "<div>";
                    self.blocks(column);
                    self.html += "</div>";
                }
                self.html += "</div>";
            }
        }
    }

    fn wrap(&mut self, tag: &str, text: &str) {
        _ = write!(self.html, "<{tag}>");
        self.inline(text.trim());
        _ = write!(self.html, "</{tag}>");
    }

    fn table(&mut self, rows: &[Vec<String>]) {
        self.html += "<table>";
        for (i, row) in rows.iter().enumerate() {
            self.html += match i {
                0 => "<thead><tr>",
                1 => "<tbody><tr>",
                _ => "<tr>",
            };
            for cell in row {
                self.wrap(if i == 0 { "th" } else { "td" }, &cell_lines(cell));
            }
            self.html += if i == 0 { "</tr></thead>" } else { "</tr>" };
        }
        self.html += if rows.len() > 1 { "</tbody></table>" } else { "</table>" };
    }

    fn image(&mut self, src: &str, alt: &str) {
        let lower = src.to_ascii_lowercase();
        // `img:` löst hydrateImages in render.js auf.
        let shown = ["img:", "https:", "http:", "data:image/", "blob:"].iter().any(|p| lower.starts_with(p));
        if shown {
            _ = write!(self.html, "<p><img src=\"{}\" alt=\"{}\"></p>", esc(src), esc(alt));
        } else {
            _ = write!(self.html, "<p class=\"md-file\">Bild: {}</p>", esc(if alt.is_empty() { src } else { alt }));
        }
    }

    fn inline(&mut self, text: &str) {
        let units: Vec<u16> = text.encode_utf16().collect();
        let part = |r: &InlineRun| String::from_utf16_lossy(&units[r.start as usize..r.end as usize]);
        for run in inline_runs(text) {
            if run.kind != InlineKind::Marker {
                self.run(&run, &part(&run));
            }
        }
    }

    fn run(&mut self, run: &InlineRun, text: &str) {
        let st = &run.style;
        let mut tags: Vec<(&str, String)> = Vec::new();
        if let Some(href) = &st.link {
            if let Some(title) = href.strip_prefix("wiki:") {
                tags.push(("a", format!(" href=\"#\" data-wiki=\"{}\"", esc(title))));
            } else if is_safe_href(href) {
                tags.push(("a", format!(" href=\"{}\"", esc(href))));
            }
        }
        for (on, tag) in [(st.bold, "strong"), (st.italic, "em"), (st.strike, "del"), (st.underline, "u"), (st.code, "code")] {
            if on {
                tags.push((tag, String::new()));
            }
        }
        if let Some(c) = color(st.color.as_deref()) {
            tags.push(("span", format!(" class=\"c-{c}\"")));
        }
        match color(st.bg.as_deref()) {
            Some("yellow") => tags.push(("mark", String::new())),
            Some(c) => tags.push(("span", format!(" class=\"hl-{c}\""))),
            None => {}
        }
        for (tag, attrs) in &tags {
            _ = write!(self.html, "<{tag}{attrs}>");
        }
        if run.kind == InlineKind::Math {
            _ = write!(self.html, "\\({}\\)", esc(text));
        } else if st.code {
            self.html += &no_math(&esc(text));
        } else if st.link.is_some() {
            self.html += &shown(text);
        } else {
            self.auto_links(text);
        }
        for (tag, _) in tags.iter().rev() {
            _ = write!(self.html, "</{tag}>");
        }
    }

    /// Text; nackte Web-Adressen (auch `<https://…>`) werden Links.
    fn auto_links(&mut self, text: &str) {
        let mut rest = text;
        while let Some(at) = next_url(rest) {
            let url = url_at(&rest[at..]);
            let bracket = rest[..at].ends_with('<') && rest[at + url.len()..].starts_with('>');
            self.html += &shown(&rest[..at - usize::from(bracket)]);
            _ = write!(self.html, "<a href=\"{0}\">{0}</a>", esc(url));
            rest = &rest[at + url.len() + usize::from(bracket)..];
        }
        self.html += &shown(rest);
    }
}

/// Beginn der nächsten Web-Adresse, die nicht mitten in einem Wort steht.
fn next_url(s: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(k) = s[from..].find("http") {
        let at = from + k;
        let tail = &s[at..];
        let host = tail.strip_prefix("https://").or_else(|| tail.strip_prefix("http://"));
        let word = s[..at].ends_with(char::is_alphanumeric);
        if !word && host.is_some_and(|h| h.starts_with(char::is_alphanumeric)) {
            return Some(at);
        }
        from = at + 4;
    }
    None
}

/// Adresse am Anfang von `s`, ohne Satzzeichen am Ende und ohne die schließende Klammer drumherum.
fn url_at(s: &str) -> &str {
    let mut url = &s[..s.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"')).unwrap_or(s.len())];
    while let Some(c) = url.chars().next_back() {
        let drop = match c {
            ')' => url.matches(')').count() > url.matches('(').count(),
            _ => ".,;:!?'*_]“”".contains(c),
        };
        if !drop {
            break;
        }
        url = &url[..url.len() - c.len_utf8()];
    }
    url
}

/// `<br>` in Tabellenzellen ist ein Zeilenumbruch.
fn cell_lines(cell: &str) -> String {
    let mut out = String::with_capacity(cell.len());
    let mut from = 0;
    while let Some(at) = find_ci(cell, "<br", from) {
        let Some(end) = cell[at..].find('>') else { break };
        out.push_str(&cell[from..at]);
        out.push('\n');
        from = at + end + 1;
    }
    out.push_str(&cell[from..]);
    out
}

/// Text maskiert: `\*` ohne den Schrägstrich, Zeilenumbrüche als `<br>`, HTML-Zeichen wie `&rarr;` bleiben.
fn shown(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek().is_some_and(|n| n.is_ascii_punctuation() || *n == '\n') {
            continue;
        }
        plain.push(c);
    }
    let mut out = String::with_capacity(plain.len() + 16);
    let mut rest = plain.as_str();
    while let Some(at) = rest.find('&') {
        out += &esc(&rest[..at]);
        let end = rest[at + 1..].find(|c: char| !c.is_ascii_alphanumeric() && c != '#').map_or(rest.len(), |k| at + 1 + k);
        if end > at + 2 && rest[end..].starts_with(';') {
            out += &rest[at..=end];
            rest = &rest[end + 1..];
        } else {
            out += "&amp;";
            rest = &rest[at + 1..];
        }
    }
    out += &esc(rest);
    no_math(&out).replace('\n', "<br>")
}

/// Ein `$`, das keine Formel ist („5 $ und 6 $“), steht für sich: KaTeX sucht nur in zusammenhängendem Text.
fn no_math(html: &str) -> String {
    html.replace('$', "<span>$</span>").replace("\\(", "\\<span>(</span>").replace("\\[", "\\<span>[</span>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text() {
        assert_eq!(html("Hallo **du *da* dort** <x>\nneu"), "<p>Hallo <strong>du </strong><strong><em>da</em></strong><strong> dort</strong> &lt;x&gt;<br>neu</p>");
        assert_eq!(html("==a== {red}b{/} ~~c~~ `d*e*`"), "<p><mark>a</mark> <span class=\"c-red\">b</span> <del>c</del> <code>d*e*</code></p>");
        assert_eq!(html("1 \\* 2 &rarr; a & b"), "<p>1 * 2 &rarr; a &amp; b</p>");
        assert_eq!(html("#### Tief"), "<h3>Tief</h3>");
    }

    #[test]
    fn listen() {
        assert_eq!(html("- a\n  - b\n- c"), "<ul><li>a<ul><li>b</li></ul></li><li>c</li></ul>");
        assert_eq!(html("1. a\n   - b\n2. c"), "<ol><li>a<ul><li>b</li></ul></li><li>c</li></ol>");
        assert_eq!(
            html("1. a\n   ```py\n   x\n   ```\n2. b"),
            "<ol><li>a</li></ol><pre><code class=\"language-py\">x\n</code></pre><ol start=\"2\"><li>b</li></ol>"
        );
        assert_eq!(html("- [x] f"), "<ul><li class=\"md-todo\"><input type=\"checkbox\" disabled checked> f</li></ul>");
        assert_eq!(html("- a\n1. b"), "<ul><li>a</li></ul><ol><li>b</li></ol>");
    }

    #[test]
    fn links() {
        assert_eq!(html("Siehe (https://a.de/x_(y)?b&c)."), "<p>Siehe (<a href=\"https://a.de/x_(y)?b&amp;c\">https://a.de/x_(y)?b&amp;c</a>).</p>");
        assert_eq!(html("[w](https://a.de) [[Zelle]]"), "<p><a href=\"https://a.de\">w</a> <a href=\"#\" data-wiki=\"Zelle\">Zelle</a></p>");
        assert_eq!(html("<https://a.de>"), "<p><a href=\"https://a.de\">https://a.de</a></p>");
    }

    #[test]
    fn formeln() {
        assert_eq!(html("Es gilt $a<b$."), "<p>Es gilt \\(a&lt;b\\).</p>");
        assert_eq!(html("$$\nx\n$$"), "<p>$$x$$</p>");
        assert_eq!(html("nur 5 $"), "<p>nur 5 <span>$</span></p>");
    }

    #[test]
    fn formeln_in_tabellen() {
        assert!(html("|a|b|\n|-|-|\n|$|x|$|$\\|y\\|$|").contains("<td>\\(|x|\\)</td><td>\\(\\|y\\|\\)</td>"));
    }

    #[test]
    fn nichts_fremdes_wird_html() {
        for md in [
            "<script>alert(1)</script>",
            "<img src=\"x\" onerror=\"alert(1)\">",
            "[a](javascript:alert(1))",
            "![\"onload=x](https://a.de/\"onerror=\"x)",
            "[[\"><script>]]",
            "<a href=\"javascript:x\">k</a>",
            "```\"><script>\n</code><script>\n```",
            "| <script> |\n|---|\n| <img onerror=x> |",
            "<details><summary><script>x</script></summary>\n<iframe>\n</details>",
            "&lt;script&gt;",
        ] {
            let h = html(md);
            let lower = h.to_ascii_lowercase();
            assert!(!lower.contains("<script") && !lower.contains("<iframe") && !lower.contains("=\"javascript"), "{md} → {h}");
            for tag in h.split('<').skip(1).filter_map(|t| t.split('>').next()) {
                assert!(!tag.replace("&quot;", "").contains(" onerror") && !tag.contains(" onload"), "{md} → {h}");
            }
        }
    }

    #[test]
    fn bloecke_der_notizen() {
        assert_eq!(html("> [!red] Achtung"), "<div class=\"md-callout blk-callout-red\"><p>Achtung</p></div>");
        assert_eq!(html("> - a\n> - b"), "<blockquote><ul><li>a</li><li>b</li></ul></blockquote>");
        assert_eq!(html("|a|b|\n|-|-|\n|1<br>2|3|"), "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>1<br>2</td><td>3</td></tr></tbody></table>");
        assert_eq!(html("![Netz](img:a)"), "<p><img src=\"img:a\" alt=\"Netz\"></p>");
    }
}

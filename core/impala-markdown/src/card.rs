//! Karteikarten: Die PWA zeigt Kartentext als freies Markdown (`marked`), in dem Bilder, `$$…$$` und
//! einfaches HTML mitten im Satz stehen dürfen. Der Block-Parser kennt sie nur als eigene Zeile; hier
//! wird die Karte dafür zurechtgelegt. Nur zur Anzeige – gespeichert wird immer der Originaltext.

use crate::block::Block;
use crate::display::{emphasis, plain_lines};
use crate::js::{collapse_ws, find_ci, trim};
use crate::parse::{FENCE, image, parse};
use crate::tex::{script, tex_text};
use crate::text::strip_marks;

/// Kartenseite als Blöcke.
pub fn card_blocks(md: &str, uid: &mut dyn FnMut() -> String) -> Vec<Block> {
    parse(&lay_out(md), uid)
}

/// Kartenseite als eine lesbare Zeile (Listen, Suche, Sortierung): Formeln als Text, Bilder mit
/// ihrem Namen, sonst „Bild“.
pub fn card_line(md: &str) -> String {
    let mut out = String::with_capacity(md.len());
    let mut text = String::new();
    for part in Parts::new(&lay_out(md)) {
        let shown = match part {
            Part::Text(t) | Part::Code(t) => {
                text.push_str(t);
                continue;
            }
            Part::Math { tex, .. } => tex_text(tex),
            Part::Image(line) => match image(line) {
                Some((alt, _)) if !trim(alt).is_empty() => alt.to_owned(),
                _ => "Bild".to_owned(),
            },
        };
        out.push_str(&strip_marks(&std::mem::take(&mut text)));
        out.push_str(&shown);
    }
    out.push_str(&strip_marks(&text));
    trim(&collapse_ws(&out)).to_owned()
}

enum Part<'a> {
    Text(&'a str),
    /// Code samt Backticks: bleibt, wie er ist.
    Code(&'a str),
    Math {
        raw: &'a str,
        tex: &'a str,
        display: bool,
    },
    Image(&'a str),
}

/// Zerlegt Markdown lückenlos; Formeln und Bilder zählen in Code nicht.
struct Parts<'a> {
    rest: &'a str,
    /// Steht `rest` am Zeilenanfang? Nur dort beginnt ein Code-Zaun.
    line_start: bool,
}

impl<'a> Parts<'a> {
    fn new(s: &'a str) -> Self {
        Parts { rest: s, line_start: true }
    }

    fn advance(&mut self, len: usize) -> &'a str {
        let (done, rest) = self.rest.split_at(len);
        self.line_start = done.ends_with('\n');
        self.rest = rest;
        done
    }
}

impl<'a> Iterator for Parts<'a> {
    type Item = Part<'a>;

    fn next(&mut self) -> Option<Part<'a>> {
        let s = self.rest;
        if s.is_empty() {
            return None;
        }
        let mut at = 0;
        while let Some(i) = s[at..].find(['`', '$', '\\', '!']) {
            at += i;
            let line_start = if at == 0 { self.line_start } else { s[..at].ends_with('\n') };
            if let Some((part, len)) = special(&s[at..], line_start) {
                if at > 0 {
                    return Some(Part::Text(self.advance(at)));
                }
                self.advance(len);
                return Some(part);
            }
            // `\$` und `\\` sind Text: das maskierte Zeichen überspringen.
            at += 1;
            if s.as_bytes()[at - 1] == b'\\' {
                at += s[at..].chars().next().map_or(0, char::len_utf8);
            }
        }
        Some(Part::Text(self.advance(s.len())))
    }
}

fn special(s: &str, line_start: bool) -> Option<(Part<'_>, usize)> {
    if line_start && s.starts_with(FENCE) {
        let ticks = s.len() - s.trim_start_matches('`').len();
        let end = s[ticks..].find(&format!("\n{}", &s[..ticks])).map_or(s.len(), |i| 2 * ticks + i + 1);
        return Some((Part::Code(&s[..end]), end));
    }
    if let Some(rest) = s.strip_prefix('`') {
        let end = rest.find(['`', '\n']).filter(|&i| rest.as_bytes()[i] == b'`')? + 2;
        return Some((Part::Code(&s[..end]), end));
    }
    if s.starts_with("![") {
        let close = s.find("](")?;
        let mut depth = 0usize;
        for (i, c) in s[close + 1..].char_indices() {
            match c {
                '\n' => return None,
                '(' => depth += 1,
                ')' if depth == 1 => {
                    let end = close + 1 + i + 1;
                    image(&s[..end])?;
                    return Some((Part::Image(&s[..end]), end));
                }
                ')' => depth -= 1,
                _ => {}
            }
        }
        return None;
    }
    for (open, close, display) in [("$$", "$$", true), ("\\[", "\\]", true), ("\\(", "\\)", false), ("$", "$", false)] {
        let Some(rest) = s.strip_prefix(open) else { continue };
        let Some(end) = rest.find(close) else { continue };
        let tex = &rest[..end];
        let len = open.len() + end + close.len();
        if !trim(tex).is_empty() && (display || !tex.contains('\n')) && !(open == "$" && tex.ends_with('\\')) {
            return Some((Part::Math { raw: &s[..len], tex, display }, len));
        }
    }
    None
}

/// Abgesetzte Formeln und Bilder auf eigene Zeilen, HTML in Markdown.
pub(crate) fn lay_out(md: &str) -> String {
    let mut out = String::with_capacity(md.len() + 16);
    // Nach einem Block auf eigener Zeile geht der Satz auf der nächsten weiter.
    let mut broke = false;
    let md = plain_lines(&md.replace("\r\n", "\n"));
    for part in Parts::new(&md) {
        let line = out.rsplit('\n').next().unwrap_or("").trim_start();
        // In Tabellenzellen und Zitaten gibt es keine eigene Zeile.
        let bound = !broke && line.starts_with(['|', '>']);
        let own_line = match &part {
            Part::Math { tex, display: true, .. } => Some(format!("$$\n{}\n$$", trim(tex))),
            Part::Image(raw) => Some((*raw).to_owned()),
            _ => None,
        };
        match (own_line, part) {
            (Some(_), Part::Math { tex, .. }) if bound => {
                out.push_str(&in_row(&format!("${}$", collapse_ws(trim(tex))), line));
            }
            (Some(block), _) if !bound => {
                let kept = out.trim_end_matches([' ', '\t']).len();
                out.truncate(kept);
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(&block);
                broke = true;
            }
            (_, part) => {
                let text = match part {
                    Part::Math { raw, .. } => in_row(raw, line),
                    Part::Text(t) => emphasis(&html_to_markdown(t)),
                    Part::Code(raw) | Part::Image(raw) => raw.to_owned(),
                };
                let text = if broke { text.trim_start_matches([' ', '\t']) } else { &text };
                if text.is_empty() {
                    continue;
                }
                if broke && !text.starts_with('\n') {
                    out.push('\n');
                }
                broke = false;
                out.push_str(text);
            }
        }
    }
    out
}

/// Formel in einer Tabellenzeile: Der Strich in `$|x|$` trennt keine Zellen.
fn in_row(math: &str, line: &str) -> String {
    if line.starts_with('|') { math.replace('|', "\\|") } else { math.to_owned() }
}

/// Einfaches HTML (Importe, KI-Text) als Markdown. Was der Block-Parser selbst kennt (`<u>`,
/// `<details>`, Kommentare) und Unbekanntes bleibt stehen.
fn html_to_markdown(s: &str) -> String {
    if !s.contains(['<', '&']) {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(['<', '&']) {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let line = out.rsplit('\n').next().unwrap_or("").trim_start();
        let cell = line.starts_with('|');
        match tag(rest, cell).or_else(|| entity(rest)) {
            Some((text, len)) => {
                out.push_str(&text);
                rest = &rest[len..];
            }
            None => {
                out.push_str(&rest[..1]);
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn tag(s: &str, cell: bool) -> Option<(String, usize)> {
    let inner = s.strip_prefix('<')?;
    // Kommentare zeigt niemand an; `<!--@c:…-->` ist die Farbe des nächsten Blocks.
    if inner.starts_with("!--") && !inner.starts_with("!--@c:") {
        return Some((String::new(), s.find("-->")? + 3));
    }
    let end = inner.find('>')?;
    let body = &inner[..end];
    let name = body.trim_start_matches('/');
    let name = name[..name.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(name.len())].to_ascii_lowercase();
    let len = end + 2;
    let closing = body.starts_with('/');
    let text = match name.as_str() {
        // Zeilenumbrüche in Zellen löst die Tabelle selbst auf.
        "br" if cell => return None,
        "p" | "div" | "ul" | "ol" if cell => String::new(),
        "br" | "p" | "div" | "ul" | "ol" => "\n".to_owned(),
        "li" => if closing { "" } else { "\n- " }.to_owned(),
        "tr" => if closing { "" } else { "\n|" }.to_owned(),
        "td" | "th" => if closing { "|" } else { "" }.to_owned(),
        "hr" => "\n---\n".to_owned(),
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" if closing => "\n".to_owned(),
        "h1" | "h2" | "h3" => format!("\n{} ", "#".repeat(usize::from(name.as_bytes()[1] - b'0'))),
        "h4" | "h5" | "h6" => "\n### ".to_owned(),
        "s" | "del" | "strike" => "~~".to_owned(),
        "mark" => "==".to_owned(),
        "kbd" | "code" => "`".to_owned(),
        "table" | "tbody" | "thead" => "\n".to_owned(),
        "a" if !closing => {
            let close = find_ci(s, "</a>", len)?;
            return Some((format!("[{}]({})", &s[len..close], attribute(body, "href")?), close + 4));
        }
        "b" | "strong" => "**".to_owned(),
        "i" | "em" => "*".to_owned(),
        "sub" | "sup" if !closing => {
            let close = find_ci(s, &format!("</{name}>"), len)?;
            return Some((script(&s[len..close], name == "sup"), close + name.len() + 3));
        }
        "img" => format!("\n![]({})\n", attribute(body, "src")?),
        "span" | "font" | "small" | "center" => String::new(),
        _ => return None,
    };
    Some((text, len))
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let at = find_ci(tag, &format!("{name}="), 0)? + name.len() + 1;
    let quote = tag[at..].chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let value = tag[at + 1..].split(quote).next()?;
    (!value.is_empty() && !value.contains(char::is_whitespace)).then_some(value)
}

fn entity(s: &str) -> Option<(String, usize)> {
    [("&nbsp;", " "), ("&amp;", "&"), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\"")]
        .iter()
        .find(|(e, _)| s.starts_with(e))
        .map(|(e, t)| ((*t).to_owned(), e.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::BlockKind;

    fn show(md: &str) -> Vec<String> {
        card_blocks(md, &mut String::new)
            .into_iter()
            .map(|b| match b.kind {
                BlockKind::Paragraph { text } => format!("p:{text}"),
                BlockKind::Math { text } => format!("f:{text}"),
                BlockKind::Image { alt, src } => format!("b:{alt}|{src}"),
                BlockKind::Quote { text } => format!("q:{text}"),
                BlockKind::Code { text, .. } => format!("c:{text}"),
                other => format!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn formeln_und_bilder_mitten_im_satz() {
        assert_eq!(show("Es gilt $$x^2$$ immer"), ["p:Es gilt", "f:x^2", "p:immer"]);
        assert_eq!(show("Siehe ![Netz](img:a) und \\[a\\]"), ["p:Siehe", "b:Netz|img:a", "p:und", "f:a"]);
        assert_eq!(show("$$\na\nb\n$$"), ["f:a\nb"]);
        assert_eq!(show("![](img:a)![](img:b)"), ["b:|img:a", "b:|img:b"]);
        assert_eq!(show("Bei $x<b>y$ gilt"), ["p:Bei $x<b>y$ gilt"]);
        assert_eq!(show("> Zitat $$x$$"), ["q:Zitat $x$"]);
    }

    #[test]
    fn code_und_maskiertes_bleiben() {
        assert_eq!(show("`$$x$$` und 5 \\$"), ["p:`$$x$$` und 5 \\$"]);
        assert_eq!(show("```\n$$x$$ <br>\n```"), ["c:$$x$$ <br>"]);
        assert_eq!(show("a ! b $ c \\"), ["p:a ! b $ c \\"]);
    }

    #[test]
    fn einfaches_html() {
        assert_eq!(show("<b>A</b> &amp; H<sub>2</sub>O"), ["p:**A** & H₂O"]);
        assert_eq!(show("<div>eins</div><div>zwei</div>"), ["p:eins", "p:zwei"]);
        assert_eq!(show("a < b und <u>c</u>"), ["p:a < b und <u>c</u>"]);
        assert_eq!(show("<img src=\"img:a\">"), ["b:|img:a"]);
    }

    #[test]
    fn eine_zeile_fuer_listen() {
        assert_eq!(card_line("**Leistung** ist $P = \\frac{U^2}{R} \\cdot 2$?"), "Leistung ist P = U²/R · 2?");
        assert_eq!(card_line("$$\\sqrt{a+b} \\le \\Omega_{max}$$"), "√(a+b) ≤ Ωₘₐₓ");
        assert_eq!(card_line("![](img:a) Was ist das?"), "Bild Was ist das?");
        assert_eq!(card_line("**==[…]==** {red}rot{/} [[Zelle]] [Link](https://x.de)"), "[…] rot Zelle Link");
        assert_eq!(card_line("$e^{-t/\\tau}$, $\\vec{F}_{\\text{G}}$ \\(x_1\\)"), "e^(-t/τ), F_G x₁");
    }
}

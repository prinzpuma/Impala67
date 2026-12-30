//! Inline-Markdown eines Textblocks in Läufe zerlegen (Regeln wie `inlineHtml` in
//! `web/editor-inline.js`): fett, kursiv, durchgestrichen, unterstrichen, Markierung `==…==`,
//! Farben `{red}…{/}` / `{bg-red}…{/}`, Code, Formeln `$…$` / `\(…\)`, Links und `[[Wiki-Links]]`.
//!
//! Die Läufe decken den Text lückenlos ab (Bereiche in UTF-16, wie Kotlin- und Swift-Strings);
//! daraus bauen die Apps Anzeige (Marker weglassen) und Live-Formatierung (Marker abblenden).

use serde::Serialize;

/// Farben der Farb-Syntax `{name}` / `{bg-name}`.
pub const INLINE_COLORS: [&str; 8] = ["gray", "red", "orange", "yellow", "green", "blue", "purple", "pink"];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub underline: bool,
    pub code: bool,
    pub color: Option<String>,
    pub bg: Option<String>,
    /// Link-Ziel; `wiki:<Titel>` für `[[Titel]]`.
    pub link: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InlineKind {
    Text,
    /// Markdown-Zeichen (`**`, `[[`, `{red}` …): in der Anzeige weg, im Eingabefeld abgeblendet.
    Marker,
    /// Formel-Quelltext ohne Delimiter.
    Math,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InlineRun {
    /// UTF-16-Bereich im Originaltext.
    pub start: u32,
    pub end: u32,
    pub kind: InlineKind,
    pub style: InlineStyle,
}

/// Link-Ziel, das angetippt werden darf (kein `javascript:` aus Import oder KI-Text). Relative
/// Pfade (`/`, `./`, `../`) gelten wie in der PWA als harmlos.
pub fn is_safe_href(href: &str) -> bool {
    let h = href.trim_start().to_ascii_lowercase();
    ["http:", "https:", "mailto:", "tel:", "#", "/", "./", "../"].iter().any(|p| h.starts_with(p))
}

/// Text in Läufe zerlegen.
pub fn inline_runs(text: &str) -> Vec<InlineRun> {
    let mut w = Walker { text, out: Vec::new(), mark: (0, 0) };
    w.walk(0, text.len(), &InlineStyle::default());
    w.out
}

/// Treffer einer Regel ab Byte `at`: Gesamtende und die inneren Bereiche.
enum Hit {
    Wiki(usize, usize),
    Code(usize, usize),
    Color { bg: bool, name: usize, name_end: usize, inner: (usize, usize) },
    Wrap(Wrap, usize, usize),
    Link { label: (usize, usize), href: (usize, usize) },
    Math(usize, usize),
}

#[derive(Clone, Copy)]
enum Wrap {
    Highlight,
    BoldItalic,
    Bold,
    Strike,
    Underline,
    Italic,
}

struct Walker<'a> {
    text: &'a str,
    out: Vec<InlineRun>,
    /// Zuletzt umgerechnete Stelle (Byte, UTF-16): Läufe kommen aufsteigend, so zählt jedes Zeichen nur einmal.
    mark: (usize, u32),
}

impl Walker<'_> {
    fn u16(&mut self, byte: usize) -> u32 {
        let (b, u) = if byte >= self.mark.0 { self.mark } else { (0, 0) };
        let u = u + self.text[b..byte].encode_utf16().count() as u32;
        self.mark = (byte, u);
        u
    }

    fn push(&mut self, from: usize, to: usize, kind: InlineKind, style: &InlineStyle) {
        if to > from {
            let (start, end) = (self.u16(from), self.u16(to));
            self.out.push(InlineRun { start, end, kind, style: style.clone() });
        }
    }

    fn walk(&mut self, from: usize, to: usize, style: &InlineStyle) {
        let mut pos = from;
        while pos < to {
            let Some((at, end, hit)) = self.find(pos, from, to) else { break };
            self.push(pos, at, InlineKind::Text, style);
            let mut st = style.clone();
            match hit {
                Hit::Wiki(a, b) => {
                    st.link = Some(format!("wiki:{}", &self.text[a..b]));
                    self.plain(at, end, a, b, &st, style, InlineKind::Text);
                }
                Hit::Code(a, b) => {
                    st.code = true;
                    self.plain(at, end, a, b, &st, style, InlineKind::Text);
                }
                Hit::Color { bg, name, name_end, inner } => {
                    let color = self.text[name..name_end].to_owned();
                    if bg { st.bg = Some(color) } else { st.color = Some(color) }
                    if inner.1 > inner.0 {
                        self.wrap(at, end, inner, &st, style);
                    } else {
                        self.push(at, end, InlineKind::Marker, style);
                    }
                }
                Hit::Wrap(kind, a, b) => {
                    match kind {
                        Wrap::Highlight => st.bg = Some("yellow".into()),
                        Wrap::BoldItalic => (st.bold, st.italic) = (true, true),
                        Wrap::Bold => st.bold = true,
                        Wrap::Strike => st.strike = true,
                        Wrap::Underline => st.underline = true,
                        Wrap::Italic => st.italic = true,
                    }
                    if b > a {
                        self.wrap(at, end, (a, b), &st, style);
                    } else {
                        self.push(at, end, InlineKind::Text, style);
                    }
                }
                Hit::Link { label, href } => {
                    let target = &self.text[href.0..href.1];
                    if is_safe_href(target) {
                        st.link = Some(target.to_owned());
                        self.wrap(at, end, label, &st, style);
                    } else {
                        self.push(at, end, InlineKind::Text, style);
                    }
                }
                Hit::Math(a, b) => self.plain(at, end, a, b, &st, style, InlineKind::Math),
            }
            pos = end;
        }
        self.push(pos, to, InlineKind::Text, style);
    }

    fn wrap(&mut self, at: usize, end: usize, inner: (usize, usize), st: &InlineStyle, outer: &InlineStyle) {
        self.push(at, inner.0, InlineKind::Marker, outer);
        self.walk(inner.0, inner.1, st);
        self.push(inner.1, end, InlineKind::Marker, outer);
    }

    #[allow(clippy::too_many_arguments)]
    fn plain(&mut self, at: usize, end: usize, a: usize, b: usize, st: &InlineStyle, outer: &InlineStyle, kind: InlineKind) {
        self.push(at, a, InlineKind::Marker, outer);
        self.push(a, b, kind, st);
        self.push(b, end, InlineKind::Marker, outer);
    }

    /// Frühester Treffer ab `pos`; an derselben Stelle gewinnt die erste Regel (wie die
    /// Alternation der früheren Regex in beiden Apps). `seg` begrenzt Rückblicke auf den Abschnitt.
    fn find(&self, pos: usize, seg: usize, to: usize) -> Option<(usize, usize, Hit)> {
        let s = &self.text[..to];
        let mut at = pos;
        while at < to {
            // Nur an diesen Zeichen kann eine Regel beginnen (alle ASCII): den Rest überspringen.
            at += s.as_bytes()[at..to].iter().position(|b| b"[`{=*~<$\\".contains(b))?;
            if let Some((end, hit)) = rule_at(s, at, seg) {
                return Some((at, end, hit));
            }
            at += s[at..].chars().next().map_or(1, char::len_utf8);
        }
        None
    }
}

/// Bytes ab `from` bis vor das erste Zeichen aus `stop`; `None`, wenn keins kommt.
fn until(s: &str, from: usize, stop: impl Fn(char) -> bool) -> Option<usize> {
    s[from..].char_indices().find(|&(_, c)| stop(c)).map(|(i, _)| from + i)
}

fn prev_char(s: &str, at: usize, seg: usize) -> Option<char> {
    if at <= seg { None } else { s[seg..at].chars().next_back() }
}

/// `open` + mindestens ein Zeichen ohne `stop` + `close` (Inhalt endet am ersten Stopp-Zeichen).
fn delimited(s: &str, at: usize, open: &str, close: &str, stop: impl Fn(char) -> bool) -> Option<(usize, usize, usize)> {
    let a = at + open.len();
    if !s[at..].starts_with(open) {
        return None;
    }
    let b = until(s, a, stop)?;
    (b > a && s[b..].starts_with(close)).then_some((a, b, b + close.len()))
}

/// `**fett mit *kursivem* Teil**`: einzelne Sterne im Inhalt sind erlaubt, solange sie paarig stehen.
fn bold_around_italic(s: &str, at: usize) -> Option<(usize, usize, usize)> {
    let a = at + s[at..].strip_prefix("**").map(|_| 2)?;
    if s[a..].starts_with(char::is_whitespace) {
        return None;
    }
    let (mut i, mut open) = (a, false);
    while let Some(k) = s[i..].find('*') {
        i += k;
        let stars = s[i..].bytes().take_while(|&b| b == b'*').count();
        // `*kursiv***`: Der erste Stern schließt kursiv, die beiden anderen fett.
        let single = stars == 1 || (stars == 3 && open);
        if single {
            open = !open;
            i += 1;
        }
        if stars >= 2 && !open {
            return (i > a && !s[..i].ends_with(char::is_whitespace)).then_some((a, i, i + 2));
        }
        if !single {
            return None;
        }
    }
    None
}

/// `open` + kürzester Inhalt (auch leer) + `close`.
fn lazy(s: &str, at: usize, open: &str, close: &str) -> Option<(usize, usize, usize)> {
    if !s[at..].starts_with(open) {
        return None;
    }
    let a = at + open.len();
    let b = a + s[a..].find(close)?;
    Some((a, b, b + close.len()))
}

fn rule_at(s: &str, at: usize, seg: usize) -> Option<(usize, Hit)> {
    if let Some((a, b, e)) = delimited(s, at, "[[", "]]", |c| c == ']' || c == '\n') {
        return Some((e, Hit::Wiki(a, b)));
    }
    if let Some((a, b, e)) = delimited(s, at, "`", "`", |c| c == '`' || c == '\n') {
        return Some((e, Hit::Code(a, b)));
    }
    if let Some(hit) = color_at(s, at) {
        return Some(hit);
    }
    if let Some((a, b, e)) = delimited(s, at, "==", "==", |c| c == '=' || c == '\n') {
        return Some((e, Hit::Wrap(Wrap::Highlight, a, b)));
    }
    if let Some((a, b, e)) = delimited(s, at, "***", "***", |c| c == '*') {
        return Some((e, Hit::Wrap(Wrap::BoldItalic, a, b)));
    }
    if let Some((a, b, e)) = delimited(s, at, "**", "**", |c| c == '*').or_else(|| bold_around_italic(s, at)) {
        return Some((e, Hit::Wrap(Wrap::Bold, a, b)));
    }
    if let Some((a, b, e)) = delimited(s, at, "~~", "~~", |c| c == '~') {
        return Some((e, Hit::Wrap(Wrap::Strike, a, b)));
    }
    if let Some((a, b, e)) = lazy(s, at, "<u>", "</u>") {
        return Some((e, Hit::Wrap(Wrap::Underline, a, b)));
    }
    if !matches!(prev_char(s, at, seg), Some('*' | '\\'))
        && let Some((a, b, e)) = delimited(s, at, "*", "*", |c| c == '*' || c == '\n')
        // „5 * 3 * 2“ ist Rechnen, nicht kursiv.
        && !s[a..b].starts_with(char::is_whitespace)
        && !s[a..b].ends_with(char::is_whitespace)
    {
        return Some((e, Hit::Wrap(Wrap::Italic, a, b)));
    }
    if let Some(hit) = link_at(s, at) {
        return Some(hit);
    }
    if prev_char(s, at, seg) != Some('\\')
        && let Some((a, b, e)) = delimited(s, at, "$", "$", |c| c == '$' || c == '\n')
        && !s[..b].ends_with('\\')
        // „kostet 5$ oder 10$“ sind Preise.
        && !(s[a..].starts_with(' ') && prev_char(s, at, seg).is_some_and(|c| c.is_ascii_digit()))
    {
        return Some((e, Hit::Math(a, b)));
    }
    paren_math_at(s, at)
}

fn color_at(s: &str, at: usize) -> Option<(usize, Hit)> {
    let rest = s[at..].strip_prefix('{')?;
    let (bg, rest) = match rest.strip_prefix("bg-") {
        Some(r) => (true, r),
        None => (false, rest),
    };
    let color = INLINE_COLORS.iter().find(|c| rest.starts_with(*c) && rest[c.len()..].starts_with('}'))?;
    let name = at + 1 + if bg { 3 } else { 0 };
    let name_end = name + color.len();
    let inner_start = name_end + 1;
    let inner_end = inner_start + s[inner_start..].find("{/}")?;
    Some((inner_end + 3, Hit::Color { bg, name, name_end, inner: (inner_start, inner_end) }))
}

fn link_at(s: &str, at: usize) -> Option<(usize, Hit)> {
    if !s[at..].starts_with('[') {
        return None;
    }
    let a = at + 1;
    let b = until(s, a, |c| c == ']')?;
    if b == a || !s[b..].starts_with("](") {
        return None;
    }
    let h = b + 2;
    let he = link_end(s, h)?;
    (he > h && s[he..].starts_with(')')).then_some((he + 1, Hit::Link { label: (a, b), href: (h, he) }))
}

/// Ende der Link-Adresse ab `from`: die Klammer, die den Link schließt. Klammern in der Adresse zählen
/// paarweise mit (`…/wiki/Kern_(Physik)`); geht die Zählung nicht auf, gilt die erste schließende.
pub(crate) fn link_end(s: &str, from: usize) -> Option<usize> {
    let stop = until(s, from, char::is_whitespace).unwrap_or(s.len());
    let mut depth = 0usize;
    for (i, c) in s[from..stop].char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(from + i),
            ')' => depth -= 1,
            _ => {}
        }
    }
    until(s, from, |c| c == ')' || c.is_whitespace())
}

/// `\(` + kürzester Inhalt (mind. ein Zeichen, kein Zeilenumbruch) + `\)`.
fn paren_math_at(s: &str, at: usize) -> Option<(usize, Hit)> {
    let a = at + s[at..].strip_prefix("\\(").map(|_| 2)?;
    let first = s[a..].chars().next().filter(|&c| c != '\n')?;
    let from = a + first.len_utf8();
    let line_end = until(s, from, |c| c == '\n').unwrap_or(s.len());
    let b = from + s[from..line_end].find("\\)")?;
    Some((b + 2, Hit::Math(a, b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sterne() {
        assert_eq!(show("5 * 3 * 2"), ["t:5 * 3 * 2"]);
        assert_eq!(show("**a *b* c**"), ["m:**", "t:a ", "m:*", "t:b", "m:*", "t: c", "m:**"]);
        assert_eq!(show("**a *b***"), ["m:**", "t:a ", "m:*", "t:b", "m:*", "m:**"]);
        assert_eq!(show("2 ** a*b ** c"), ["t:2 ** a*b ** c"]);
        assert_eq!(show("**offen *b* c"), ["t:**offen ", "m:*", "t:b", "m:*", "t: c"]);
    }

    /// Läufe als „Art:Text“ zum Vergleichen.
    fn show(text: &str) -> Vec<String> {
        let units: Vec<u16> = text.encode_utf16().collect();
        inline_runs(text)
            .iter()
            .map(|r| {
                let t = String::from_utf16(&units[r.start as usize..r.end as usize]).unwrap();
                let k = match r.kind {
                    InlineKind::Text => "t",
                    InlineKind::Marker => "m",
                    InlineKind::Math => "f",
                };
                format!("{k}:{t}")
            })
            .collect()
    }

    #[test]
    fn grundformate() {
        assert_eq!(show("a **fett** b"), ["t:a ", "m:**", "t:fett", "m:**", "t: b"]);
        assert_eq!(show("*k* ~~s~~ <u>u</u>"), ["m:*", "t:k", "m:*", "t: ", "m:~~", "t:s", "m:~~", "t: ", "m:<u>", "t:u", "m:</u>"]);
        assert_eq!(show("`a*b*`"), ["m:`", "t:a*b*", "m:`"]);
        assert_eq!(show("***bi***")[1], "t:bi");
    }

    #[test]
    fn verschachtelt_und_stile() {
        let runs = inline_runs("~~a **b** c~~");
        let b = runs.iter().find(|r| r.kind == InlineKind::Text && r.style.bold).unwrap();
        assert!(b.style.strike && (b.start, b.end) == (6, 7));
        let c = inline_runs("{bg-red}x{/}");
        assert_eq!(c[1].style.bg.as_deref(), Some("red"));
        assert_eq!(inline_runs("==m==")[1].style.bg.as_deref(), Some("yellow"));
    }

    #[test]
    fn link_mit_klammern_in_der_adresse() {
        let link = |t: &str| inline_runs(t).into_iter().find_map(|r| r.style.link);
        assert_eq!(show("[K](https://x.de/Kern_(Physik)) da")[3], "t: da");
        assert_eq!(link("([K](https://x.de/Kern_(Physik)))").as_deref(), Some("https://x.de/Kern_(Physik)"));
        assert_eq!(link("[K](https://x.de/a)b)").as_deref(), Some("https://x.de/a"));
        // Ohne passende Klammer endet die Adresse wie bisher an der ersten schließenden.
        assert_eq!(link("[K](https://x.de/a(b) c").as_deref(), Some("https://x.de/a(b"));
    }

    #[test]
    fn links_und_wiki() {
        let r = inline_runs("[Seite](#abc) und [[Zelle]]");
        assert_eq!(r[1].style.link.as_deref(), Some("#abc"));
        assert_eq!(r.last().unwrap().kind, InlineKind::Marker);
        assert!(r.iter().any(|x| x.style.link.as_deref() == Some("wiki:Zelle")));
        assert_eq!(show("[x](javascript:alert(1))")[0], "t:[x](javascript:alert(1))");
    }

    #[test]
    fn formeln() {
        assert_eq!(show("a $x^2$ b"), ["t:a ", "m:$", "f:x^2", "m:$", "t: b"]);
        assert_eq!(show("\\(a+b\\)"), ["m:\\(", "f:a+b", "m:\\)"]);
        assert_eq!(show("5 \\$ und 6 $"), ["t:5 \\$ und 6 $"]);
        assert_eq!(show("kostet 5$ oder 10$"), ["t:kostet 5$ oder 10$"]);
        assert_eq!(show("2$x$"), ["t:2", "m:$", "f:x", "m:$"]);
    }

    #[test]
    fn utf16_bereiche() {
        let r = inline_runs("😀 **ä**");
        assert_eq!((r[0].start, r[0].end), (0, 3));
        assert_eq!((r[2].start, r[2].end), (5, 6));
    }
}

//! Inline-Markdown eines Textblocks in Läufe zerlegen (fett, kursiv, durchgestrichen, unterstrichen,
//! Markierung `==…==`, Farben `{red}…{/}` / `{bg-red}…{/}`, Code, Formeln `$…$` / `\(…\)`, Links und
//! `[[Wiki-Links]]`), wie `inlineHtml` in web/editor-inline.js.
//!
//! Die Läufe decken den Text lückenlos ab (UTF-16-Bereiche, wie Swift-`NSRange` und Kotlin-Indizes).
//! Daraus bauen die Apps Anzeige (Marker entfallen) und Live-Formatierung beim Bearbeiten (Marker
//! abgeblendet, Text zeichengleich). Erkannt wird wie ein Regex mit Alternativen: an jeder Stelle die
//! erste passende Regel, Inhalt von Formaten rekursiv.

/// Art eines Laufs: normaler Text, Markierungszeichen (`**`, `{red}` …) oder Formelquelltext.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineKind {
    Text,
    Marker,
    Math,
}

/// Gestaltung eines Laufs; Formate wirken auf alles Verschachtelte.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub underline: bool,
    pub code: bool,
    /// Textfarbe (`gray`, `red`, …).
    pub color: Option<String>,
    /// Hintergrundfarbe; `==…==` ist `yellow`.
    pub bg: Option<String>,
    /// Link-Ziel: Adresse oder `wiki:<Titel>`.
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineRun {
    /// UTF-16-Bereich `[start, end)` im Originaltext.
    pub start: u32,
    pub end: u32,
    pub kind: InlineKind,
    pub style: InlineStyle,
}

const COLORS: [&str; 8] = ["gray", "red", "orange", "yellow", "green", "blue", "purple", "pink"];

/// Harmlose Link-Ziele (`isSafeHref` der PWA); `javascript:` u. ä. bleibt sichtbarer Text.
pub fn is_safe_href(href: &str) -> bool {
    let h = href.trim().to_ascii_lowercase();
    ["http:", "https:", "mailto:", "tel:", "#", "/", "./", "../"].iter().any(|p| h.starts_with(p))
}

/// Text in Läufe zerlegen.
pub fn inline_runs(text: &str) -> Vec<InlineRun> {
    let c: Vec<char> = text.chars().collect();
    let mut u16pos = Vec::with_capacity(c.len() + 1);
    let mut acc = 0u32;
    for ch in &c {
        u16pos.push(acc);
        acc += ch.len_utf16() as u32;
    }
    u16pos.push(acc);
    let mut w = Walker { c: &c, u16pos: &u16pos, out: Vec::new() };
    w.walk(0, c.len(), &InlineStyle::default());
    w.out
}

/// Ob der Text Inline-Formeln enthält.
pub fn has_inline_math(text: &str) -> bool {
    (text.contains('$') || text.contains("\\(")) && inline_runs(text).iter().any(|r| r.kind == InlineKind::Math)
}

/// Was an einer Stelle erkannt wurde; Bereiche sind Zeichenindizes.
enum Hit {
    /// Inhalt ohne weitere Formate (Wiki-Link, Code, Formel).
    Plain(usize, usize, InlineKind, InlineStyle),
    /// Inhalt mit weiteren Formaten.
    Wrap(usize, usize, InlineStyle),
    /// Unsicherer Link: alles bleibt Text.
    Text,
    /// `\$`: der Backslash ist Marker, das Dollarzeichen Text.
    EscapedDollar,
}

struct Walker<'a> {
    c: &'a [char],
    u16pos: &'a [u32],
    out: Vec<InlineRun>,
}

impl Walker<'_> {
    fn push(&mut self, from: usize, to: usize, kind: InlineKind, style: &InlineStyle) {
        if to > from {
            self.out.push(InlineRun { start: self.u16pos[from], end: self.u16pos[to], kind, style: style.clone() });
        }
    }

    fn walk(&mut self, lo: usize, hi: usize, style: &InlineStyle) {
        let mut pos = lo;
        let mut text_from = lo;
        while pos < hi {
            let Some((end, hit)) = self.match_at(lo, pos, hi, style) else {
                pos += 1;
                continue;
            };
            self.push(text_from, pos, InlineKind::Text, style);
            match hit {
                Hit::Plain(a, b, kind, st) => {
                    self.push(pos, a, InlineKind::Marker, style);
                    self.push(a, b, kind, &st);
                    self.push(b, end, InlineKind::Marker, style);
                }
                Hit::Wrap(a, b, st) => {
                    self.push(pos, a, InlineKind::Marker, style);
                    self.walk(a, b, &st);
                    self.push(b, end, InlineKind::Marker, style);
                }
                Hit::Text => self.push(pos, end, InlineKind::Text, style),
                Hit::EscapedDollar => {
                    self.push(pos, pos + 1, InlineKind::Marker, style);
                    self.push(pos + 1, end, InlineKind::Text, style);
                }
            }
            pos = end;
            text_from = end;
        }
        self.push(text_from, hi, InlineKind::Text, style);
    }

    fn at(&self, i: usize, hi: usize, s: &str) -> bool {
        s.chars().enumerate().all(|(k, ch)| i + k < hi && self.c[i + k] == ch)
    }

    fn at_ci(&self, i: usize, hi: usize, s: &str) -> bool {
        s.chars().enumerate().all(|(k, ch)| i + k < hi && self.c[i + k].to_ascii_lowercase() == ch)
    }

    /// Erste Stelle ab `from` (vor `hi`), an der `stop` zutrifft.
    fn find(&self, from: usize, hi: usize, stop: impl Fn(char) -> bool) -> Option<usize> {
        (from..hi).find(|&i| stop(self.c[i]))
    }

    /// `open` + mindestens ein Zeichen ohne `excl` + `close` (das mit `excl` beginnt), wie `X([^…]+)X`.
    fn delimited(&self, p: usize, hi: usize, open: &str, close: &str, excl: &[char]) -> Option<(usize, usize, usize)> {
        if !self.at(p, hi, open) {
            return None;
        }
        let a = p + open.chars().count();
        let b = self.find(a, hi, |ch| excl.contains(&ch))?;
        (b > a && self.at(b, hi, close)).then(|| (a, b, b + close.chars().count()))
    }

    /// Erste passende Regel an `p`, in der Reihenfolge von editor-inline.js.
    fn match_at(&self, lo: usize, p: usize, hi: usize, style: &InlineStyle) -> Option<(usize, Hit)> {
        let c = self.c;
        let with = |f: &dyn Fn(&mut InlineStyle)| {
            let mut st = style.clone();
            f(&mut st);
            st
        };
        if let Some((a, b, end)) = self.delimited(p, hi, "[[", "]]", &[']', '\n']) {
            let label: String = c[a..b].iter().collect();
            return Some((end, Hit::Plain(a, b, InlineKind::Text, with(&|s| s.link = Some(format!("wiki:{label}"))))));
        }
        if let Some((a, b, end)) = self.delimited(p, hi, "`", "`", &['`', '\n']) {
            return Some((end, Hit::Plain(a, b, InlineKind::Text, with(&|s| s.code = true))));
        }
        if let Some(hit) = self.color(p, hi, style) {
            return Some(hit);
        }
        if let Some((a, b, end)) = self.delimited(p, hi, "==", "==", &['=', '\n']) {
            return Some((end, Hit::Wrap(a, b, with(&|s| s.bg = Some("yellow".into())))));
        }
        if let Some((a, b, end)) = self.delimited(p, hi, "***", "***", &['*']) {
            return Some((end, Hit::Wrap(a, b, with(&|s| (s.bold, s.italic) = (true, true)))));
        }
        if let Some((a, b, end)) = self.delimited(p, hi, "**", "**", &['*']) {
            return Some((end, Hit::Wrap(a, b, with(&|s| s.bold = true))));
        }
        if let Some((a, b, end)) = self.delimited(p, hi, "~~", "~~", &['~']) {
            return Some((end, Hit::Wrap(a, b, with(&|s| s.strike = true))));
        }
        if self.at_ci(p, hi, "<u>") {
            let a = p + 3;
            if let Some(b) = (a..hi).find(|&i| self.at_ci(i, hi, "</u>")) {
                return Some((b + 4, Hit::Wrap(a, b, with(&|s| s.underline = true))));
            }
        }
        if (p == lo || !matches!(c[p - 1], '*' | '\\'))
            && let Some((a, b, end)) = self.delimited(p, hi, "*", "*", &['*', '\n'])
        {
            return Some((end, Hit::Wrap(a, b, with(&|s| s.italic = true))));
        }
        if let Some(hit) = self.link(p, hi, style) {
            return Some(hit);
        }
        if (p == lo || c[p - 1] != '\\')
            && let Some((a, b, end)) = self.delimited(p, hi, "$", "$", &['$', '\n'])
            && c[b - 1] != '\\'
        {
            return Some((end, Hit::Plain(a, b, InlineKind::Math, style.clone())));
        }
        if self.at(p, hi, "\\(") && p + 2 < hi && c[p + 2] != '\n' {
            // `\\\((.+?)\\\)`: kürzester Inhalt (mindestens ein Zeichen) ohne Zeilenumbruch.
            let a = p + 2;
            let mut i = a + 1;
            while i < hi && c[i] != '\n' {
                if self.at(i, hi, "\\)") {
                    return Some((i + 2, Hit::Plain(a, i, InlineKind::Math, style.clone())));
                }
                i += 1;
            }
        }
        if self.at(p, hi, "\\$") {
            return Some((p + 2, Hit::EscapedDollar));
        }
        None
    }

    /// `{(bg-)?farbe}…{/}`, Inhalt kürzestmöglich und auch leer.
    fn color(&self, p: usize, hi: usize, style: &InlineStyle) -> Option<(usize, Hit)> {
        if !self.at(p, hi, "{") {
            return None;
        }
        let bg = self.at(p + 1, hi, "bg-");
        let q = p + 1 + if bg { 3 } else { 0 };
        let name = COLORS.iter().find(|n| self.at(q, hi, n) && self.at(q + n.len(), hi, "}"))?;
        let a = q + name.len() + 1;
        let b = (a..hi).find(|&i| self.at(i, hi, "{/}"))?;
        let mut st = style.clone();
        if bg {
            st.bg = Some((*name).to_string());
        } else {
            st.color = Some((*name).to_string());
        }
        Some((b + 3, Hit::Wrap(a, b, st)))
    }

    /// `[label](href)`; unsichere Ziele bleiben Text.
    fn link(&self, p: usize, hi: usize, style: &InlineStyle) -> Option<(usize, Hit)> {
        if !self.at(p, hi, "[") {
            return None;
        }
        let a = p + 1;
        let b = self.find(a, hi, |ch| ch == ']')?;
        if b == a || !self.at(b + 1, hi, "(") {
            return None;
        }
        let h = b + 2;
        let e = self.find(h, hi, |ch| ch == ')' || ch.is_whitespace())?;
        if e == h || self.c[e] != ')' {
            return None;
        }
        let href: String = self.c[h..e].iter().collect();
        if !is_safe_href(&href) {
            return Some((e + 1, Hit::Text));
        }
        let mut st = style.clone();
        st.link = Some(href);
        Some((e + 1, Hit::Wrap(a, b, st)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Läufe als lesbare Liste: `(text, art, kurzstil)`.
    fn show(text: &str) -> Vec<(String, char, String)> {
        let u: Vec<u16> = text.encode_utf16().collect();
        inline_runs(text)
            .into_iter()
            .map(|r| {
                let t = String::from_utf16_lossy(&u[r.start as usize..r.end as usize]);
                let k = match r.kind {
                    InlineKind::Text => 't',
                    InlineKind::Marker => 'm',
                    InlineKind::Math => '$',
                };
                let s = &r.style;
                let mut st = String::new();
                for (on, ch) in [(s.bold, 'b'), (s.italic, 'i'), (s.strike, 's'), (s.underline, 'u'), (s.code, 'c')] {
                    if on {
                        st.push(ch);
                    }
                }
                for (v, p) in [(&s.color, "C:"), (&s.bg, "B:"), (&s.link, "L:")] {
                    if let Some(v) = v {
                        st.push_str(&format!("{p}{v}"));
                    }
                }
                (t, k, st)
            })
            .collect()
    }

    fn r(t: &str, k: char, s: &str) -> (String, char, String) {
        (t.to_string(), k, s.to_string())
    }

    #[test]
    fn lueckenlos_und_utf16() {
        for text in ["", "a **b** c", "😀 *ä* $x$ [[Seite]] {red}rot{/}", "**", "\\$5 und $"] {
            let runs = inline_runs(text);
            let mut at = 0;
            for run in &runs {
                assert_eq!(run.start, at, "{text}");
                assert!(run.end > run.start);
                at = run.end;
            }
            assert_eq!(at as usize, text.encode_utf16().count());
        }
        assert_eq!(show("😀 *x*")[1], r("*", 'm', ""));
        assert_eq!(inline_runs("😀 *x*")[1].start, 3);
    }

    #[test]
    fn formate() {
        assert_eq!(
            show("a **b** c"),
            vec![r("a ", 't', ""), r("**", 'm', ""), r("b", 't', "b"), r("**", 'm', ""), r(" c", 't', "")]
        );
        assert_eq!(show("***x***")[1], r("x", 't', "bi"));
        assert_eq!(show("~~x~~")[1], r("x", 't', "s"));
        assert_eq!(show("<U>x</u>")[1], r("x", 't', "u"));
        assert_eq!(show("==x==")[1], r("x", 't', "B:yellow"));
        assert_eq!(show("`a*b*`")[1], r("a*b*", 't', "c"));
        assert_eq!(show("{bg-red}x{/}"), vec![r("{bg-red}", 'm', ""), r("x", 't', "B:red"), r("{/}", 'm', "")]);
        assert_eq!(show("{blue}*x*{/}")[2], r("x", 't', "iC:blue"));
        assert_eq!(show("{red}{/}"), vec![r("{red}", 'm', ""), r("{/}", 'm', "")]);
        // Kein Kursiv direkt nach `*` oder `\`.
        assert_eq!(show("\\*x*"), vec![r("\\*x*", 't', "")]);
        assert_eq!(show("**a *b* c**")[0], r("**a ", 't', ""));
    }

    #[test]
    fn links() {
        assert_eq!(show("[[Seite A]]")[1], r("Seite A", 't', "L:wiki:Seite A"));
        assert_eq!(show("[x](https://a.de)")[1], r("x", 't', "L:https://a.de"));
        assert_eq!(show("[**x**](#p1)")[2], r("x", 't', "bL:#p1"));
        assert_eq!(show("[x](javascript:alert(1))"), vec![r("[x](javascript:alert(1)", 't', ""), r(")", 't', "")]);
        assert!(is_safe_href(" ../a") && is_safe_href("MAILTO:x") && !is_safe_href("data:x"));
    }

    #[test]
    fn formeln() {
        assert_eq!(show("a $x^2$ b")[2], r("x^2", '$', ""));
        assert_eq!(show("\\(a*b*c\\)")[1], r("a*b*c", '$', ""));
        assert_eq!(show("\\$5 und $"), vec![r("\\", 'm', ""), r("$", 't', ""), r("5 und $", 't', "")]);
        assert_eq!(show("$a\\$"), vec![r("$a", 't', ""), r("\\", 'm', ""), r("$", 't', "")]);
        assert!(has_inline_math("x $y$") && !has_inline_math("5 $") && !has_inline_math("a\n$b\n$"));
    }
}

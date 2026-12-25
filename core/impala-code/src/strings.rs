//! Zeichenketten: Vorsätze, Escapes, eingeschobener Code und Variablen.

use crate::Token;
use crate::langs::{Quote, Subst};
use crate::lexer::{Lexer, balanced, variable_end};
use crate::painter::{char_at, is_word, past, skip, skip_blank};

impl Lexer<'_, '_> {
    /// Zeichenkette direkt ab `i` (auch mit Vorsatz aus Sonderzeichen: `$"…"`, `@"…"`).
    pub fn quoted(&mut self, i: usize) -> Option<usize> {
        let lang = self.lang;
        let open = skip(self.s, i, self.to, |c| !is_word(c) && lang.prefixes.contains(c));
        self.literal(i, open)
    }

    /// Zeichenkette mit Buchstaben davor (`r"…"`, `f'…'`), wenn `i..end` nur aus Vorsätzen besteht.
    pub fn prefixed(&mut self, i: usize, end: usize) -> Option<usize> {
        let prefix = &self.s[i..end];
        if prefix.len() > 3 || !prefix.chars().all(|c| self.lang.prefixes.contains(c)) {
            return None;
        }
        // Rust: r#"…"#
        let hashes = skip(self.s, end, self.to, |c| c == '#');
        if prefix.contains('r') && hashes > end && char_at(self.s, hashes, self.to) == Some('"') {
            let close = format!("\"{}", &self.s[end..hashes]);
            return Some(self.text(i, past(self.s, hashes + 1, self.to, &close)));
        }
        // C++: R"trenner(…)trenner"
        if prefix.ends_with('R') && self.lang.preprocessor && char_at(self.s, end, self.to) == Some('"') {
            let paren = skip(self.s, end + 1, self.to, |c| c != '(' && c != '\n');
            let close = format!("){}\"", &self.s[end + 1..paren]);
            return Some(self.text(i, past(self.s, paren, self.to, &close)));
        }
        self.literal(i, end)
    }

    fn text(&mut self, from: usize, end: usize) -> usize {
        self.p.put(from, end, Token::Text);
        self.end_value(end)
    }

    fn literal(&mut self, start: usize, open: usize) -> Option<usize> {
        let q = self.lang.quotes.iter().find(|q| self.s[open..self.to].starts_with(q.open))?;
        let prefix = &self.s[start..open];
        let raw =
            prefix.contains(['r', 'R', '@']) && prefix != "@" || prefix == "@" && !self.lang.name_chars.contains('@');
        let subst = match q.subst {
            Subst::Brace if !prefix.contains(['f', 'F', 't', 'T', '$']) => Subst::None,
            s => s,
        };
        let end = self.body(start, open + q.open.len(), q, raw, subst);
        // JSON-Schlüssel.
        if self.lang.quoted_keys && self.s[skip_blank(self.s, end, self.to)..self.to].starts_with(':') {
            self.p.recolor(start, Token::Constant);
        }
        Some(self.end_value(end))
    }

    fn body(&mut self, start: usize, from: usize, q: &Quote, raw: bool, subst: Subst) -> usize {
        let (s, to) = (self.s, self.to);
        // `seg`: Anfang des noch ungefärbten Stücks.
        let (mut seg, mut i) = (start, from);
        while let Some(c) = char_at(s, i, to) {
            if s[i..to].starts_with(q.close) {
                let end = i + q.close.len();
                if !q.escape && q.close.len() == 1 && s[end..to].starts_with(q.close) {
                    i = end + 1;
                    continue;
                }
                self.p.put(seg, end, Token::Text);
                return end;
            }
            if c == '\n' && !q.multiline {
                break;
            }
            if let Some((at, open, close)) = self.subst_open(i, subst) {
                // `{{` ist eine Klammer im Text.
                if subst == Subst::Brace && s[at + 1..to].starts_with('{') {
                    i = at + 2;
                    continue;
                }
                if let Some(end) = balanced(s, at, to, open, close) {
                    self.p.put(seg, i, Token::Text);
                    self.nested(at + 1, end);
                    (seg, i) = (end + 1, end + 1);
                    continue;
                }
            }
            if c == '\\' && q.escape {
                // Auch in rohen Zeichenketten (Python) beendet `\"` sie nicht.
                i += 1 + char_at(s, i + 1, to).map_or(0, char::len_utf8);
                continue;
            }
            let variable = if c == '$' && q.vars && !raw { variable_end(s, i, to) } else { None };
            if let Some(end) = variable {
                self.p.put(seg, i, Token::Text);
                self.p.put(i, end, Token::Constant);
                (seg, i) = (end, end);
                continue;
            }
            i += c.len_utf8();
        }
        let end = i.min(to);
        self.p.put(seg, end, Token::Text);
        end
    }
}

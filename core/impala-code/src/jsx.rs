//! JSX in JavaScript/TypeScript: Tags wie in HTML, `{…}` ist wieder Code.

use crate::Token;
use crate::lexer::{Lexer, balanced};
use crate::painter::{char_at, skip};

fn is_tag(c: char) -> bool {
    c.is_alphanumeric() || "._:-".contains(c)
}

impl Lexer<'_, '_> {
    /// Element ab `<` samt Inhalt bis zum passenden Ende; `None`, wenn es kein Tag ist (`a < b`, `<T>(x)`).
    pub fn jsx(&mut self, start: usize) -> Option<usize> {
        let (s, to) = (self.s, self.to);
        let name_end = skip(s, start + 1, to, is_tag);
        let name = &s[start + 1..name_end];
        let rest = &s[name_end..to];
        let is_element = match char_at(s, name_end, to)? {
            '>' => rest.contains(&format!("</{name}")),
            '/' => rest.starts_with("/>"),
            c if c.is_whitespace() => {
                !name.is_empty()
                    && !rest.trim_start().starts_with(['=', '<', ','])
                    && !rest.trim_start().starts_with("extends ")
            }
            _ => false,
        };
        if !is_element || name.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        let (mut i, mut open) = (start, 0u32);
        while let Some(c) = char_at(s, i, to) {
            match c {
                '<' => {
                    let closing = s[i..to].starts_with("</");
                    let (end, selfclosing) = self.jsx_tag(i + if closing { 2 } else { 1 });
                    i = end;
                    match (closing, selfclosing) {
                        (true, _) => open = open.saturating_sub(1),
                        (false, false) => open += 1,
                        _ => {}
                    }
                    if open == 0 {
                        return Some(i);
                    }
                }
                '{' => i = self.braces(i),
                _ => i += c.len_utf8(),
            }
        }
        Some(to)
    }

    fn braces(&mut self, i: usize) -> usize {
        let end = balanced(self.s, i, self.to, '{', '}').unwrap_or(self.to);
        self.nested(i + 1, end);
        (end + 1).min(self.to)
    }

    /// Tag ab dem Namen bis hinter `>`; zweiter Wert: endet auf `/>`.
    fn jsx_tag(&mut self, from: usize) -> (usize, bool) {
        let (s, to) = (self.s, self.to);
        let mut i = skip(s, from, to, is_tag);
        self.p.put(from, i, Token::Tag);
        while let Some(c) = char_at(s, i, to) {
            match c {
                '>' => return (i + 1, s[..i].ends_with('/')),
                '{' => i = self.braces(i),
                '"' | '\'' => {
                    let end = s[i + 1..to].find(c).map_or(to, |k| i + k + 2);
                    self.p.put(i, end, Token::Text);
                    i = end;
                }
                c if is_tag(c) => {
                    let end = skip(s, i, to, is_tag);
                    self.p.put(i, end, Token::Constant);
                    i = end;
                }
                _ => i += c.len_utf8(),
            }
        }
        (to, false)
    }
}

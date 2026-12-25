//! Sammelt die farbigen Läufe und bietet die Text-Helfer, die alle Zerleger brauchen.

use crate::{CodeRun, Token};

pub(crate) struct Painter<'a> {
    pub text: &'a str,
    /// Läufe in Bytes, aufsteigend.
    runs: Vec<(usize, usize, Token)>,
}

impl<'a> Painter<'a> {
    pub fn new(text: &'a str) -> Self {
        Painter { text, runs: Vec::new() }
    }

    /// Bereich färben. Läufe kommen aufsteigend; was schon gefärbt ist, bleibt.
    pub fn put(&mut self, from: usize, to: usize, token: Token) {
        let from = self.runs.last().map_or(from, |r| from.max(r.1));
        if to <= from {
            return;
        }
        match self.runs.last_mut() {
            Some(last) if last.1 == from && last.2 == token => last.1 = to,
            _ => self.runs.push((from, to, token)),
        }
    }

    /// Den letzten Lauf umfärben, wenn er bei `from` beginnt.
    pub fn recolor(&mut self, from: usize, token: Token) {
        if let Some(last) = self.runs.last_mut().filter(|r| r.0 == from) {
            last.2 = token;
        }
    }

    pub fn finish(self) -> Vec<CodeRun> {
        let (mut byte, mut utf16) = (0, 0u32);
        let mut at = |to: usize| {
            utf16 += self.text[byte..to].encode_utf16().count() as u32;
            byte = to;
            utf16
        };
        self.runs.iter().map(|&(a, b, token)| CodeRun { start: at(a), end: at(b), token }).collect()
    }
}

/// Zeichen ab `at` (vor `to`).
pub(crate) fn char_at(s: &str, at: usize, to: usize) -> Option<char> {
    if at < to { s[at..to].chars().next() } else { None }
}

/// Erstes Byte ab `from`, dessen Zeichen `test` nicht mehr erfüllt.
pub(crate) fn skip(s: &str, from: usize, to: usize, test: impl Fn(char) -> bool) -> usize {
    s[from..to].find(|c| !test(c)).map_or(to, |i| from + i)
}

/// Leerzeichen und Tabs überspringen (nicht den Zeilenumbruch).
pub(crate) fn skip_blank(s: &str, from: usize, to: usize) -> usize {
    skip(s, from, to, |c| c == ' ' || c == '\t')
}

/// Ende der Zeile, in der `from` steht (vor dem Umbruch).
pub(crate) fn line_end(s: &str, from: usize, to: usize) -> usize {
    s[from..to].find('\n').map_or(to, |i| from + i)
}

/// Ende hinter dem nächsten `needle` ab `from`, sonst `to`.
pub(crate) fn past(s: &str, from: usize, to: usize, needle: &str) -> usize {
    s[from..to].find(needle).map_or(to, |i| from + i + needle.len())
}

/// Zeilen des Bereichs als (Anfang, Ende ohne Umbruch).
pub(crate) fn lines(s: &str, from: usize, to: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut at = Some(from);
    std::iter::from_fn(move || {
        let start = at?;
        let end = line_end(s, start, to);
        at = (end < to).then_some(end + 1);
        Some((start, end))
    })
}

pub(crate) fn is_word(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

/// Ende einer Zahl ab `at`: Hex/Binär/Oktal, Nachkommastellen, Exponent, Trenner und Endungen (`10L`, `1.5f`).
pub(crate) fn number_end(s: &str, at: usize, to: usize) -> usize {
    let b = s.as_bytes();
    let radix = b[at] == b'0' && at + 1 < to && matches!(b[at + 1] | 32, b'x' | b'b' | b'o');
    let mut i = at;
    while i < to {
        let c = b[i];
        let exp = !radix
            && c | 32 == b'e'
            && matches!(b.get(i + 1), Some(b'+' | b'-'))
            && i + 2 < to
            && b[i + 2].is_ascii_digit();
        if exp {
            i += 2;
            continue;
        }
        let point = !radix && c == b'.' && i + 1 < to && b[i + 1].is_ascii_digit() && !s[at..i].contains('.');
        if !(point || c.is_ascii_alphanumeric() || c == b'_') {
            break;
        }
        i += 1;
    }
    i
}

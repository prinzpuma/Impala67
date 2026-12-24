//! Datenformate und Stile: CSS, YAML, INI/TOML.

use crate::Token;
use crate::painter::{Painter, char_at, is_word, line_end, lines, number_end, past, skip, skip_blank};

/// Zeichenkette in `"` oder `'` bis zum Endzeichen, höchstens bis `to`.
fn quoted(s: &str, i: usize, to: usize, q: char) -> usize {
    let mut escaped = false;
    for (k, c) in s[i + 1..to].char_indices() {
        if escaped {
            escaped = false;
        } else if c == '\\' && q == '"' {
            escaped = true;
        } else if c == q {
            return i + k + 2;
        }
    }
    to
}

// ---- CSS, SCSS, Less ----

/// Elemente, die in Selektoren wie Tags aussehen.
fn is_name(c: char) -> bool {
    is_word(c) || c == '-'
}

pub(crate) fn css(p: &mut Painter, from: usize, to: usize) {
    let s = p.text;
    let mut i = from;
    // Hinter `eigenschaft:` steht bis `;` oder `}` ein Wert.
    let mut value = false;
    // Hinter `@media` & Co. stehen Bedingungen und Namen, keine Elemente.
    let mut rule = false;
    while let Some(c) = char_at(s, i, to) {
        let rest = &s[i..to];
        let next = char_at(s, i + c.len_utf8(), to);
        let name_end = skip(s, i + c.len_utf8(), to, is_name);
        let (end, token) = match c {
            '/' if rest.starts_with("/*") => (past(s, i + 2, to, "*/"), Some(Token::Comment)),
            '/' if rest.starts_with("//") => (line_end(s, i, to), Some(Token::Comment)),
            '"' | '\'' => (quoted(s, i, line_end(s, i, to), c), Some(Token::Text)),
            ';' | '{' | '}' => {
                (value, rule) = (false, false);
                (i + 1, None)
            }
            '@' if name_end > i + 1 => {
                // `@media`, `@include`; in Less auch Variablen – beide Farben unterscheidet das Thema.
                (value, rule) = (false, true);
                (name_end, Some(Token::Keyword))
            }
            '$' if name_end > i + 1 => {
                // `$farbe: …` leitet auch einen Wert ein.
                let colon = skip_blank(s, name_end, to);
                value = value || s[colon..to].starts_with(':');
                (name_end, Some(Token::Constant))
            }
            '#' if value && next.is_some_and(|c| c.is_ascii_hexdigit()) => (name_end, Some(Token::Constant)),
            '#' | '.' if !value && next.is_some_and(is_name) && !next.is_some_and(|c| c.is_ascii_digit()) => {
                (name_end, Some(Token::Constant))
            }
            ':' if !value && next.is_some_and(|c| c == ':' || is_name(c)) => {
                let from = skip(s, i, to, |c| c == ':');
                (skip(s, from, to, is_name), Some(Token::Tag))
            }
            '[' if !value => (skip(s, i, to, |c| !"\"']\n".contains(c)), Some(Token::Constant)),
            '!' if value => (name_end, Some(Token::Constant)),
            '.' | '-' | '+' if next.is_some_and(|c| c.is_ascii_digit()) => {
                (number(s, i + 1, to), Some(Token::Constant))
            }
            _ if c.is_ascii_digit() => (number(s, i, to), Some(Token::Constant)),
            _ if is_name(c) => {
                let end = skip(s, i, to, is_name);
                let call = s[end..to].starts_with('(');
                if call && &s[i..end] == "url" && !s[end + 1..to].starts_with(['"', '\'']) {
                    p.put(i, end, Token::Builtin);
                    let close = skip(s, end + 1, to, |c| c != ')' && c != '\n');
                    p.put(end + 1, close, Token::Text);
                    i = close;
                    continue;
                }
                let token = if value {
                    call.then_some(Token::Builtin)
                } else if is_property(s, end, to) {
                    value = true;
                    Some(Token::Constant)
                } else if rule {
                    matches!(&s[i..end], "and" | "or" | "not" | "only").then_some(Token::Keyword)
                } else {
                    Some(Token::Tag)
                };
                (end, token)
            }
            _ => (i + c.len_utf8(), None),
        };
        if let Some(token) = token {
            p.put(i, end, token);
        }
        i = end.max(i + c.len_utf8());
    }
}

fn number(s: &str, i: usize, to: usize) -> usize {
    let end = number_end(s, i, to);
    if s[end..to].starts_with('%') { end + 1 } else { end }
}

/// `name:` ist eine Eigenschaft, wenn vor der nächsten `{` ein `;` oder `}` kommt (`a:hover {` nicht).
fn is_property(s: &str, end: usize, to: usize) -> bool {
    let colon = skip_blank(s, end, to);
    if !s[colon..to].starts_with(':') || s[colon..to].starts_with("::") {
        return false;
    }
    let stop = s[colon..to].find(['{', ';', '}', ')']).map(|k| s.as_bytes()[colon + k]);
    stop != Some(b'{')
}

// ---- YAML ----

pub(crate) fn yaml(p: &mut Painter, from: usize, to: usize) {
    let s = p.text;
    // Einrückung der Zeile, die einen mehrzeiligen Text (`|`, `>`) eröffnet hat.
    let mut block: Option<usize> = None;
    for (start, end) in lines(s, from, to) {
        let at = skip_blank(s, start, end);
        if let Some(indent) = block {
            if at == end || at - start > indent {
                p.put(at, end, Token::Text);
                continue;
            }
            block = None;
        }
        if s[start..end].trim_end() == "---" {
            p.put(start, end, Token::Constant);
            continue;
        }
        let mut i = at;
        while s[i..end].starts_with("- ") || &s[i..end] == "-" {
            p.put(i, i + 1, Token::Bullet);
            i = skip_blank(s, i + 1, end);
        }
        if let Some(colon) = yaml_key(s, i, end) {
            p.put(i, colon + 1, Token::Constant);
            i = colon + 1;
        }
        yaml_value(p, i, end);
        let value = strip_comment(&s[i..end]).trim();
        if value.starts_with(['|', '>']) && value.len() <= 3 {
            block = Some(at - start);
        }
    }
}

/// Stelle des Doppelpunkts hinter einem Schlüssel.
fn yaml_key(s: &str, i: usize, end: usize) -> Option<usize> {
    let from = match char_at(s, i, end)? {
        q @ ('"' | '\'') => quoted(s, i, end, q),
        '{' | '[' | '#' | '&' | '!' => return None,
        _ => i,
    };
    let mut at = from;
    loop {
        at += s[at..end].find(':')?;
        if s[from..at].contains(" #") {
            return None;
        }
        if at + 1 == end || s[at + 1..].starts_with([' ', '\t']) {
            return Some(at);
        }
        at += 1;
    }
}

fn strip_comment(line: &str) -> &str {
    if line.trim_start().starts_with('#') { "" } else { line.split(" #").next().unwrap_or(line) }
}

fn yaml_value(p: &mut Painter, from: usize, end: usize) {
    let s = p.text;
    let mut i = skip_blank(s, from, end);
    let flow = s[i..end].starts_with(['{', '[']);
    while let Some(c) = char_at(s, i, end) {
        let stop = match c {
            '#' if s[..i].ends_with([' ', '\t', '\n']) || i == 0 => {
                p.put(i, end, Token::Comment);
                return;
            }
            '"' | '\'' => {
                let stop = quoted(s, i, end, c);
                let key = flow && s[stop..end].starts_with(':');
                p.put(i, stop, if key { Token::Constant } else { Token::Text });
                stop
            }
            '{' | '}' | '[' | ']' | ',' if flow => i + 1,
            _ if c.is_whitespace() => i + c.len_utf8(),
            _ => {
                // Ein Wert reicht bis zum Kommentar, in `[…]` und `{…}` bis zum Trenner.
                let word = &s[i..end];
                let len = if flow {
                    word.find([',', '}', ']']).unwrap_or(word.len()).min(word.find(": ").map_or(word.len(), |k| k + 1))
                } else {
                    strip_comment(word).len()
                };
                let text = word[..len].trim_end();
                let token = if flow && text.ends_with(':') { Token::Constant } else { yaml_token(text) };
                p.put(i, i + text.len(), token);
                i + len.max(c.len_utf8())
            }
        };
        i = stop;
    }
}

fn yaml_token(text: &str) -> Token {
    let literal = ["true", "false", "yes", "no", "null", "~"].iter().any(|l| text.eq_ignore_ascii_case(l));
    let digits = text.trim_start_matches(['-', '+']);
    let number = digits.starts_with(|c: char| c.is_ascii_digit())
        && digits.chars().all(|c| c.is_ascii_digit() || ".-:+eExXTZ_".contains(c));
    match text.chars().next() {
        _ if literal || number => Token::Constant,
        Some('&' | '*') => Token::Constant,
        Some('!') => Token::Keyword,
        _ => Token::Text,
    }
}

// ---- INI, TOML ----

pub(crate) fn ini(p: &mut Painter, from: usize, to: usize) {
    let s = p.text;
    let mut i = from;
    while i < to {
        let end = line_end(s, i, to);
        let at = skip_blank(s, i, end);
        let line = &s[at..end];
        let next = match line.find('=') {
            _ if line.starts_with(['#', ';']) => {
                p.put(at, end, Token::Comment);
                end
            }
            _ if line.starts_with('[') => {
                let close = s[at..end].rfind(']').map_or(end, |k| at + k + 1);
                p.put(at, close, Token::Section);
                ini_value(p, close, end, end)
            }
            Some(k) => {
                p.put(at, at + line[..k].trim_end().len(), Token::Constant);
                ini_value(p, at + k + 1, end, to)
            }
            None => ini_value(p, at, end, to),
        };
        i = next.max(end) + 1;
    }
}

/// Wert bis zum Zeilenende; mehrzeilige Zeichenketten reichen weiter. Liefert das Ende.
fn ini_value(p: &mut Painter, from: usize, end: usize, to: usize) -> usize {
    let s = p.text;
    let mut i = from;
    while i < end {
        let Some(c) = char_at(s, i, end) else { break };
        let rest = &s[i..to];
        if let Some(mark) = ["\"\"\"", "'''"].into_iter().find(|m| rest.starts_with(m)) {
            let stop = past(s, i + 3, to, mark);
            p.put(i, stop, Token::Text);
            i = stop;
        } else if c == '"' || c == '\'' {
            let stop = quoted(s, i, end, c);
            p.put(i, stop, Token::Text);
            i = stop;
        } else if c == '#' || c == ';' {
            p.put(i, end, Token::Comment);
            i = end;
        } else if c.is_ascii_digit() {
            // Auch Datum und Uhrzeit.
            let stop = skip(s, i, end, |c| c.is_ascii_alphanumeric() || "_.:-+".contains(c));
            p.put(i, stop, Token::Constant);
            i = stop;
        } else if is_word(c) {
            let stop = skip(s, i, end, is_word);
            if matches!(&s[i..stop], "true" | "false" | "on" | "off" | "yes" | "no") {
                p.put(i, stop, Token::Constant);
            }
            i = stop;
        } else {
            i += c.len_utf8();
        }
    }
    i
}

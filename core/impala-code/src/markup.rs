//! HTML/XML (mit eingebettetem CSS und JavaScript), Markdown und Diff.

use crate::langs::{Lang, find};
use crate::painter::{Painter, char_at, is_word, line_end, lines, past, skip, skip_blank};
use crate::{Token, lexer, paint};

fn is_tag(c: char) -> bool {
    c.is_alphanumeric() || "_.:-".contains(c)
}

pub(crate) fn xml(p: &mut Painter, from: usize, to: usize) {
    let s = p.text;
    let mut i = from;
    while let Some(k) = s[i..to].find(['<', '&']) {
        i += k;
        let rest = &s[i..to];
        if rest.starts_with('&') {
            i = entity(p, i, to, Token::Builtin);
        } else if rest.starts_with("<!--") {
            let end = past(s, i + 4, to, "-->");
            p.put(i, end, Token::Comment);
            i = end;
        } else if rest.starts_with("<![CDATA[") {
            i = past(s, i, to, "]]>");
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            let end = past(s, i, to, if rest.starts_with("<?") { "?>" } else { ">" });
            p.put(i, end, Token::Constant);
            i = end;
        } else {
            i = element(p, i, to);
        }
    }
}

/// `&amp;`, `&#223;`; liefert das Ende (sonst hinter dem `&`).
fn entity(p: &mut Painter, i: usize, to: usize, token: Token) -> usize {
    let end = skip(p.text, i + 1, to, |c| c == '#' || c.is_ascii_alphanumeric());
    if end > i + 1 && p.text[end..to].starts_with(';') {
        p.put(i, end + 1, token);
        return end + 1;
    }
    i + 1
}

/// Tag ab `<`; bei `<style>` und `<script>` auch der Inhalt.
fn element(p: &mut Painter, i: usize, to: usize) -> usize {
    let s = p.text;
    let closing = s[i..to].starts_with("</");
    let from = i + if closing { 2 } else { 1 };
    let mut at = skip(s, from, to, is_tag);
    if at == from || s[from..].starts_with(|c: char| c.is_ascii_digit()) {
        return i + 1;
    }
    p.put(from, at, Token::Tag);
    let name = s[from..at].to_ascii_lowercase();
    let mut value = false;
    while let Some(c) = char_at(s, at, to) {
        match c {
            '>' => {
                at += 1;
                break;
            }
            '<' => return at,
            '=' => {
                value = true;
                at += 1;
                continue;
            }
            '"' | '\'' => {
                let end = s[at + 1..to].find(c).map_or(to, |k| at + k + 2);
                p.put(at, end, Token::Text);
                at = end;
            }
            c if c.is_whitespace() => {
                at += c.len_utf8();
                continue;
            }
            _ if value => {
                let end = skip(s, at, to, |c| !c.is_whitespace() && !"\"'=<>`".contains(c));
                p.put(at, end, Token::Text);
                at = end.max(at + c.len_utf8());
            }
            c if is_tag(c) => {
                let end = skip(s, at, to, is_tag);
                p.put(at, end, Token::Constant);
                at = end;
            }
            _ => at += c.len_utf8(),
        }
        value = false;
    }
    let inner = match name.as_str() {
        "style" => "css",
        "script" => "javascript",
        _ => return at,
    };
    if closing || s[..at].ends_with("/>") {
        return at;
    }
    let close = format!("</{name}");
    let end = s[at..to].to_ascii_lowercase().find(&close).map_or(to, |k| at + k);
    if let Some(syntax) = find(inner) {
        paint(syntax, p, at, end);
    }
    end
}

// ---- Markdown ----

pub(crate) fn markdown(p: &mut Painter, from: usize, to: usize) {
    let s = p.text;
    let mut fence: Option<&str> = None;
    // Eingerückter Code nur nach einer Leerzeile, sonst ist es eine Fortsetzung.
    let mut blank = true;
    for (start, end) in lines(s, from, to) {
        let line = &s[start..end];
        let text = line.trim_start();
        let at = end - text.len();
        if let Some(open) = fence {
            p.put(start, (end + 1).min(to), Token::Comment);
            if text.starts_with(open) {
                fence = None;
            }
            continue;
        }
        let mark = skip(s, at, end, |c| c == '#');
        if text.starts_with("```") || text.starts_with("~~~") {
            fence = Some(&text[..3]);
            p.put(at, (end + 1).min(to), Token::Comment);
        } else if blank && (line.starts_with("    ") || line.starts_with('\t')) && !text.is_empty() {
            p.put(at, end, Token::Comment);
            continue;
        } else if (1..=6).contains(&(mark - at)) && s[mark..end].starts_with([' ', '\t']) {
            p.put(at, end, Token::Section);
        } else if text.starts_with('>') {
            p.put(at, end, Token::Tag);
        } else if !is_rule(text) {
            let mut from = at;
            if let Some(stop) = bullet(s, at, end) {
                p.put(at, stop, Token::Bullet);
                from = stop;
            }
            inline(p, from, end);
        }
        blank = text.is_empty();
    }
}

/// `---`, `* * *`
fn is_rule(line: &str) -> bool {
    let mark = line.chars().next().filter(|c| "-*_".contains(*c));
    mark.is_some_and(|m| line.chars().all(|c| c == m || c == ' ') && line.matches(m).count() >= 3)
}

/// Ende eines Listenzeichens (`-`, `1.`).
fn bullet(s: &str, at: usize, end: usize) -> Option<usize> {
    let digits = skip(s, at, end, |c| c.is_ascii_digit());
    let stop = match char_at(s, digits, end)? {
        '.' if digits > at => digits + 1,
        '-' | '*' | '+' if digits == at => at + 1,
        _ => return None,
    };
    s[stop..end].starts_with([' ', '\t']).then_some(stop)
}

fn inline(p: &mut Painter, from: usize, to: usize) {
    let s = p.text;
    let mut i = from;
    while let Some(c) = char_at(s, i, to) {
        let rest = &s[i..to];
        let wrapped = |mark: &str| {
            let inner = rest.strip_prefix(mark)?;
            let len = inner.find(mark).filter(|&n| n > 0 && !inner.starts_with(' '))?;
            Some(i + len + 2 * mark.len())
        };
        let inside_word = s[from..i].ends_with(is_word);
        let hit = match c {
            '`' => wrapped("`").map(|e| (e, Token::Comment)),
            '*' => wrapped("**").map(|e| (e, Token::Strong)).or_else(|| wrapped("*").map(|e| (e, Token::Emphasis))),
            '_' if !inside_word => {
                wrapped("__").map(|e| (e, Token::Strong)).or_else(|| wrapped("_").map(|e| (e, Token::Emphasis)))
            }
            '&' => {
                i = entity(p, i, to, Token::Constant);
                continue;
            }
            '<' => {
                let end = past(s, i, to, ">");
                xml(p, i, end);
                i = end;
                continue;
            }
            // `[Text](ziel)`: Der Text ist hervorgehoben, das Ziel nicht.
            '[' => rest.find("](").map(|k| {
                p.put(i + 1, i + k, Token::Text);
                (past(s, i + k, to, ")"), Token::Text)
            }),
            _ => None,
        };
        match hit {
            Some((end, _)) if c == '[' => i = end,
            Some((end, token)) => {
                p.put(i, end, token);
                i = end;
            }
            None => i += c.len_utf8(),
        }
    }
}

// ---- Diff ----

pub(crate) fn diff(p: &mut Painter, from: usize, to: usize) {
    let s = p.text;
    for (start, end) in lines(s, from, to) {
        let line = &s[start..end];
        let head = ["Index: ", "index", "===", "---", "+++", "*** ", "diff --git"];
        if line.starts_with("@@") {
            // Hinter dem zweiten `@@` steht nur Zusammenhang.
            p.put(start, past(s, start + 2, end, "@@"), Token::Constant);
        } else if head.iter().any(|h| line.starts_with(h)) {
            p.put(start, end, Token::Comment);
        } else if line.starts_with(['+', '!']) {
            p.put(start, end, Token::Addition);
        } else if line.starts_with('-') {
            p.put(start, end, Token::Deletion);
        }
    }
}

/// Zeile eines Terminal-Mitschnitts: Eingabe hinter `$ `, `# `, `> ` oder `>>> `, sonst Ausgabe.
pub(crate) fn session(input: &'static Lang, marks: &[&str], p: &mut Painter, from: usize, to: usize) {
    let s = p.text;
    for (start, end) in lines(s, from, to) {
        let prompt = marks.iter().find_map(|m| {
            // Vor `$`/`#` darf Benutzer und Pfad stehen (`user@rechner:~$ `).
            let k = if m.len() == 2 { s[start..end].find(m)? } else { s[start..end].starts_with(m).then_some(0)? };
            let lead = &s[start..start + k];
            let ok = !lead.contains(' ') && (lead.is_empty() || lead.contains(['@', '~', '/', ']']));
            ok.then_some(start + k + m.len())
        });
        if let Some(at) = prompt {
            p.put(start, at, Token::Constant);
            lexer::paint(input, p, skip_blank(s, at, end), line_end(s, at, end));
        }
    }
}

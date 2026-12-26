use std::borrow::Cow;
use std::fmt::Write as _;

use super::math_symbols::{accent_mark, is_style_wrapper, latex_symbol, map_mathbb_char};

// ---------------------------------------------------------------------------
// LaTeX-Bereinigung & Textumbruch

pub(super) fn take_braced(s: &str) -> Option<(&str, &str)> {
    let mut depth = 1usize;
    for (idx, b) in s.bytes().enumerate() {
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&s[..idx], &s[idx + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

fn ascii_cmd_len(s: &str) -> usize {
    s.bytes().take_while(u8::is_ascii_alphabetic).count()
}

/// Entpackt Stil-Hüllen (`\text{…}`, `\mathrm{…}`, …) sowie `\mathbb{…}` in einem Durchlauf.
fn expand_style_and_mathbb(input: &str) -> Cow<'_, str> {
    let mut out: Option<String> = None;
    let mut rest = input;
    let mut consumed = 0usize;

    while let Some(pos) = rest.find('\\') {
        let after = &rest[pos + 1..];
        let name_len = ascii_cmd_len(after);
        let name = &after[..name_len];
        let tail = &after[name_len..];

        if name == "mathbb"
            && let Some(a) = tail.strip_prefix('{')
            && let Some((inner, r)) = take_braced(a)
        {
            let buf = out.get_or_insert_with(|| {
                let mut s = String::with_capacity(input.len());
                s.push_str(&input[..consumed]);
                s
            });
            buf.push_str(&rest[..pos]);
            let expanded = expand_style_and_mathbb(inner);
            buf.extend(expanded.chars().map(map_mathbb_char));
            consumed = input.len() - r.len();
            rest = r;
            continue;
        }

        let after_open = if name == "operatorname" {
            tail.strip_prefix("*{").or_else(|| tail.strip_prefix('{'))
        } else if is_style_wrapper(name) {
            tail.strip_prefix('{')
        } else {
            None
        };

        if let Some(a) = after_open
            && let Some((inner, r)) = take_braced(a)
        {
            let buf = out.get_or_insert_with(|| {
                let mut s = String::with_capacity(input.len());
                s.push_str(&input[..consumed]);
                s
            });
            buf.push_str(&rest[..pos]);
            buf.push_str(&expand_style_and_mathbb(inner));
            consumed = input.len() - r.len();
            rest = r;
            continue;
        }

        let step = pos + 1 + name_len;
        if let Some(buf) = out.as_mut() {
            buf.push_str(&rest[..step]);
        }
        consumed += step;
        rest = tail;
    }

    match out {
        Some(mut buf) => {
            buf.push_str(rest);
            Cow::Owned(buf)
        }
        None => Cow::Borrowed(input),
    }
}

/// Ersetzt `\frac`/`\dfrac`/`\tfrac`/`\cfrac`, `\binom`/`\dbinom`/`\tbinom` und `\sqrt` rekursiv.
fn expand_math_macros(input: &str) -> Cow<'_, str> {
    let mut out: Option<String> = None;
    let mut rest = input;
    let mut consumed = 0usize;

    while let Some(pos) = rest.find('\\') {
        let after = &rest[pos + 1..];
        let name_len = ascii_cmd_len(after);
        let name = &after[..name_len];
        let tail = &after[name_len..];

        match name {
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                if let Some(a1) = tail.strip_prefix('{')
                    && let Some((num, r1)) = take_braced(a1)
                    && let Some(a2) = r1.trim_start().strip_prefix('{')
                    && let Some((den, r2)) = take_braced(a2)
                {
                    let buf = out.get_or_insert_with(|| {
                        let mut s = String::with_capacity(input.len());
                        s.push_str(&input[..consumed]);
                        s
                    });
                    buf.push_str(&rest[..pos]);
                    let n = expand_math_macros(num);
                    let d = expand_math_macros(den);
                    if n.contains([' ', '+', '-']) {
                        let _ = write!(buf, "({n})");
                    } else {
                        buf.push_str(&n);
                    }
                    buf.push('/');
                    if d.contains([' ', '+', '-']) {
                        let _ = write!(buf, "({d})");
                    } else {
                        buf.push_str(&d);
                    }
                    consumed = input.len() - r2.len();
                    rest = r2;
                    continue;
                }
                if name != "frac" && tail.starts_with('{') {
                    let buf = out.get_or_insert_with(|| {
                        let mut s = String::with_capacity(input.len());
                        s.push_str(&input[..consumed]);
                        s
                    });
                    buf.push_str(&rest[..pos]);
                    buf.push_str("\\frac{");
                    rest = &tail[1..];
                    consumed = input.len() - rest.len();
                    continue;
                }
            }
            "binom" | "dbinom" | "tbinom" => {
                if let Some(a1) = tail.strip_prefix('{')
                    && let Some((n, r1)) = take_braced(a1)
                    && let Some(a2) = r1.trim_start().strip_prefix('{')
                    && let Some((k, r2)) = take_braced(a2)
                {
                    let buf = out.get_or_insert_with(|| {
                        let mut s = String::with_capacity(input.len());
                        s.push_str(&input[..consumed]);
                        s
                    });
                    buf.push_str(&rest[..pos]);
                    let n = expand_math_macros(n);
                    let k = expand_math_macros(k);
                    let _ = write!(buf, "binom({}, {})", n.trim(), k.trim());
                    consumed = input.len() - r2.len();
                    rest = r2;
                    continue;
                }
                if name != "binom" && tail.starts_with('{') {
                    let buf = out.get_or_insert_with(|| {
                        let mut s = String::with_capacity(input.len());
                        s.push_str(&input[..consumed]);
                        s
                    });
                    buf.push_str(&rest[..pos]);
                    buf.push_str("\\binom{");
                    rest = &tail[1..];
                    consumed = input.len() - rest.len();
                    continue;
                }
            }
            "sqrt" => {
                let buf = out.get_or_insert_with(|| {
                    let mut s = String::with_capacity(input.len());
                    s.push_str(&input[..consumed]);
                    s
                });
                buf.push_str(&rest[..pos]);
                let mut cur = tail;
                if let Some(a) = cur.strip_prefix('[')
                    && let Some(end) = a.find(']')
                {
                    let _ = write!(buf, "^{{{}}}", &a[..end]);
                    cur = &a[end + 1..];
                }
                buf.push('√');
                if let Some(a) = cur.trim_start().strip_prefix('{')
                    && let Some((inner, r)) = take_braced(a)
                {
                    let inner = expand_math_macros(inner.trim());
                    let single = inner.chars().count() == 1
                        || (inner.starts_with('\\') && inner[1..].bytes().all(|b| b.is_ascii_alphabetic()));
                    if single {
                        buf.push_str(&inner);
                    } else {
                        let _ = write!(buf, "({inner})");
                    }
                    rest = r;
                } else {
                    rest = cur;
                }
                consumed = input.len() - rest.len();
                continue;
            }
            _ => {}
        }

        let step = pos + 1 + name_len;
        if let Some(buf) = out.as_mut() {
            buf.push_str(&rest[..step]);
        }
        consumed += step;
        rest = tail;
    }

    match out {
        Some(mut buf) => {
            buf.push_str(rest);
            Cow::Owned(buf)
        }
        None => Cow::Borrowed(input),
    }
}

/// Ersetzt `\name` über den ganzen Befehlsnamen (nicht per Präfix, sonst würde `\le` in `\left` greifen).
fn replace_commands(s: &str) -> Cow<'_, str> {
    let mut out: Option<String> = None;
    let mut rest = s;
    let mut consumed = 0usize;

    while let Some(pos) = rest.find('\\') {
        let after = &rest[pos + 1..];
        let name_len = ascii_cmd_len(after);
        if name_len > 0 {
            let name = &after[..name_len];
            if let Some(sym) = latex_symbol(name) {
                let buf = out.get_or_insert_with(|| {
                    let mut b = String::with_capacity(s.len());
                    b.push_str(&s[..consumed]);
                    b
                });
                buf.push_str(&rest[..pos]);
                buf.push_str(sym);
                rest = &after[name_len..];
                // Unsichtbarer Begrenzer `\left.` / `\right.` schluckt den Punkt.
                if (name == "left" || name == "right")
                    && let Some(r) = rest.strip_prefix('.')
                {
                    rest = r;
                }
                consumed = s.len() - rest.len();
                continue;
            }
            let step = pos + 1 + name_len;
            if let Some(buf) = out.as_mut() {
                buf.push_str(&rest[..step]);
            }
            consumed += step;
            rest = &after[name_len..];
            continue;
        }

        let repl = match after.as_bytes().first().copied() {
            Some(b',' | b';' | b':' | b' ') => Some(" "),
            Some(b'!' | b'(' | b')' | b'[' | b']') => Some(""),
            Some(b'{' | b'}' | b'%' | b'_' | b'&' | b'#' | b'$') => Some(&after[..1]),
            Some(b'|') => Some("‖"),
            _ => None,
        };
        if let Some(rep) = repl {
            let buf = out.get_or_insert_with(|| {
                let mut b = String::with_capacity(s.len());
                b.push_str(&s[..consumed]);
                b
            });
            buf.push_str(&rest[..pos]);
            buf.push_str(rep);
            rest = &after[1..];
            consumed = s.len() - rest.len();
        } else {
            let step = pos + 1;
            if let Some(buf) = out.as_mut() {
                buf.push_str(&rest[..step]);
            }
            consumed += step;
            rest = after;
        }
    }

    match out {
        Some(mut buf) => {
            buf.push_str(rest);
            Cow::Owned(buf)
        }
        None => Cow::Borrowed(s),
    }
}

fn push_accented(out: &mut String, inner: &str, name: &str, mark: char) {
    let t = inner.trim();
    if t.is_empty() {
        return;
    }
    // Mehrzeichen-Überstrich (`\overline{AB}`) markiert jedes Zeichen mit Combining Overline.
    if name == "overline" && t.chars().count() > 1 {
        for c in t.chars() {
            out.push(c);
            out.push('\u{0305}');
        }
        return;
    }
    let mut chars = t.chars();
    if let Some(first) = chars.next() {
        out.push(first);
        out.push(mark);
        out.push_str(chars.as_str());
    }
}

/// Ersetzt LaTeX-Akzente (`\dot{x}`, `\ddot{x}`, `\tilde{C}`, `\hat{\omega}`, auch `\dot x`).
fn replace_accents(s: &str) -> Cow<'_, str> {
    let mut out: Option<String> = None;
    let mut rest = s;
    let mut consumed = 0usize;

    while let Some(pos) = rest.find('\\') {
        let after = &rest[pos + 1..];
        let name_len = ascii_cmd_len(after);
        if name_len > 0
            && let Some(mark) = accent_mark(&after[..name_len])
        {
            let name = &after[..name_len];
            let tail = &after[name_len..];
            let tail_trim = tail.trim_start();
            if let Some(a) = tail_trim.strip_prefix('{')
                && let Some((inner, r)) = take_braced(a)
            {
                let buf = out.get_or_insert_with(|| {
                    let mut b = String::with_capacity(s.len());
                    b.push_str(&s[..consumed]);
                    b
                });
                buf.push_str(&rest[..pos]);
                let inner_done = replace_accents(inner);
                push_accented(buf, &inner_done, name, mark);
                rest = r;
                consumed = s.len() - rest.len();
                continue;
            }
            if tail.starts_with(char::is_whitespace)
                && let Some(ch) = tail_trim.chars().next()
                && !ch.is_whitespace()
            {
                let buf = out.get_or_insert_with(|| {
                    let mut b = String::with_capacity(s.len());
                    b.push_str(&s[..consumed]);
                    b
                });
                buf.push_str(&rest[..pos]);
                buf.push(ch);
                buf.push(mark);
                rest = &tail_trim[ch.len_utf8()..];
                consumed = s.len() - rest.len();
                continue;
            }
        }
        let step = pos + 1;
        if let Some(buf) = out.as_mut() {
            buf.push_str(&rest[..step]);
        }
        consumed += step;
        rest = after;
    }

    match out {
        Some(mut buf) => {
            buf.push_str(rest);
            Cow::Owned(buf)
        }
        None => Cow::Borrowed(s),
    }
}

pub(super) fn format_math_cow(raw: &str) -> Cow<'_, str> {
    if !raw.contains(['$', '\\']) && !raw.contains("{,}") {
        return Cow::Borrowed(raw);
    }
    // `{,}` ist die deutsche Dezimalkomma-Schreibweise in LaTeX.
    let mut s: Cow<'_, str> = if raw.contains('$') { Cow::Owned(raw.replace('$', "")) } else { Cow::Borrowed(raw) };
    if s.contains("{,}") {
        s = Cow::Owned(s.replace("{,}", ","));
    }
    if !s.contains('\\') {
        return s;
    }
    if let Cow::Owned(next) = expand_style_and_mathbb(&s) {
        s = Cow::Owned(next);
    }
    if let Cow::Owned(next) = expand_math_macros(&s) {
        s = Cow::Owned(next);
    }
    if s.contains('\\')
        && let Cow::Owned(next) = replace_commands(&s)
    {
        s = Cow::Owned(next);
    }
    if s.contains('\\')
        && let Cow::Owned(next) = replace_accents(&s)
    {
        s = Cow::Owned(next);
    }
    s
}

pub fn format_math_text(raw: &str) -> String {
    format_math_cow(raw).into_owned()
}


pub(super) fn for_each_bold<'a>(mut rest: &'a str, mut f: impl FnMut(bool, &'a str)) {
    while let Some(pos) = rest.find("**") {
        let after = &rest[pos + 2..];
        if let Some(end) = after.find("**")
            && end > 0
        {
            if pos > 0 {
                f(false, &rest[..pos]);
            }
            f(true, &after[..end]);
            rest = &after[end + 2..];
            continue;
        }
        break;
    }
    if !rest.is_empty() {
        f(false, rest);
    }
}

pub(super) fn count_bold_markers(text: &str) -> usize {
    text.matches("**").count()
}

pub(super) fn plain_math_cow(raw: &str) -> Cow<'_, str> {
    let math = format_math_cow(raw);
    if !math.contains("**") {
        return math;
    }
    let mut out = String::with_capacity(math.len());
    for_each_bold(&math, |_, chunk| out.push_str(chunk));
    Cow::Owned(out)
}

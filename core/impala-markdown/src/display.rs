//! Freies Markdown (KI-Antworten, Karten, importierter Text) für die Anzeige in die Schreibweise der
//! Notizen bringen: Der Block-Parser kennt nur, was der Editor schreibt. Gespeichert wird das nie.

use crate::js::trim;

/// Zeilenweise: Code-Zäune nach links (`~~~` wird ```` ``` ````), Überschriften ab Ebene 4 auf 3, Tabellen
/// ohne Rand-Striche, unterstrichene Überschriften, `***`/`___` als Trennlinie.
pub(crate) fn plain_lines(md: &str) -> String {
    let lines: Vec<&str> = md.split('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let body = line.trim_start_matches([' ', '\t']);
        let next = lines.get(i + 1).copied().unwrap_or("");
        i += 1;
        if let Some((mark, count)) = fence(body) {
            let lead = line.len() - body.len();
            let closes = |l: &str| {
                let t = trim(l);
                t.len() >= count && t.bytes().all(|b| b == mark)
            };
            let from = i;
            while i < lines.len() && !closes(lines[i]) {
                i += 1;
            }
            let code = &lines[from..i];
            // Steht im Code selbst eine ```-Zeile, braucht der Zaun mehr Striche.
            let inner = code.iter().map(|l| l.bytes().take_while(|&b| b == b'`').count()).max().unwrap_or(0);
            let ticks = "`".repeat(if inner < 3 { 3 } else { inner + 1 });
            out.push(format!("{ticks}{}", trim(&body[count..])));
            for l in code {
                let cut = l.bytes().take(lead).take_while(|b| matches!(b, b' ' | b'\t')).count();
                out.push(l[cut..].to_owned());
            }
            if i < lines.len() {
                out.push(ticks);
                i += 1;
            }
            continue;
        }
        let hashes = body.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&hashes) && body[hashes..].starts_with([' ', '\t']) {
            out.push(format!("{}{}", &"###"[..hashes.min(3)], &body[hashes..]));
        } else if is_rule(body) {
            out.push("---".to_owned());
        } else if body.starts_with('>') {
            out.push(body.to_owned());
        } else if !body.is_empty() && next.len() >= 3 && trim(next).bytes().all(|b| b == b'=') && !trim(next).is_empty() {
            out.push(format!("# {body}"));
            i += 1;
        } else if body.contains('|') && is_separator(next) {
            out.push(row(body));
            while i < lines.len() && lines[i].contains('|') && !trim(lines[i]).is_empty() {
                out.push(row(lines[i]));
                i += 1;
            }
        } else {
            out.push(line.to_owned());
        }
    }
    out.join("\n")
}

/// Code-Zaun am Zeilenanfang: Zeichen und Anzahl.
fn fence(body: &str) -> Option<(u8, usize)> {
    let mark = body.bytes().next().filter(|b| matches!(b, b'`' | b'~'))?;
    let count = body.bytes().take_while(|&b| b == mark).count();
    // „```x```“ in einer Zeile ist Code im Satz.
    (count >= 3 && !(mark == b'`' && body[count..].contains('`'))).then_some((mark, count))
}

/// `***`, `___`, `* * *`, `- - -`
fn is_rule(body: &str) -> bool {
    let marks: Vec<u8> = body.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    marks.len() >= 3 && matches!(marks[0], b'*' | b'_' | b'-') && marks.iter().all(|b| *b == marks[0])
}

fn is_separator(line: &str) -> bool {
    line.contains('|') && line.contains('-') && trim(line).chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn row(line: &str) -> String {
    let t = trim(line);
    let (open, close) = (if t.starts_with('|') { "" } else { "|" }, if t.ends_with('|') { "" } else { "|" });
    format!("{open}{t}{close}")
}

/// `_kursiv_` und `__fett__` als `*…*` und `**…**`; Unterstriche in Wörtern und Adressen bleiben.
/// Link-Titel (`[a](url "Titel")`) fallen weg.
pub(crate) fn emphasis(s: &str) -> String {
    if !s.contains('_') && !s.contains("](") {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(c) = s[i..].chars().next() {
        if c == '_' && !out.ends_with(|p: char| p.is_alphanumeric() || matches!(p, '_' | '\\')) {
            let count = s[i..].bytes().take_while(|&b| b == b'_').count();
            if let Some(end) = closing(s, i + count, count) {
                let stars = "*".repeat(count);
                out.push_str(&stars);
                out.push_str(&emphasis(&s[i + count..end]));
                out.push_str(&stars);
                i = end + count;
                continue;
            }
            out.push_str(&s[i..i + count]);
            i += count;
            continue;
        }
        let len = if s[i..].starts_with("](") || s[i..].starts_with("http") {
            // Adresse als Ganzes
            s[i..].find(char::is_whitespace).unwrap_or(s.len() - i)
        } else {
            c.len_utf8()
        };
        out.push_str(&s[i..i + len]);
        let link = s[i..].starts_with("](");
        i += len;
        if link && let Some(title) = link_title(&s[i..]) {
            i += title;
        }
    }
    out
}

/// Länge von ` "Titel"` direkt vor der schließenden Klammer.
fn link_title(s: &str) -> Option<usize> {
    let quoted = s.trim_start_matches(' ').strip_prefix('"')?;
    let end = quoted.find('"').filter(|&k| quoted[k + 1..].starts_with(')') && !quoted[..k].contains('\n'))?;
    Some(s.len() - quoted.len() + end + 1)
}

/// Schließende Unterstriche gleicher Zahl im selben Absatz.
fn closing(s: &str, from: usize, count: usize) -> Option<usize> {
    if count > 3 || s[from..].starts_with(char::is_whitespace) {
        return None;
    }
    let limit = s[from..].find("\n\n").map_or(s.len(), |k| from + k);
    let mut i = from;
    while let Some(k) = s[i..limit].find('_') {
        i += k;
        let run = s[i..limit].bytes().take_while(|&b| b == b'_').count();
        let before = s[..i].chars().next_back().is_some_and(|c| !c.is_whitespace() && c != '\\');
        let after = s[i + run..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        if run == count && before && after && i > from {
            return Some(i);
        }
        i += run;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeilen() {
        assert_eq!(plain_lines("#### Tief\nText\n***"), "### Tief\nText\n---");
        assert_eq!(plain_lines("Titel\n===="), "# Titel");
        assert_eq!(plain_lines("a | b\n--|--\n1 | 2\n\nx|y"), "|a | b|\n|--|--|\n|1 | 2|\n\nx|y");
        assert_eq!(plain_lines("1. a\n   ```py\n   x = 1\n     y\n   ```\n2. b"), "1. a\n```py\nx = 1\n  y\n```\n2. b");
        assert_eq!(plain_lines("~~~\n# kein Titel\n~~~"), "```\n# kein Titel\n```");
        assert_eq!(plain_lines("````md\n```\nx\n```\n````"), "````md\n```\nx\n```\n````");
        assert_eq!(plain_lines("```\noffen"), "```\noffen");
    }

    #[test]
    fn unterstriche() {
        assert_eq!(emphasis("_a_ und __b c__, snake_case_x, _ x _"), "*a* und **b c**, snake_case_x, _ x _");
        assert_eq!(emphasis("https://a.de/_x_ [l](b_c_d) (_e_)"), "https://a.de/_x_ [l](b_c_d) (*e*)");
        assert_eq!(emphasis("__init__ \\_a_"), "**init** \\_a_");
        assert_eq!(emphasis("[a](https://b.de/x_y \"T\") c"), "[a](https://b.de/x_y) c");
    }
}

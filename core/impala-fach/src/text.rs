//! Textregeln wie in `web/fach.js`: Bereinigen, Wortgrenzen-Treffer und Sammelseiten-Titel.
//!
//! Ohne die Unicode-Tabellen der `regex`-Bibliothek (WASM-Größe, siehe `impala-ai`): Wortgrenze ist
//! hier „kein Buchstabe und keine Ziffer“ nach `char::is_alphanumeric`. Abweichung von `\p{L}\p{N}`
//! der PWA nur bei seltenen kombinierenden Zeichen (`Other_Alphabetic`), die als Buchstabe zählen.

use std::collections::HashMap;

/// Länge, auf die Titel, Tags und Stapelnamen gekürzt werden (UTF-16-Einheiten wie `slice`).
const MAX_LEN: usize = 80;

/// `\s` in JavaScript (Leerraum und Zeilenenden).
pub(crate) fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}'
    )
}

pub(crate) fn is_word(c: char) -> bool {
    c.is_alphanumeric()
}

/// Erste `n` UTF-16-Einheiten (wie `String.prototype.slice(0, n)`); ein halbiertes Zeichen fällt weg.
pub(crate) fn utf16_prefix(s: &str, n: usize) -> &str {
    let mut units = 0;
    for (i, c) in s.char_indices() {
        units += c.len_utf16();
        if units > n {
            return &s[..i];
        }
    }
    s
}

/// `sanitize`: Steuerzeichen und Leerraum zu einem Leerzeichen, getrimmt, auf 80 Einheiten gekürzt.
pub fn sanitize(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut space = false;
    for c in value.chars() {
        if c <= '\u{1F}' || is_js_space(c) {
            space = true;
        } else {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(c);
        }
    }
    utf16_prefix(&out, MAX_LEN).to_owned()
}

/// Gleich ohne Groß-/Kleinschreibung (Kleinbuchstabe je Zeichen, wie das `i`-Flag mit `u`).
fn same(a: char, b: char) -> bool {
    a == b || fold(a) == fold(b)
}

fn fold(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

/// Beginnt `text[at..]` mit `term` (ohne Groß-/Kleinschreibung)? Liefert das Ende.
fn starts_with_at(text: &[char], at: usize, term: &[char]) -> Option<usize> {
    let end = at + term.len();
    (end <= text.len() && text[at..end].iter().zip(term).all(|(&a, &b)| same(a, b))).then_some(end)
}

/// Text für die Begriffssuche, einmal aufbereitet und von allen Fächern geteilt: Zeichen, ihre
/// Kleinform und die Stellen ohne Buchstabe/Ziffer (nur hinter ihnen darf ein Begriff beginnen).
pub(crate) struct Haystack {
    chars: Vec<char>,
    folded: Vec<char>,
    bounds: Vec<usize>,
}

impl Haystack {
    pub(crate) fn new(text: &str) -> Haystack {
        let chars: Vec<char> = text.chars().collect();
        let folded = chars.iter().map(|&c| fold(c)).collect();
        let bounds = chars.iter().enumerate().filter(|&(_, &c)| !is_word(c)).map(|(i, _)| i).collect();
        Haystack { chars, folded, bounds }
    }
}

/// Begriffe eines Fachs, längste zuerst (wie `buildBoundaryRegex`), in Kleinform.
pub(crate) struct Terms {
    list: Vec<Vec<char>>,
    /// Erstes Zeichen → Indizes in `list`, in deren Reihenfolge. An einer Stelle kommen nur Begriffe
    /// mit passendem Anfang in Frage; vorher wurden an jeder Wortgrenze alle verglichen (Fach einer
    /// Seite mit vielen Unterseiten: ~60 ms je Aufruf).
    by_first: HashMap<char, Vec<usize>>,
    /// Leere Begriffe passen überall (als kürzeste stehen sie hinten).
    empty: Vec<usize>,
}

impl Terms {
    pub(crate) fn new<'a>(terms: impl IntoIterator<Item = &'a String>) -> Option<Terms> {
        let mut list: Vec<&String> = terms.into_iter().collect();
        if list.is_empty() {
            return None;
        }
        // Stabil absteigend nach UTF-16-Länge wie `sort((a, b) => b.length - a.length)`.
        list.sort_by_key(|t| std::cmp::Reverse(t.encode_utf16().count()));
        let list: Vec<Vec<char>> = list.into_iter().map(|t| t.chars().map(fold).collect()).collect();
        let (mut by_first, mut empty) = (HashMap::<char, Vec<usize>>::new(), Vec::new());
        for (i, t) in list.iter().enumerate() {
            match t.first() {
                Some(&c) => by_first.entry(c).or_default().push(i),
                None => empty.push(i),
            }
        }
        Some(Terms { list, by_first, empty })
    }

    /// Anzahl der Treffer wie `text.match(regex).length` für
    /// `(?:^|[^\p{L}\p{N}])(?:t1|t2…)(?=$|[^\p{L}\p{N}])` mit `giu`.
    pub(crate) fn count(&self, text: &Haystack) -> usize {
        if text.chars.is_empty() {
            return 0;
        }
        let mut count = 0;
        // Erste Stelle, an der weitergesucht wird (hinter dem letzten Treffer).
        let mut next = 0;
        if let Some(end) = self.at(text, 0) {
            count += 1;
            next = end;
        }
        // Das Trennzeichen gehört zum Treffer und steht hinter dem vorigen.
        for &b in &text.bounds {
            if b < next {
                continue;
            }
            if let Some(end) = self.at(text, b + 1) {
                count += 1;
                next = end;
            }
        }
        count
    }

    /// Erster Begriff ab `at`, hinter dem eine Wortgrenze steht (wie das Zurückgehen der Alternative).
    fn at(&self, text: &Haystack, at: usize) -> Option<usize> {
        let bucket = text.folded.get(at).and_then(|c| self.by_first.get(c));
        bucket
            .into_iter()
            .flatten()
            .chain(&self.empty)
            .map(|&i| &self.list[i])
            .filter_map(|t| {
                let end = at + t.len();
                (end <= text.folded.len() && text.folded[at..end] == t[..]).then_some(end)
            })
            .find(|&end| end == text.chars.len() || !is_word(text.chars[end]))
    }
}

/// Wörter, an denen eine Sammelseite zu erkennen ist (`OVERVIEW_TITLE`).
const OVERVIEW_WORDS: [&str; 12] = [
    "semester",
    "wintersemester",
    "sommersemester",
    "übersicht",
    "uebersicht",
    "overview",
    "dashboard",
    "stundenplan",
    "studienplan",
    "klausurplan",
    "lernplan",
    "inhaltsverzeichnis",
];

/// `OVERVIEW_TITLE.test(...)`: vorn nur Zeichen ohne Buchstabe/Ziffer, dann ein Wort, dahinter
/// Ende oder kein Buchstabe („Semester3“ zählt).
pub(crate) fn overview_word(title: &[char]) -> bool {
    let start = title.iter().position(|&c| is_word(c)).unwrap_or(title.len());
    OVERVIEW_WORDS.iter().any(|w| {
        let w: Vec<char> = w.chars().collect();
        starts_with_at(title, start, &w).is_some_and(|end| end == title.len() || !title[end].is_alphabetic())
    })
}

/// `/^(?:fach|fachbereich|subject)\s*:\s*(.+)$/i` auf einem bereinigten Tag: der Teil hinter dem Doppelpunkt.
pub(crate) fn tag_value(tag: &str) -> Option<String> {
    let chars: Vec<char> = tag.chars().collect();
    ["fach", "fachbereich", "subject"].iter().find_map(|p| {
        let p: Vec<char> = p.chars().collect();
        let mut i = starts_with_at(&chars, 0, &p)?;
        while i < chars.len() && is_js_space(chars[i]) {
            i += 1;
        }
        if chars.get(i) != Some(&':') {
            return None;
        }
        let after = i + 1;
        let mut j = after;
        while j < chars.len() && is_js_space(chars[j]) {
            j += 1;
        }
        // `\s*` gibt notfalls ein Leerzeichen an `(.+)` zurück.
        let from = if j == chars.len() && j > after { j - 1 } else { j };
        (from < chars.len()).then(|| chars[from..].iter().collect())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(list: &[&str]) -> Terms {
        let owned: Vec<String> = list.iter().map(|s| s.to_string()).collect();
        Terms::new(&owned).unwrap()
    }

    fn chars(s: &str) -> Haystack {
        Haystack::new(s)
    }

    fn plain(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn treffer_nur_an_wortgrenzen() {
        let t = terms(&["info", "informatik"]);
        assert_eq!(t.count(&chars("Informatik und info")), 2);
        assert_eq!(t.count(&chars("infos")), 0);
        assert_eq!(t.count(&chars("mathe,mathe mathe")), 0);
        let m = terms(&["mathe"]);
        assert_eq!(m.count(&chars("mathe,mathe mathe")), 3);
        assert_eq!(m.count(&chars("Mathematik")), 0);
    }

    #[test]
    fn bereinigen_wie_js() {
        assert_eq!(sanitize("  a\u{0}\u{1}b \t c  "), "a b c");
        assert_eq!(sanitize(&"x".repeat(100)).len(), 80);
    }

    #[test]
    fn sammelseiten_und_tags() {
        assert!(overview_word(&plain("— Semester 3")));
        assert!(overview_word(&plain("Semester3")));
        assert!(!overview_word(&plain("Semesterplanung")));
        assert_eq!(tag_value("Fach: Mathe").as_deref(), Some("Mathe"));
        assert_eq!(tag_value("fachbereich :Physik").as_deref(), Some("Physik"));
        assert_eq!(tag_value("fach"), None);
    }
}

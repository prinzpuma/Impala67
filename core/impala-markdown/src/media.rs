//! Gespeicherte Medien in Markdown (`img:…`, `file:…`): Verweise finden und beim Export durch Dateipfade
//! ersetzen. Außerhalb der App führten die internen IDs ins Leere.

use std::ops::Range;

/// Ein Verweis auf eine gespeicherte Datei; `name` ist Bildtext bzw. Dateiname (kann leer sein).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaRef {
    pub id: String,
    pub name: String,
}

struct Found<'a> {
    range: Range<usize>,
    id: &'a str,
    name: &'a str,
    /// Einrückung eines `:::file`-Blocks; `None` bei `![…](…)`.
    indent: Option<&'a str>,
}

/// Alle Verweise, jede ID einmal, in Textreihenfolge.
pub fn media_refs(markdown: &str) -> Vec<MediaRef> {
    let mut out: Vec<MediaRef> = Vec::new();
    for f in find(markdown) {
        if !out.iter().any(|r| r.id == f.id) {
            out.push(MediaRef { id: f.id.to_owned(), name: f.name.to_owned() });
        }
    }
    out
}

/// Verweise auf `href(id)` umschreiben: Bilder bleiben Bilder, Dateiblöcke werden Links. Ohne Ziel bleibt
/// der Verweis stehen.
pub fn rewrite_media(markdown: &str, href: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut at = 0;
    for f in find(markdown) {
        let Some(target) = href(f.id) else { continue };
        out += &markdown[at..f.range.start];
        out += &match f.indent {
            None => format!("![{}]({target})", f.name),
            Some(indent) => format!("{indent}[{}]({target})", if f.name.is_empty() { "Datei" } else { f.name }),
        };
        at = f.range.end;
    }
    out + &markdown[at..]
}

fn find(md: &str) -> Vec<Found<'_>> {
    let mut out = Vec::new();
    let mut start = 0;
    for line in md.split_inclusive('\n') {
        match file_line(line, start) {
            Some(f) => out.push(f),
            None => images(line, start, &mut out),
        }
        start += line.len();
    }
    out
}

/// `:::file file:<ID> <Name>` als ganze Zeile.
fn file_line(line: &str, start: usize) -> Option<Found<'_>> {
    let body = line.trim_start();
    let indent = &line[..line.len() - body.len()];
    let rest = body.trim_end().strip_prefix(":::file")?;
    let target = rest.trim_start();
    if target.len() == rest.len() {
        return None;
    }
    let (id, name) = target.split_once(char::is_whitespace).unwrap_or((target, ""));
    is_stored(id).then(|| Found {
        range: start..start + indent.len() + body.trim_end().len(),
        id,
        name: name.trim(),
        indent: Some(indent),
    })
}

/// `![Text](img:<ID>)`, auch mit Titel hinter der Adresse.
fn images<'a>(line: &'a str, start: usize, out: &mut Vec<Found<'a>>) {
    let mut at = 0;
    while let Some(open) = line[at..].find("![").map(|i| at + i) {
        at = open + 2;
        let Some(close) = line[at..].find(']').map(|i| at + i) else { return };
        let Some(target) = line[close + 1..].strip_prefix('(') else { continue };
        let len = target.find(|c: char| c == ')' || c.is_whitespace()).unwrap_or(target.len());
        let (id, tail) = target.split_at(len);
        let title = tail.trim_start();
        let end = if title.starts_with(['"', '\'']) { title.find(')') } else { title.starts_with(')').then_some(0) };
        let Some(end) = end.filter(|_| is_stored(id)) else { continue };
        let stop = line.len() - title.len() + end + 1;
        out.push(Found { range: start + open..start + stop, id, name: &line[at..close], indent: None });
        at = stop;
    }
}

fn is_stored(id: &str) -> bool {
    id.strip_prefix("img:").or_else(|| id.strip_prefix("file:")).is_some_and(|rest| !rest.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn findet_und_ersetzt() {
        let md = "A ![Foto [1]](img:x) ![Skizze](img:a \"T\") und ![Netz](https://a.de/b.png)\n\
                  \x20 :::file file:v Mein Film.mp4\n:::file file:n\n:::file https://a.de/x.mp4 X\n![](img:a)";
        let refs: Vec<_> = media_refs(md).into_iter().map(|r| (r.id, r.name)).collect();
        let own = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(refs, [own("img:a", "Skizze"), own("file:v", "Mein Film.mp4"), own("file:n", "")]);
        let out = rewrite_media(md, &|id| (id != "file:v").then(|| format!("_assets/{}", &id[id.len() - 1..])));
        assert_eq!(
            out,
            "A ![Foto [1]](img:x) ![Skizze](_assets/a) und ![Netz](https://a.de/b.png)\n\
             \x20 :::file file:v Mein Film.mp4\n[Datei](_assets/n)\n:::file https://a.de/x.mp4 X\n![](_assets/a)"
        );
    }

    #[test]
    fn unfertiges_bleibt() {
        for md in ["![", "![a](img:x", "![a](img:)", ":::filefile:x", ":::file", "![ä](img:x 'offen", "![a] (img:x)"] {
            assert!(media_refs(md).is_empty(), "{md}");
            assert_eq!(rewrite_media(md, &|_| Some("y".into())), md);
        }
    }
}

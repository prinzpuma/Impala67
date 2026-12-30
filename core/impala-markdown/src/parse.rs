//! Markdown (`pg.content`) → Blöcke. Verhalten wie `parse()` in web/editor-markdown.js; die
//! dortigen Regexe sind hier von Hand nachgebaut (Kommentar je Regel = JS-Regex).

use crate::block::{Block, BlockKind, HeadingLevel, ListStyle};
use crate::js::{find_ci, is_word, is_ws, no_lt, prefix_word, strip_digits, strip_prefix_ci, trim, trim_start};
use crate::mime::mime_from_name;
use std::borrow::Cow;

pub(crate) const FENCE: &str = "```";

/// Parst Markdown in Blöcke. `uid` liefert neue Block-IDs, in derselben Reihenfolge wie im JS
/// (Kinder vor dem umschließenden Block).
pub fn parse(md: &str, uid: &mut dyn FnMut() -> String) -> Vec<Block> {
    parse_with(md, &mut Cx { uid, written: Vec::new() })
}

/// Wie [`parse`], dazu je nummeriertem Punkt die Nummer aus dem Text (Block-ID, Nummer): Eine von Code
/// unterbrochene Liste zählt in der Anzeige so weiter, wie sie geschrieben ist.
pub(crate) fn parse_numbered(md: &str, uid: &mut dyn FnMut() -> String) -> (Vec<Block>, Vec<(String, u32)>) {
    let mut cx = Cx { uid, written: Vec::new() };
    let blocks = parse_with(md, &mut cx);
    (blocks, cx.written)
}

struct Cx<'a> {
    uid: &'a mut dyn FnMut() -> String,
    written: Vec<(String, u32)>,
}

impl Cx<'_> {
    fn uid(&mut self) -> String {
        (self.uid)()
    }
}

fn parse_with(md: &str, cx: &mut Cx) -> Vec<Block> {
    let norm: Cow<'_, str> = if md.contains('\r') {
        Cow::Owned(md.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(md)
    };
    let lines: Vec<&str> = norm.split('\n').collect();
    parse_lines(&lines, cx)
}

struct Color<'a> {
    text: Option<&'a str>,
    bg: Option<&'a str>,
}

fn parse_lines(lines: &[&str], cx: &mut Cx) -> Vec<Block> {
    // Kopie nur, wenn hinter einem Block-Ende in derselben Zeile noch Text steht ([`put_back`]).
    let mut lines = Cow::Borrowed(lines);
    let mut out = Vec::new();
    let mut pending: Option<Color> = None;
    let mut i = 0;
    let mut push = |kind: BlockKind, id: String, pending: &mut Option<Color>| {
        let mut b = Block::new(id, kind);
        if let Some(c) = pending.take() {
            b.text_color = c.text.map(str::to_owned);
            b.bg_color = c.bg.map(str::to_owned);
        }
        out.push(b);
    };

    while i < lines.len() {
        let line = lines[i];
        let trimmed = trim(line);
        if trimmed.is_empty() {
            i += 1;
            continue;
        }
        if let Some((text, bg)) = color_meta(trimmed) {
            pending = Some(Color { text, bg });
            i += 1;
            continue;
        }

        // Code-Zaun. Enthält der Code selbst ```-Zeilen, schreibt serialize einen längeren Zaun
        // (````); der schließt erst bei gleich vielen Backticks. Fehlt der (alte Daten), endet der
        // Block wie früher an der ersten ```-Zeile.
        if line.starts_with(FENCE) {
            let ticks = line.len() - line.trim_start_matches('`').len();
            let language = match trim(&line[ticks..]) {
                "" => "text",
                l => l,
            };
            let start = i + 1;
            let end = fence_end(&lines, i).unwrap_or(lines.len());
            let text = lines[start..end].join("\n");
            i = end + 1;
            // Ein einzelnes Wort hinter dem Zaun ist eine Sprachangabe (nächster Zaun in alten Daten), kein Text.
            let rest = lines.get(end).map_or("", |closing| trim(closing.trim_start_matches('`')));
            if rest.contains(is_ws) {
                put_back(&mut lines, i, rest);
            }
            push(BlockKind::Code { language: language.to_owned(), text }, cx.uid(), &mut pending);
            continue;
        }

        // Formel: /^(\$\$|\\\[)(.*)$/ auf der getrimmten Zeile
        if let Some((end_token, first)) = math_start(trimmed) {
            let mut buf = Vec::new();
            let mut rest = "";
            i += 1;
            if let Some(end) = first.find(end_token) {
                buf.push(&first[..end]);
                rest = trim(&first[end + end_token.len()..]);
            } else {
                buf.push(first);
                while i < lines.len() {
                    let l = lines[i];
                    i += 1;
                    if let Some(end) = l.find(end_token) {
                        buf.push(&l[..end]);
                        rest = trim(&l[end + end_token.len()..]);
                        break;
                    }
                    buf.push(l);
                }
            }
            let mut text = trim(&buf.join("\n")).to_owned();
            // Satzzeichen hinter der Formel („$$x^2$$.“) gehören zu ihr, alles andere ist Text darunter.
            if rest.chars().all(|c| matches!(c, '.' | ',' | ';' | ':' | '!' | '?')) {
                text.push_str(rest);
            } else {
                put_back(&mut lines, i, rest);
            }
            push(BlockKind::Math { text }, cx.uid(), &mut pending);
            continue;
        }

        // /^:::heft\s+(\S+)/
        if let Some(heft_id) = heft(line) {
            push(BlockKind::Heft { heft_id: heft_id.to_owned() }, cx.uid(), &mut pending);
            i += 1;
            continue;
        }

        // /^:::file\s+(\S+)(?:\s+(.*))?$/
        if let Some((src, name)) = file(line) {
            push(BlockKind::File { src: src.to_owned(), name: name.to_owned() }, cx.uid(), &mut pending);
            i += 1;
            continue;
        }

        // Spalten (rekursiv)
        if prefix_word(line, ":::columns", false).is_some() {
            let mut cols: Vec<Vec<Block>> = Vec::new();
            let mut depth = 1;
            let mut buf: Vec<&str> = Vec::new();
            i += 1;
            while i < lines.len() && depth > 0 {
                let l = lines[i];
                // Code im Inneren als Ganzes übernehmen: Ein `</details>` oder `:::end` darin ist Text.
                if let Some(end) = fence_end(&lines, i).filter(|&e| trim(lines[e]).bytes().all(|b| b == b'`')) {
                    buf.extend_from_slice(&lines[i..=end]);
                    i = end + 1;
                    continue;
                }
                if prefix_word(l, ":::columns", false).is_some() {
                    depth += 1;
                }
                if prefix_word(l, ":::end", false).is_some() {
                    depth -= 1;
                    if depth == 0 {
                        i += 1;
                        break;
                    }
                }
                if depth == 1 && prefix_word(l, ":::split", false).is_some() {
                    cols.push(parse_lines(&buf, cx));
                    buf.clear();
                    i += 1;
                    continue;
                }
                buf.push(l);
                i += 1;
            }
            cols.push(parse_lines(&buf, cx));
            for c in cols.iter_mut() {
                if c.is_empty() {
                    c.push(empty_paragraph(cx));
                }
            }
            push(BlockKind::Columns { columns: cols }, cx.uid(), &mut pending);
            continue;
        }

        // Aufklappbereich <details> (verschachtelt)
        if prefix_word(trimmed, "<details", true).is_some() {
            let open = has_word_ci(line, "open");
            // Alles in einer Zeile: `<details><summary>Titel</summary>Inhalt</details>`
            let mut summary = summary_in(line).map(|(title, _)| title);
            let rest = summary_in(line).or_else(|| line.split_once('>')).map_or("", |(_, rest)| rest);
            let mut depth = 1;
            let mut buf: Vec<&str> = Vec::new();
            i += 1;
            put_back_details(&mut lines, i, rest);
            while i < lines.len() && depth > 0 {
                let mut l = lines[i];
                // Code im Inneren als Ganzes übernehmen: Ein `</details>` oder `:::end` darin ist Text.
                if let Some(end) = fence_end(&lines, i).filter(|&e| trim(lines[e]).bytes().all(|b| b == b'`')) {
                    buf.extend_from_slice(&lines[i..=end]);
                    i = end + 1;
                    continue;
                }
                let mut t = trim(l);
                if prefix_word(t, "<details", true).is_some() {
                    depth += 1;
                } else if let Some(end) = closing_at_end(&lines, i) {
                    t = &t[..end];
                    l = t;
                    lines.to_mut().insert(i + 1, "</details>");
                }
                if let Some(rest) = strip_prefix_ci(t, "</details>", true) {
                    depth -= 1;
                    if depth == 0 {
                        i += 1;
                        put_back(&mut lines, i, rest);
                        break;
                    }
                }
                // /^\s*<summary>([\s\S]*?)<\/summary>/i – nur der erste, ein weiterer ist Text.
                let titled = depth == 1 && summary.is_none() && strip_prefix_ci(t, "<summary>", true).is_some();
                if let Some((title, rest)) = summary_in(l).filter(|_| titled) {
                    summary = Some(title);
                    i += 1;
                    put_back_details(&mut lines, i, rest);
                    continue;
                }
                buf.push(l);
                i += 1;
            }
            let mut children = parse_lines(&buf, cx);
            if children.is_empty() {
                children.push(empty_paragraph(cx));
            }
            let summary = summary.unwrap_or("").to_owned();
            push(BlockKind::Toggle { summary, open, children }, cx.uid(), &mut pending);
            continue;
        }

        // Callout `> [!farbe] Titel` + folgende >-Zeilen
        if let Some((color, first)) = callout_head(line) {
            let mut buf: Vec<&str> = if first.is_empty() { Vec::new() } else { vec![first] };
            i += 1;
            while i < lines.len() && lines[i].starts_with('>') && callout_head(lines[i]).is_none() {
                buf.push(strip_quote(lines[i]));
                i += 1;
            }
            let mut children = parse_lines(&buf, cx);
            if children.is_empty() {
                children.push(empty_paragraph(cx));
            }
            push(BlockKind::Callout { color: color.to_ascii_lowercase(), children }, cx.uid(), &mut pending);
            continue;
        }

        // Zitat
        if line.starts_with('>') {
            let mut buf = Vec::new();
            while i < lines.len() && lines[i].starts_with('>') && callout_head(lines[i]).is_none() {
                buf.push(unescape(strip_quote(lines[i]), &quote_opens));
                i += 1;
            }
            push(BlockKind::Quote { text: buf.join("\n") }, cx.uid(), &mut pending);
            continue;
        }

        // GFM-Tabelle
        if is_table_line(line) {
            let mut rows: Vec<Vec<String>> = Vec::new();
            let table_start = i;
            while i < lines.len() && is_table_line(lines[i]) {
                let t = trim(lines[i]);
                let t = t.strip_prefix('|').unwrap_or(t);
                let raw = t.strip_suffix('|').unwrap_or(t);
                if !is_table_separator(raw, i - table_start) {
                    rows.push(split_cells(raw));
                }
                i += 1;
            }
            let width = rows.iter().map(Vec::len).max().unwrap_or(0).max(2);
            for r in rows.iter_mut() {
                r.resize(width, String::new());
            }
            if rows.is_empty() {
                rows = vec![vec![String::new(); 2]; 2];
            }
            push(BlockKind::Table { rows }, cx.uid(), &mut pending);
            continue;
        }

        if is_divider(line) {
            push(BlockKind::Divider, cx.uid(), &mut pending);
            i += 1;
            continue;
        }

        // Bild – Video/Audio/PDF als Medienblock (sonst kaputtes <img>)
        if let Some((alt, src)) = image(line) {
            let mime = mime_from_name(src).unwrap_or("");
            let kind = if mime.starts_with("video/") || mime.starts_with("audio/") || mime == "application/pdf" {
                BlockKind::File { src: src.to_owned(), name: alt.to_owned() }
            } else {
                BlockKind::Image { alt: alt.to_owned(), src: src.to_owned() }
            };
            push(kind, cx.uid(), &mut pending);
            i += 1;
            continue;
        }

        // /^(#{1,3})\s+(.*)$/
        if let Some((level, text)) = heading(line) {
            push(BlockKind::Heading { level, text: text.to_owned() }, cx.uid(), &mut pending);
            i += 1;
            continue;
        }

        // /^(\s*)([-*+]|\d+[.)])\s+(.*)$/ – Einrückung: 2 Leerzeichen oder 1 Tab je Ebene
        if let Some(item) = list_item(line) {
            let lead = indent_width(item.lead);
            let cont_indent = lead + 2;
            let mut cont = String::new();
            i += 1;
            // Folgezeilen (Shift+Enter) stehen 2 Leerzeichen tiefer
            while i < lines.len() {
                let l = lines[i];
                let body = l.trim_start_matches([' ', '\t']);
                let ws = indent_width(&l[..l.len() - body.len()]);
                if ws < cont_indent || starts_with_marker(body) || body.starts_with(FENCE) {
                    break;
                }
                cont.push('\n');
                let mut text_line: String = std::iter::repeat_n(' ', ws - cont_indent).collect();
                text_line.push_str(body);
                cont.push_str(&unescape(&text_line, &list_line_opens));
                i += 1;
            }
            let indent = u32::try_from(lead / 2).unwrap_or(u32::MAX);
            let todo = if item.bullet { todo_prefix(item.rest) } else { None };
            let (style, first) = match todo {
                Some((checked, rest)) => (ListStyle::Todo { checked }, Cow::Borrowed(rest)),
                None if item.bullet => (ListStyle::Bullet, unescape(item.rest, &bullet_opens)),
                None => (ListStyle::Number, Cow::Borrowed(item.rest)),
            };
            let kind = BlockKind::List { style, indent, text: first.into_owned() + &cont };
            let id = cx.uid();
            if let Some(n) = item.number {
                cx.written.push((id.clone(), n));
            }
            push(kind, id, &mut pending);
            continue;
        }

        // Absatz: Folgezeilen bis Leerzeile oder Blockanfang
        let start = i;
        i += 1;
        while i < lines.len() && !trim(lines[i]).is_empty() && !starts_block(lines[i]) {
            i += 1;
        }
        let text = lines[start..i]
            .iter()
            .enumerate()
            .map(|(k, l)| unescape(l, if k == 0 { &opens_block } else { &starts_block }))
            .collect::<Vec<_>>()
            .join("\n");
        push(BlockKind::Paragraph { text }, cx.uid(), &mut pending);
    }
    out
}

/// Beginnt in Zeile `at` ein Code-Zaun: Zeile, die ihn schließt (fehlt sie: `None`).
fn fence_end(lines: &[&str], at: usize) -> Option<usize> {
    let line = lines[at].strip_prefix(FENCE)?;
    let ticks = FENCE.len() + line.len() - line.trim_start_matches('`').len();
    let closes = |fence: &str| (at + 1..lines.len()).find(|&k| lines[k].starts_with(fence));
    match ticks {
        3 => closes(FENCE),
        _ => closes(&"`".repeat(ticks)).or_else(|| closes(FENCE)),
    }
}

// --- Geschützte Zeilen -------------------------------------------------------------------------
// Ein Absatz „3. Oktober“ wäre beim nächsten Lesen eine Liste (und die 3 weg), „> 5“ ein Zitat.
// serialize schreibt solche Zeilen deshalb wie in CommonMark mit `\` nach der Einrückung
// (`\> 5`, `\- x`) bzw. vor dem Punkt einer Zahl (`3\. Oktober`); parse nimmt genau diesen `\`
// wieder weg. Zeilen, die schon so aussehen (`\- x` als Text), bekommen einen weiteren `\` – so ist
// der Rückweg eindeutig.

/// Stelle, an der serialize den `\` einfügt.
pub(crate) fn escape_at(line: &str) -> usize {
    let lead = line.len() - trim_start(line).len();
    let body = &line[lead..];
    let digits = body.len() - body.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits > 0 && body[digits..].starts_with(['.', ')']) { lead + digits } else { lead }
}

/// Den von serialize gesetzten `\` entfernen (Gegenstück zu `escape_at`).
fn drop_escape(line: &str) -> Option<String> {
    let lead = line.len() - trim_start(line).len();
    let body = &line[lead..];
    let digits = body.len() - body.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let at = if body.starts_with('\\') {
        lead
    } else if digits > 0 && (body[digits..].starts_with("\\.") || body[digits..].starts_with("\\)")) {
        lead + digits
    } else {
        return None;
    };
    Some(format!("{}{}", &line[..at], &line[at + 1..]))
}

/// Muss `line` geschützt geschrieben werden? `opens` = würde sie an dieser Stelle als anderer
/// Block (bzw. Blockgrenze) gelesen.
pub(crate) fn needs_escape(line: &str, opens: &dyn Fn(&str) -> bool) -> bool {
    let mut l = Cow::Borrowed(line);
    loop {
        if opens(&l) {
            return true;
        }
        match drop_escape(&l) {
            Some(u) => l = Cow::Owned(u),
            None => return false,
        }
    }
}

/// Gegenstück zu `needs_escape` beim Lesen.
fn unescape<'a>(line: &'a str, opens: &dyn Fn(&str) -> bool) -> Cow<'a, str> {
    match drop_escape(line) {
        Some(u) if needs_escape(&u, opens) => Cow::Owned(u),
        _ => Cow::Borrowed(line),
    }
}

/// Für Vorschauen (Auszug, Teaser, Bibliothek): geschützte Zeile ohne ihren `\`.
pub(crate) fn shown(line: &str) -> Cow<'_, str> {
    let any = |l: &str| opens_block(l) || starts_block(l) || list_line_opens(l) || bullet_opens(l) || quote_opens(l);
    unescape(line, &any)
}

/// Erste Zeile eines Absatzes: Liest parse_lines sie als etwas anderes als einen Absatz?
pub(crate) fn opens_block(line: &str) -> bool {
    let t = trim(line);
    color_meta(t).is_some()
        || line.starts_with(FENCE)
        || math_start(t).is_some()
        || heft(line).is_some()
        || file(line).is_some()
        || prefix_word(line, ":::columns", false).is_some()
        || prefix_word(t, "<details", true).is_some()
        || line.starts_with('>')
        || is_table_line(line)
        || is_divider(line)
        || image(line).is_some()
        || heading(line).is_some()
        || list_item(line).is_some()
}

/// Folgezeile eines Listenpunkts: beendet sie den Punkt?
pub(crate) fn list_line_opens(line: &str) -> bool {
    let body = line.trim_start_matches([' ', '\t']);
    starts_with_marker(body) || body.starts_with(FENCE)
}

/// Text eines Aufzählungspunkts: „[ ] x“ wäre ein To-do.
pub(crate) fn bullet_opens(text: &str) -> bool {
    todo_prefix(trim_start(text)).is_some()
}

/// Zitatzeile: „[!rot] x“ wäre ein Callout-Kopf.
pub(crate) fn quote_opens(line: &str) -> bool {
    callout_head(&format!(">{line}")).is_some()
}

fn empty_paragraph(cx: &mut Cx) -> Block {
    Block::new(cx.uid(), BlockKind::Paragraph { text: String::new() })
}

/// /^<!--@c:([a-z]+)?(?:;bg:([a-z]+))?-->$/
pub(crate) fn color_meta(t: &str) -> Option<(Option<&str>, Option<&str>)> {
    let mid = t.strip_prefix("<!--@c:")?.strip_suffix("-->")?;
    let rest = mid.trim_start_matches(|c: char| c.is_ascii_lowercase());
    let text = &mid[..mid.len() - rest.len()];
    let bg = match rest {
        "" => None,
        _ => {
            let bg = rest.strip_prefix(";bg:")?;
            if bg.is_empty() || !bg.chars().all(|c| c.is_ascii_lowercase()) {
                return None;
            }
            Some(bg)
        }
    };
    Some(((!text.is_empty()).then_some(text), bg))
}

fn math_start(t: &str) -> Option<(&'static str, &str)> {
    let (end, first) = if let Some(r) = t.strip_prefix("$$") { ("$$", r) } else { ("\\]", t.strip_prefix("\\[")?) };
    no_lt(first).then_some((end, first))
}

/// `\s+(\S+)` nach einem Präfix: (Wert, Rest dahinter)
fn ws_then_token(rest: &str) -> Option<(&str, &str)> {
    let after = trim_start(rest);
    if after.len() == rest.len() || after.is_empty() {
        return None;
    }
    let end = after.find(is_ws).unwrap_or(after.len());
    Some((&after[..end], &after[end..]))
}

fn heft(line: &str) -> Option<&str> {
    ws_then_token(line.strip_prefix(":::heft")?).map(|(id, _)| id)
}

fn file(line: &str) -> Option<(&str, &str)> {
    let (src, rest) = ws_then_token(line.strip_prefix(":::file")?)?;
    // (?:\s+(.*))?$ – Name ohne Zeilenende-Zeichen
    let name = trim_start(rest);
    no_lt(name).then_some((src, name))
}

/// /^>\s*\[!([a-z]+)\]\s*(.*)$/i → (Farbe, Titel).
/// Abweichung (JS-Fehler): JS verlangt für den Callout `(.*)$`, schließt die Zeile aber schon
/// ohne `$` vom Zitat aus. Enthält der Titel U+2028/U+2029, nimmt keine Regel die Zeile – die
/// Zitat-Schleife läuft ohne Fortschritt endlos (Editor hängt). Hier gilt eine Regel für beides:
/// solche Zeilen sind Callouts.
fn callout_head(line: &str) -> Option<(&str, &str)> {
    let rest = trim_start(line.strip_prefix('>')?).strip_prefix("[!")?;
    let after = rest.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    let color = &rest[..rest.len() - after.len()];
    if color.is_empty() {
        return None;
    }
    Some((color, trim_start(after.strip_prefix(']')?)))
}

/// .replace(/^>\s?/, "")
fn strip_quote(line: &str) -> &str {
    let rest = line.strip_prefix('>').unwrap_or(line);
    match rest.chars().next() {
        Some(c) if is_ws(c) => &rest[c.len_utf8()..],
        _ => rest,
    }
}

/// /^\s*\|.*\|\s*$/
fn is_table_line(line: &str) -> bool {
    let t = trim(line);
    t.len() >= 2 && t.starts_with('|') && t.ends_with('|') && no_lt(&t[1..t.len() - 1])
}

/// Trennzeile unter dem Tabellenkopf (`index` = Zeile der Tabelle). Nur die zweite Zeile darf kurz sein
/// (`|-|-|`); anderswo zählen nur echte Trennstriche (`---`). Abweichung (JS-Fehler): JS hielt jede Zeile aus
/// Leerraum, `-` und `:` dafür – leere Zeilen und Zeilen mit „-“ in allen Zellen gingen beim Laden verloren.
fn is_table_separator(raw: &str, index: usize) -> bool {
    if index == 1 {
        return raw.contains('-') && raw.chars().all(|c| is_ws(c) || matches!(c, ':' | '|' | '-'));
    }
    raw.split('|').all(|cell| {
        let c = trim(cell).trim_matches(':');
        c.len() >= 3 && c.bytes().all(|b| b == b'-')
    })
}

/// raw.split(/(?<!\\)\|/) und je Zelle `\|` → `|`, trim
fn split_cells(raw: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut start = 0;
    let mut prev = '\0';
    for (k, c) in raw.char_indices() {
        if c == '|' && prev != '\\' {
            cells.push(&raw[start..k]);
            start = k + 1;
        }
        prev = c;
    }
    cells.push(&raw[start..]);
    cells.into_iter().map(|c| trim(&c.replace("\\|", "|")).to_owned()).collect()
}

/// /^\s*---+\s*$/
pub(crate) fn is_divider(line: &str) -> bool {
    let t = trim(line);
    t.len() >= 3 && t.bytes().all(|b| b == b'-')
}

/// /^!\[([^\]]*)\]\(([^)\s]+)\)\s*$/ → (alt, src), dazu nachsichtiger als die JS-Regex:
/// Alt-Text mit `]` (Dateiname „Foto [1]“) und paarige Klammern in der Adresse
/// („Datei_(1).jpg“) – beides war sonst nach dem Speichern ein Absatz mit Markdown-Text.
pub(crate) fn image(line: &str) -> Option<(&str, &str)> {
    let (alt, after) = line.strip_prefix("![")?.split_once("](")?;
    let src = after.trim_end_matches(is_ws).strip_suffix(')')?;
    let ok = !src.is_empty() && !src.contains(is_ws) && (!src.contains(')') || balanced(src));
    ok.then_some((alt, src))
}

fn balanced(s: &str) -> bool {
    let mut depth = 0usize;
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' => match depth.checked_sub(1) {
                Some(d) => depth = d,
                None => return false,
            },
            _ => {}
        }
    }
    depth == 0
}

fn heading(line: &str) -> Option<(HeadingLevel, &str)> {
    let rest = line.trim_start_matches('#');
    let level = match line.len() - rest.len() {
        1 => HeadingLevel::H1,
        2 => HeadingLevel::H2,
        3 => HeadingLevel::H3,
        _ => return None,
    };
    let text = trim_start(rest);
    (text.len() < rest.len() && no_lt(text)).then_some((level, text))
}

struct ListItem<'a> {
    lead: &'a str,
    bullet: bool,
    /// Geschriebene Nummer eines nummerierten Punkts.
    number: Option<u32>,
    rest: &'a str,
}

/// `[-*+]` bzw. `\d+[.)]` am Anfang: (Aufzählungszeichen?, Rest)
fn marker(s: &str) -> Option<(bool, &str)> {
    if let Some(r) = s.strip_prefix(['-', '*', '+']) {
        return Some((true, r));
    }
    let r = strip_digits(s)?;
    Some((false, r.strip_prefix(['.', ')'])?))
}

fn list_item(line: &str) -> Option<ListItem<'_>> {
    let body = trim_start(line);
    let (bullet, after) = marker(body)?;
    let rest = trim_start(after);
    (rest.len() < after.len() && no_lt(rest)).then(|| ListItem {
        lead: &line[..line.len() - body.len()],
        bullet,
        number: if bullet { None } else { body[..body.len() - after.len() - 1].parse().ok() },
        rest,
    })
}

/// /^([-*+]|\d+[.)])\s/
fn starts_with_marker(s: &str) -> bool {
    marker(s).is_some_and(|(_, r)| r.starts_with(is_ws))
}

/// Breite der Einrückung, Tab = 2 Leerzeichen (alle JS-Leerzeichen sind 1 UTF-16-Einheit).
fn indent_width(lead: &str) -> usize {
    lead.chars().map(|c| if c == '\t' { 2 } else { 1 }).sum()
}

/// /^\[( |x|X)\]\s?(.*)$/
fn todo_prefix(text: &str) -> Option<(bool, &str)> {
    let rest = text.strip_prefix('[')?;
    let checked = match rest.chars().next()? {
        ' ' => false,
        'x' | 'X' => true,
        _ => return None,
    };
    let rest = rest[1..].strip_prefix(']')?;
    let rest = match rest.chars().next() {
        Some(c) if is_ws(c) => &rest[c.len_utf8()..],
        _ => rest,
    };
    Some((checked, rest))
}

/// /\bopen\b/i irgendwo in der Zeile
fn has_word_ci(line: &str, word: &str) -> bool {
    let mut from = 0;
    while let Some(k) = find_ci(line, word, from) {
        let before = line[..k].chars().next_back().is_none_or(|c| !is_word(c));
        let after = line[k + word.len()..].chars().next().is_none_or(|c| !is_word(c));
        if before && after {
            return true;
        }
        from = k + 1;
    }
    false
}

/// /<summary>([\s\S]*?)<\/summary>(.*)/i → (Titel, Rest der Zeile)
fn summary_in(line: &str) -> Option<(&str, &str)> {
    let start = find_ci(line, "<summary>", 0)? + "<summary>".len();
    let end = find_ci(line, "</summary>", start)?;
    Some((&line[start..end], &line[end + "</summary>".len()..]))
}

/// Text, der hinter dem Ende eines Blocks in derselben Zeile steht (KI-Antworten, Importe), als eigene
/// Zeile `at` weiterlesen: Er ginge sonst beim nächsten Speichern verloren. Bloße Satzzeichen
/// (```` ``` ````, `$$`, `|---|`) sind kein Text und rissen nur den Rest der Seite in einen Block.
fn put_back<'a>(lines: &mut Cow<[&'a str]>, at: usize, rest: &'a str) {
    let rest = trim(rest);
    if !rest.bytes().all(|b| b.is_ascii_punctuation() || b == b' ') {
        lines.to_mut().insert(at, rest);
    }
}

/// [`put_back`] hinter dem Kopf eines Aufklappbereichs; `</details>` steht danach je am Zeilenanfang.
fn put_back_details<'a>(lines: &mut Cow<[&'a str]>, at: usize, mut rest: &'a str) {
    let mut at = at;
    while let Some(end) = find_ci(rest, "</details>", 1) {
        let before = lines.len();
        put_back(lines, at, &rest[..end]);
        at += lines.len() - before;
        rest = &rest[end..];
    }
    put_back(lines, at, rest);
}

/// „letzter Satz</details>“ in Zeile `at`: Stelle des `</details>` in der getrimmten Zeile. Schließt nur, wenn
/// vor dem nächsten `<details>` kein eigenes `</details>` mehr kommt; sonst gehört es zum Text.
fn closing_at_end(lines: &[&str], at: usize) -> Option<usize> {
    let line = trim(lines[at]);
    let end = line.len().checked_sub("</details>".len())?;
    if end == 0 || !line.get(end..)?.eq_ignore_ascii_case("</details>") {
        return None;
    }
    let tag = lines[at + 1..].iter().map(|l| trim(l)).find(|l| {
        prefix_word(l, "<details", true).is_some() || strip_prefix_ci(l, "</details>", true).is_some()
    });
    tag.is_none_or(|l| !l.starts_with("</")).then_some(end)
}

/// Beginnt mit dieser Zeile ein neuer Block (Absatzende)? Wie die JS-Regex im Absatz-Zweig:
/// /^(#{1,3}\s|>|\s*([-*+]|\d+[.)])\s|\s*\||\s*---+\s*$|:::|<details\b|<\/details\b|\$\$|\\\[)/
/// plus Code-Zaun, Farbmarke und Bild.
pub(crate) fn starts_block(line: &str) -> bool {
    let hashes = line.len() - line.trim_start_matches('#').len();
    let body = trim_start(line);
    ((1..=3).contains(&hashes) && line[hashes..].starts_with(is_ws))
        || line.starts_with('>')
        || starts_with_marker(body)
        || body.starts_with('|')
        || is_divider(line)
        || line.starts_with(":::")
        || prefix_word(line, "<details", false).is_some()
        || prefix_word(line, "</details", false).is_some()
        || line.starts_with("$$")
        || line.starts_with("\\[")
        || line.starts_with(FENCE)
        || color_meta(trim(line)).is_some()
        || image(line).is_some()
}

#[cfg(test)]
mod bench_tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn parse_leistung_und_roundtrip() {
        let mut md = String::new();
        for s in 0..25 {
            md.push_str(&format!("# Abschnitt {s}\n\nDies ist ein normaler Absatz mit **fett**, *kursiv* und `Code` sowie einer [[Verlinkung]].\n\n"));
            md.push_str("- Punkt eins\n  - Unterpunkt A\n  - Unterpunkt B\n- [x] Erledigt\n- [ ] Offen\n\n");
            md.push_str("```rust\nfn demo(x: i32) -> i32 { x * 2 }\n```\n\n");
            md.push_str("$$\n\\int_0^1 x^2 \\, dx = \\frac{1}{3}\n$$\n\n");
            md.push_str("| Spalte A | Spalte B |\n|---|---|\n| Wert 1 | Wert 2 |\n\n");
        }
        let mut n = 0usize;
        let blocks = parse(&md, &mut || { n += 1; format!("b{n}") });
        assert!(blocks.len() > 100);

        let t0 = Instant::now();
        let mut total = 0usize;
        for _ in 0..50 {
            let mut k = 0usize;
            total += parse(&md, &mut || { k += 1; format!("b{k}") }).len();
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert!(total > 0);
        eprintln!("markdown::parse (~{} lines): 50 runs = {ms:.2} ms ({:.2} ms/run)", md.lines().count(), ms / 50.0);
    }
}

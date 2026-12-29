//! Befehle aus Slash-, Link- und Blockmenü sowie die Kürzel beim Tippen („## “, „---“). Vorlage ist die PWA.

use super::*;

/// Ziele von „Umwandeln in“ in Menü-Reihenfolge; Namen wie im Slash-Menü.
const TURN_TARGETS: [&str; 11] =
    ["p", "h1", "h2", "h3", "todo", "bullet", "number", "toggle", "quote", "callout", "code"];

/// Einträge des Menüs „Umwandeln in“.
pub fn turn_targets() -> Vec<crate::SlashCommand> {
    TURN_TARGETS.iter().filter_map(|key| crate::SLASH_COMMANDS.iter().find(|c| c.key == *key).copied()).collect()
}

/// Was ein Kürzel aus einem Absatz macht.
enum Shortcut {
    /// Kürzel am Anfang; der Text hinter dem Caret bleibt.
    Prefix(ShortcutType),
    Divider,
    Math,
    Code(String),
}

/// Kürzel in einem Absatz mit dem ganzen Text `text`, in dem gerade vor `caret` (UTF-16) getippt wurde.
fn shortcut(text: &str, caret: u32) -> Option<Shortcut> {
    match text {
        // „—-“ / „–-“: Intelligente Gedankenstriche (iPad) machen aus „--“ einen Strich.
        "---" | "—-" | "–-" => return Some(Shortcut::Divider),
        "$$" => return Some(Shortcut::Math),
        _ => {}
    }
    let upto = &text[..byte_at16(text, caret)];
    if let Some(language) = text.strip_prefix("```") {
        // Nur „```sprache“ als ganzer Text mit dem Caret am Ende: Drei Backticks vor bestehendem Text machten
        // ihn sonst zur „Sprache“, und der Text wäre weg.
        let whole = upto == text && !language.contains(|c: char| c.is_whitespace() || c == '`');
        let language = if language.is_empty() { "javascript" } else { language };
        return whole.then(|| Shortcut::Code(language.to_owned()));
    }
    // Nur direkt nach dem Leerzeichen: „1. “ aus „1. Punkt“ soll beim Löschen nichts umwandeln.
    let (kind, rest) = shortcut_type(upto).filter(|_| upto.ends_with(' '))?;
    rest.is_empty().then_some(Shortcut::Prefix(kind))
}

/// Löst dieser Text beim Tippen ein Kürzel aus ([`EditCommand::Shortcut`])? Nur für Absätze fragen.
pub fn is_live_shortcut(text: &str, caret: u32) -> bool {
    shortcut(text, caret).is_some()
}

pub(super) fn run_shortcut(list: &mut Vec<Block>, i: usize, text: &str, caret: u32, uid: NewId) -> Outcome {
    let (BlockKind::Paragraph { .. }, Some(found)) = (&list[i].kind, shortcut(text, caret)) else {
        return Outcome::NOTHING;
    };
    let id = list[i].id.clone();
    match found {
        Shortcut::Prefix(kind) => {
            list[i].set_rich_text(text[byte_at16(text, caret)..].to_owned());
            let target = match kind {
                ShortcutType::H1 => "h1",
                ShortcutType::H2 => "h2",
                ShortcutType::H3 => "h3",
                ShortcutType::Bullet => "bullet",
                ShortcutType::Number => "number",
                ShortcutType::Todo { .. } => "todo",
                ShortcutType::Quote => "quote",
                ShortcutType::Code => "code",
            };
            list[i] = convert_block(&list[i], target);
            if let (ShortcutType::Todo { checked: true }, BlockKind::List { style, .. }) = (kind, &mut list[i].kind) {
                *style = ListStyle::Todo { checked: true };
            }
            Outcome::changed().focus(id, FocusAt::Offset, 0)
        }
        Shortcut::Divider => divider(list, i, "", "", uid),
        Shortcut::Math => {
            list[i].kind = BlockKind::Math { text: String::new() };
            Outcome::changed().focus(id, FocusAt::Open, 0)
        }
        Shortcut::Code(language) => {
            list[i].kind = BlockKind::Code { language, text: String::new() };
            Outcome::changed().focus(id, FocusAt::Offset, 0)
        }
    }
}

/// Trennlinie an der Schreibmarke: `before` bleibt darüber stehen, `after` steht darunter in einem neuen Absatz.
fn divider(list: &mut Vec<Block>, i: usize, before: &str, after: &str, uid: NewId) -> Outcome {
    let below = Block::paragraph(uid(), after.to_owned());
    let below_id = below.id.clone();
    place_block(list, i, before, BlockKind::Divider, uid);
    let at = if trim(before).is_empty() { i + 1 } else { i + 2 };
    list.insert(at, below);
    Outcome::changed().focus(below_id, FocusAt::Offset, 0)
}

/// Neuer Block anstelle des Textblocks `i`; hat der noch Text (`keep`), bleibt er davor stehen. Liefert die ID.
fn place_block(list: &mut Vec<Block>, i: usize, keep: &str, kind: BlockKind, uid: NewId) -> String {
    if trim(keep).is_empty() {
        list[i] = Block::new(list[i].id.clone(), kind);
        return list[i].id.clone();
    }
    list[i].set_rich_text(keep.to_owned());
    list.insert(i + 1, Block::new(uid(), kind));
    list[i + 1].id.clone()
}

/// Eintrag `key` des Slash-Menüs. „/suche“ (`query` Zeichen) vor `end` entfällt, Text dahinter bleibt.
pub(super) fn slash(list: &mut Vec<Block>, i: usize, key: &str, end: u32, query: u32, uid: NewId) -> Outcome {
    let Some(text) = list[i].rich_text() else { return Outcome::NOTHING };
    let id = list[i].id.clone();
    let end_byte = byte_at16(text, end);
    let start = byte_at16(text, end.saturating_sub(query + 1));
    let start = if text[start..end_byte].starts_with('/') { start } else { end_byte };
    let (before, after) = (text[..start].to_owned(), text[end_byte..].to_owned());
    let caret = len16(&before);
    let rest = format!("{before}{after}");
    let empty = |uid: NewId| vec![Block::paragraph(uid(), String::new())];

    let kind = match key {
        "p" | "h1" | "h2" | "h3" | "todo" | "bullet" | "number" | "quote" => {
            list[i].set_rich_text(rest);
            list[i] = convert_block(&list[i], key);
            return Outcome::changed().focus(id, FocusAt::Offset, caret);
        }
        "divider" => return divider(list, i, &before, &after, uid),
        // Text und Schreibmarke stehen bereit; Datei wählen bzw. Heft anlegen macht die App ([`EditCommand::Insert`]).
        "image" | "pdf" | "file" | "heft" => {
            list[i].set_rich_text(rest);
            return Outcome::changed().focus(id, FocusAt::Offset, caret);
        }
        // Danach öffnet die App das Link-Menü.
        "link" => {
            list[i].set_rich_text(format!("{before}[[{after}"));
            return Outcome::changed().focus(id, FocusAt::Offset, caret + 2);
        }
        // Callout und Toggle nehmen den Text auf.
        "callout" => {
            let child = Block::paragraph(uid(), rest);
            let child_id = child.id.clone();
            list[i] = Block::new(id, BlockKind::Callout { color: "blue".into(), children: vec![child] });
            return Outcome::changed().focus(child_id, FocusAt::Offset, caret);
        }
        "toggle" => {
            let kind = BlockKind::Toggle { summary: rest, open: true, children: empty(uid) };
            list[i] = Block::new(id.clone(), kind);
            return Outcome::changed().focus(id, FocusAt::Summary, 0);
        }
        "code" => BlockKind::Code { language: "javascript".into(), text: String::new() },
        "mermaid" | "svg" => BlockKind::Code { language: key.into(), text: String::new() },
        "math" => BlockKind::Math { text: String::new() },
        "table" => BlockKind::Table { rows: vec![vec![String::new(); 2]; 2] },
        "columns" => BlockKind::Columns { columns: vec![empty(uid), empty(uid)] },
        _ => return Outcome::NOTHING,
    };
    let first_child = match &kind {
        BlockKind::Columns { columns } => columns[0].first().map(|b| b.id.clone()),
        _ => None,
    };
    let is_code = matches!(kind, BlockKind::Code { .. });
    let new_id = place_block(list, i, &rest, kind, uid);
    match first_child {
        Some(child) => Outcome::changed().focus(child, FocusAt::Offset, 0),
        None => Outcome::changed().focus(new_id, if is_code { FocusAt::Offset } else { FocusAt::Open }, 0),
    }
}

/// „[[suche“ vor `end` wird zum Link auf die Seite, Text dahinter bleibt.
pub(super) fn link(b: &mut Block, end: u32, page: &str, title: &str) -> Outcome {
    let Some(text) = b.rich_text() else { return Outcome::NOTHING };
    let end = byte_at16(text, end);
    let start = text[..end].rfind("[[").unwrap_or(end);
    // Eckige Klammern im Titel beendeten den Link-Text vorzeitig.
    let title = title.replace(['[', ']'], "");
    let title = if trim(&title).is_empty() { "Ohne Titel" } else { &title };
    let head = format!("{}[{title}](#{page})", &text[..start]);
    let caret = len16(&head);
    let whole = head + &text[end..];
    b.set_rich_text(whole);
    Outcome::changed().focus(b.id.clone(), FocusAt::Offset, caret)
}

/// „Umwandeln in“ ([`turn_into`]) samt Schreibmarke.
pub(super) fn turn(b: &mut Block, target: &str, uid: NewId) -> Outcome {
    let next = turn_into(b, target, uid);
    if next == *b {
        return Outcome::NOTHING;
    }
    *b = next;
    match &b.kind {
        BlockKind::Toggle { .. } => Outcome::changed().focus(b.id.clone(), FocusAt::Summary, 0),
        BlockKind::Callout { .. } => Outcome::changed().focus(b.id.clone(), FocusAt::Inside, 0),
        _ => Outcome::changed().focus(b.id.clone(), FocusAt::End, 0),
    }
}

/// Text- und Hintergrundfarbe schließen sich aus; `None` entfernt beide.
pub(super) fn color(b: &mut Block, color: Option<&str>, background: bool) -> Outcome {
    let color = color.map(str::to_owned);
    let (text, bg) = if background { (None, color) } else { (color, None) };
    if (&b.text_color, &b.bg_color) == (&text, &bg) {
        return Outcome::NOTHING;
    }
    (b.text_color, b.bg_color) = (text, bg);
    Outcome::changed()
}

/// Bild, Datei oder Heft hinter Block `i`; ein leerer Textblock macht dafür Platz.
pub(super) fn insert(list: &mut Vec<Block>, i: usize, block: &Block) -> Outcome {
    if list[i].rich_text().is_some_and(|t| trim(t).is_empty()) {
        list[i] = block.clone();
    } else {
        list.insert(i + 1, block.clone());
    }
    Outcome::changed()
}

/// Plus am Griff: Absatz mit „/“ darunter, die App öffnet das Slash-Menü.
pub(super) fn slash_below(list: &mut Vec<Block>, i: usize, uid: NewId) -> Outcome {
    let b = Block::paragraph(uid(), "/".into());
    let id = b.id.clone();
    list.insert(i + 1, b);
    Outcome::changed().focus(id, FocusAt::Offset, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(md: &str, cmd: impl Fn(String) -> EditCommand) -> (String, FocusAt, u32) {
        let mut n = 0;
        let mut uid = || {
            n += 1;
            format!("n{n}")
        };
        let mut blocks = crate::parse(md, &mut uid);
        let id = blocks[0].id.clone();
        let out = apply(&mut blocks, &cmd(id), &mut uid);
        let focus = out.focus.map_or((FocusAt::Select, 0), |f| (f.at, f.offset));
        (crate::serialize(&blocks).trim().to_owned(), focus.0, focus.1)
    }

    fn slash(md: &str, key: &str, end: u32, query: u32) -> (String, FocusAt, u32) {
        run(md, |id| EditCommand::Slash { id, key: key.into(), end, query })
    }

    #[test]
    fn slash_behaelt_den_text_um_die_schreibmarke() {
        assert_eq!(slash("Übung /h2 Rest", "h2", 9, 2), ("## Übung  Rest".into(), FocusAt::Offset, 6));
        assert_eq!(slash("vor /tr nach", "divider", 7, 2).0, "vor \n\n---\n\n nach");
        assert_eq!(slash("/tr", "divider", 3, 2).0, "---");
        assert_eq!(slash("vor /code", "code", 9, 4).0, "vor \n\n```javascript\n\n```");
        assert_eq!(slash("/svg", "svg", 4, 3).0, "```svg\n\n```");
        assert_eq!(slash("a /li b", "link", 5, 2), ("a [[ b".into(), FocusAt::Offset, 4));
        assert_eq!(slash("a /bi", "image", 5, 2), ("a".into(), FocusAt::Offset, 2));
        assert_eq!(slash("Merke /ca", "callout", 9, 2).1, FocusAt::Offset);
        assert_eq!(slash("Merke /to", "toggle", 9, 2).1, FocusAt::Summary);
        assert_eq!(slash("/ta", "table", 3, 2).1, FocusAt::Open);
        assert_eq!(slash("/xx", "gibtsnicht", 3, 2).0, "/xx");
    }

    #[test]
    fn link_ersetzt_die_suche() {
        let link = |md: &str, end, title: &str| {
            run(md, |id| EditCommand::Link { id, end, page: "p1".into(), title: title.into() })
        };
        assert_eq!(link("siehe [[Ze dort", 10, "[Kap. 1] Zelle").0, "siehe [Kap. 1 Zelle](#p1) dort");
        assert_eq!(link("[[", 2, ""), ("[Ohne Titel](#p1)".into(), FocusAt::Offset, 17));
    }

    #[test]
    fn kuerzel_beim_tippen() {
        // Der getippte Text steht erst im Befehl, im Block noch der Stand davor.
        let typed = |text: &str, caret| {
            assert!(is_live_shortcut(text, caret), "{text}");
            run("x", |id| EditCommand::Shortcut { id, text: text.into(), caret })
        };
        assert_eq!(typed("## Titel", 3), ("## Titel".into(), FocusAt::Offset, 0));
        assert_eq!(typed("[x] fertig", 4).0, "- [x] fertig");
        assert_eq!(typed("—-", 2).0, "---");
        assert_eq!(typed("```rust", 7).0, "```rust\n\n```");
        assert_eq!(typed("$$", 2).1, FocusAt::Open);
        assert!(!is_live_shortcut("```x y", 3) && !is_live_shortcut("1. Punkt", 8) && !is_live_shortcut("##", 2));
    }

    #[test]
    fn blockmenue() {
        let turn = |md: &str, to: &str| run(md, |id| EditCommand::TurnInto { id, target: to.into() });
        assert_eq!(turn("- [x] a", "h1"), ("# a".into(), FocusAt::End, 0));
        assert_eq!(turn("a", "p").1, FocusAt::Select, "unverändert, kein Ziel");
        assert_eq!(turn_targets().len(), 11);
        let heft = Block::new("h".into(), BlockKind::Heft { heft_id: "x".into() });
        let insert = |md: &str| run(md, |id| EditCommand::Insert { id, block: heft.clone() }).0;
        assert!(insert("Text").starts_with("Text\n") && !insert("a").is_empty());
        assert_eq!(run("a", |id| EditCommand::SlashBelow { id }), ("a\n\n/".into(), FocusAt::Offset, 1));
        let mut b = Block::new("a".into(), BlockKind::Paragraph { text: "a".into() });
        color(&mut b, Some("red"), false);
        color(&mut b, Some("blue"), true);
        assert_eq!((b.text_color.as_deref(), b.bg_color.as_deref()), (None, Some("blue")));
        assert!(color(&mut b, None, false).changed && !color(&mut b, None, true).changed);
    }
}

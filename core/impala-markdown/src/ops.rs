//! Regeln des Block-Editors, gemeinsam für PWA (WASM), Android und iPad (FFI).
//!
//! Zwei Schichten: Regeln für einen Block (Kürzel, Umwandeln, Inline-Marker) und [`apply`], das einen
//! Tastendruck bzw. Menübefehl ([`EditCommand`]) auf eine Blockliste anwendet und sagt, wohin der Caret
//! gehört. Oberfläche, Caret-Messung und Codefelder bleiben in den Apps; Stand und Verlauf hält
//! [`crate::EditSession`].

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::block::{Block, BlockKind, HeadingLevel, ListStyle};
use crate::js::{len16, trim};

mod menu;
pub use menu::{is_live_shortcut, turn_targets};

/// Tiefste Listenebene.
const MAX_INDENT: u32 = 6;

/// Liefert IDs für neue Blöcke.
pub type NewId<'a> = &'a mut dyn FnMut() -> String;

// ---------- Ein Block ----------

impl Block {
    fn paragraph(id: String, text: String) -> Self {
        Block::new(id, BlockKind::Paragraph { text })
    }

    /// Text eines Blocks mit genau einem Rich-Text-Feld (JS `TEXTY`); Code und Formeln zählen nicht.
    fn rich_text(&self) -> Option<&str> {
        match &self.kind {
            BlockKind::Paragraph { text }
            | BlockKind::Heading { text, .. }
            | BlockKind::List { text, .. }
            | BlockKind::Quote { text } => Some(text),
            _ => None,
        }
    }

    fn set_rich_text(&mut self, new: String) {
        if let BlockKind::Paragraph { text }
        | BlockKind::Heading { text, .. }
        | BlockKind::List { text, .. }
        | BlockKind::Quote { text } = &mut self.kind
        {
            *text = new;
        }
    }

    fn indent(&self) -> Option<u32> {
        match self.kind {
            BlockKind::List { indent, .. } => Some(indent),
            _ => None,
        }
    }

    /// Eine Ebene ausrücken; `false`, wenn es keine tiefere Ebene gibt.
    fn outdent(&mut self) -> bool {
        match &mut self.kind {
            BlockKind::List { indent, .. } if *indent > 0 => {
                *indent -= 1;
                true
            }
            _ => false,
        }
    }

    /// Der Block, der nach Enter unter diesem entsteht: Listen setzen sich fort (To-dos ohne Haken),
    /// unter allem anderen steht ein Absatz. Farben gehen nicht mit.
    fn continuation(&self, id: String, text: String) -> Block {
        match self.kind {
            BlockKind::List { style, indent, .. } => {
                let style = match style {
                    ListStyle::Todo { .. } => ListStyle::Todo { checked: false },
                    other => other,
                };
                Block::new(id, BlockKind::List { style, indent, text })
            }
            _ => Block::paragraph(id, text),
        }
    }

    /// Kind-Listen: Kinder von Callout und Toggle bzw. je Spalte eine.
    fn child_lists(&self) -> &[Vec<Block>] {
        match &self.kind {
            BlockKind::Callout { children, .. } | BlockKind::Toggle { children, .. } => std::slice::from_ref(children),
            BlockKind::Columns { columns } => columns,
            _ => &[],
        }
    }

    fn child_lists_mut(&mut self) -> &mut [Vec<Block>] {
        match &mut self.kind {
            BlockKind::Callout { children, .. } | BlockKind::Toggle { children, .. } => std::slice::from_mut(children),
            BlockKind::Columns { columns } => columns,
            _ => &mut [],
        }
    }

    fn renew_ids(&mut self, uid: NewId) {
        self.id = uid();
        for list in self.child_lists_mut() {
            for b in list {
                b.renew_ids(uid);
            }
        }
    }

    /// Steht `id` in diesem Block (er selbst oder tiefer)?
    pub(crate) fn contains(&self, id: &str) -> bool {
        self.id == id || self.child_lists().iter().flatten().any(|b| b.contains(id))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutType {
    H1,
    H2,
    H3,
    Bullet,
    Number,
    Todo { checked: bool },
    Quote,
    Code,
}

/// Markdown-Kürzel am Zeilenanfang und der Text dahinter.
const SHORTCUTS: [(&str, ShortcutType); 13] = [
    ("# ", ShortcutType::H1),
    ("## ", ShortcutType::H2),
    ("### ", ShortcutType::H3),
    ("- ", ShortcutType::Bullet),
    ("* ", ShortcutType::Bullet),
    ("+ ", ShortcutType::Bullet),
    ("1. ", ShortcutType::Number),
    ("1) ", ShortcutType::Number),
    ("[] ", ShortcutType::Todo { checked: false }),
    ("[ ] ", ShortcutType::Todo { checked: false }),
    ("[x] ", ShortcutType::Todo { checked: true }),
    ("[X] ", ShortcutType::Todo { checked: true }),
    ("> ", ShortcutType::Quote),
];

pub fn shortcut_type(line: &str) -> Option<(ShortcutType, String)> {
    if let Some(language) = line.strip_prefix("```") {
        return Some((ShortcutType::Code, language.trim().to_owned()));
    }
    SHORTCUTS.iter().find_map(|(prefix, kind)| line.strip_prefix(prefix).map(|rest| (*kind, rest.to_owned())))
}

/// In einen Textblock umwandeln; Text, Einzug, Haken und Farben bleiben. Blöcke ohne eigenen Text
/// (Tabelle, Toggle …) geben ihren Klartext ab statt leer zu werden.
pub fn convert_block(block: &Block, target_type: &str) -> Block {
    let text = match &block.kind {
        BlockKind::Code { text, .. } | BlockKind::Math { text } | BlockKind::Other { text, .. } => text.clone(),
        _ => block.rich_text().map_or_else(|| crate::plain_text(block), str::to_owned),
    };
    let indent = block.indent().unwrap_or(0);
    let heading = |level, text: String| {
        // Überschriften sind einzeilig (Markdown): Umbrüche spalteten beim Laden einen Absatz ab.
        BlockKind::Heading { level, text: text.replace('\n', " ") }
    };
    let kind = match target_type {
        "p" | "paragraph" | "text" => BlockKind::Paragraph { text },
        "h1" => heading(HeadingLevel::H1, text),
        "h2" => heading(HeadingLevel::H2, text),
        "h3" => heading(HeadingLevel::H3, text),
        "bullet" => BlockKind::List { style: ListStyle::Bullet, indent, text },
        "number" => BlockKind::List { style: ListStyle::Number, indent, text },
        "todo" => {
            let checked = matches!(block.kind, BlockKind::List { style: ListStyle::Todo { checked: true }, .. });
            BlockKind::List { style: ListStyle::Todo { checked }, indent, text }
        }
        "quote" => BlockKind::Quote { text },
        "code" => {
            let language = match &block.kind {
                BlockKind::Code { language, .. } => language.clone(),
                _ => String::new(),
            };
            BlockKind::Code { language, text }
        }
        _ => return block.clone(),
    };
    with_kind(block, kind)
}

fn with_kind(b: &Block, kind: BlockKind) -> Block {
    Block { id: b.id.clone(), kind, text_color: b.text_color.clone(), bg_color: b.bg_color.clone() }
}

/// „Umwandeln in“ (Blockmenü und Tastenkürzel aller Apps). `target` ist ein JS-Typname. Nichts geht
/// verloren: Textblöcke behalten Text, Einzug, Haken und Farben, Toggle ↔ Callout ihre Kinder, alles
/// andere (Code, Tabelle, Bild …) wird als Ganzes Kind des neuen Toggles/Callouts. Ziele ohne
/// Umwandlung (Tabelle, Spalten …) lassen den Block unverändert.
pub fn turn_into(block: &Block, target: &str, uid: NewId) -> Block {
    if block.type_name() == target {
        return block.clone();
    }
    let own_text = match &block.kind {
        BlockKind::Other { text, .. } => Some(text.clone()),
        _ => block.rich_text().map(str::to_owned),
    };
    let wrapped = |uid: NewId| Block::new(uid(), block.kind.clone());
    let kind = match (target, &block.kind, own_text) {
        ("toggle", _, Some(summary)) => {
            BlockKind::Toggle { summary, open: true, children: vec![Block::paragraph(uid(), String::new())] }
        }
        ("toggle", BlockKind::Callout { children, .. }, _) => {
            BlockKind::Toggle { summary: String::new(), open: true, children: children.clone() }
        }
        ("toggle", ..) => BlockKind::Toggle { summary: String::new(), open: true, children: vec![wrapped(uid)] },
        ("callout", kind, own_text) => {
            let mut children = match (own_text, kind) {
                (Some(text), _) => vec![Block::paragraph(uid(), text)],
                (None, BlockKind::Toggle { summary, children, .. }) => {
                    let mut all = Vec::with_capacity(children.len() + 1);
                    if !summary.trim().is_empty() {
                        all.push(Block::paragraph(uid(), summary.clone()));
                    }
                    all.extend(children.iter().cloned());
                    all
                }
                _ => vec![wrapped(uid)],
            };
            if children.is_empty() {
                children.push(Block::paragraph(uid(), String::new()));
            }
            BlockKind::Callout { color: "blue".into(), children }
        }
        ("code", _, own_text) => BlockKind::Code {
            language: "javascript".into(),
            text: own_text.unwrap_or_else(|| crate::plain_text(block)),
        },
        _ => return convert_block(block, target),
    };
    with_kind(block, kind)
}

/// Neu geparste Blöcke (Änderung von außen: Sync, KI) mit den angezeigten abgleichen: Ein Block, dessen
/// Markdown gleich geblieben ist, wird durch den bisherigen ersetzt (alte IDs samt Kindern, in
/// Reihenfolge). So bleiben Eingabefeld, Fokus und Caret stehen, wenn ein anderer Block geändert wurde.
pub fn keep_ids(old: &[Block], new: Vec<Block>) -> Vec<Block> {
    let mut pool: HashMap<String, Vec<&Block>> = HashMap::new();
    for b in old.iter().rev() {
        pool.entry(crate::serialize_block(b)).or_default().push(b);
    }
    new.into_iter()
        .map(|b| match pool.get_mut(&crate::serialize_block(&b)).and_then(Vec::pop) {
            Some(same) => same.clone(),
            None => b,
        })
        .collect()
}

/// Laufende Nummern nummerierter Listen je Ebene. Jede Kind-Liste zählt für sich.
pub fn list_numbers<'a>(blocks: impl IntoIterator<Item = &'a Block>) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    number_list(&mut blocks.into_iter(), &mut out);
    out
}

fn number_list(blocks: &mut dyn Iterator<Item = &Block>, out: &mut Vec<(String, u32)>) {
    let mut counters = [0u32; 8];
    for b in blocks {
        let BlockKind::List { style, indent, .. } = &b.kind else {
            counters.fill(0);
            for list in b.child_lists() {
                number_list(&mut list.iter(), out);
            }
            continue;
        };
        let depth = (*indent as usize).min(counters.len() - 1);
        if *style == ListStyle::Number {
            counters[depth] += 1;
            counters[depth + 1..].fill(0);
            out.push((b.id.clone(), counters[depth]));
        } else {
            counters[depth..].fill(0);
        }
    }
}

/// Auswahl mit Inline-Markern umschließen bzw. vorhandene entfernen. Positionen und der gelieferte
/// Caret in UTF-16.
pub fn wrap_markers(text: &str, start_utf16: u32, end_utf16: u32, before: &str, after: &str) -> (String, u32) {
    let start = byte_at16(text, start_utf16);
    let end = byte_at16(text, end_utf16).max(start);
    let (pre, mid, post) = (&text[..start], &text[start..end], &text[end..]);

    let italic = before == "*";
    let inner = mid.strip_prefix(before).and_then(|m| m.strip_suffix(after)).filter(|_| {
        !italic || (mid.starts_with("***") && mid.ends_with("***")) || (!mid.starts_with("**") && !mid.ends_with("**"))
    });
    let outer = pre.strip_suffix(before).zip(post.strip_prefix(after)).filter(|_| !italic || italic_around(pre, post));

    let (head, tail) = if mid.is_empty() {
        (format!("{pre}{before}"), format!("{after}{post}"))
    } else if let Some(inner) = inner {
        (format!("{pre}{inner}"), post.to_owned())
    } else if let Some((pre, post)) = outer {
        (format!("{pre}{mid}"), post.to_owned())
    } else {
        (format!("{pre}{before}{mid}{after}"), post.to_owned())
    };
    let caret = len16(&head) as u32;
    (head + &tail, caret)
}

/// Byte-Position zu einer UTF-16-Position; mitten in einem Ersatzzeichenpaar gilt dessen Anfang.
fn byte_at16(s: &str, at: u32) -> usize {
    crate::js::head16(s, at as usize).len()
}

/// Steht die Auswahl in einem Kursiv-Paar? `*` und `***` ja, `**` (nur fett) nein – sonst würde
/// Strg+I in einem fetten Wort ein Sternchen je Seite entfernen und aus Fett Kursiv machen.
fn italic_around(pre: &str, post: &str) -> bool {
    let left = pre.len() - pre.trim_end_matches('*').len();
    let right = post.len() - post.trim_start_matches('*').len();
    left % 2 == 1 && right % 2 == 1
}

// ---------- Befehle ----------

/// Tastendruck oder Menübefehl an einem Block (auch in Callout, Toggle oder Spalte).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum EditCommand {
    /// Enter bzw. eingefügte Zeilen: Der Text des Blocks verteilt sich auf `lines`. `tail`: so viele
    /// UTF-16-Zeichen der letzten Zeile stehen hinter dem Caret.
    Split {
        id: String,
        lines: Vec<String>,
        tail: u32,
    },
    /// Rücktaste am Blockanfang.
    Backspace {
        id: String,
    },
    /// Entf am Blockende.
    MergeNext {
        id: String,
    },
    /// Tab (`1`) bzw. Umschalt+Tab (`-1`).
    Indent {
        id: String,
        delta: i32,
    },
    /// In der eigenen Liste um eine Stelle nach oben (`-1`) oder unten (`1`).
    Move {
        id: String,
        delta: i32,
    },
    /// In der eigenen Liste vor den Nachbarn `before` setzen, ohne ihn ans Ende (Ziehen am Griff).
    Place {
        id: String,
        before: Option<String>,
    },
    Duplicate {
        id: String,
    },
    Delete {
        id: String,
    },
    /// Eintrag `key` des Slash-Menüs gewählt; „/suche“ (`query` UTF-16-Zeichen) steht vor `end`.
    Slash {
        id: String,
        key: String,
        end: u32,
        query: u32,
    },
    /// „[[suche“ vor `end` durch einen Link auf die Seite ersetzen.
    Link {
        id: String,
        end: u32,
        page: String,
        title: String,
    },
    /// Kürzel beim Tippen („## “, „---“, „$$“, „```js“); `text` ist der ganze Text des Absatzes.
    Shortcut {
        id: String,
        text: String,
        caret: u32,
    },
    /// „Umwandeln in“; `target` ist der Schlüssel aus dem Slash-Menü.
    TurnInto {
        id: String,
        target: String,
    },
    /// Blockfarbe, ohne `color` entfernen.
    Color {
        id: String,
        color: Option<String>,
        background: bool,
    },
    /// Bild, Datei oder Heft dahinter einfügen, statt eines leeren Textblocks an dessen Stelle.
    Insert {
        id: String,
        block: Block,
    },
    /// Neuer Absatz mit „/“ darunter (Plus am Griff).
    SlashBelow {
        id: String,
    },
}

impl EditCommand {
    pub fn id(&self) -> &str {
        match self {
            EditCommand::Split { id, .. }
            | EditCommand::Backspace { id }
            | EditCommand::MergeNext { id }
            | EditCommand::Indent { id, .. }
            | EditCommand::Move { id, .. }
            | EditCommand::Place { id, .. }
            | EditCommand::Duplicate { id }
            | EditCommand::Delete { id }
            | EditCommand::Slash { id, .. }
            | EditCommand::Link { id, .. }
            | EditCommand::Shortcut { id, .. }
            | EditCommand::TurnInto { id, .. }
            | EditCommand::Color { id, .. }
            | EditCommand::Insert { id, .. }
            | EditCommand::SlashBelow { id } => id,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FocusAt {
    /// Im Text an `offset` (UTF-16).
    Offset,
    /// Am Textende.
    End,
    /// An der Nahtstelle zweier verschmolzener Texte (`offset`).
    Join,
    /// Titel des Toggles.
    Summary,
    /// Im letzten bearbeitbaren Teil dieses Strukturblocks (Tabelle, Code, Callout …).
    Inside,
    /// Den (obersten) Block als Ganzes auswählen.
    Select,
    /// Neue Formel oder Tabelle zum Bearbeiten öffnen.
    Open,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Focus {
    pub id: String,
    pub at: FocusAt,
    pub offset: u32,
}

/// Wirkung eines Befehls. Ohne `focus` bleibt der Caret, wo er ist.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub changed: bool,
    pub focus: Option<Focus>,
}

impl Outcome {
    const NOTHING: Outcome = Outcome { changed: false, focus: None };

    fn changed() -> Self {
        Outcome { changed: true, focus: None }
    }

    fn focus(mut self, id: impl Into<String>, at: FocusAt, offset: usize) -> Self {
        self.focus = Some(Focus { id: id.into(), at, offset: offset as u32 });
        self
    }
}

/// Ort eines Blocks: Weg durch die Container (Blockindex, Kind-Liste) und Index in seiner Liste.
struct Place {
    path: Vec<(usize, usize)>,
    index: usize,
}

fn locate(list: &[Block], id: &str) -> Option<Place> {
    if let Some(index) = list.iter().position(|b| b.id == id) {
        return Some(Place { path: Vec::new(), index });
    }
    list.iter().enumerate().find_map(|(k, b)| {
        b.child_lists().iter().enumerate().find_map(|(n, children)| {
            let mut place = locate(children, id)?;
            place.path.insert(0, (k, n));
            Some(place)
        })
    })
}

/// Liste am Ende von `path`. Der Weg stammt immer aus [`locate`] auf derselben Liste.
fn list_at<'a>(root: &'a mut Vec<Block>, path: &[(usize, usize)]) -> &'a mut Vec<Block> {
    path.iter().fold(root, |list, &(k, n)| &mut list[k].child_lists_mut()[n])
}

/// Wendet `cmd` auf `root` an. Regeln wie in Notion; Vorlage ist die PWA.
pub fn apply(root: &mut Vec<Block>, cmd: &EditCommand, uid: NewId) -> Outcome {
    let Some(place) = locate(root, cmd.id()) else { return Outcome::NOTHING };
    match cmd {
        EditCommand::Split { lines, tail, .. } => split(root, &place, lines, *tail, uid),
        EditCommand::Backspace { .. } => backspace(root, &place),
        EditCommand::MergeNext { .. } => merge_next(root, &place),
        EditCommand::Indent { delta, .. } => indent(list_at(root, &place.path), place.index, *delta),
        EditCommand::Move { delta, .. } => {
            let list = list_at(root, &place.path);
            let target = place.index as i64 + i64::from(delta.signum());
            if *delta == 0 || !(0..list.len() as i64).contains(&target) {
                return Outcome::NOTHING;
            }
            list.swap(place.index, target as usize);
            Outcome::changed()
        }
        EditCommand::Place { before, .. } => {
            let (list, from) = (list_at(root, &place.path), place.index);
            let to = match before {
                None => list.len(),
                Some(id) => match list.iter().position(|b| b.id == *id) {
                    Some(to) => to,
                    None => return Outcome::NOTHING,
                },
            };
            if to == from || to == from + 1 {
                return Outcome::NOTHING;
            }
            let block = list.remove(from);
            list.insert(if to > from { to - 1 } else { to }, block);
            Outcome::changed()
        }
        EditCommand::Duplicate { .. } => {
            let list = list_at(root, &place.path);
            let mut copy = list[place.index].clone();
            copy.renew_ids(uid);
            list.insert(place.index + 1, copy);
            Outcome::changed()
        }
        EditCommand::Delete { .. } => delete(root, &place, uid),
        _ => {
            let (list, i) = (list_at(root, &place.path), place.index);
            match cmd {
                EditCommand::Slash { key, end, query, .. } => menu::slash(list, i, key, *end, *query, uid),
                EditCommand::Link { end, page, title, .. } => menu::link(&mut list[i], *end, page, title),
                EditCommand::Shortcut { text, caret, .. } => menu::run_shortcut(list, i, text, *caret, uid),
                EditCommand::TurnInto { target, .. } => menu::turn(&mut list[i], target, uid),
                EditCommand::Color { color, background, .. } => {
                    menu::color(&mut list[i], color.as_deref(), *background)
                }
                EditCommand::Insert { block, .. } => menu::insert(list, i, block),
                EditCommand::SlashBelow { .. } => menu::slash_below(list, i, uid),
                _ => Outcome::NOTHING,
            }
        }
    }
}

fn split(root: &mut Vec<Block>, place: &Place, lines: &[String], tail: u32, uid: NewId) -> Outcome {
    let i = place.index;
    let list = list_at(root, &place.path);
    let (Some((first, rest)), Some(_)) = (lines.split_first(), list[i].rich_text()) else { return Outcome::NOTHING };
    let Some(last_line) = rest.last() else { return Outcome::NOTHING };
    let id = list[i].id.clone();
    // Nur eine schon vorher leere Zeile: Bei markiertem Text ersetzt Enter erst die Markierung.
    let was_blank = list[i].rich_text().is_some_and(|t| trim(t).is_empty());

    if let [only] = rest {
        // Enter in leerer Zeile: Liste ausrücken bzw. beenden, Zitat beenden, Container verlassen.
        if was_blank && trim(first).is_empty() && trim(only).is_empty() {
            if list[i].outdent() {
                return Outcome::changed().focus(id, FocusAt::Offset, 0);
            }
            match list[i].kind {
                BlockKind::List { .. } | BlockKind::Quote { .. } => {
                    list[i] = convert_block(&list[i], "p");
                    return Outcome::changed().focus(id, FocusAt::Offset, 0);
                }
                BlockKind::Paragraph { .. } if i > 0 && i + 1 == list.len() => {
                    if let Some((&(k, _), outer)) = place.path.split_last() {
                        let b = list.remove(i);
                        list_at(root, outer).insert(k + 1, b);
                        return Outcome::changed().focus(id, FocusAt::Offset, 0);
                    }
                }
                _ => {}
            }
        } else if first.is_empty() {
            // Enter am Anfang eines Blocks mit Text: leerer Block DARÜBER, der Block selbst bleibt.
            // Sonst wanderte der Text nach unten: eine Überschrift verlöre ihre Art, ein To-do den Haken.
            let above = list[i].continuation(uid(), String::new());
            list[i].set_rich_text(only.clone());
            list.insert(i, above);
            return Outcome::changed().focus(id, FocusAt::Offset, 0);
        }
    }

    list[i].set_rich_text(first.clone());
    let mut new: Vec<Block> = Vec::with_capacity(rest.len());
    for line in rest {
        let next = new.last().unwrap_or(&list[i]).continuation(uid(), line.clone());
        new.push(next);
    }
    let last_id = new.last().map(|b| b.id.clone()).unwrap_or_default();
    list.splice(i + 1..i + 1, new);
    Outcome::changed().focus(last_id, FocusAt::Offset, len16(last_line).saturating_sub(tail as usize))
}

fn backspace(root: &mut Vec<Block>, place: &Place) -> Outcome {
    let i = place.index;
    let nested = !place.path.is_empty();
    let list = list_at(root, &place.path);
    let id = list[i].id.clone();
    let to_paragraph = |b: &mut Block| {
        *b = convert_block(b, "p");
        Outcome::changed().focus(b.id.clone(), FocusAt::Offset, 0)
    };

    // Ein Codeblock mit Inhalt bleibt, erst ein leerer wird zu Text.
    if let BlockKind::Code { text, .. } = &list[i].kind {
        return if text.is_empty() { to_paragraph(&mut list[i]) } else { Outcome::NOTHING };
    }
    let Some(text) = list[i].rich_text().map(str::to_owned) else { return Outcome::NOTHING };
    let blank = trim(&text).is_empty();
    // Der allererste Block der Seite bleibt, wie er ist.
    if i == 0 && !nested {
        return Outcome::NOTHING;
    }
    let prev_is_text = i > 0 && list[i - 1].rich_text().is_some();

    // Stufe 1: Ausrücken bzw. zu Text. Listenpunkte mit Text verschmelzen direkt mit Text darüber.
    if list[i].outdent() {
        return Outcome::changed().focus(id, FocusAt::Offset, 0);
    }
    match list[i].kind {
        BlockKind::List { .. } if !blank && prev_is_text => {}
        BlockKind::Paragraph { .. } => {}
        _ => return to_paragraph(&mut list[i]),
    }

    // Stufe 2: mit dem Vorgänger verschmelzen.
    if i == 0 {
        return backspace_at_container_start(root, place, blank);
    }
    if prev_is_text {
        let prev = &mut list[i - 1];
        let before = prev.rich_text().unwrap_or_default().to_owned();
        let join = len16(&before);
        prev.set_rich_text(before + &text);
        let prev_id = prev.id.clone();
        list.remove(i);
        return Outcome::changed().focus(prev_id, FocusAt::Join, join);
    }

    // Vorgänger ist Struktur: Text wandert nie hinein, ein leerer Absatz verschwindet.
    let prev_id = list[i - 1].id.clone();
    let atom = matches!(
        list[i - 1].kind,
        BlockKind::Divider
            | BlockKind::Image { .. }
            | BlockKind::File { .. }
            | BlockKind::Math { .. }
            | BlockKind::Heft { .. }
    );
    let outcome = if blank {
        list.remove(i);
        Outcome::changed()
    } else if nested {
        return Outcome::NOTHING;
    } else {
        Outcome::NOTHING
    };
    // Auswählen lassen sich nur oberste Blöcke: In einem Container träfe es den ganzen Container, und
    // die nächste Rücktaste löschte ihn samt Inhalt.
    outcome.focus(prev_id, if atom && !nested { FocusAt::Select } else { FocusAt::Inside }, 0)
}

/// Rücktaste im ersten Absatz eines Callouts, Toggles oder einer Spalte.
fn backspace_at_container_start(root: &mut Vec<Block>, place: &Place, blank: bool) -> Outcome {
    let Some((&(k, _), outer)) = place.path.split_last() else { return Outcome::NOTHING };
    let container = &list_at(root, outer)[k];
    let container_id = container.id.clone();
    if matches!(container.kind, BlockKind::Toggle { .. }) {
        return Outcome::NOTHING.focus(container_id, FocusAt::Summary, 0);
    }
    let list = list_at(root, &place.path);
    if blank && list.len() > 1 {
        list.remove(0);
        // Weiter im nächsten Block; Nicht-Text (Bild …) nimmt keinen Caret auf.
        return match &list[0] {
            b if b.rich_text().is_some() => Outcome::changed().focus(b.id.clone(), FocusAt::Offset, 0),
            _ => Outcome::changed(),
        };
    }
    if outer.is_empty() { Outcome::NOTHING.focus(container_id, FocusAt::Select, 0) } else { Outcome::NOTHING }
}

fn merge_next(root: &mut Vec<Block>, place: &Place) -> Outcome {
    let i = place.index;
    let list = list_at(root, &place.path);
    let (Some(text), Some(next)) = (list[i].rich_text().map(str::to_owned), list.get(i + 1)) else {
        return Outcome::NOTHING;
    };
    let Some(next_text) = next.rich_text() else {
        let next_id = next.id.clone();
        return if place.path.is_empty() {
            Outcome::NOTHING.focus(next_id, FocusAt::Select, 0)
        } else {
            Outcome::NOTHING
        };
    };
    // Entf in einer leeren Zeile entfernt nur sie: Überschrift, To-do und Farbe darunter bleiben.
    if text.is_empty() && matches!(list[i].kind, BlockKind::Paragraph { .. }) {
        let next_id = next.id.clone();
        list.remove(i);
        return Outcome::changed().focus(next_id, FocusAt::Offset, 0);
    }
    let join = len16(&text);
    let merged = text + next_text;
    list[i].set_rich_text(merged);
    list.remove(i + 1);
    Outcome::changed().focus(list[i].id.clone(), FocusAt::Join, join)
}

/// Einrücken nur unter einen Listenpunkt, höchstens eine Ebene tiefer als er.
fn indent(list: &mut [Block], i: usize, delta: i32) -> Outcome {
    let above = i.checked_sub(1).and_then(|p| list[p].indent());
    let BlockKind::List { indent, .. } = &mut list[i].kind else { return Outcome::NOTHING };
    let next = match delta.signum() {
        1 if above.is_some_and(|a| *indent <= a) => (*indent + 1).min(MAX_INDENT),
        -1 => indent.saturating_sub(1),
        _ => *indent,
    };
    if next == *indent {
        return Outcome::NOTHING;
    }
    *indent = next;
    Outcome::changed()
}

/// Löschen; der Caret geht ans Ende des Textes darüber, sonst an den Anfang des Textes darunter. Eine
/// Kind-Liste bleibt nie leer, sonst verschwände ihr Container beim Speichern.
fn delete(root: &mut Vec<Block>, place: &Place, uid: NewId) -> Outcome {
    let i = place.index;
    let list = list_at(root, &place.path);
    list.remove(i);
    if list.is_empty() && !place.path.is_empty() {
        list.push(Block::paragraph(uid(), String::new()));
    }
    let takes_caret = |b: &&Block| b.rich_text().is_some() || matches!(b.kind, BlockKind::Code { .. });
    let outcome = Outcome::changed();
    if let Some(prev) = i.checked_sub(1).and_then(|p| list.get(p)).filter(takes_caret) {
        outcome.focus(prev.id.clone(), FocusAt::End, 0)
    } else if let Some(next) = list.get(i).filter(takes_caret) {
        outcome.focus(next.id.clone(), FocusAt::Offset, 0)
    } else {
        outcome
    }
}

#[cfg(test)]
#[path = "ops_tests.rs"]
mod tests;

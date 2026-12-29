//! Markdown-Blöcke des Editors für native Apps (Kotlin, Swift): Die Typen spiegeln
//! `impala_markdown::Block` ohne Serde. Parsen und Schreiben laufen im Kern, damit die Plattform
//! Seiteninhalte als Blöcke anzeigen und bearbeiten kann, ohne Markdown selbst zu kennen.

use impala_markdown::{Block, BlockKind, HeadingLevel, ListStyle};

mod code;
mod editor;
mod session;

/// Ein Block mit stabiler `id` und optionalen Farben.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MdBlock {
    pub id: String,
    pub kind: MdBlockKind,
    pub text_color: Option<String>,
    pub bg_color: Option<String>,
}

/// Blocktyp samt Inhalt; Kind-Blöcke (Callout, Toggle, Spalten) sind verschachtelt.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum MdBlockKind {
    Paragraph {
        text: String,
    },
    Heading {
        level: MdHeadingLevel,
        text: String,
    },
    ListItem {
        style: MdListStyle,
        indent: u32,
        text: String,
    },
    Quote {
        text: String,
    },
    Divider,
    Image {
        alt: String,
        src: String,
    },
    /// Eingebettetes Heft (`:::heft <id>`).
    Heft {
        heft_id: String,
    },
    /// Datei/Medium; `src` ist `file:<id>` oder eine URL.
    File {
        src: String,
        name: String,
    },
    Code {
        language: String,
        text: String,
    },
    Math {
        text: String,
    },
    Table {
        rows: Vec<Vec<String>>,
    },
    Callout {
        color: String,
        children: Vec<MdBlock>,
    },
    Toggle {
        summary: String,
        open: bool,
        children: Vec<MdBlock>,
    },
    Columns {
        columns: Vec<Vec<MdBlock>>,
    },
    /// Unbekannter Typ aus fremden Daten: wird wie ein Absatz geschrieben.
    Other {
        type_name: String,
        text: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MdHeadingLevel {
    H1,
    H2,
    H3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MdListStyle {
    Bullet,
    Number,
    Todo { checked: bool },
}

impl From<HeadingLevel> for MdHeadingLevel {
    fn from(l: HeadingLevel) -> Self {
        match l {
            HeadingLevel::H1 => MdHeadingLevel::H1,
            HeadingLevel::H2 => MdHeadingLevel::H2,
            HeadingLevel::H3 => MdHeadingLevel::H3,
        }
    }
}

impl From<MdHeadingLevel> for HeadingLevel {
    fn from(l: MdHeadingLevel) -> Self {
        match l {
            MdHeadingLevel::H1 => HeadingLevel::H1,
            MdHeadingLevel::H2 => HeadingLevel::H2,
            MdHeadingLevel::H3 => HeadingLevel::H3,
        }
    }
}

impl From<ListStyle> for MdListStyle {
    fn from(s: ListStyle) -> Self {
        match s {
            ListStyle::Bullet => MdListStyle::Bullet,
            ListStyle::Number => MdListStyle::Number,
            ListStyle::Todo { checked } => MdListStyle::Todo { checked },
        }
    }
}

impl From<MdListStyle> for ListStyle {
    fn from(s: MdListStyle) -> Self {
        match s {
            MdListStyle::Bullet => ListStyle::Bullet,
            MdListStyle::Number => ListStyle::Number,
            MdListStyle::Todo { checked } => ListStyle::Todo { checked },
        }
    }
}

fn md_blocks(blocks: Vec<Block>) -> Vec<MdBlock> {
    blocks.into_iter().map(MdBlock::from).collect()
}

fn blocks_from_md(blocks: Vec<MdBlock>) -> Vec<Block> {
    blocks.into_iter().map(Block::from).collect()
}

impl From<Block> for MdBlock {
    fn from(b: Block) -> Self {
        let kind = match b.kind {
            BlockKind::Paragraph { text } => MdBlockKind::Paragraph { text },
            BlockKind::Heading { level, text } => MdBlockKind::Heading { level: level.into(), text },
            BlockKind::List { style, indent, text } => MdBlockKind::ListItem { style: style.into(), indent, text },
            BlockKind::Quote { text } => MdBlockKind::Quote { text },
            BlockKind::Divider => MdBlockKind::Divider,
            BlockKind::Image { alt, src } => MdBlockKind::Image { alt, src },
            BlockKind::Heft { heft_id } => MdBlockKind::Heft { heft_id },
            BlockKind::File { src, name } => MdBlockKind::File { src, name },
            BlockKind::Code { language, text } => MdBlockKind::Code { language, text },
            BlockKind::Math { text } => MdBlockKind::Math { text },
            BlockKind::Table { rows } => MdBlockKind::Table { rows },
            BlockKind::Callout { color, children } => MdBlockKind::Callout { color, children: md_blocks(children) },
            BlockKind::Toggle { summary, open, children } => {
                MdBlockKind::Toggle { summary, open, children: md_blocks(children) }
            }
            BlockKind::Columns { columns } => {
                MdBlockKind::Columns { columns: columns.into_iter().map(md_blocks).collect() }
            }
            BlockKind::Other { type_name, text } => MdBlockKind::Other { type_name, text },
        };
        MdBlock { id: b.id, kind, text_color: b.text_color, bg_color: b.bg_color }
    }
}

impl From<MdBlock> for Block {
    fn from(b: MdBlock) -> Self {
        let kind = match b.kind {
            MdBlockKind::Paragraph { text } => BlockKind::Paragraph { text },
            MdBlockKind::Heading { level, text } => BlockKind::Heading { level: level.into(), text },
            MdBlockKind::ListItem { style, indent, text } => BlockKind::List { style: style.into(), indent, text },
            MdBlockKind::Quote { text } => BlockKind::Quote { text },
            MdBlockKind::Divider => BlockKind::Divider,
            MdBlockKind::Image { alt, src } => BlockKind::Image { alt, src },
            MdBlockKind::Heft { heft_id } => BlockKind::Heft { heft_id },
            MdBlockKind::File { src, name } => BlockKind::File { src, name },
            MdBlockKind::Code { language, text } => BlockKind::Code { language, text },
            MdBlockKind::Math { text } => BlockKind::Math { text },
            MdBlockKind::Table { rows } => BlockKind::Table { rows },
            MdBlockKind::Callout { color, children } => {
                BlockKind::Callout { color, children: blocks_from_md(children) }
            }
            MdBlockKind::Toggle { summary, open, children } => {
                BlockKind::Toggle { summary, open, children: blocks_from_md(children) }
            }
            MdBlockKind::Columns { columns } => {
                BlockKind::Columns { columns: columns.into_iter().map(blocks_from_md).collect() }
            }
            MdBlockKind::Other { type_name, text } => BlockKind::Other { type_name, text },
        };
        Block { id: b.id, kind, text_color: b.text_color, bg_color: b.bg_color }
    }
}

/// Markdown in Blöcke. Neue Block-IDs sind UUIDv4.
#[uniffi::export]
pub fn markdown_to_blocks(markdown: String) -> Vec<MdBlock> {
    let mut new_id = || uuid::Uuid::new_v4().to_string();
    md_blocks(impala_markdown::parse(&markdown, &mut new_id))
}

/// Seite einer Karteikarte in Blöcke (nur Anzeige): Bilder, `$$…$$` und einfaches HTML mitten im Satz
/// werden wie in der PWA dargestellt.
#[uniffi::export]
pub fn markdown_to_card_blocks(markdown: String) -> Vec<MdBlock> {
    let mut new_id = || uuid::Uuid::new_v4().to_string();
    md_blocks(impala_markdown::card_blocks(&markdown, &mut new_id))
}

/// Blöcke zurück in Markdown (Block-IDs gehen dabei verloren).
#[uniffi::export]
pub fn blocks_to_markdown(blocks: Vec<MdBlock>) -> String {
    impala_markdown::serialize(&blocks_from_md(blocks))
}

/// Klartext des Markdowns: die Klartexte der Blöcke, zeilenweise getrennt.
#[uniffi::export]
pub fn markdown_plain_text(markdown: String) -> String {
    let mut new_id = || uuid::Uuid::new_v4().to_string();
    impala_markdown::parse(&markdown, &mut new_id)
        .iter()
        .map(impala_markdown::plain_text)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Bis zu 7 Vorschauzeilen einer Seite (Startseite „Weitermachen“).
#[uniffi::export]
pub fn markdown_excerpt(title: String, content: String) -> Vec<String> {
    impala_markdown::excerpt(&title, &content)
}

/// Klartext einer Karte (Bilder/HTML raus, Formeln als „…“).
#[uniffi::export]
pub fn markdown_card_text(markdown: String) -> String {
    impala_markdown::card_text(&markdown)
}

/// Seite einer Karteikarte als eine lesbare Zeile (Listen, Suche): Formeln als Text, Bilder mit Namen.
#[uniffi::export]
pub fn markdown_card_line(markdown: String) -> String {
    impala_markdown::card_line(&markdown)
}

/// SVG-Codeblock als eigenständiges Bild (kleine XML-Fehler repariert); `None`: kein SVG.
#[uniffi::export]
pub fn svg_source(text: String) -> Option<String> {
    impala_markdown::svg_source(&text)
}

/// Erster Fließtext-Absatz, höchstens 180 Zeichen (Tagesartikel).
#[uniffi::export]
pub fn markdown_teaser(body: String) -> String {
    impala_markdown::teaser(&body)
}

#[cfg(test)]
mod tests;

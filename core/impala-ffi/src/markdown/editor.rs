//! Editor-Hilfen: Markdown-Kürzel, Inline-Läufe, Slash-Menü, Auslöser.

use super::*;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MdWrapResult {
    pub text: String,
    pub caret: u32,
}

/// Löst der Text `text` eines Absatzes beim Tippen ein Kürzel aus (`MdCommand::Shortcut`)?
#[uniffi::export]
pub fn md_is_live_shortcut(text: String, caret: u32) -> bool {
    impala_markdown::is_live_shortcut(&text, caret)
}

/// Neu geparste Blöcke (Änderung von außen) mit den angezeigten abgleichen: unveränderte Blöcke behalten
/// ihre bisherige ID samt Kindern, damit Eingabefeld und Fokus stehen bleiben.
#[uniffi::export]
pub fn md_keep_ids(old: Vec<MdBlock>, new: Vec<MdBlock>) -> Vec<MdBlock> {
    md_blocks(impala_markdown::keep_ids(&blocks_from_md(old), blocks_from_md(new)))
}

#[uniffi::export]
pub fn md_list_numbers(blocks: Vec<MdBlock>) -> std::collections::HashMap<String, u32> {
    let bs = blocks_from_md(blocks);
    impala_markdown::list_numbers(&bs).into_iter().collect()
}

/// Klartext eines Blocks ohne Struktur (`plainTextOf` der PWA): Toggle-Titel und Kinder, Tabellenzellen,
/// Spalten, Bild-Alt-Text. Für „Umwandeln in“, damit Tabellen und Spalten ihren Text behalten.
#[uniffi::export]
pub fn md_plain_text(block: MdBlock) -> String {
    impala_markdown::plain_text(&block.into())
}

#[uniffi::export]
pub fn md_wrap_markers(text: String, start_utf16: u32, end_utf16: u32, before: String, after: String) -> MdWrapResult {
    let (text, caret) = impala_markdown::wrap_markers(&text, start_utf16, end_utf16, &before, &after);
    MdWrapResult { text, caret }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MdInlineKind {
    Text,
    Marker,
    Math,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MdInlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub underline: bool,
    pub code: bool,
    pub color: Option<String>,
    pub bg: Option<String>,
    /// Link-Ziel; `wiki:<Titel>` für `[[Titel]]`.
    pub link: Option<String>,
}

/// Lauf eines Textblocks; `start`/`end` in UTF-16 (Kotlin-/Swift-Indizes).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MdInlineRun {
    pub start: u32,
    pub end: u32,
    pub kind: MdInlineKind,
    pub style: MdInlineStyle,
}

/// Inline-Markdown eines Textblocks in lückenlose Läufe zerlegen (fett, kursiv, Farben, Code,
/// Formeln, Links, Wiki-Links).
#[uniffi::export]
pub fn md_inline_runs(text: String) -> Vec<MdInlineRun> {
    impala_markdown::inline_runs(&text)
        .into_iter()
        .map(|r| MdInlineRun {
            start: r.start,
            end: r.end,
            kind: match r.kind {
                impala_markdown::InlineKind::Text => MdInlineKind::Text,
                impala_markdown::InlineKind::Marker => MdInlineKind::Marker,
                impala_markdown::InlineKind::Math => MdInlineKind::Math,
            },
            style: MdInlineStyle {
                bold: r.style.bold,
                italic: r.style.italic,
                strike: r.style.strike,
                underline: r.style.underline,
                code: r.style.code,
                color: r.style.color,
                bg: r.style.bg,
                link: r.style.link,
            },
        })
        .collect()
}

/// Eintrag des Slash-Menüs; `icon`: Name im Icon-Sprite, sonst `glyph` als Zeichen.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SlashCommand {
    pub key: String,
    pub label: String,
    pub hint: String,
    pub icon: Option<String>,
    pub glyph: String,
}

/// Slash-Befehle, deren Name oder Schlüssel `query` enthält (leer = alle).
#[uniffi::export]
pub fn slash_commands(query: String) -> Vec<SlashCommand> {
    impala_markdown::slash_commands(&query).into_iter().map(Into::into).collect()
}

/// Ziele von „Umwandeln in“ (`MdCommand::TurnInto`) in Menü-Reihenfolge.
#[uniffi::export]
pub fn md_turn_targets() -> Vec<SlashCommand> {
    impala_markdown::turn_targets().into_iter().map(Into::into).collect()
}

impl From<impala_markdown::SlashCommand> for SlashCommand {
    fn from(c: impala_markdown::SlashCommand) -> Self {
        SlashCommand {
            key: c.key.into(),
            label: c.label.into(),
            hint: c.hint.into(),
            icon: c.icon.map(Into::into),
            glyph: c.glyph.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum EditorTrigger {
    Link { query: String },
    Slash { query: String },
}

/// Menü-Auslöser direkt vor der Schreibmarke (`[[suche` vor `/befehl`), sonst `None`.
#[uniffi::export]
pub fn editor_trigger(before_caret: String) -> Option<EditorTrigger> {
    impala_markdown::editor_trigger(&before_caret).map(|t| match t {
        impala_markdown::EditorTrigger::Link { query } => EditorTrigger::Link { query },
        impala_markdown::EditorTrigger::Slash { query } => EditorTrigger::Slash { query },
    })
}

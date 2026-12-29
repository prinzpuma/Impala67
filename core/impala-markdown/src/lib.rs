//! Markdown ↔ Blöcke des Editors (Seiteninhalt `pg.content`) und reine Text-Auswertung
//! (Klartext, Vorschauen, Wiki-/Seitenlinks, Backlink-Regel).
//!
//! Maßstab ist web/editor-markdown.js: `serialize(parse(md))` ergibt dasselbe wie im JS
//! (Golden-Tests in `tests/`). [`html`] macht daraus die Anzeige der PWA (Chat, Karten, Verlauf).

mod block;
mod card;
mod display;
mod html;
mod inline;
mod js;
mod media;
mod mime;
mod ops;
mod parse;
mod print;
mod serialize;
mod session;
mod slash;
mod svg;
mod tex;
mod text;

pub use block::{Block, BlockKind, HeadingLevel, ListStyle};
pub use card::{card_blocks, card_line};
pub use html::html;
pub use inline::{INLINE_COLORS, InlineKind, InlineRun, InlineStyle, inline_runs, is_safe_href};
pub use media::{MediaRef, media_refs, rewrite_media};
pub use mime::{extension_for, mime_from_name};
pub use ops::*;
pub use parse::parse;
pub use print::{PrintOptions, percent_encode, print_document};
pub use serialize::{serialize, serialize_block};
pub use session::{Edit, EditSession, HISTORY_LIMIT, Patch, TYPING_PAUSE_MS};
pub use slash::{EditorTrigger, SLASH_COMMANDS, SlashCommand, editor_trigger, slash_commands};
pub use svg::svg_source;
pub use text::{card_text, excerpt, first_line, has_backlinks, links_to, page_link, plain_text, teaser, wiki_links};

/// Neu formatieren: `serialize(parse(md))` (Block-IDs sind dabei egal).
pub fn normalize(md: &str) -> String {
    serialize(&parse(md, &mut String::new))
}

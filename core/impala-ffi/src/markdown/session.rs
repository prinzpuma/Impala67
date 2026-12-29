//! Offene Seite des Editors für native Apps (`impala_markdown::EditSession`): Tastenregeln und Verlauf.

use std::sync::{Mutex, MutexGuard, PoisonError};

use impala_markdown::{EditCommand, FocusAt, Patch};

use super::*;

/// Tastendruck oder Menübefehl an einem Block (auch in Callout, Toggle oder Spalte).
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum MdCommand {
    /// Enter bzw. eingefügte Zeilen; `tail`: UTF-16-Zeichen der letzten Zeile hinter dem Caret.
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
    /// Einrücken (`1`) bzw. Ausrücken (`-1`).
    Indent {
        id: String,
        delta: i32,
    },
    /// Um eine Stelle nach oben (`-1`) oder unten (`1`).
    Move {
        id: String,
        delta: i32,
    },
    /// Vor den Nachbarn `before` setzen, ohne ihn ans Ende (Ziehen am Griff).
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
        block: MdBlock,
    },
    /// Neuer Absatz mit „/“ darunter (Plus am Griff).
    SlashBelow {
        id: String,
    },
}

/// Wohin der Caret nach einem Befehl gehört.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum MdFocus {
    /// Im Text an `offset` (UTF-16).
    Text { id: String, offset: u32 },
    /// Am Textende.
    End { id: String },
    /// Titel des Toggles.
    Summary { id: String },
    /// Im letzten bearbeitbaren Teil dieses Strukturblocks.
    Inside { id: String },
    /// Den obersten Block als Ganzes auswählen.
    Select { id: String },
    /// Neue Formel oder Tabelle zum Bearbeiten öffnen.
    Open { id: String },
}

/// Ersetzt `removed` oberste Blöcke ab `from` durch `blocks`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MdPatch {
    pub from: u32,
    pub removed: u32,
    pub blocks: Vec<MdBlock>,
}

/// Ohne `patch` hat sich nichts geändert, ohne `focus` bleibt der Caret.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MdEdit {
    pub patch: Option<MdPatch>,
    pub focus: Option<MdFocus>,
}

/// Verlaufsschritt; `meta` ist der Text, den die App zu diesem Stand abgelegt hat.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MdHistoryStep {
    pub patch: MdPatch,
    pub meta: String,
}

impl From<MdCommand> for EditCommand {
    fn from(c: MdCommand) -> Self {
        match c {
            MdCommand::Split { id, lines, tail } => EditCommand::Split { id, lines, tail },
            MdCommand::Backspace { id } => EditCommand::Backspace { id },
            MdCommand::MergeNext { id } => EditCommand::MergeNext { id },
            MdCommand::Indent { id, delta } => EditCommand::Indent { id, delta },
            MdCommand::Move { id, delta } => EditCommand::Move { id, delta },
            MdCommand::Place { id, before } => EditCommand::Place { id, before },
            MdCommand::Duplicate { id } => EditCommand::Duplicate { id },
            MdCommand::Delete { id } => EditCommand::Delete { id },
            MdCommand::Slash { id, key, end, query } => EditCommand::Slash { id, key, end, query },
            MdCommand::Link { id, end, page, title } => EditCommand::Link { id, end, page, title },
            MdCommand::Shortcut { id, text, caret } => EditCommand::Shortcut { id, text, caret },
            MdCommand::TurnInto { id, target } => EditCommand::TurnInto { id, target },
            MdCommand::Color { id, color, background } => EditCommand::Color { id, color, background },
            MdCommand::Insert { id, block } => EditCommand::Insert { id, block: block.into() },
            MdCommand::SlashBelow { id } => EditCommand::SlashBelow { id },
        }
    }
}

impl From<impala_markdown::Focus> for MdFocus {
    fn from(f: impala_markdown::Focus) -> Self {
        let (id, offset) = (f.id, f.offset);
        match f.at {
            FocusAt::Offset | FocusAt::Join => MdFocus::Text { id, offset },
            FocusAt::End => MdFocus::End { id },
            FocusAt::Summary => MdFocus::Summary { id },
            FocusAt::Inside => MdFocus::Inside { id },
            FocusAt::Select => MdFocus::Select { id },
            FocusAt::Open => MdFocus::Open { id },
        }
    }
}

impl From<Patch> for MdPatch {
    fn from(p: Patch) -> Self {
        MdPatch {
            from: p.from as u32,
            removed: p.removed as u32,
            blocks: p.blocks.iter().map(|b| b.as_ref().clone().into()).collect(),
        }
    }
}

/// Die App hält ihre angezeigten Blöcke selbst, meldet Änderungen mit [`MdEditSession::splice`] und wendet
/// die [`MdPatch`]es aus Befehlen und Verlauf an. Zeiten in Millisekunden einer stetigen Uhr.
#[derive(uniffi::Object)]
pub struct MdEditSession {
    inner: Mutex<impala_markdown::EditSession>,
}

impl MdEditSession {
    fn lock(&self) -> MutexGuard<'_, impala_markdown::EditSession> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[uniffi::export]
impl MdEditSession {
    #[uniffi::constructor]
    pub fn new(blocks: Vec<MdBlock>) -> Self {
        MdEditSession { inner: Mutex::new(impala_markdown::EditSession::new(blocks_from_md(blocks))) }
    }

    /// Stand neu setzen (Änderung von außen). Ohne `keep_history` ist der Verlauf danach leer: „Rückgängig“
    /// machte sonst die Änderung des anderen Geräts weg.
    pub fn replace(&self, blocks: Vec<MdBlock>, keep_history: bool) {
        self.lock().replace(blocks_from_md(blocks), keep_history);
    }

    /// Änderung der App melden; `len` ist die Blockzahl davor. `false`: Stand passt nicht, dann
    /// [`MdEditSession::replace`] aufrufen. `typing`: Texteingabe, in kurzer Folge ein Schritt.
    pub fn splice(&self, len: u32, patch: MdPatch, typing: bool, now_ms: f64, meta: String) -> bool {
        let from = patch.from as usize;
        let range = from..from + patch.removed as usize;
        self.lock().splice(len as usize, range, blocks_from_md(patch.blocks), typing, now_ms, meta)
    }

    pub fn run(&self, command: MdCommand, now_ms: f64) -> MdEdit {
        let mut new_id = || uuid::Uuid::new_v4().to_string();
        let edit = self.lock().run(&command.into(), &mut new_id, now_ms, String::new());
        MdEdit { patch: edit.patch.map(Into::into), focus: edit.focus.map(Into::into) }
    }

    /// Rückgängig bzw. Wiederholen; `meta` beschreibt den jetzigen Stand.
    pub fn step(&self, redo: bool, meta: String) -> Option<MdHistoryStep> {
        self.lock().step(redo, meta).map(|(patch, meta)| MdHistoryStep { patch: patch.into(), meta })
    }

    /// `meta` des nächsten Schritts, ohne ihn zu gehen; `None`, wenn es keinen gibt.
    pub fn peek(&self, redo: bool) -> Option<String> {
        self.lock().peek(redo).map(str::to_owned)
    }
}

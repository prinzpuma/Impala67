//! Eine offene Seite im Editor: Blöcke samt Rückgängig/Wiederholen, gemeinsam für alle drei Apps.
//!
//! Die App zeigt ihre eigene Kopie der Blöcke an und meldet jede Änderung als Ausschnitt
//! ([`EditSession::splice`]); Befehle und Verlaufsschritte kommen umgekehrt als [`Patch`] zurück. Über die
//! Brücke gehen so nur geänderte oberste Blöcke statt der ganzen Seite. Verlaufsstände teilen sich
//! unveränderte Blöcke, ein Schritt kostet nur je Block einen Zeiger.

use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;

use crate::block::Block;
use crate::ops::{EditCommand, Focus, NewId, apply, list_numbers};

/// So viele Schritte lassen sich höchstens zurücknehmen.
pub const HISTORY_LIMIT: usize = 200;
/// Tippen bis zu einer Pause dieser Länge ist ein Schritt.
pub const TYPING_PAUSE_MS: f64 = 700.0;

type Blocks = Vec<Arc<Block>>;

/// Ersetzt `removed` oberste Blöcke ab `from` durch `blocks`.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub from: usize,
    pub removed: usize,
    pub blocks: Blocks,
}

/// Ergebnis eines Befehls: Änderung (falls es eine gab) und neuer Ort des Carets.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub patch: Option<Patch>,
    pub focus: Option<Focus>,
}

/// Stand vor einer Änderung; `meta` gehört der App (Caret, Scrollstand, Titel).
#[derive(Clone, Debug)]
struct Step {
    blocks: Blocks,
    meta: String,
}

#[derive(Clone, Debug, Default)]
pub struct EditSession {
    blocks: Blocks,
    undo: VecDeque<Step>,
    redo: VecDeque<Step>,
    /// Zeitpunkt der letzten Texteingabe, solange der Tipp-Schritt offen ist.
    typing: Option<f64>,
}

impl EditSession {
    pub fn new(blocks: Vec<Block>) -> Self {
        EditSession { blocks: shared(blocks), ..Default::default() }
    }

    pub fn blocks(&self) -> impl Iterator<Item = &Block> {
        self.blocks.iter().map(Arc::as_ref)
    }

    /// Stand von außen (Laden, Sync), kein Verlaufsschritt. `keep_history`: frühere Schritte bleiben.
    pub fn replace(&mut self, blocks: Vec<Block>, keep_history: bool) {
        self.blocks = shared(blocks);
        self.typing = None;
        if !keep_history {
            self.undo.clear();
            self.redo.clear();
        }
    }

    /// Änderung der App übernehmen. `len`: Blockzahl der App vor der Änderung. Passt sie nicht zum Stand
    /// hier, ändert sich nichts und es kommt `false` zurück – die App lädt ihren Stand dann neu
    /// ([`EditSession::replace`]), statt dass Verlauf und Anzeige auseinanderlaufen.
    /// `typing`: Texteingabe; in kurzer Folge ein Schritt. Alles andere ist je ein eigener.
    pub fn splice(
        &mut self,
        len: usize,
        patch: Range<usize>,
        new: Vec<Block>,
        typing: bool,
        now: f64,
        meta: String,
    ) -> bool {
        if len != self.blocks.len() || patch.start > patch.end || patch.end > len {
            return false;
        }
        self.begin_step(typing, now, meta);
        self.blocks.splice(patch, shared(new));
        true
    }

    /// Tipp-Schritt abschließen (Feld verlassen).
    pub fn settle(&mut self) {
        self.typing = None;
    }

    pub fn run(&mut self, cmd: &EditCommand, uid: NewId, now: f64, meta: String) -> Edit {
        let Some(top) = self.blocks.iter().position(|b| b.contains(cmd.id())) else {
            return Edit { patch: None, focus: None };
        };
        // Nur `Place` reicht über die direkten Nachbarn hinaus: Kopiert wird bloß das betroffene Fenster.
        let window = match cmd {
            EditCommand::Place { before: Some(id), .. } => {
                let to = self.blocks.iter().position(|b| b.contains(id)).unwrap_or(top);
                top.min(to)..top.max(to) + 1
            }
            EditCommand::Place { before: None, .. } => top..self.blocks.len(),
            _ => top.saturating_sub(1)..(top + 2).min(self.blocks.len()),
        };
        let mut work: Vec<Block> = self.blocks[window.clone()].iter().map(|b| b.as_ref().clone()).collect();
        let outcome = apply(&mut work, cmd, uid);
        if !outcome.changed {
            return Edit { patch: None, focus: outcome.focus };
        }
        let mut patch = diff(&self.blocks[window.clone()], shared(work));
        patch.from += window.start;
        // Einrücken in kurzer Folge ist ein Schritt.
        self.begin_step(matches!(cmd, EditCommand::Indent { .. }), now, meta);
        self.blocks.splice(patch.from..patch.from + patch.removed, patch.blocks.iter().cloned());
        Edit { patch: Some(patch), focus: outcome.focus }
    }

    /// Rückgängig bzw. Wiederholen. `meta` beschreibt den jetzigen Stand, zurück kommt das des erreichten.
    pub fn step(&mut self, redo: bool, meta: String) -> Option<(Patch, String)> {
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        let target = from.pop_back()?;
        push_capped(to, Step { blocks: self.blocks.clone(), meta });
        self.typing = None;
        let patch = diff(&self.blocks, target.blocks.clone());
        self.blocks = target.blocks;
        Some((patch, target.meta))
    }

    /// `meta` des nächsten Schritts, ohne ihn zu gehen.
    pub fn peek(&self, redo: bool) -> Option<&str> {
        if redo { self.redo.back() } else { self.undo.back() }.map(|s| s.meta.as_str())
    }

    pub fn serialize(&self) -> String {
        crate::serialize::serialize_all(self.blocks())
    }

    pub fn list_numbers(&self) -> Vec<(String, u32)> {
        list_numbers(self.blocks())
    }

    fn begin_step(&mut self, typing: bool, now: f64, meta: String) {
        let continues = typing && self.typing.is_some_and(|last| now - last <= TYPING_PAUSE_MS);
        if !continues {
            push_capped(&mut self.undo, Step { blocks: self.blocks.clone(), meta });
        }
        self.redo.clear();
        self.typing = typing.then_some(now);
    }
}

fn shared(blocks: Vec<Block>) -> Blocks {
    blocks.into_iter().map(Arc::new).collect()
}

fn push_capped(stack: &mut VecDeque<Step>, step: Step) {
    if stack.len() >= HISTORY_LIMIT {
        stack.pop_front();
    }
    stack.push_back(step);
}

/// Kleinster Ausschnitt, der `old` in `new` überführt (gleicher Anfang und gleiches Ende bleiben).
fn diff(old: &[Arc<Block>], mut new: Blocks) -> Patch {
    let same = |a: &Arc<Block>, b: &Arc<Block>| Arc::ptr_eq(a, b) || a == b;
    let from = old.iter().zip(&new).take_while(|(a, b)| same(a, b)).count();
    let end = old[from..].iter().rev().zip(new[from..].iter().rev()).take_while(|(a, b)| same(a, b)).count();
    new.truncate(new.len() - end);
    Patch { from, removed: old.len() - end - from, blocks: new.split_off(from) }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;

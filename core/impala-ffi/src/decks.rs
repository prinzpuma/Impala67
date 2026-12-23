//! Stapel (Pfade mit `::`): anlegen, umbenennen, verschieben, sortieren, duplizieren, archivieren,
//! Papierkorb, Stapel-Optionen und Überblick – mit den Events und Payloads der PWA
//! (`web/app-click-anki.js`, `web/app-sidebar-events.js`, `web/extras.js`, `web/render-anki.js`).

use impala_model::State;
use impala_model::command::{DECK_SEP as SEP, DeckCommand, clean_deck_name};
use impala_model::js;
use impala_model::overview;
use impala_model::tree::{DeckTreeEntry, flatten_tree_entries};
use serde_json::Value;

use crate::cards::DeckInfo;
use crate::commands::rule_error;
use crate::{CoreError, ImpalaCore};

mod api;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LeechAction {
    /// Karte nach zu vielen Fehlern aussetzen.
    Suspend,
    /// Nur markieren.
    Mark,
}

/// Stapel-Optionen mit Vererbung (`"Mathe::Analysis"` → `"Mathe"` → `"*"` → Standardwerte).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeckConfig {
    pub new_per_day: u32,
    pub rev_per_day: u32,
    /// Fehler (Nochmal) bis zur Leech-Markierung.
    pub leech_threshold: u32,
    pub leech_action: LeechAction,
}

/// Wie es heute weitergeht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CardsPhase {
    /// Noch keine Karten.
    Empty,
    /// Jetzt etwas zu lernen.
    Open,
    /// Pause: später heute kommen noch Lernschritte.
    Waiting,
    /// Für heute fertig.
    Done,
}

/// Der heutige Lerntag über alle Stapel.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CardsToday {
    pub phase: CardsPhase,
    /// Heute noch offen (`review + learn + new`).
    pub open: u64,
    /// Heute noch lernbar, aber über der Tagesportion (`study_more`).
    pub more: u64,
    pub review: u64,
    pub learn: u64,
    pub new: u64,
    /// Heute schon gelernte Karten.
    pub learned: u64,
    /// Geschätzte Lernzeit für `open` nach dem eigenen Tempo.
    pub minutes: u64,
    /// Nächster Lernschritt heute (ISO), für die Pause.
    pub next_learn_at: Option<String>,
    /// In wie vielen Lerntagen nach heute wieder etwas ansteht.
    pub next_in_days: Option<u32>,
}

/// Karteikarten-Übersicht: der heutige Tag und alle Stapel (ausgeklappt).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CardsOverview {
    pub today: CardsToday,
    pub decks: Vec<DeckEntry>,
}

/// Eine Zeile im Stapelbaum mit Kennzahlen.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeckEntry {
    /// Voller Name; Unterstapel als `"Eltern::Kind"`.
    pub name: String,
    /// Kurzname / letzter Abschnitt („Analysis“ bei „Mathe::Analysis“).
    pub label: String,
    /// Elternstapel (`None` bei oberster Ebene).
    pub parent: Option<String>,
    /// Ebene im Baum (0 = oberste Ebene).
    pub depth: i32,
    /// Hat dieser Stapel sichtbare Unterstapel?
    pub has_kids: bool,
    /// Ist dieser Stapel eingeklappt?
    pub collapsed: bool,
    /// Aktive Karten im Stapel samt Unterstapeln.
    pub total: u64,
    /// Davon ausgesetzt.
    pub suspended: u64,
    /// Neue Karten heute (mit Tageslimit).
    pub new: u64,
    /// Offene Lernschritte heute.
    pub learn: u64,
    /// Jetzt fällige Lernschritte.
    pub learn_now: u64,
    /// Fällige Wiederholungen (mit Tageslimit).
    pub review: u64,
    /// Fällige Karten (`review + learn`).
    pub due: u64,
    /// Jetzt fällige Karten (`review + learn_now`).
    pub due_now: u64,
    /// Karten heute offen (`!done`).
    pub open: bool,
    /// Heute noch offen (`review + learn + new`).
    pub today: u64,
    /// Geschätzte Lernzeit für `today` (0 = nichts offen).
    pub minutes: u64,
    /// Heute schon gelernte Karten.
    pub learned_today: u64,
    /// Kenntnisstand ohne ausgesetzte Karten: nie gelernt, in Lernschritten, im Aufbau, sicher.
    pub stock_new: u64,
    pub stock_learning: u64,
    pub stock_young: u64,
    pub stock_mature: u64,
    /// In wie vielen Lerntagen nach heute wieder etwas ansteht (`None`: nichts geplant).
    pub next_in_days: Option<u32>,
    /// Manuelle Reihenfolge (`reorder_decks`), `None` = alphabetisch.
    pub order: Option<f64>,
}

/// Gleiche Felder hier und im Kern: in beide Richtungen übertragen.
macro_rules! same_fields {
    ($from:ty => $to:ident: $($field:ident),+ $(,)?) => {
        impl From<$from> for $to {
            fn from(e: $from) -> Self {
                $to { $($field: e.$field),+ }
            }
        }
    };
}

macro_rules! deck_entry_fields {
    ($($field:ident),+ $(,)?) => {
        same_fields!(DeckTreeEntry => DeckEntry: $($field),+);
        same_fields!(DeckEntry => DeckTreeEntry: $($field),+);
    };
}

deck_entry_fields!(
    name,
    label,
    parent,
    depth,
    has_kids,
    collapsed,
    total,
    suspended,
    new,
    learn,
    learn_now,
    review,
    due,
    due_now,
    open,
    today,
    minutes,
    learned_today,
    stock_new,
    stock_learning,
    stock_young,
    stock_mature,
    next_in_days,
    order
);

impl From<overview::CardsToday> for CardsToday {
    fn from(t: overview::CardsToday) -> Self {
        CardsToday {
            phase: match t.phase {
                overview::CardsPhase::Empty => CardsPhase::Empty,
                overview::CardsPhase::Open => CardsPhase::Open,
                overview::CardsPhase::Waiting => CardsPhase::Waiting,
                overview::CardsPhase::Done => CardsPhase::Done,
            },
            open: t.open,
            more: t.more,
            review: t.review,
            learn: t.learn,
            new: t.new,
            learned: t.learned,
            minutes: t.minutes,
            next_learn_at: t.next_learn_at,
            next_in_days: t.next_in_days,
        }
    }
}

/// Kurzname eines Stapels („Mathe::Analysis“ → „Analysis“).
#[uniffi::export]
pub fn deck_label(name: String) -> String {
    impala_model::tree::deck_label(&name).to_owned()
}

/// Elternteil eines Stapels („Mathe::Analysis“ → Some("Mathe"), „Mathe“ → None).
#[uniffi::export]
pub fn deck_parent(name: String) -> Option<String> {
    impala_model::tree::deck_parent(&name).map(str::to_owned)
}

/// Stapel aus `cards_overview` neu einklappen, ohne die Kennzahlen neu zu berechnen.
#[uniffi::export]
pub fn flatten_decks(decks: Vec<DeckEntry>, collapsed: Vec<String>) -> Vec<DeckEntry> {
    let decks = decks.into_iter().map(DeckTreeEntry::from).collect();
    flatten_tree_entries(decks, &collapsed.into_iter().collect()).into_iter().map(DeckEntry::from).collect()
}

/// Name bereinigen (Regel im Kern: `clean_deck_name`).
fn clean_name(raw: &str) -> Result<String, CoreError> {
    clean_deck_name(raw).map_err(rule_error)
}

fn conf_number(v: &Value, default: u32) -> u32 {
    let n = js::to_number(Some(v));
    if n.is_finite() { n.clamp(0.0, f64::from(u32::MAX)) as u32 } else { default }
}

fn to_config(conf: &impala_model::tree::DeckConf) -> DeckConfig {
    DeckConfig {
        new_per_day: conf_number(conf.new_per_day(), 20),
        rev_per_day: conf_number(conf.rev_per_day(), 200),
        leech_threshold: conf_number(conf.leech_threshold(), 8),
        leech_action: if conf.suspends_leeches() { LeechAction::Suspend } else { LeechAction::Mark },
    }
}

#[cfg(test)]
mod tests;

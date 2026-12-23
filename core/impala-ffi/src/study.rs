//! Tagesportion und Übungsrunden: wie viele Karten heute dran sind, „Noch 10“ und Runden außer der
//! Reihe („Heute Gelerntes“, „Alle Karten“). Vorlage: `studyMore` in `web/state.js`,
//! `startCustomStudy` in `web/app-click-anki.js`.

use impala_model::command::SettingsCommand;
use impala_model::study::StudyOptions;
use impala_storage::{SqliteStorage, Storage, Write};
use serde_json::{Value, json};

use crate::cards::wall_now;
use crate::view::StateReads;
use crate::{CoreError, ImpalaCore};

/// Meta-Schlüssel der erhöhten Tagesziele (nur dieses Gerät): `{ day, decks: { Stapel: Ziel } }`.
const TARGET_KEY: &str = "studyTarget";
/// So viele Karten bringt „Noch 10“.
const MORE_CARDS: usize = 10;

/// Welche Karten eine Runde außer der Reihe zeigt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PracticeKind {
    /// Heute schon Gelerntes noch einmal.
    LearnedToday,
    /// Alle Karten, auch ausgesetzte.
    All,
}

/// Erhöhte Ziele des Lerntags, der bei `day_start` beginnt; sonst leer.
fn targets_in(storage: &SqliteStorage, day_start: i64) -> serde_json::Map<String, Value> {
    let raw = storage.meta(TARGET_KEY).ok().flatten();
    match raw.and_then(|r| serde_json::from_str::<Value>(&r).ok()) {
        Some(v) if v["day"].as_i64() == Some(day_start) => v["decks"].as_object().cloned().unwrap_or_default(),
        _ => serde_json::Map::new(),
    }
}

impl ImpalaCore {
    /// Lernoptionen für jetzt samt Tagesportion (Einstellung oder das mit „Noch 10“ erhöhte Ziel).
    pub(crate) fn study_options<'a>(&self, deck: Option<&'a str>, utc_offset_minutes: i32) -> StudyOptions<'a> {
        let mut opts = StudyOptions::with_offset(deck, wall_now(), i64::from(utc_offset_minutes));
        opts.portion = self.read().state().daily_portion().map(|set| {
            let targets = self.with_storage(|s| targets_in(s, opts.day_start.millis()));
            let target = targets.get(deck.unwrap_or_default()).and_then(Value::as_u64).unwrap_or(0);
            set.max(target as usize)
        });
        opts
    }
}

#[uniffi::export]
impl ImpalaCore {
    /// Karten am Tag (synchronisierte Einstellung); 0 = ohne Grenze.
    pub fn daily_portion(&self) -> u32 {
        self.read().state().daily_portion().map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX))
    }

    /// Karten am Tag festlegen; 0 = ohne Grenze.
    pub fn set_daily_portion(&self, cards: u32) -> Result<(), CoreError> {
        let mut patch = serde_json::Map::new();
        patch.insert("cardsPortion".into(), json!(cards));
        self.run_command(SettingsCommand::Patch(patch))
    }

    /// „Noch 10“: heute zehn Karten über das schon Gelernte hinaus, je Stapel (`None`: alle) und nur
    /// auf diesem Gerät. Danach `study_queue` neu lesen.
    pub fn study_more(&self, deck: Option<String>, utc_offset_minutes: i32) -> Result<(), CoreError> {
        let opts = StudyOptions::with_offset(deck.as_deref(), wall_now(), i64::from(utc_offset_minutes));
        let day = opts.day_start.millis();
        let mut inner = self.lock();
        let learned = inner.state().learned_today(deck.as_deref(), opts.day_start).len();
        let mut decks = targets_in(&inner.storage, day);
        decks.insert(deck.unwrap_or_default(), json!(learned + MORE_CARDS));
        let value = json!({ "day": day, "decks": decks }).to_string();
        inner.storage.apply(vec![Write::SetMeta(TARGET_KEY.into(), Some(value))])?;
        Ok(())
    }

    /// Karten-IDs einer Runde außer der Reihe, gemischt; `deck` samt Unterstapeln (`None`: alle).
    pub fn practice_round(&self, deck: Option<String>, kind: PracticeKind, utc_offset_minutes: i32) -> Vec<String> {
        let view = self.read();
        let state = view.state();
        let mut ids: Vec<String> = match (kind, &deck) {
            (PracticeKind::LearnedToday, _) => {
                let opts = StudyOptions::with_offset(None, wall_now(), i64::from(utc_offset_minutes));
                let cards = state.learned_today(deck.as_deref(), opts.day_start);
                cards.into_iter().map(|c| c.id().to_owned()).collect()
            }
            (PracticeKind::All, Some(d)) => state.cards_in_deck_tree(d, false),
            (PracticeKind::All, None) => state.active_cards().into_iter().map(|c| c.id().to_owned()).collect(),
        };
        ids.sort_by_cached_key(|_| uuid::Uuid::new_v4());
        ids
    }
}

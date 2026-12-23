//! Karteikarten: Stapel, Lernwarteschlange (FSRS, `impala-srs`) und Bewerten wie in der PWA
//! (`rateAndReviewCard` in `web/app-dialogs.js`: ein `cardReview`-Event mit dem neuen Lernstand).

use std::time::{SystemTime, UNIX_EPOCH};

use impala_model::Card;
use impala_model::command::{CardCommand, DeckCommand, NewCard, ReviewCommand, card_deck, card_srs, stored_srs};
use impala_srs::Timestamp;
use serde_json::Value;

use crate::commands::rule_error;
use crate::view::StateReads;
use crate::{CoreError, ImpalaCore, Inner};

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CardStage {
    New,
    Learning,
    Review,
    Relearning,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CardInfo {
    pub id: String,
    /// Vorder-/Rückseite als Markdown.
    pub front: String,
    pub back: String,
    pub deck: String,
    pub page_id: Option<String>,
    pub stage: CardStage,
    /// Fällig ab (ISO), leer bei Altkarten ohne Lernstand.
    pub due: String,
    pub suspended: bool,
    /// Zu oft vergessen (Leech-Markierung).
    pub leech: bool,
    /// Angelegt am (ISO), leer bei sehr alten Karten.
    pub created: String,
    /// So oft bewertet.
    pub reps: u32,
    /// Einzeln archiviert (nicht: über den Stapel).
    pub archived: bool,
    pub trashed: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeckInfo {
    /// Voller Name; Unterstapel als `"Eltern::Kind"`.
    pub name: String,
    pub cards: u64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StudyQueue {
    /// Jetzt zu lernen, in Lernreihenfolge (die erste Karte zeigen).
    pub due_now: Vec<CardInfo>,
    pub learn: u64,
    pub review: u64,
    pub new: u64,
    /// Nächster Lernschritt heute (ISO), wenn gerade nichts fällig ist.
    pub next_learn_at: Option<String>,
    /// Für jetzt fertig, später heute kommen noch Lernschritte.
    pub finished_for_now: bool,
    /// Heute nichts mehr zu tun.
    pub done: bool,
    /// Heute noch lernbar, aber über der Tagesportion (`study_more`).
    pub held_back: u64,
}

fn text(c: &Card, key: &str) -> String {
    match c.get(key) {
        Some(Value::String(s)) => s,
        _ => String::new(),
    }
}

pub(crate) fn info(c: &Card) -> CardInfo {
    CardInfo {
        id: c.id().to_owned(),
        front: text(c, "front"),
        back: text(c, "back"),
        deck: c.deck_name().to_owned(),
        page_id: Some(text(c, "pageId")).filter(|p| !p.is_empty()),
        stage: match c.srs_state() {
            Some("learning") => CardStage::Learning,
            Some("review") => CardStage::Review,
            Some("relearning") => CardStage::Relearning,
            _ => CardStage::New,
        },
        due: c.srs_due().unwrap_or_default().to_owned(),
        suspended: c.is_suspended(),
        leech: c.truthy("leech"),
        created: text(c, "created"),
        reps: c.srs().and_then(|s| s.get("reps")).and_then(Value::as_u64).unwrap_or(0) as u32,
        archived: c.is_archived(),
        trashed: c.is_trashed(),
    }
}

pub(crate) fn wall_now() -> Timestamp {
    Timestamp::from_millis(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64))
}

/// Gleichverteilte Zufallszahl in [0, 1) für die Intervall-Streuung.
fn fuzz_sample() -> f64 {
    let bits = u64::from_le_bytes(uuid::Uuid::new_v4().as_bytes()[..8].try_into().unwrap_or_default());
    (bits >> 11) as f64 / (1u64 << 53) as f64
}

impl Inner {
    /// Neuer Stapel-Name wird erst angelegt (wie der Karten-Editor der PWA).
    pub(crate) fn ensure_deck(&mut self, deck: &str) -> Result<(), CoreError> {
        self.run_command(DeckCommand::Ensure { name: deck.to_owned() })
    }
}

#[uniffi::export]
impl ImpalaCore {
    /// Stapel außerhalb von Papierkorb und Archiv, mit Kartenzahl.
    pub fn decks(&self) -> Vec<DeckInfo> {
        let inner = self.read();
        let state = inner.model.state();
        let mut counts: std::collections::HashMap<&str, u64> = std::collections::HashMap::new();
        for c in state.active_cards() {
            *counts.entry(c.deck_name()).or_default() += 1;
        }
        let mut names: Vec<String> = state
            .decks
            .values()
            .filter(|d| !d.is_trashed() && !d.is_archived())
            .filter_map(|d| d.name.clone())
            .collect();
        let mut known: std::collections::HashSet<String> = names.iter().cloned().collect();
        // In Kartenreihenfolge ergänzen (nicht in HashMap-Reihenfolge), damit die Liste stabil bleibt.
        for c in state.active_cards() {
            let d = c.deck_name();
            if !known.contains(d) {
                known.insert(d.to_owned());
                names.push(d.to_owned());
            }
        }
        names
            .into_iter()
            .map(|name| {
                let cards = counts.get(name.as_str()).copied().unwrap_or(0);
                DeckInfo { name, cards }
            })
            .collect()
    }

    /// Karten eines Stapels (ohne Unterstapel), außerhalb von Papierkorb und Archiv.
    pub fn cards_in_deck(&self, deck: String) -> Vec<CardInfo> {
        let inner = self.read();
        inner.model.state().active_cards().into_iter().filter(|c| c.deck_name() == deck).map(info).collect()
    }

    /// Alle Karten außerhalb von Papierkorb und Archiv in einem Durchgang.
    pub fn active_cards(&self) -> Vec<CardInfo> {
        self.read().model.state().active_cards().into_iter().map(info).collect()
    }

    pub fn card(&self, id: String) -> Option<CardInfo> {
        self.read().model.state().cards.get(&id).map(info)
    }

    /// Lernwarteschlange jetzt, begrenzt auf die Tagesportion. `deck`: Stapel samt Unterstapeln
    /// (`None`: alle).
    /// `utc_offset_minutes`: aktueller Versatz der Ortszeit (MEZ +60, MESZ +120) für die Tagesgrenze.
    pub fn study_queue(&self, deck: Option<String>, utc_offset_minutes: i32, mix: bool) -> StudyQueue {
        let inner = self.read();
        let state = inner.model.state();
        let mut opts = self.study_options(deck.as_deref(), utc_offset_minutes);
        opts.mix = mix;
        let snap = state.study_snapshot(&opts);
        StudyQueue {
            due_now: snap.due_now.iter().filter_map(|id| state.cards.get(id)).map(info).collect(),
            learn: snap.counts.learn as u64,
            review: snap.counts.review as u64,
            new: snap.counts.new as u64,
            next_learn_at: snap.next_learn_at,
            finished_for_now: snap.finished_for_now,
            done: snap.done,
            held_back: snap.held_back as u64,
        }
    }

    /// Intervall-Texte der vier Antwort-Knöpfe (Nochmal, Schwer, Gut, Einfach), z. B. „10 Min“.
    pub fn review_preview(&self, card_id: String) -> Result<Vec<String>, CoreError> {
        let inner = self.read();
        let now = wall_now();
        Ok(card_srs(inner.card(&card_id)?, now).map_err(rule_error)?.preview(now).to_vec())
    }

    /// Karte bewerten (`grade` 1 = Nochmal … 4 = Einfach): neuer Lernstand als `cardReview`.
    pub fn review_card(&self, card_id: String, grade: u8) -> Result<(), CoreError> {
        let mut inner = self.lock();
        let now = wall_now();
        let review_id = uuid::Uuid::new_v4().to_string();
        let rate =
            ReviewCommand::Rate { id: card_id.clone(), grade, now, fuzz: fuzz_sample(), review_id: review_id.clone() };
        let event = inner.command_event(&rate)?;
        // Stand vor der Bewertung für „Rückgängig“ (wie `undoStack` in `web/extras.js`).
        let card = inner.card(&card_id)?;
        let undo = crate::card_ops::ReviewUndo {
            id: card_id.clone(),
            review_id,
            srs: stored_srs(card, now).map_err(rule_error)?,
            was_suspended: card.is_suspended(),
        };
        inner.run_events(event)?;
        // Die Bewertung steht. Ein Fehler beim Merken fürs „Rückgängig“ darf sie nicht als
        // gescheitert melden (die Oberfläche bewertete sonst ein zweites Mal); es fehlt nur der Eintrag.
        let _ = inner.push_review_undo(undo);
        Ok(())
    }

    /// Neue Karte; liefert ihre ID. Ohne `deck`: „Standard“.
    pub fn create_card(
        &self,
        front: String,
        back: String,
        deck: Option<String>,
        page_id: Option<String>,
    ) -> Result<String, CoreError> {
        let mut inner = self.lock();
        if let Some(d) = card_deck(&deck) {
            inner.ensure_deck(d)?;
        }
        let id = uuid::Uuid::new_v4().to_string();
        inner.run_command(NewCard { id: id.clone(), front, back, deck, page_id })?;
        Ok(id)
    }

    /// Vorder-/Rückseite oder Stapel ändern (`None` = unverändert).
    pub fn update_card(
        &self,
        id: String,
        front: Option<String>,
        back: Option<String>,
        deck: Option<String>,
    ) -> Result<(), CoreError> {
        let mut inner = self.lock();
        let new_deck = card_deck(&deck).map(str::to_owned);
        // Erst prüfen und bauen, dann einen neuen Stapel anlegen, dann die Karte ändern.
        let event = inner.command_event(&CardCommand::Edit { id, front, back, deck })?;
        if let Some(d) = new_deck {
            inner.ensure_deck(&d)?;
        }
        inner.run_events(event)?;
        Ok(())
    }

    /// Karte in den Papierkorb.
    pub fn trash_card(&self, id: String) -> Result<(), CoreError> {
        self.run_command(CardCommand::Trash { id })
    }
}

#[cfg(test)]
mod tests;

//! Persönliche FSRS-7-Gewichte aus dem eigenen Antwort-Protokoll.

use fsrs::{
    CardPrefix, CardPrefixes, CardReviews, ComputeParametersInput, DEFAULT_PARAMETERS, FSRS,
    compute_parameters_from_card_prefixes,
};
use impala_sort::SortExt;

use crate::{
    Answer,
    plan::{REQUEST_RETENTION, steps, valid},
};

/// Weniger Antworten mit mindestens einem halben Tag Abstand sagen zu wenig über das eigene Gedächtnis.
const MIN_ANSWERS: usize = 400;
/// So viel länger als mit Standardgewichten dürfen die ersten Abstände höchstens werden. Wer bisher
/// fast alles wusste, bekäme sonst aus wenigen Wochen Daten Abstände von Jahrzehnten.
const MAX_STRETCH: f32 = 5.0;

/// Rechnet die Gewichte aus den Verläufen aller Karten (je Karte ab der ersten Bewertung, zeitlich
/// sortiert). `None`: noch zu wenige Antworten. Leere Liste: Standardgewichte bleiben besser.
///
/// Geprüft wird an Antworten, die beim Rechnen fehlten: Gewichte aus den älteren 80 % müssen die
/// neuesten 20 % besser vorhersagen als der Standard. Erst dann zählen alle Antworten.
pub fn fit(histories: &[Vec<Answer>]) -> Option<Vec<f32>> {
    let mut answers: Vec<(i64, CardPrefix)> = Vec::new();
    let mut cards = Vec::with_capacity(histories.len());
    let mut spaced = 0;
    for (i, history) in histories.iter().enumerate() {
        let reviews = steps(history);
        for (k, answer) in history.iter().enumerate().skip(1) {
            spaced += usize::from(reviews[k].delta_t >= 0.5);
            answers.push((answer.at.millis(), CardPrefix { card_index: i as u32, len: k as u32 + 1 }));
        }
        cards.push(CardReviews { card_id: i as i64, reviews });
    }
    if spaced < MIN_ANSWERS {
        return None;
    }
    answers.sort_small_by_key(|(t, _)| *t);
    let mut prefixes: Vec<CardPrefix> = answers.into_iter().map(|(_, p)| p).collect();
    let newest = prefixes.split_off(prefixes.len() * 4 / 5);

    let mut data = CardPrefixes { cards, prefixes };
    let trial = train(&data);
    let older = std::mem::replace(&mut data.prefixes, newest);
    let better = match (trial.and_then(|w| loss(&w, &data)), loss(&DEFAULT_PARAMETERS, &data)) {
        (Some(own), Some(standard)) => own < standard,
        _ => false,
    };
    if !better {
        return Some(Vec::new());
    }
    let newest = std::mem::replace(&mut data.prefixes, older);
    data.prefixes.extend(newest);
    Some(train(&data).filter(|w| plausible(w)).unwrap_or_default())
}

fn train(data: &CardPrefixes) -> Option<Vec<f32>> {
    // Mit den Strafen für unvernünftige Abstände: Ohne sie rechnet FSRS-7 aus zwei Monaten Daten
    // nach zweimal „Gut“ leicht 9 Monate statt 10 Tage aus.
    let options = ComputeParametersInput { enable_sched_penalties: true, ..Default::default() };
    compute_parameters_from_card_prefixes(data, options).ok().filter(|w| valid(w))
}

fn plausible(w: &[f32]) -> bool {
    match (first_intervals(w), first_intervals(&DEFAULT_PARAMETERS)) {
        (Some(own), Some(standard)) => own.iter().zip(&standard).all(|(own, std)| *own <= std * MAX_STRETCH),
        _ => false,
    }
}

/// Tage nach „Einfach“ und nach fünfmal „Gut“ in Folge (das erste zählt als Lernschritt).
fn first_intervals(w: &[f32]) -> Option<Vec<f32>> {
    let model = FSRS::new(w).ok()?;
    let new = model.next_states_with_elapsed_days(None, REQUEST_RETENTION, 0.0).ok()?;
    let mut days = vec![new.easy.interval];
    let (mut memory, mut elapsed) = (new.good.memory, 0.0);
    for _ in 0..4 {
        let good = model.next_states_with_elapsed_days(Some(memory), REQUEST_RETENTION, elapsed).ok()?.good;
        (memory, elapsed) = (good.memory, good.interval);
        days.push(good.interval);
    }
    Some(days)
}

/// Vorhersagefehler (Log-Loss) der Gewichte.
fn loss(w: &[f32], data: &CardPrefixes) -> Option<f32> {
    Some(FSRS::new(w).ok()?.evaluate_from_card_prefixes(data, |_| true).ok()?.log_loss)
}

//! FSRS-7 (Crate `fsrs`) mit Standard- oder persönlichen Gewichten.
//!
//! Alle Geräte lesen dieselben Gewichte aus den Einstellungen ([`SETTINGS_KEY`]) und den fertigen
//! Lernstand aus dem Event der Bewertung. Ältere Apps rechnen mit FSRS-5 auf `stability` weiter:
//! Dort steht deshalb immer die Zahl der Tage bis 90 % Abrufwahrscheinlichkeit. Der eigentliche
//! FSRS-7-Zustand liegt daneben in `fsrs7` und gilt nur, solange `at` die letzte Bewertung ist.

use fsrs::{DEFAULT_PARAMETERS, FSRS, FSRSReview, MemoryState};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{Rating, Srs, Timestamp};

/// Schlüssel der persönlichen Gewichte in den (synchronisierten) Einstellungen.
pub const SETTINGS_KEY: &str = "fsrs7";
/// Ziel: Eine Karte kommt dran, wenn ihre Abrufwahrscheinlichkeit auf 90 % gefallen ist.
pub(crate) const REQUEST_RETENTION: f32 = 0.9;

/// Eine Antwort aus dem Protokoll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Answer {
    pub at: Timestamp,
    pub rating: Rating,
}

/// FSRS-7-Zustand einer Karte, wie in `card.srs.fsrs7` gespeichert.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    slow: f64,
    fast: f64,
    difficulty: f64,
    /// Kennung der Gewichte, mit denen gerechnet wurde ([`Plan::id`]).
    weights: u32,
    /// Bewertung, nach der dieser Stand gilt.
    at: Timestamp,
}

/// Persönliche Gewichte in den Einstellungen.
#[derive(Clone, Debug, PartialEq)]
pub struct Weights {
    /// Leer: Die Standardgewichte sagen die eigenen Antworten besser voraus.
    pub w: Vec<f32>,
    /// Bewertungen im Protokoll, als zuletzt gerechnet wurde.
    pub reviews: usize,
}

impl Weights {
    pub fn to_value(&self) -> Value {
        json!({ "w": self.w.iter().map(|&w| rounded(w, 1e4)).collect::<Vec<_>>(), "reviews": self.reviews })
    }

    /// `None`: noch nie gerechnet oder unlesbar.
    pub fn from_value(v: &Value) -> Option<Weights> {
        let w = v.get("w")?.as_array()?.iter().map(|x| x.as_f64().map(|x| x as f32)).collect::<Option<Vec<_>>>()?;
        Some(Weights { w, reviews: v.get("reviews")?.as_u64()? as usize })
    }
}

/// Rechnet den Lernplan mit einem Satz Gewichte.
pub struct Plan {
    model: FSRS,
    id: u32,
}

impl Plan {
    /// Plan aus den Einstellungen; fehlende oder ungültige Gewichte: Standard.
    pub fn from_settings(v: Option<&Value>) -> Plan {
        let own = v.and_then(Weights::from_value).filter(|w| valid(&w.w));
        Plan::new(own.as_ref().map_or(&DEFAULT_PARAMETERS, |w| &w.w))
    }

    fn new(w: &[f32]) -> Plan {
        // FNV-1a über die gerundeten Gewichte: auf jedem Gerät dieselbe Kennung.
        let id = w.iter().flat_map(|&w| ((f64::from(w) * 1e4).round() as i32).to_le_bytes());
        let id = id.fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
        Plan { model: FSRS::new(w).unwrap_or_default(), id }
    }

    /// Zustand vor der nächsten Bewertung und wann er entstand; `None` bei neuen Karten.
    /// Gespeichert, sonst aus dem Protokoll nachgerechnet (`history`: lückenlos seit der ersten
    /// Bewertung oder leer), sonst aus der Stabilität: Die Karte fällt dann am selben Tag auf 90 %.
    pub(crate) fn memory(&self, srs: &Srs, history: impl FnOnce() -> Vec<Answer>) -> Option<(MemoryState, Timestamp)> {
        if let Some(m) = self.stored(srs) {
            return Some((m, srs.last?));
        }
        let answers = history();
        if let Some(last) = answers.last() {
            let state = self.model.memory_state(fsrs::FSRSItem { reviews: steps(&answers) }, None);
            if let Ok(state) = state {
                return Some((state, last.at));
            }
        }
        let state = self.model.memory_state_from_sm2(2.5, srs.known_stability() as f32, REQUEST_RETENTION).ok()?;
        Some((state, srs.last.unwrap_or(srs.due)))
    }

    /// Gespeicherter Zustand, falls er zur letzten Bewertung und zu diesen Gewichten gehört.
    pub(crate) fn stored(&self, srs: &Srs) -> Option<MemoryState> {
        let m = srs.fsrs7.as_ref().filter(|m| m.weights == self.id && Some(m.at) == srs.last)?;
        Some(MemoryState { stability: m.slow as f32, difficulty: m.difficulty as f32, stability_fast: m.fast as f32 })
    }

    pub(crate) fn save(&self, m: MemoryState, at: Timestamp) -> Memory {
        Memory {
            slow: rounded(m.stability, 1e6),
            fast: rounded(m.stability_fast, 1e6),
            difficulty: rounded(m.difficulty, 1e6),
            weights: self.id,
            at,
        }
    }

    /// Zustand und Tage bis 90 % je Antwort (Nochmal, Schwer, Gut, Einfach).
    pub(crate) fn next(&self, memory: Option<MemoryState>, elapsed_days: f64) -> Option<[(MemoryState, f64); 4]> {
        let n =
            self.model.next_states_with_elapsed_days(memory, REQUEST_RETENTION, elapsed_days.max(0.0) as f32).ok()?;
        Some([n.again, n.hard, n.good, n.easy].map(|s| (s.memory, f64::from(s.interval))))
    }

    pub(crate) fn retrievability(&self, m: MemoryState, elapsed_days: f64) -> f64 {
        f64::from(self.model.current_retrievability(m, elapsed_days as f32))
    }
}

pub(crate) fn valid(w: &[f32]) -> bool {
    w.len() == DEFAULT_PARAMETERS.len() && w.iter().all(|w| w.is_finite())
}

fn rounded(x: f32, scale: f64) -> f64 {
    (f64::from(x) * scale).round() / scale
}

/// Antworten einer Karte mit den Abständen in Tagen (auch Bruchteile, wie FSRS-7 sie erwartet).
pub(crate) fn steps(answers: &[Answer]) -> Vec<FSRSReview> {
    let mut before = answers.first().map(|a| a.at);
    let step = |a: &Answer| {
        let delta_t = before.map_or(0.0, |b| a.at.days_since(b).max(0.0)) as f32;
        before = Some(a.at);
        FSRSReview { rating: u32::from(a.rating.grade()), delta_t }
    };
    answers.iter().map(step).collect()
}

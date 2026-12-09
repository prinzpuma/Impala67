//! Lernstand eines Unterthemas im Wissensgraph (graph.js `mastery`): wie viele Karten bewertet und fällig
//! sind, die mittlere Abrufwahrscheinlichkeit und daraus ein Zustand mit Anzeigetext.

use impala_srs::Timestamp;

use crate::types::State;

/// Zustand eines Unterthemas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MasteryState {
    /// Lücke ohne Karten.
    Gap,
    Discover,
    Building,
    Fragile,
    Mastered,
}

impl MasteryState {
    /// Anzeigetext (`stateLabel`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Gap => "Lernlücke",
            Self::Discover => "Noch nicht gelernt",
            Self::Building => "Im Aufbau",
            Self::Fragile => "Auffrischen",
            Self::Mastered => "Gelernt",
        }
    }
}

/// Lernstand eines Unterthemas.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Mastery {
    /// Aktive Karten (ohne Papierkorb und Archiv).
    pub cards: u32,
    /// Davon schon gelernt (mit Abrufwahrscheinlichkeit).
    pub rated: u32,
    /// Davon jetzt fällig.
    pub due: u32,
    /// Mittlere Abrufwahrscheinlichkeit der bewerteten Karten (0–1).
    pub value: f64,
    pub state: MasteryState,
}

/// Lernstand aus den Karten `card_ids`; eine Lücke (`gap`) hat keine Karten.
pub fn skill_mastery(state: &State, card_ids: &[String], gap: bool, now: Timestamp) -> Mastery {
    if gap {
        return Mastery { cards: 0, rated: 0, due: 0, value: 0.0, state: MasteryState::Gap };
    }
    let (mut cards, mut rated, mut due, mut sum) = (0u32, 0u32, 0u32, 0.0);
    for card in card_ids.iter().filter_map(|id| state.cards.get(id)) {
        if card.is_trashed() || state.is_card_archived(card) {
            continue;
        }
        cards += 1;
        let Some(srs) = card.srs_typed() else { continue };
        let Some(r) = srs.retrievability_at(now) else { continue };
        rated += 1;
        sum += r;
        if srs.due <= now {
            due += 1;
        }
    }
    let value = if rated > 0 { sum / f64::from(rated) } else { 0.0 };
    let state = if rated >= 3 && due == 0 && value >= 0.85 {
        MasteryState::Mastered
    } else if rated == 0 {
        MasteryState::Discover
    } else if due > 0 || value < 0.7 {
        MasteryState::Fragile
    } else {
        MasteryState::Building
    };
    Mastery { cards, rated, due, value, state }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn state(cards: serde_json::Value) -> State {
        let mut st = State::default();
        for (id, v) in cards.as_object().unwrap() {
            let card: crate::types::Card = serde_json::from_value(v.clone()).unwrap();
            st.cards.insert(id.clone(), card);
        }
        st
    }

    fn srs(due: &str, last: &str, stability: f64) -> serde_json::Value {
        json!({ "state": "review", "due": due, "last": last, "stability": stability, "difficulty": 5.0, "reps": 3, "lapses": 0 })
    }

    #[test]
    fn zustaende() {
        let now = Timestamp::parse_iso("2026-12-01T00:00:00.000Z").unwrap();
        let fresh = srs("2026-12-20T00:00:00.000Z", "2026-11-30T00:00:00.000Z", 30.0);
        let s = state(json!({
            "a": { "id": "a", "front": "A", "srs": fresh },
            "b": { "id": "b", "front": "B", "srs": fresh },
            "c": { "id": "c", "front": "C", "srs": fresh },
            "d": { "id": "d", "front": "D", "srs": srs("2026-11-20T00:00:00.000Z", "2026-11-01T00:00:00.000Z", 2.0) },
            "n": { "id": "n", "front": "N" },
            "t": { "id": "t", "front": "T", "srs": fresh, "trashed": true },
        }));
        let ids = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let m = skill_mastery(&s, &ids(&["a", "b", "c", "t", "x"]), false, now);
        assert_eq!((m.cards, m.rated, m.due, m.state), (3, 3, 0, MasteryState::Mastered));
        let m = skill_mastery(&s, &ids(&["a", "d"]), false, now);
        assert_eq!((m.rated, m.due, m.state), (2, 1, MasteryState::Fragile));
        let m = skill_mastery(&s, &ids(&["a"]), false, now);
        assert_eq!(m.state, MasteryState::Building);
        let m = skill_mastery(&s, &ids(&["n"]), false, now);
        assert_eq!((m.cards, m.rated, m.state.label()), (1, 0, "Noch nicht gelernt"));
        assert_eq!(skill_mastery(&s, &ids(&["a"]), true, now).state.label(), "Lernlücke");
    }
}

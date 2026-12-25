//! „Weißt du's noch?“: täglich eine andere schon gelernte Karte, nur zum Aufdecken. Der Lernplan
//! bleibt unberührt.

use impala_markdown::card_text;
use impala_model::{Card, State};
use impala_srs::cloze::cloze_recall;
use impala_srs::{LocalZone, Timestamp};

/// Weniger gelernte Karten: noch keine Wendekarte.
const MIN_POOL: usize = 5;
const MIN_FRONT: usize = 3;
const MAX_QUESTION: usize = 140;
const MAX_ANSWER: usize = 220;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Recall {
    pub id: String,
    pub question: String,
    pub answer: String,
}

/// Die Karte des Tages (Ortszeit). Jede Karte bekommt je Tag eine Zufallszahl, die kleinste gewinnt:
/// So bleibt es den ganzen Tag dieselbe Karte, auf allen Geräten, auch wenn beim Lernen weitere
/// dazukommen. Karten ohne lesbare Frage oder Antwort (nur Bilder) überspringt die Auswahl.
pub fn recall(state: &State, now_ms: i64, zone: &dyn LocalZone) -> Option<Recall> {
    let day = Timestamp(now_ms).local_days(zone);
    let pool: Vec<(u64, &Card)> = state
        .active_cards()
        .into_iter()
        .filter(|c| !c.is_suspended() && c.srs_state() == Some("review") && !c.front().trim().is_empty())
        .map(|c| (daily_rank(day, c.id()), c))
        .collect();
    if pool.len() < MIN_POOL {
        return None;
    }
    let mut after = None;
    // Fast immer passt gleich die erste; ein vollständiges Sortieren lohnt nicht.
    while let Some(&(rank, card)) = pool.iter().filter(|(r, _)| after.is_none_or(|a| *r > a)).min_by_key(|(r, _)| *r) {
        if let Some(found) = texts(card) {
            return Some(found);
        }
        after = Some(rank);
    }
    None
}

fn texts(card: &Card) -> Option<Recall> {
    if card_text(card.front()).chars().count() < MIN_FRONT {
        return None;
    }
    let (question, answer) = match cloze_recall(card.front()) {
        Some(c) => {
            let answers: Vec<String> = c.answers.iter().map(|a| card_text(a)).filter(|a| !a.is_empty()).collect();
            (card_text(&c.question), answers.join(" · "))
        }
        None => (card_text(card.front()), card_text(card.back())),
    };
    (!answer.is_empty()).then(|| Recall {
        id: card.id().to_owned(),
        question: cut(question, MAX_QUESTION),
        answer: cut(answer, MAX_ANSWER),
    })
}

/// FNV-1a über Tag und Karten-ID, am Ende gemischt (sonst lägen ähnliche IDs nah beieinander).
fn daily_rank(day: i64, id: &str) -> u64 {
    let hash = day
        .to_le_bytes()
        .iter()
        .chain(id.as_bytes())
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3));
    (hash ^ (hash >> 32)).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

fn cut(text: String, max: usize) -> String {
    if text.chars().count() <= max {
        return text;
    }
    let mut out: String = text.chars().take(max - 1).collect();
    out.truncate(out.trim_end().len());
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use impala_model::Model;
    use serde_json::json;

    const NOW: i64 = 1_796_738_400_000;
    const DAY: i64 = 86_400_000;

    fn state(cards: &[(&str, &str, &str, &str)]) -> State {
        let mut state = Model::new().state().clone();
        for (id, front, back, stage) in cards {
            let card: Card = serde_json::from_value(
                json!({ "id": id, "front": front, "back": back, "deck": "Mathe", "srs": { "state": stage } }),
            )
            .unwrap();
            state.cards.insert((*id).to_owned(), card);
        }
        state
    }

    #[test]
    fn karte_bleibt_den_tag_ueber_gleich() {
        let mut cards: Vec<(String, String)> = (0..20).map(|i| (format!("c{i}"), format!("Frage {i}"))).collect();
        let build = |cards: &[(String, String)]| {
            state(&cards.iter().map(|(i, f)| (i.as_str(), f.as_str(), "Antwort", "review")).collect::<Vec<_>>())
        };
        let s = build(&cards);
        let first = recall(&s, NOW, &0i64).unwrap();
        assert_eq!(recall(&s, NOW + 3 * 3_600_000, &0i64), Some(first.clone()));
        // andere Reihenfolge (anderes Gerät) ändert nichts
        cards.reverse();
        assert_eq!(recall(&build(&cards), NOW, &0i64), Some(first));
        // über mehrere Tage wechseln die Karten
        let days: std::collections::HashSet<String> =
            (0..14).filter_map(|d| recall(&s, NOW + d * DAY, &0i64)).map(|r| r.id).collect();
        assert!(days.len() > 5, "{days:?}");
    }

    #[test]
    fn auswahl_und_texte() {
        assert_eq!(recall(&state(&[("a", "Frage", "Antwort", "review")]), NOW, &0i64), None);
        // Nur eine hat lesbare Texte: immer sie, auch wenn andere vorn liegen.
        let s = state(&[
            ("a", "![Bild](x.png)", "Antwort", "review"),
            ("b", "Frage", "![Bild](x.png)", "review"),
            ("c", "**Ableitung** von {{c1::sin}} ist {{c2::cos}}", "", "review"),
            ("d", "![Bild](y.png)", "Antwort", "review"),
            ("e", "![Bild](z.png)", "Antwort", "review"),
            ("f", "Neue Karte", "Antwort", "new"),
        ]);
        for d in 0..10 {
            let r = recall(&s, NOW + d * DAY, &0i64).unwrap();
            assert_eq!((r.id.as_str(), r.answer.as_str()), ("c", "sin · cos"));
            assert!(r.question.starts_with("Ableitung von"));
        }
        let card = |back: &str| serde_json::from_value(json!({ "id": "m", "front": "Laufzeit von Mergesort?", "back": back })).unwrap();
        assert_eq!(texts(&card(r"$O(n \log n)$ in jedem Fall")).unwrap().answer, "O(n log n) in jedem Fall");
        assert_eq!(texts(&card(r"$$x_1 > \frac{a}{2}$$")).unwrap().answer, "x₁ > a/2");
        assert_eq!(cut("äöü ".repeat(50), 10), "äöü äöü ä…");
    }
}

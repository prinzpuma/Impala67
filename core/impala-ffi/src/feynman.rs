//! Feynman-Prüfung beim Lernen (`impala_ai::feynman`): Anfrage bauen und KI-Antwort auswerten.
//! Die Anfrage selbst schickt die App über ihren KI-Weg.

/// Anfrage an die KI: Prompt und System-Prompt.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AiRequest {
    pub prompt: String,
    pub system: String,
}

/// Rubrik der KI zu einer Karte, Note 1–4 und der Vorschlagssatz darunter.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FeynmanVerdict {
    pub card_id: String,
    pub hit: Vec<String>,
    pub missing: Vec<String>,
    pub wrong: Vec<String>,
    pub comment: String,
    pub note: i32,
    pub suggestion: String,
}

#[uniffi::export]
pub fn feynman_request(front: String, back: String, explanation: String) -> AiRequest {
    AiRequest {
        prompt: impala_ai::feynman::feynman_prompt(&front, &back, &explanation),
        system: impala_ai::feynman::COACH_SYSTEM.to_owned(),
    }
}

/// KI-Antwort `raw` zur Karte `card_id` auswerten (kaputte Antworten ergeben eine leere Rubrik, Note 3).
#[uniffi::export]
pub fn feynman_verdict(card_id: String, raw: String) -> FeynmanVerdict {
    let v = impala_ai::feynman::parse_feynman(&raw);
    FeynmanVerdict {
        card_id,
        suggestion: v.suggestion(),
        note: i32::from(v.note),
        hit: v.hit,
        missing: v.missing,
        wrong: v.wrong,
        comment: v.comment,
    }
}

/// Problemzone der Lernanalyse: Anfrage für eine Abruf-Karte aus der Notiz.
#[uniffi::export]
pub fn weak_spot_request(title: String, content: String) -> AiRequest {
    AiRequest {
        prompt: impala_ai::weak_card::weak_spot_prompt(&title, &content),
        system: impala_ai::weak_card::CARD_AUTHOR_SYSTEM.to_owned(),
    }
}

/// Karte aus der KI-Antwort `raw` (ohne brauchbare Antwort eine Erklär-Karte), Stapel „Problemzonen“.
#[uniffi::export]
pub fn weak_spot_card(title: String, raw: String) -> crate::card_transfer::PlainCard {
    let (front, back) = impala_ai::weak_card::weak_spot_card(&title, &raw);
    crate::card_transfer::PlainCard { front, back, deck: impala_ai::weak_card::WEAK_SPOT_DECK.to_owned() }
}

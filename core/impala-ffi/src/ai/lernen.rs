//! KI-Aufgaben rund ums Kartenlernen (`impala_ai::lernen`): Feynman-Prüfung und Karte aus einer Notiz.

use impala_ai::lernen::{self, Prompt};
use impala_model::command::NewCard;

use super::*;

/// Ergebnis der Feynman-Prüfung: Rubrik und vorgeschlagene Note.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FeynmanResult {
    pub hit: Vec<String>,
    pub missing: Vec<String>,
    pub wrong: Vec<String>,
    pub comment: String,
    /// 1 = „Nochmal“ … 4 = „Einfach“.
    pub grade: u8,
    /// Schlusssatz mit der vorgeschlagenen Note.
    pub suggestion: String,
}

impl AiAssistant {
    fn ask(&self, p: Prompt) -> Result<String, AiFailure> {
        self.complete(p.prompt, Some(p.system.to_owned()))
    }
}

#[uniffi::export]
impl AiAssistant {
    /// Vergleicht die Erklärung des Lernenden mit der Rückseite der Karte. Blockiert (Netz).
    pub fn check_feynman(&self, front: String, back: String, explanation: String) -> Result<FeynmanResult, AiFailure> {
        let raw = self.ask(lernen::feynman_prompt(&front, &back, &explanation))?;
        let v = lernen::feynman_verdict(&raw)
            .ok_or_else(|| AiFailure::Other { reason: "Die KI-Antwort war nicht lesbar.".into() })?;
        let suggestion = v.suggestion();
        Ok(FeynmanResult {
            hit: v.hit,
            missing: v.missing,
            wrong: v.wrong,
            comment: v.comment,
            grade: v.grade,
            suggestion,
        })
    }

    /// „＋ Karte“ in den Problemzonen: legt eine Karte zur schwierigsten Kernidee der Seite an, ohne KI eine
    /// Abruf-Karte. Liefert die Karten-ID. Blockiert (Netz).
    pub fn card_from_page(&self, page_id: String) -> Result<String, CoreError> {
        let page = {
            let inner = self.core();
            inner.model.state().pages.get(&page_id).map(|p| (p.title().to_owned(), p.content().to_owned()))
        };
        let (title, content) = page.ok_or_else(|| crate::not_found("Seite", &page_id))?;
        let raw = self.ask(lernen::note_card_prompt(&title, &content)).ok();
        let card = lernen::note_card(&title, raw.as_deref());
        let mut inner = self.core();
        inner.ensure_deck(lernen::PROBLEM_DECK)?;
        let id = uuid::Uuid::new_v4().to_string();
        inner.run_command(NewCard {
            id: id.clone(),
            front: card.front,
            back: card.back,
            deck: Some(lernen::PROBLEM_DECK.into()),
            page_id: Some(page_id),
        })?;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Antwortet immer mit demselben Text.
    struct Says(&'static str);

    impl HttpClient for Says {
        async fn send(&self, _: &Request) -> Result<Response, NetError> {
            let body = json!({ "choices": [{ "message": { "role": "assistant", "content": self.0 } }] });
            Ok(Response { status: 200, headers: vec![], body: body.to_string().into_bytes() })
        }
    }

    fn assistant(core: &ImpalaCore, says: &'static str) -> Arc<AiAssistant> {
        let options = AiOptions {
            providers_json: Some(
                json!([{ "id": "f", "name": "F", "base": "https://ai.test/v1", "key": "k" }]).to_string(),
            ),
            provider_id: Some("f".into()),
            model: Some("m".into()),
            ..Default::default()
        };
        AiAssistant::start(core, Says(says), options, None, None)
    }

    #[test]
    fn feynman() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let check = |says| assistant(&core, says).check_feynman("F".into(), "A".into(), "x".into());
        let r = check(r#"{"getroffen":["a"],"note":4,"kommentar":"gut"}"#).unwrap();
        assert_eq!((r.grade, r.hit.len()), (4, 1));
        assert!(r.suggestion.contains("„Einfach“"));
        assert!(matches!(check("Sehr schön erklärt."), Err(AiFailure::Other { .. })));
    }

    #[test]
    fn karte_aus_seite() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let page = core.create_page("Integrale".into(), "Fläche".into(), None, None).unwrap();
        let make = |says| {
            let id = assistant(&core, says).card_from_page(page.clone()).unwrap();
            core.card(id).unwrap()
        };
        let card = make(r#"{"front":"Was ist $\int$?","back":"Fläche"}"#);
        assert_eq!((card.front.as_str(), card.deck.as_str()), (r"Was ist $\int$?", "Problemzonen"));
        assert!(make("keine Ahnung").front.contains("„Integrale“"));
        assert!(assistant(&core, "").card_from_page("weg".into()).is_err());
    }
}

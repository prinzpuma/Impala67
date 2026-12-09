//! Tagesartikel (`impala_ai::article`): Anfrage bauen und KI-Antwort zerlegen.
//! Die Anfrage selbst schickt die App über ihren KI-Weg.

use crate::feynman::AiRequest;
use crate::study_records::ArticleNoteItem;

/// Fertiger Artikel aus der KI-Antwort.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ArticleText {
    pub title: String,
    pub body: String,
}

/// Anfrage für den Tagesartikel zu `subject` aus `notes` (siehe `chooseArticleNotes`).
#[uniffi::export]
pub fn article_request(subject: String, notes: Vec<ArticleNoteItem>, earlier_titles: Vec<String>) -> AiRequest {
    let notes: Vec<impala_ai::article::ArticleNote> = notes
        .into_iter()
        .map(|n| impala_ai::article::ArticleNote { title: n.title, text: n.text, archived: n.archived })
        .collect();
    AiRequest {
        prompt: impala_ai::article::article_prompt(&subject, &notes, &earlier_titles),
        system: impala_ai::article::ARTICLE_SYSTEM.to_owned(),
    }
}

/// KI-Antwort in Überschrift und Text zerlegen; `None`, wenn sie leer ist.
#[uniffi::export]
pub fn article_text(raw: String, fallback_title: String) -> Option<ArticleText> {
    impala_ai::article::split_article(&raw, &fallback_title).map(|(title, body)| ArticleText { title, body })
}

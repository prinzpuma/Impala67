//! Fach-Erkennung (`impala-fach`) auf dem Datenmodell.

use impala_fach::card_subject;
use impala_model::State;
use impala_model::learning_time::LearningSessionData;

/// Echtes Fach einer Seite; „Übersicht“ und „Sonstiges“ zählen nicht.
pub fn known_page_subject(state: &State, id: &str) -> Option<&'static str> {
    let name = state.page_subject(id, false).name;
    impala_fach::is_known(name).then_some(name)
}

/// Fach einer Lernsitzung aus dem, womit gelernt wurde (Seite oder Stapel). Die nativen Apps speichern
/// ihre Sitzungen ohne Fach; ohne diesen Weg stünde ihre ganze Lernzeit unter „Ohne Fach“.
pub fn session_subject(state: &State, s: &LearningSessionData) -> Option<&'static str> {
    let source = s.source_id.as_deref().filter(|id| !id.is_empty())?;
    match s.category.as_str() {
        "notes" | "notebook" => known_page_subject(state, source),
        "cards" => Some(card_subject(state, source, None).name).filter(|n| impala_fach::is_known(n)),
        _ => None,
    }
}

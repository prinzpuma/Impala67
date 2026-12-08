//! Hinweise während des Lernens (`impala_model::study_hints`, web/lernmuster.js Teil 4 und 5): Ehrlich
//! bewerten nach langem Zögern, Pause, wenn Fehler und Denkzeit steigen. Je Lernansicht eine Instanz.

use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use impala_model::study_hints::{ReviewSignal, StudyHints as Hints};

use crate::ImpalaCore;

/// Eine Bewertung für die Hinweise.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StudyReviewSignal {
    /// 1 = Nochmal … 4 = Einfach.
    pub grade: u8,
    /// Denkzeit bis zum Aufdecken.
    pub think_ms: i64,
    /// Wievielte Karte der Sitzung (0 = neue Sitzung).
    pub pos: u32,
    /// Erklärung getippt/diktiert (Feynman).
    pub typed: bool,
    /// App während der Karte verlassen.
    pub distracted: bool,
    /// Lernhilfen (Experimente) auf dieser Karte benutzt.
    pub helpers: bool,
    /// Selbst als „unsicher“ oder „geraten“ markiert.
    pub unsure: bool,
}

#[derive(uniffi::Object)]
pub struct StudyHints(Mutex<Hints>);

#[uniffi::export]
impl StudyHints {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(Hints::new())))
    }

    /// Nach jeder Bewertung: höchstens ein Hinweistext. Die eigene Median-Denkzeit kommt aus der
    /// Telemetrie des Kerns.
    pub fn on_review(&self, core: Arc<ImpalaCore>, signal: StudyReviewSignal) -> Option<String> {
        let median = core.lock().model.state().think_median();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        let s = ReviewSignal {
            grade: signal.grade,
            think_ms: signal.think_ms,
            pos: signal.pos,
            typed: signal.typed,
            distracted: signal.distracted,
            helpers: signal.helpers,
            unsure: signal.unsure,
        };
        self.0.lock().unwrap_or_else(|e| e.into_inner()).on_review(&s, median, now)
    }
}

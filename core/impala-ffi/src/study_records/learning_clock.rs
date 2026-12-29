//! Lernuhr für die nativen Apps (`impala_model::learning_clock`).

use std::sync::Mutex;

use impala_model::learning_clock;

use super::{LearningSessionInput, TimeSegment};

/// Wo gerade gelernt wird: Kategorie (`notes`, `notebook`, `cards`, `ai`) und Quelle (Seite, Stapel, Chat).
/// Das Fach leitet die Auswertung aus der Quelle ab.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LearnContext {
    pub category: String,
    pub source_id: Option<String>,
}

/// Was die App nach einem Aufruf der [`LearningClock`] tun soll.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ClockStep {
    /// Mit `save_learning_session` speichern.
    pub save: Option<LearningSessionInput>,
    /// Leerlauf-Tier zeigen (nie in Notizen).
    pub animal: bool,
    /// Jetzt an eine Pause erinnern, einmal je Lernblock.
    pub remind: bool,
}

impl From<learning_clock::ClockStep> for ClockStep {
    fn from(s: learning_clock::ClockStep) -> Self {
        let save = s.save.map(|r| LearningSessionInput {
            id: Some(r.id),
            started_at: r.started_at,
            ended_at: r.ended_at,
            duration_seconds: r.duration_seconds,
            segments: r
                .segments
                .into_iter()
                .map(|s| TimeSegment { started_at: s.started_at, ended_at: s.ended_at })
                .collect(),
            category: r.context.category,
            subject: r.context.subject,
            subject_source: r.context.subject_source,
            source_id: r.context.source_id,
        });
        ClockStep { save, animal: s.animal, remind: s.remind }
    }
}

/// Misst die Lernzeit: Leerlauf, Pausen, neue Sitzungen und die Pausen-Erinnerung. Zeiten in UTC-Millisekunden.
#[derive(Default, uniffi::Object)]
pub struct LearningClock {
    clock: Mutex<learning_clock::LearningClock>,
}

impl LearningClock {
    fn run(&self, f: impl FnOnce(&mut learning_clock::LearningClock) -> learning_clock::ClockStep) -> ClockStep {
        f(&mut self.clock.lock().unwrap_or_else(|e| e.into_inner())).into()
    }
}

fn uid() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[uniffi::export]
impl LearningClock {
    #[uniffi::constructor]
    pub fn new() -> Self {
        Self::default()
    }

    /// Diese Stelle ist jetzt vorn; `None`: nichts zu messen (andere Ansicht, Hintergrund, Lernanalyse aus).
    pub fn show(&self, now_ms: i64, context: Option<LearnContext>) -> ClockStep {
        let context = context.map(|c| learning_clock::LearnContext {
            category: c.category,
            source_id: c.source_id,
            ..Default::default()
        });
        self.run(|c| c.show(now_ms, context, uid))
    }

    /// Eingabe: hält wach und setzt nach einer Leerlauf-Pause fort.
    pub fn poke(&self, now_ms: i64) -> ClockStep {
        self.run(|c| c.poke(now_ms, uid))
    }

    /// Alle paar Sekunden; `reminders`: Pausen-Erinnerung eingeschaltet.
    pub fn tick(&self, now_ms: i64, reminders: bool) -> ClockStep {
        self.run(|c| c.tick(now_ms, reminders))
    }

    /// „5 Min Pause“: pausiert bis zur nächsten Eingabe, der Lernblock beginnt von vorn.
    pub fn rest(&self, now_ms: i64) -> ClockStep {
        self.run(|c| c.hold(now_ms, true))
    }
}

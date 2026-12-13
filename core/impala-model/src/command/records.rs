//! Noten und Lernsitzungen (Fortschritt-Ansicht und Lernzeit der PWA): eintragen, ersetzen, löschen.

use serde_json::{Value, json};

use super::{Command, Out, Rule};
use crate::types::State;

/// Lernsitzung zum Speichern; `segments` sind die aktiven Abschnitte (Anfang, Ende).
#[derive(Debug, Clone, PartialEq)]
pub struct SessionInput {
    pub id: String,
    pub started_at: String,
    pub ended_at: String,
    pub duration_seconds: u64,
    pub segments: Vec<(String, String)>,
    pub category: String,
    pub subject: Option<String>,
    pub subject_source: Option<String>,
    pub source_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RecordCommand {
    /// Note eintragen: `grade` 1…6, `weight` mindestens 0,25 (Standard 1), `date` als `JJJJ-MM-TT`
    /// im Ortskalender der App. Fach und Datum werden getrimmt.
    GradeAdd { id: String, subject: String, grade: f64, weight: Option<f64>, date: String, comment: Option<String> },
    /// Note löschen (bleibt im Log als gelöscht markiert).
    GradeDelete { id: String },
    /// Lernsitzung anlegen oder ersetzen. Fehlende Felder bleiben weg: der Kern behält dann den
    /// alten Wert. Eine gelöschte Sitzung bleibt gelöscht, wenn die Löschung neuer ist.
    SessionSave(Box<SessionInput>),
    /// Lernsitzung löschen (bleibt im Log als gelöscht markiert).
    SessionDelete { id: String },
}

impl Command for RecordCommand {
    fn event(&self, state: &State) -> Result<Option<Out>, Rule> {
        Ok(Some(match self {
            RecordCommand::GradeAdd { id, subject, grade, weight, date, comment } => {
                let (subject, date) = (subject.trim(), date.trim());
                if subject.is_empty() || !grade.is_finite() || !(1.0..=6.0).contains(grade) || date.len() != 10 {
                    return Err(Rule::Invalid("Bitte Fach, Datum und eine Note von 1 bis 6 angeben".into()));
                }
                let weight = weight.filter(|w| w.is_finite() && *w != 0.0).unwrap_or(1.0).max(0.25);
                let payload = json!({
                    "id": id, "subject": subject, "grade": grade, "weight": weight, "date": date,
                    "comment": comment.as_deref().unwrap_or_default().trim(),
                });
                ("gradeAdd", payload)
            }
            RecordCommand::GradeDelete { id } => {
                if !state.grades.contains_key(id) {
                    return Err(Rule::not_found("grade", id));
                }
                ("gradeDelete", json!({ "id": id }))
            }
            RecordCommand::SessionSave(s) => {
                if s.started_at.is_empty() || s.ended_at.is_empty() {
                    return Err(Rule::Invalid("Beginn und Ende der Lernsitzung fehlen".into()));
                }
                let segments: Vec<Value> =
                    s.segments.iter().map(|(a, b)| json!({ "startedAt": a, "endedAt": b })).collect();
                let mut payload = json!({
                    "id": s.id, "startedAt": s.started_at, "endedAt": s.ended_at,
                    "durationSeconds": s.duration_seconds, "segments": segments,
                    "category": if s.category.is_empty() { "other" } else { s.category.as_str() },
                });
                for (key, value) in
                    [("subject", &s.subject), ("subjectSource", &s.subject_source), ("sourceId", &s.source_id)]
                {
                    if let Some(v) = value {
                        payload[key] = Value::from(v.as_str());
                    }
                }
                ("learningSessionUpsert", payload)
            }
            RecordCommand::SessionDelete { id } => {
                if !state.learning_sessions.contains_key(id) {
                    return Err(Rule::not_found("learning_session", id));
                }
                ("learningSessionDelete", json!({ "id": id }))
            }
        }))
    }
}

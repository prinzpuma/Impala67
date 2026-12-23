//! Lernzeit: Sitzungen, Tages-/Wochensummen, Serie, Wochenziel, Startseiten-Hinweis.

use super::*;

// ---------------------------------------------------------------------------
// Lernzeit

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TimeSegment {
    pub started_at: String,
    pub ended_at: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LearningSessionInfo {
    pub id: String,
    pub started_at: String,
    pub ended_at: String,
    pub duration_seconds: u64,
    /// Aktive Abschnitte (Pausen sind Lücken).
    pub segments: Vec<TimeSegment>,
    /// `notes`, `notebook`, `cards`, `ai` oder `other`.
    pub category: String,
    pub subject: Option<String>,
    pub subject_source: Option<String>,
    /// Seite, Stapel oder Chat, in dem gelernt wurde.
    pub source_id: Option<String>,
    pub updated: String,
}

/// Eingabe für `save_learning_session`; ohne `id` entsteht eine neue Sitzung.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LearningSessionInput {
    pub id: Option<String>,
    pub started_at: String,
    pub ended_at: String,
    pub duration_seconds: u64,
    pub segments: Vec<TimeSegment>,
    pub category: String,
    pub subject: Option<String>,
    pub subject_source: Option<String>,
    pub source_id: Option<String>,
}

pub(super) fn opt_text(v: Option<Value>) -> Option<String> {
    v.as_ref().and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned)
}

pub(super) fn session_info(s: &LearningSession) -> LearningSessionInfo {
    let text = |v: &Option<String>| v.clone().unwrap_or_default();
    let segments = match s.get("segments") {
        Some(Value::Array(list)) => list
            .iter()
            .filter_map(|seg| {
                let part = |k: &str| seg.get(k).and_then(Value::as_str).map(str::to_owned);
                Some(TimeSegment { started_at: part("startedAt")?, ended_at: part("endedAt")? })
            })
            .collect(),
        _ => Vec::new(),
    };
    LearningSessionInfo {
        id: text(&s.id),
        started_at: text(&s.started_at),
        ended_at: text(&s.ended_at),
        duration_seconds: s.duration_seconds.unwrap_or(0.0).max(0.0) as u64,
        segments,
        category: opt_text(s.get("category")).unwrap_or_else(|| "other".to_owned()),
        subject: opt_text(s.get("subject")),
        subject_source: opt_text(s.get("subjectSource")),
        source_id: opt_text(s.get("sourceId")),
        updated: text(&s.updated),
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum HomeNudgeInfo {
    None,
    StreakAtRisk { streak_days: u32 },
    GoalInReach { minutes_left: f64 },
    GoalReached,
    TodayProgress { minutes: u32 },
}

impl From<impala_model::learning_time::HomeNudge> for HomeNudgeInfo {
    fn from(n: impala_model::learning_time::HomeNudge) -> Self {
        match n {
            impala_model::learning_time::HomeNudge::None => Self::None,
            impala_model::learning_time::HomeNudge::StreakAtRisk { streak_days } => Self::StreakAtRisk { streak_days },
            impala_model::learning_time::HomeNudge::GoalInReach { minutes_left } => Self::GoalInReach { minutes_left },
            impala_model::learning_time::HomeNudge::GoalReached => Self::GoalReached,
            impala_model::learning_time::HomeNudge::TodayProgress { minutes } => Self::TodayProgress { minutes },
        }
    }
}

fn session_info_to_data(s: &LearningSessionInfo) -> impala_model::learning_time::LearningSessionData {
    impala_model::learning_time::LearningSessionData {
        id: s.id.clone(),
        started_at: s.started_at.clone(),
        ended_at: if s.ended_at.is_empty() { None } else { Some(s.ended_at.clone()) },
        duration_seconds: s.duration_seconds,
        segments: s
            .segments
            .iter()
            .map(|seg| impala_model::learning_time::TimeSegment {
                started_at: seg.started_at.clone(),
                ended_at: seg.ended_at.clone(),
            })
            .collect(),
        category: s.category.clone(),
        subject: s.subject.clone(),
        subject_source: s.subject_source.clone(),
        source_id: s.source_id.clone(),
    }
}

#[uniffi::export]
pub fn learning_time_merged_seconds(sessions: Vec<LearningSessionInfo>) -> u64 {
    let data: Vec<impala_model::learning_time::LearningSessionData> =
        sessions.iter().map(session_info_to_data).collect();
    impala_model::learning_time::merged_seconds(&data)
}

#[uniffi::export]
impl ImpalaCore {
    /// Sekunden je lokalem Kalendertag `JJJJ-MM-TT` (nach Beginn der Sitzung, mit der Ortszeit dieses
    /// Tages); gerechnet werden nur Tage, die sich seit dem letzten Aufruf geändert haben.
    pub fn learning_totals(&self, now_ms: i64, zone: Arc<dyn DeviceZone>) -> std::collections::HashMap<String, u64> {
        let view = self.read();
        let mut totals = self.day_totals.lock().unwrap_or_else(|e| e.into_inner());
        totals.read(&view.model.state().learning_sessions, None, now_ms, &local_zone(zone))
    }

    /// Sekunden je Bereich (`cards`, `notebook`, `notes`, `ai`, `other`) aller Sitzungen mit Beginn in
    /// `from_ms..to_ms`.
    pub fn learning_category_seconds(&self, from_ms: i64, to_ms: i64) -> std::collections::HashMap<String, u64> {
        let view = self.read();
        impala_model::learning_totals::category_seconds(&view.model.state().learning_sessions, from_ms, to_ms)
    }
}

#[uniffi::export]
pub fn learning_time_week_data(
    totals: std::collections::HashMap<String, u64>,
    now_ms: i64,
    week_offset: i32,
    zone: Arc<dyn DeviceZone>,
) -> Vec<u64> {
    impala_model::learning_time::week_data(&totals, now_ms, week_offset, &local_zone(zone)).to_vec()
}

#[uniffi::export]
pub fn learning_time_streak_days(
    totals: std::collections::HashMap<String, u64>,
    now_ms: i64,
    zone: Arc<dyn DeviceZone>,
) -> u32 {
    impala_model::learning_time::streak_days(&totals, now_ms, &local_zone(zone))
}

#[uniffi::export]
pub fn learning_time_weekday_index(now_ms: i64, zone: Arc<dyn DeviceZone>) -> u32 {
    impala_model::learning_time::weekday_index(now_ms, &local_zone(zone))
}

#[uniffi::export]
pub fn learning_time_normalize_goal(stored: u32) -> u32 {
    impala_model::learning_time::normalize_week_goal(stored)
}

#[uniffi::export]
pub fn learning_time_cycle_goal(current: u32) -> u32 {
    impala_model::learning_time::cycle_week_goal(current)
}

#[uniffi::export]
pub fn learning_time_home_nudge(
    streak: u32,
    today_seconds: u64,
    week_seconds: u64,
    goal_min: u32,
    current_hour: u32,
) -> HomeNudgeInfo {
    impala_model::learning_time::home_nudge(streak, today_seconds, week_seconds, goal_min, current_hour).into()
}

#[uniffi::export]
pub fn learning_time_home_nudge_text(
    streak: u32,
    today_seconds: u64,
    week_seconds: u64,
    goal_min: u32,
    current_hour: u32,
) -> String {
    impala_model::learning_time::home_nudge(streak, today_seconds, week_seconds, goal_min, current_hour).message()
}

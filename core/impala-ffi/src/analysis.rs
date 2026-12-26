//! UniFFI-Export für Lernanalyse und Lernmuster (Android / iOS).

use std::collections::HashSet;

use impala_model::analysis::{
    self as m, GoalAnalysis, HomeAnalysis as CoreHomeAnalysis, PatternData as CorePatternData,
    compute_goal as core_compute_goal,
};

use std::sync::Arc;

use crate::ImpalaCore;
use crate::stats::map_from;
use crate::zone::{DeviceZone, local_zone};

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Goal {
    pub goal_min: i32,
    pub days: Vec<f64>,
    pub done: f64,
    pub today: i32,
    pub pace: f64,
    pub need: f64,
    pub left: i32,
    pub text: String,
    pub warn: bool,
    pub reach_day: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SubjectRow {
    pub subject: String,
    pub now: f64,
    pub before: f64,
    pub delta: i32,
    pub deck: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Subjects {
    pub rows: Vec<SubjectRow>,
    pub worst: Option<SubjectRow>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Slot {
    pub label: String,
    pub hint: String,
    pub n: i32,
    pub rate: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BestTime {
    pub slots: Vec<Slot>,
    pub best: Option<Slot>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DueWeek {
    pub counts: Vec<i32>,
    pub labels: Vec<String>,
    pub peak: i32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HomeAnalysis {
    pub goal: Goal,
    pub subjects: Subjects,
    pub time: BestTime,
    pub forecast: DueWeek,
    pub headline: String,
    pub action: Option<String>,
    pub action_deck: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RateRow {
    pub label: String,
    pub n: i32,
    pub rate: f64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HourRate {
    pub hour: i32,
    pub n: i32,
    pub rate: f64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ExpRow {
    pub label: String,
    pub n: i32,
    pub average: f64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProblemPage {
    pub page_id: String,
    pub minutes: i32,
    pub lost: i32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PatternData {
    pub position: Vec<RateRow>,
    pub timer: Vec<RateRow>,
    pub hours: Option<Vec<HourRate>>,
    pub experiments: Vec<ExpRow>,
    pub problems: Vec<ProblemPage>,
    pub empty: bool,
}

map_from!(GoalAnalysis => Goal {
    goal_min as i32, days, done, today as i32, pace, need, left as i32, text, warn, reach_day: opt_as i32,
});
map_from!(m::SubjectRow => SubjectRow { subject, now, before, delta, deck });
map_from!(m::SubjectsAnalysis => Subjects { rows: vec, worst: opt, text });
map_from!(m::TimeSlot => Slot { label, hint, n as i32, rate });
map_from!(m::BestTimeAnalysis => BestTime { slots: vec, best: opt, text });
map_from!(CoreHomeAnalysis => HomeAnalysis { goal: into, subjects: into, time: into, forecast: into, headline, action, action_deck });
map_from!(m::RateRow => RateRow { label, n as i32, rate });
map_from!(m::HourRate => HourRate { hour as i32, n as i32, rate });
map_from!(m::ExpRow => ExpRow { label, n as i32, average });
map_from!(m::ProblemPage => ProblemPage { page_id, minutes as i32, lost as i32 });
map_from!(CorePatternData => PatternData { position: vec, timer: vec, hours: opt_vec, experiments: vec, problems: vec, empty });

impl From<m::ForecastAnalysis> for DueWeek {
    fn from(f: m::ForecastAnalysis) -> Self {
        DueWeek {
            counts: f.counts.into_iter().map(|c| c as i32).collect(),
            labels: f.labels,
            peak: f.peak.map_or(-1, |p| p as i32),
            text: f.text,
        }
    }
}

#[uniffi::export]
pub fn compute_goal(goal_min: i32, days: Vec<f64>, today: i32, pace: f64) -> Goal {
    core_compute_goal(goal_min.max(0) as u32, &days, today.clamp(0, 6) as u8, pace).into()
}

#[uniffi::export]
impl ImpalaCore {
    /// Lernanalyse der Startseite: `null`, falls es noch gar keine Lerndaten gibt.
    pub fn home_analysis(
        &self,
        now_ms: i64,
        zone: Arc<dyn DeviceZone>,
        goal_min: i32,
        days: Vec<f64>,
        pace: f64,
    ) -> Option<HomeAnalysis> {
        let inner = self.read();
        inner
            .model
            .state()
            .home_analysis(now_ms, &local_zone(zone), goal_min.max(0) as u32, &days, pace)
            .map(Into::into)
    }

    /// Lernmuster des Statistik-Tabs (Position, Timer, Tageszeit, Experimente, Problemzonen).
    pub fn pattern_data(&self, live_pages: Option<Vec<String>>) -> PatternData {
        let inner = self.read();
        let set = live_pages.map(|pages| pages.into_iter().collect::<HashSet<String>>());
        inner.model.state().pattern_data(set.as_ref()).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_analysis_und_pattern_data_in_memory() {
        let core = ImpalaCore::open_in_memory().unwrap();
        // Noch keine Lerndaten -> None
        let a = core.home_analysis(1_700_000_000_000, Arc::new(crate::zone::Fixed(60)), 60, vec![0.0; 7], 0.0);
        assert_eq!(a, None);

        let p = core.pattern_data(None);
        assert!(p.empty);
    }
}

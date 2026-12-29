//! Lernzeit-Logik (`web/lernzeit.js`, `web/home-view.js`) für die PWA als WASM.

use impala_model::learning_clock::{self, ClockStep};
use impala_model::learning_time::{self, LearningSessionData};
use serde_json::Value;
use wasm_bindgen::prelude::*;

use crate::js::{browser_zone, from_js, to_js};
use crate::model::ModelCore;

/// Intervall-Vereinigung: Vereinigt überlappende Zeitabschnitte (Wanduhrzeit).
#[wasm_bindgen(js_name = lzMergedSeconds)]
pub fn lz_merged_seconds(sessions: &JsValue) -> Result<f64, JsError> {
    let val = from_js(sessions).map_err(|e| JsError::new(&e))?;
    let list: Vec<LearningSessionData> = serde_json::from_value(val).map_err(|e| JsError::new(&e.to_string()))?;
    Ok(learning_time::merged_seconds(&list) as f64)
}

/// Laufende Sitzung des Trackers (`currentAsSession`) oder keine.
pub(crate) fn live_session(live: &JsValue) -> Option<LearningSessionData> {
    if live.is_null() || live.is_undefined() {
        return None;
    }
    from_js(live).ok().and_then(|v| serde_json::from_value(v).ok())
}

#[wasm_bindgen]
impl ModelCore {
    /// Sekunden je Kalendertag `{ "JJJJ-MM-TT": s }`; gerechnet werden nur geänderte Tage.
    #[wasm_bindgen(js_name = learningTotals)]
    pub fn learning_totals(&mut self, live: &JsValue, now_ms: f64) -> JsValue {
        let live = live_session(live);
        let sessions = &self.m.state().learning_sessions;
        let totals = self.day_totals.read(sessions, live.as_ref(), now_ms as i64, &browser_zone());
        to_js(&serde_json::to_value(totals).unwrap_or(Value::Null))
    }
}

/// Die 7 Tage der Woche (Mo–So) als Sekunden-Array.
#[wasm_bindgen(js_name = lzWeekData)]
pub fn lz_week_data(totals: &JsValue, now_ms: f64, week_offset: i32) -> Result<JsValue, JsError> {
    let val = from_js(totals).map_err(|e| JsError::new(&e))?;
    let map: std::collections::HashMap<String, u64> = serde_json::from_value(val).unwrap_or_default();
    let week = learning_time::week_data(&map, now_ms as i64, week_offset, &browser_zone());
    Ok(to_js(&serde_json::to_value(week).unwrap_or(Value::Null)))
}

/// Aufeinanderfolgende Tage mit mindestens 5 Minuten Lernzeit.
#[wasm_bindgen(js_name = lzStreakDays)]
pub fn lz_streak_days(totals: &JsValue, now_ms: f64) -> Result<u32, JsError> {
    let val = from_js(totals).map_err(|e| JsError::new(&e))?;
    let map: std::collections::HashMap<String, u64> = serde_json::from_value(val).unwrap_or_default();
    Ok(learning_time::streak_days(&map, now_ms as i64, &browser_zone()))
}

/// Wochenziel normalisieren (mindestens 30 min, Standard 300).
#[wasm_bindgen(js_name = lzNormalizeWeekGoal)]
pub fn lz_normalize_week_goal(stored: u32) -> u32 {
    learning_time::normalize_week_goal(stored)
}

/// Schaltet durch die Vorgaben 120, 300, 480, 720 min.
#[wasm_bindgen(js_name = lzCycleWeekGoal)]
pub fn lz_cycle_week_goal(current: u32) -> u32 {
    learning_time::cycle_week_goal(current)
}

/// Home-Hinweis als Enum-Objekt `{ kind: "...", ... }`.
#[wasm_bindgen(js_name = lzHomeNudge)]
pub fn lz_home_nudge(streak: u32, today_seconds: f64, week_seconds: f64, goal_min: u32, current_hour: u32) -> JsValue {
    let nudge = learning_time::home_nudge(streak, today_seconds as u64, week_seconds as u64, goal_min, current_hour);
    to_js(&serde_json::to_value(nudge).unwrap_or(Value::Null))
}

/// Fertig formulierter deutscher Satz für die Begrüßung auf der Startseite.
#[wasm_bindgen(js_name = lzHomeNudgeText)]
pub fn lz_home_nudge_text(
    streak: u32,
    today_seconds: f64,
    week_seconds: f64,
    goal_min: u32,
    current_hour: u32,
) -> String {
    let nudge = learning_time::home_nudge(streak, today_seconds as u64, week_seconds as u64, goal_min, current_hour);
    nudge.message()
}

/// Lernzeit: „45 Min“, „2 h“, „1 h 30“.
#[wasm_bindgen(js_name = formatDuration)]
pub fn format_duration(minutes: f64) -> String {
    learning_time::format_duration(minutes)
}

/// „gerade eben“, „vor 5 Min.“, „heute 14:02“, „gestern …“, Wochentag, „8. Dez.“ (Ortszeit des Browsers).
#[wasm_bindgen(js_name = relativeTime)]
pub fn relative_time(iso: &str, now_ms: f64) -> String {
    impala_model::relative_time::relative_time(iso, now_ms as i64, &browser_zone())
}

/// Überschrift der Chatliste: „Heute“, „Gestern“, „Letzte 7 Tage“, „November 2026“ (Ortszeit des Browsers).
#[wasm_bindgen(js_name = dayGroup)]
pub fn day_group(iso: &str, now_ms: f64) -> String {
    impala_model::relative_time::day_group(iso, now_ms as i64, &browser_zone())
}

/// Begrüßung nach Stunde der Ortszeit.
#[wasm_bindgen(js_name = greeting)]
pub fn greeting(hour: u32) -> String {
    impala_model::relative_time::greeting(hour).into()
}

/// Lernuhr (`impala_model::learning_clock`): misst, wo und wie lange gelernt wird.
#[wasm_bindgen]
pub struct LearningClock {
    clock: learning_clock::LearningClock,
    uid: js_sys::Function,
}

impl LearningClock {
    fn run(&mut self, f: impl FnOnce(&mut learning_clock::LearningClock, &dyn Fn() -> String) -> ClockStep) -> JsValue {
        let uid = &self.uid;
        let step = f(&mut self.clock, &|| uid.call0(&JsValue::NULL).ok().and_then(|v| v.as_string()).unwrap_or_default());
        to_js(&serde_json::to_value(step).unwrap_or(Value::Null))
    }
}

/// Jeder Aufruf liefert `{ save, animal, remind }`; `save` ist der Inhalt von `learningSessionUpsert` oder `null`.
#[wasm_bindgen]
impl LearningClock {
    #[wasm_bindgen(constructor)]
    pub fn new(uid: js_sys::Function) -> Self {
        LearningClock { clock: Default::default(), uid }
    }

    /// Gezeigte Stelle `{ category, sourceId, subject, subjectSource }` oder `null`.
    pub fn show(&mut self, now_ms: f64, context: &JsValue) -> JsValue {
        let context = from_js(context).ok().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        self.run(|c, uid| c.show(now_ms as i64, context, uid))
    }

    pub fn poke(&mut self, now_ms: f64) -> JsValue {
        self.run(|c, uid| c.poke(now_ms as i64, uid))
    }

    pub fn tick(&mut self, now_ms: f64, reminders: bool) -> JsValue {
        self.run(|c, _| c.tick(now_ms as i64, reminders))
    }

    pub fn hold(&mut self, now_ms: f64, rest: bool) -> JsValue {
        self.run(|c, _| c.hold(now_ms as i64, rest))
    }

    /// Laufende Sitzung für Summen bis jetzt, sonst `null`.
    pub fn live(&self, now_ms: f64) -> JsValue {
        self.clock.live(now_ms as i64).map_or(JsValue::NULL, |s| to_js(&serde_json::to_value(s).unwrap_or(Value::Null)))
    }
}

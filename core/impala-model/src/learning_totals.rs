//! Laufend gehaltene Tagessummen der Lernzeit. Statt bei jeder Anzeige alle Sitzungen (tausende
//! nach ein paar Monaten) zu vereinigen, rechnet [`DayTotals`] nur Tage neu, an denen sich seit dem
//! letzten Lesen etwas geändert hat. Was sich geändert hat, zeigt der Vergleich mit dem zuletzt
//! gesehenen Stand der Tabelle – so ist es egal, ob eine Sitzung lokal, per Sync oder durch ein
//! Neuladen dazukam.

use std::collections::{HashMap, HashSet};

use impala_srs::{LocalZone, Timestamp};

use crate::jsmap::JsMap;
use crate::learning_time::{LearningSessionData, StudyDay, merged_seconds, parse_ms, study_days};
use crate::types::LearningSession;

const DAY_MS: i64 = 86_400_000;

/// Zählt die Sitzung für die Auswertung (nicht gelöscht, mit Dauer)?
fn counts(s: &LearningSession) -> bool {
    !s.truthy("deleted") && s.duration_seconds.unwrap_or(0.0) > 0.0
}

fn day_of(started_at: &str, zone: &dyn LocalZone) -> Option<String> {
    parse_ms(started_at).map(|ms| Timestamp(ms).day_key(zone))
}

#[derive(Default)]
pub struct DayTotals {
    /// Stand der Tabelle beim letzten Lesen (geteilt, keine Kopie der Sitzungen).
    seen: JsMap<LearningSession>,
    day_by_id: HashMap<String, String>,
    ids_by_day: HashMap<String, HashSet<String>>,
    totals: HashMap<String, u64>,
    /// Zeitversatz beim letzten Lesen: Ein Gerät in einer anderen Zeitzone ordnet alle Tage neu zu.
    offset: Option<i64>,
}

impl DayTotals {
    /// Sekunden je Kalendertag (Ortszeit, nach Beginn der Sitzung). `live` ist die laufende Sitzung
    /// und ersetzt ihre gespeicherte Fassung.
    pub fn read(
        &mut self,
        sessions: &JsMap<LearningSession>,
        live: Option<&LearningSessionData>,
        now_ms: i64,
        zone: &dyn LocalZone,
    ) -> HashMap<String, u64> {
        self.refresh(sessions, now_ms, zone);
        let mut out = self.totals.clone();
        let Some(live) = live else { return out };
        let live_day = day_of(&live.started_at, zone);
        let stored_day = self.day_by_id.get(&live.id);
        for day in [stored_day, live_day.as_ref()].into_iter().flatten() {
            let mut list = self.sessions_of(day, Some(&live.id));
            if live_day.as_ref() == Some(day) {
                list.push(live.clone());
            }
            if list.is_empty() {
                out.remove(day);
            } else {
                out.insert(day.clone(), merged_seconds(&list));
            }
        }
        out
    }

    fn refresh(&mut self, sessions: &JsMap<LearningSession>, now_ms: i64, zone: &dyn LocalZone) {
        let offset = Some(zone.offset_minutes_at(now_ms));
        if self.offset != offset {
            *self = DayTotals { offset, ..DayTotals::default() };
        }
        let changed = sessions.changed_since(&self.seen);
        if changed.is_empty() {
            return;
        }
        let mut dirty: HashSet<String> = HashSet::new();
        for id in changed {
            if let Some(day) = self.day_by_id.remove(&id) {
                if let Some(ids) = self.ids_by_day.get_mut(&day) {
                    ids.remove(&id);
                }
                dirty.insert(day);
            }
            let day = sessions.get(&id).filter(|s| counts(s)).and_then(|s| day_of(s.started_at.as_deref()?, zone));
            if let Some(day) = day {
                self.ids_by_day.entry(day.clone()).or_default().insert(id.clone());
                self.day_by_id.insert(id, day.clone());
                dirty.insert(day);
            }
        }
        self.seen = sessions.clone();
        for day in dirty {
            let list = self.sessions_of(&day, None);
            if list.is_empty() {
                self.ids_by_day.remove(&day);
                self.totals.remove(&day);
            } else {
                self.totals.insert(day, merged_seconds(&list));
            }
        }
    }

    fn sessions_of(&self, day: &str, without: Option<&str>) -> Vec<LearningSessionData> {
        let ids = self.ids_by_day.get(day).into_iter().flatten().filter(|id| without != Some(id.as_str()));
        ids.filter_map(|id| self.seen.get(id)).map(LearningSessionData::from).collect()
    }
}

/// [`study_days`] direkt aus den gespeicherten Sitzungen; ältere als der Zeitraum fallen vorab weg.
/// `subject_of` ergänzt das Fach, wo die Sitzung keines hat.
pub fn recent_study_days(
    sessions: &JsMap<LearningSession>,
    live: Option<&LearningSessionData>,
    now_ms: i64,
    count: u32,
    zone: &dyn LocalZone,
    mut subject_of: impl FnMut(&LearningSessionData) -> Option<String>,
) -> Vec<StudyDay> {
    let since = Timestamp(now_ms - (i64::from(count) + 1) * DAY_MS).to_iso();
    let recent: Vec<LearningSessionData> = sessions
        .values()
        .filter(|s| counts(s))
        .filter(|s| {
            let end = s.ended_at.as_deref().filter(|e| !e.is_empty()).or(s.started_at.as_deref());
            end.unwrap_or_default() >= since.as_str()
        })
        .map(LearningSessionData::from)
        .map(|mut s| {
            if s.subject.as_deref().is_none_or(str::is_empty) {
                s.subject = subject_of(&s);
            }
            s
        })
        .collect();
    study_days(&recent, live, now_ms, count, zone)
}

/// Sekunden je Bereich (`cards`, `notebook`, `notes`, `ai`, `other`) aller Sitzungen, die in
/// `from_ms..to_ms` beginnen.
pub fn category_seconds(sessions: &JsMap<LearningSession>, from_ms: i64, to_ms: i64) -> HashMap<String, u64> {
    let mut out = HashMap::new();
    for s in sessions.values().filter(|s| counts(s)) {
        if !s.started_at.as_deref().and_then(parse_ms).is_some_and(|ms| (from_ms..to_ms).contains(&ms)) {
            continue;
        }
        let category = s.get("category");
        let category = category.as_ref().and_then(serde_json::Value::as_str).filter(|c| !c.is_empty());
        *out.entry(category.unwrap_or("other").to_owned()).or_default() += s.duration_seconds.unwrap_or(0.0) as u64;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::learning_time::totals_by_day;
    use serde_json::json;

    fn session(day: u32, from: &str, to: &str, secs: u32) -> LearningSession {
        let at = |t: &str| format!("2026-11-{day:02}T{t}:00.000Z");
        serde_json::from_value(json!({
            "startedAt": at(from), "endedAt": at(to), "durationSeconds": secs, "deleted": false,
            "segments": [{ "startedAt": at(from), "endedAt": at(to) }],
        }))
        .unwrap()
    }

    fn put(map: &mut JsMap<LearningSession>, id: &str, mut s: LearningSession) {
        s.id = Some(id.into());
        map.insert(id.into(), s);
    }

    /// Vergleich mit der vollen Rechnung nach jedem Schritt.
    fn check(t: &mut DayTotals, map: &JsMap<LearningSession>, live: Option<&LearningSessionData>, offset: i64) {
        let all: Vec<LearningSessionData> = map.values().filter(|s| counts(s)).map(Into::into).collect();
        assert_eq!(t.read(map, live, 0, &offset), totals_by_day(&all, live, &offset));
    }

    #[test]
    fn gleich_wie_volle_rechnung() {
        let mut map = JsMap::new();
        let mut t = DayTotals::default();
        check(&mut t, &map, None, 0);
        put(&mut map, "a", session(7, "10:00", "10:10", 600));
        put(&mut map, "b", session(7, "10:05", "10:20", 900)); // überlappt a
        put(&mut map, "c", session(8, "23:30", "23:40", 600));
        check(&mut t, &map, None, 0);
        // Geändert, auf anderen Tag verschoben, gelöscht, entfernt
        put(&mut map, "a", session(7, "10:00", "10:30", 1800));
        check(&mut t, &map, None, 0);
        put(&mut map, "b", session(9, "10:00", "10:20", 1200));
        check(&mut t, &map, None, 0);
        map.get_mut("a").unwrap().set("deleted", json!(true));
        check(&mut t, &map, None, 0);
        map.remove("b");
        check(&mut t, &map, None, 0);
        // Laufende Sitzung: neu, als Ersatz der gespeicherten, an einem anderen Tag; danach wieder ohne
        let mut live = LearningSessionData::from(&session(8, "23:30", "23:50", 1200));
        for id in ["neu", "c"] {
            live.id = id.into();
            check(&mut t, &map, Some(&live), 0);
        }
        live = LearningSessionData { id: "c".into(), ..LearningSessionData::from(&session(12, "08:00", "08:05", 300)) };
        check(&mut t, &map, Some(&live), 0);
        check(&mut t, &map, None, 0);
        // Andere Zeitzone: 23:30 UTC liegt jetzt am Folgetag
        check(&mut t, &map, None, 60);
        // Ganz neuer Zustand (Neuladen)
        let mut other = JsMap::new();
        put(&mut other, "c", session(3, "10:00", "10:10", 600));
        check(&mut t, &other, None, 60);
    }
}

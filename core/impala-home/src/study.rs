//! Lernzeit-Karte: Tagesuhr (24 Strahlen = Stunden, Farben = Fächer) und Landschaft der letzten
//! acht Wochen als Tagesauswahl. Hier entstehen Zahlen, Sätze und Maße; die Oberflächen zeichnen nur.

use impala_fach::subject_color;
use impala_model::State;
use impala_model::learning_time::{LearningSessionData, StudyDay, format_duration};
use impala_model::learning_totals::recent_study_days;
use impala_model::relative_time::{short_date, weekday_name, weekday_of};
use impala_sort::SortExt;
use impala_srs::{LocalZone, days_from_civil};
use serde::{Deserialize, Serialize};

use crate::subjects::session_subject;

/// Lernzeit ohne (erkanntes) Fach.
pub const NO_SUBJECT: &str = "Ohne Fach";
/// Kürzester sichtbarer Abschnitt eines Strahls, als Anteil seiner Länge.
const MIN_PART: f64 = 0.02;

/// Lernphasen der letzten `count` Tage (letzter = heute); Sitzungen ohne Fach bekommen das ihrer
/// Seite oder ihres Stapels.
pub fn study_days(
    state: &State,
    live: Option<&LearningSessionData>,
    now_ms: i64,
    count: u32,
    zone: &dyn LocalZone,
) -> Vec<StudyDay> {
    // Viele Sitzungen gehören zu wenigen Seiten: jede nur einmal erkennen.
    let mut known: Vec<(String, String, Option<&'static str>)> = Vec::new();
    recent_study_days(&state.learning_sessions, live, now_ms, count, zone, |s| {
        let source = s.source_id.clone()?;
        if let Some((.., subject)) = known.iter().find(|(c, id, _)| *c == s.category && *id == source) {
            return subject.map(str::to_owned);
        }
        let subject = session_subject(state, s);
        known.push((s.category.clone(), source, subject));
        subject.map(str::to_owned)
    })
}

/// Ein Abschnitt eines Strahls: von/bis als Anteil (0 innen, 1 außen).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RayPart {
    /// Stelle in [`Summary::subjects`].
    pub subject: u32,
    pub from: f64,
    pub to: f64,
}

/// Eine Stunde der Tagesuhr.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Hour {
    pub minutes: f64,
    pub parts: Vec<RayPart>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubjectTime {
    pub name: String,
    /// `--fach-0` … `--fach-8`
    pub color: u8,
    pub minutes: f64,
}

/// „**3** von 28 Tagen gelernt“: Wert (fett) und Text dahinter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    pub value: String,
    pub text: String,
}

/// Auswertung eines Zeitraums.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    /// Lernzeit in Minuten.
    pub total: f64,
    /// 24 Stunden ab Mitternacht.
    pub hours: Vec<Hour>,
    /// Fächer, längste Zeit zuerst.
    pub subjects: Vec<SubjectTime>,
    pub headline: String,
    pub facts: Vec<Fact>,
    /// Satz über der Landschaft, solange nichts berührt wird.
    pub hint: String,
}

/// Ein Tag der Landschaft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LandDay {
    pub minutes: f64,
    /// „Heute“ oder „Montag, 3. Nov.“
    pub name: String,
    /// Höhe des Hügels in Prozent, leicht geglättet.
    pub height: f64,
    /// Beschriftung der Achse („3. Nov.“ an Montagen, „Heute“), sonst leer.
    pub tick: String,
}

fn day_number(day: &str) -> i64 {
    let mut parts = day.split('-').map(|p| p.parse::<i64>().unwrap_or(1));
    let mut next = || parts.next().unwrap_or(1);
    days_from_civil(next(), next().clamp(1, 12), next().clamp(1, 31))
}

fn day_name(days: &[StudyDay], i: usize) -> String {
    if i + 1 == days.len() {
        return "Heute".into();
    }
    let n = day_number(&days[i].day);
    format!("{}, {}", weekday_name(n), short_date(n))
}

fn clock(min: f64) -> String {
    let m = min.floor() as i64;
    format!("{}:{:02}", m / 60, m % 60)
}

fn fact(value: impl Into<String>, text: impl Into<String>) -> Fact {
    Fact { value: value.into(), text: text.into() }
}

/// Stunden, Fächer und Sätze der Tage `from..=to` (Stellen in `days`); `streak`: Lerntage in Folge.
pub fn summary(days: &[StudyDay], from: u32, to: u32, streak: u32) -> Summary {
    let last = days.len().saturating_sub(1);
    let to = (to as usize).min(last);
    let from = (from as usize).min(to);
    let range = days.get(from..=to).unwrap_or_default();
    let single = from == to;

    let mut subjects: Vec<SubjectTime> = Vec::new();
    // Je Stunde die Minuten je Fach, zunächst in der Reihenfolge des Auftretens
    let mut hours: Vec<Vec<f64>> = vec![Vec::new(); 24];
    let mut longest: Option<(f64, usize)> = None;
    for (i, day) in range.iter().enumerate() {
        for p in &day.phases {
            let color = p.subject.as_deref().map_or(0, subject_color);
            let name = p.subject.as_deref().filter(|_| color > 0).unwrap_or(NO_SUBJECT);
            let at = subjects.iter().position(|s| s.name == name).unwrap_or_else(|| {
                subjects.push(SubjectTime { name: name.to_owned(), color, minutes: 0.0 });
                subjects.len() - 1
            });
            subjects[at].minutes += p.minutes;
            if longest.is_none_or(|(min, _)| p.minutes > min) {
                longest = Some((p.minutes, from + i));
            }
            // Lücken innerhalb der Phase verteilen sich gleichmäßig auf ihre Stunden
            let share = p.minutes / (p.end - p.start).max(f64::EPSILON);
            for (h, slot) in hours.iter_mut().enumerate() {
                let (start, end) = (h as f64 * 60.0, h as f64 * 60.0 + 60.0);
                let min = (p.end.min(end) - p.start.max(start)) * share;
                if min > 0.0 {
                    slot.resize(slot.len().max(at + 1), 0.0);
                    slot[at] += min;
                }
            }
        }
    }
    let total: f64 = subjects.iter().map(|s| s.minutes).sum();

    // Fächer nach Zeit ordnen; unter einer Minute zählen sie nur in der Summe
    let mut order: Vec<usize> = (0..subjects.len()).filter(|&i| subjects[i].minutes >= 1.0).collect();
    order.sort_small_by(|&a, &b| subjects[b].minutes.total_cmp(&subjects[a].minutes));
    let hour_total: Vec<f64> = hours.iter().map(|h| h.iter().sum()).collect();
    // Ein einzelner Tag misst sich an der vollen Stunde, ein Zeitraum an seiner stärksten Stunde.
    let full = if single { 60.0 } else { hour_total.iter().copied().fold(30.0, f64::max) };
    let hours = hours
        .iter()
        .zip(&hour_total)
        .map(|(by, &minutes)| {
            let mut parts = Vec::new();
            let mut r = 0.0;
            for (at, &i) in order.iter().enumerate().filter(|_| minutes >= 0.5) {
                let min = by.get(i).copied().unwrap_or(0.0);
                if min > 0.0 && r < 1.0 {
                    let next = (r + (min / full).max(MIN_PART)).min(1.0);
                    parts.push(RayPart { subject: at as u32, from: r, to: next });
                    r = next;
                }
            }
            Hour { minutes, parts }
        })
        .collect();

    Summary {
        total,
        hours,
        headline: headline(days, from, single, total, &hour_total),
        facts: facts(days, from, to, total, longest, streak),
        hint: if single && !days.is_empty() {
            format!("{} ist ausgewählt.", day_name(days, from))
        } else {
            "Tippe auf einen Tag, dann zeigt die Uhr nur diesen Tag.".into()
        },
        subjects: order.iter().map(|&i| subjects[i].clone()).collect(),
    }
}

fn headline(days: &[StudyDay], from: usize, single: bool, total: f64, hours: &[f64]) -> String {
    if total < 1.0 {
        return match days.get(from) {
            Some(_) if single => format!("{}: nichts gelernt.", day_name(days, from)),
            _ => "In dieser Zeit hast du nicht gelernt.".into(),
        };
    }
    if single && let (Some(first), Some(last)) = (days[from].phases.first(), days[from].phases.last()) {
        let name = day_name(days, from);
        return format!("{name}: gelernt zwischen {} und {} Uhr.", clock(first.start), clock(last.end));
    }
    // Die drei Stunden mit der meisten Lernzeit, bei Gleichstand die frühesten
    let mut best = (0, f64::MIN);
    for (h, w) in hours.windows(3).enumerate() {
        let min: f64 = w.iter().sum();
        if min > best.1 {
            best = (h, min);
        }
    }
    format!("Am meisten lernst du zwischen {} und {} Uhr.", best.0, best.0 + 3)
}

fn facts(
    days: &[StudyDay],
    from: usize,
    to: usize,
    total: f64,
    longest: Option<(f64, usize)>,
    streak: u32,
) -> Vec<Fact> {
    let mut out = Vec::new();
    let Some((longest, at)) = longest.filter(|_| total >= 1.0) else { return out };
    let single = from == to;
    if !single {
        let active = days[from..=to].iter().filter(|d| d.minutes >= 1.0).count();
        out.push(fact(active.to_string(), format!("von {} Tagen gelernt", to - from + 1)));
        out.push(fact(format_duration(total / active.max(1) as f64), "pro Lerntag"));
    }
    let when = if single { String::new() } else { format!(" ({})", short_date(day_number(&days[at].day))) };
    out.push(fact(format_duration(longest), format!("am Stück war am längsten{when}")));
    if streak > 1 {
        out.push(fact(streak.to_string(), "Tage am Stück"));
    }
    out
}

/// Die Tage als Hügelkette. Aus einzelnen Tagen werden durch leichtes Glätten Hügel; die genaue Zeit
/// steht im Text.
pub fn landscape(days: &[StudyDay]) -> Vec<LandDay> {
    let max = days.iter().map(|d| d.minutes).fold(60.0, f64::max);
    let last = days.len().saturating_sub(1);
    days.iter()
        .enumerate()
        .map(|(i, day)| {
            let around = days[i.saturating_sub(1)].minutes + 2.0 * day.minutes + days[(i + 1).min(last)].minutes;
            let n = day_number(&day.day);
            let tick = match i {
                _ if i == last => "Heute".into(),
                // Kurz vor heute stießen die Beschriftungen zusammen
                _ if weekday_of(n) == 0 && i + 3 < days.len() => short_date(n),
                _ => String::new(),
            };
            LandDay {
                minutes: day.minutes,
                name: day_name(days, i),
                height: 12.0 + (around / 4.0 / max).powf(0.7) * 50.0,
                tick,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use impala_model::Model;
    use impala_model::learning_time::StudyPhase;
    use serde_json::json;

    fn day(day: &str, phases: &[(f64, f64, f64, &str)]) -> StudyDay {
        StudyDay {
            day: day.into(),
            minutes: phases.iter().map(|p| p.2).sum(),
            phases: phases
                .iter()
                .map(|&(start, end, minutes, s)| StudyPhase {
                    start,
                    end,
                    minutes,
                    subject: Some(s.to_owned()).filter(|s| !s.is_empty()),
                })
                .collect(),
        }
    }

    fn week() -> Vec<StudyDay> {
        vec![
            day("2026-11-02", &[(600.0, 720.0, 90.0, "Mathematik")]), // Montag
            day("2026-11-03", &[]),
            day("2026-11-04", &[(630.0, 660.0, 30.0, "Physik"), (700.0, 700.4, 0.4, "Kunst")]),
            day("2026-11-05", &[]),
            day("2026-11-06", &[(1439.0, 1440.0, 1.0, "Sonstiges")]),
            day("2026-11-07", &[(545.0, 575.0, 30.0, "Physik")]),
        ]
    }

    #[test]
    fn zeitraum() {
        let s = summary(&week(), 0, 5, 4);
        let subjects: Vec<_> = s.subjects.iter().map(|x| (x.name.as_str(), x.color, x.minutes)).collect();
        assert_eq!(subjects, [("Mathematik", 1, 90.0), ("Physik", 2, 60.0), (NO_SUBJECT, 0, 1.0)]);
        assert_eq!(s.headline, "Am meisten lernst du zwischen 9 und 12 Uhr.");
        // 10 Uhr: 45 Min Mathematik (90 Min auf zwei Stunden) und 30 Min Physik – die stärkste Stunde
        assert_eq!(s.hours[10].minutes, 75.0);
        assert_eq!(s.hours[10].parts[0], RayPart { subject: 0, from: 0.0, to: 0.6 });
        assert_eq!((s.hours[10].parts[1].subject, s.hours[10].parts[1].to), (1, 1.0));
        assert!((s.hours[23].parts[0].to - MIN_PART).abs() < 1e-9);
        assert!(s.hours[3].parts.is_empty());
        let facts: Vec<String> = s.facts.iter().map(|f| format!("{} {}", f.value, f.text)).collect();
        assert_eq!(
            facts,
            [
                "4 von 6 Tagen gelernt",
                "38 Min pro Lerntag",
                "1 h 30 am Stück war am längsten (2. Nov.)",
                "4 Tage am Stück"
            ]
        );
        assert!(s.hint.starts_with("Tippe auf einen Tag"));
    }

    #[test]
    fn einzelner_tag() {
        let s = summary(&week(), 5, 5, 1);
        assert_eq!(s.headline, "Heute: gelernt zwischen 9:05 und 9:35 Uhr.");
        assert_eq!(s.hours[9].parts, [RayPart { subject: 0, from: 0.0, to: 0.5 }]);
        assert_eq!(s.facts, [fact("30 Min", "am Stück war am längsten")]);
        assert_eq!(s.hint, "Heute ist ausgewählt.");
        let empty = summary(&week(), 1, 1, 0);
        assert_eq!(empty.headline, "Dienstag, 3. Nov.: nichts gelernt.");
        assert!(empty.facts.is_empty());
        assert_eq!(summary(&[], 0, 3, 0).headline, "In dieser Zeit hast du nicht gelernt.");
        assert_eq!(summary(&week()[3..4], 7, 9, 0).headline, "Heute: nichts gelernt.");
    }

    #[test]
    fn huegel() {
        let land = landscape(&week());
        let ticks: Vec<&str> = land.iter().map(|d| d.tick.as_str()).collect();
        assert_eq!(ticks, ["2. Nov.", "", "", "", "", "Heute"]);
        assert_eq!(land[4].name, "Freitag, 6. Nov.");
        assert_eq!(land[0].height.round(), 53.0); // (90 + 2·90 + 0) / 4 von 90 Minuten
        assert!(land.iter().all(|d| (12.0..=62.0).contains(&d.height)));
        assert!(landscape(&[]).is_empty());
    }

    /// Die nativen Apps speichern Sitzungen ohne Fach: Es kommt von der Seite oder dem Stapel.
    #[test]
    fn fach_aus_seite_und_stapel() {
        let mut state = Model::new().state().clone();
        let page = json!({ "id": "p", "title": "Mathematik 1", "updated": "2026-11-07T08:00:00Z" });
        state.pages.insert("p".into(), serde_json::from_value(page).unwrap());
        let mut add = |id: &str, category: &str, source: &str, hour: u32| {
            let at = format!("2026-11-07T{hour:02}:00:00Z");
            let s = json!({
                "id": id, "startedAt": at, "endedAt": at, "durationSeconds": 600,
                "category": category, "sourceId": source
            });
            state.learning_sessions.insert(id.into(), serde_json::from_value(s).unwrap());
        };
        add("a", "notes", "p", 8);
        add("b", "cards", "Physik::Optik", 9);
        add("c", "ai", "chat", 10);
        add("d", "notebook", "geloescht", 11);
        let now = 1_794_052_800_000; // 2026-11-07 12:00 UTC
        let days = study_days(&state, None, now, 1, &0i64);
        let subjects: Vec<_> = days[0].phases.iter().map(|p| p.subject.as_deref()).collect();
        assert_eq!(subjects, [Some("Mathematik"), Some("Physik"), None, None]);
    }
}

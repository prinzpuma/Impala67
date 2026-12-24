//! Startseite der nativen Apps (`impala-home`): Blätter-Mappe, Wendekarte und Lernzeit-Karte.

use std::sync::Arc;

use impala_home::{recall, study, subjects};
use impala_model::conflict::CONFLICT_PREFIX;
use impala_model::learning_time::{StudyDay, StudyPhase};

use crate::ImpalaCore;
use crate::views::{PageKind, PageSummary, summary};
use crate::zone::{DeviceZone, local_zone};

/// Ein Blatt der Mappe: zuletzt bearbeitete Seite mit allem, was darauf steht.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HomeSheet {
    /// `updated` zählt bei Heften auch die Striche.
    pub page: PageSummary,
    /// Erkanntes Fach; leer ohne.
    pub subject: String,
    /// Fachfarbe 0–8 (0 = ohne Fach).
    pub color: u8,
    /// Erste Textzeilen einer Notiz; leer bei Heft, PDF und leerer Seite.
    pub excerpt: Vec<String>,
    /// Seiten des Hefts, sonst 0.
    pub heft_pages: u32,
}

/// „Weißt du's noch?“: Karte des Tages, auf allen Geräten dieselbe.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HomeRecall {
    pub card_id: String,
    pub question: String,
    pub answer: String,
}

/// Zusammenhängende Lernphase; `start`/`end` in Minuten seit Mitternacht (Ortszeit).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StudyPhaseInfo {
    pub start: f64,
    pub end: f64,
    pub minutes: f64,
    pub subject: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StudyDayInfo {
    /// `JJJJ-MM-TT`
    pub day: String,
    pub minutes: f64,
    pub phases: Vec<StudyPhaseInfo>,
}

/// Abschnitt eines Strahls der Tagesuhr, von/bis als Anteil (0 innen, 1 außen).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StudyRayPart {
    /// Stelle in `StudySummary.subjects`.
    pub subject: u32,
    pub inner: f64,
    pub outer: f64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StudyHour {
    pub minutes: f64,
    pub parts: Vec<StudyRayPart>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StudySubject {
    pub name: String,
    /// Fachfarbe 0–8 (0 = ohne Fach).
    pub color: u8,
    pub minutes: f64,
}

/// „**3** von 28 Tagen gelernt“: Wert (fett) und Text dahinter.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct StudyFact {
    pub value: String,
    pub text: String,
}

/// Auswertung eines Zeitraums der Lernzeit-Karte.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StudySummary {
    /// Lernzeit in Minuten.
    pub total: f64,
    /// 24 Stunden ab Mitternacht.
    pub hours: Vec<StudyHour>,
    /// Längste Zeit zuerst.
    pub subjects: Vec<StudySubject>,
    pub headline: String,
    pub facts: Vec<StudyFact>,
    /// Satz über der Landschaft, solange nichts berührt wird.
    pub hint: String,
}

/// Ein Tag der 8-Wochen-Landschaft.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StudyLandDay {
    pub minutes: f64,
    /// „Heute“ oder „Montag, 3. Nov.“
    pub name: String,
    /// Höhe des Hügels in Prozent.
    pub height: f64,
    /// Beschriftung der Achse, meist leer.
    pub tick: String,
}

fn to_days(days: Vec<StudyDayInfo>) -> Vec<StudyDay> {
    let phase = |p: StudyPhaseInfo| StudyPhase { start: p.start, end: p.end, minutes: p.minutes, subject: p.subject };
    days.into_iter()
        .map(|d| StudyDay { day: d.day, minutes: d.minutes, phases: d.phases.into_iter().map(phase).collect() })
        .collect()
}

/// Auswertung der Tage `from..=to` (Stellen in `days`); `streak`: Lerntage in Folge.
#[uniffi::export]
pub fn study_summary(days: Vec<StudyDayInfo>, from: u32, to: u32, streak: u32) -> StudySummary {
    let s = study::summary(&to_days(days), from, to, streak);
    let part = |p: study::RayPart| StudyRayPart { subject: p.subject, inner: p.from, outer: p.to };
    StudySummary {
        total: s.total,
        hours: s
            .hours
            .into_iter()
            .map(|h| StudyHour { minutes: h.minutes, parts: h.parts.into_iter().map(part).collect() })
            .collect(),
        subjects: s
            .subjects
            .into_iter()
            .map(|x| StudySubject { name: x.name, color: x.color, minutes: x.minutes })
            .collect(),
        headline: s.headline,
        facts: s.facts.into_iter().map(|f| StudyFact { value: f.value, text: f.text }).collect(),
        hint: s.hint,
    }
}

/// Hügel und Beschriftungen der Landschaft, je Tag einer.
#[uniffi::export]
pub fn study_landscape(days: Vec<StudyDayInfo>) -> Vec<StudyLandDay> {
    study::landscape(&to_days(days))
        .into_iter()
        .map(|d| StudyLandDay { minutes: d.minutes, name: d.name, height: d.height, tick: d.tick })
        .collect()
}

#[uniffi::export]
impl ImpalaCore {
    /// Zuletzt bearbeitete Seiten als Blätter, neueste zuerst.
    pub fn home_sheets(&self, limit: u32) -> Vec<HomeSheet> {
        let inner = self.read();
        let state = inner.model.state();
        inner
            .model
            .recent_pages(limit as usize, |_| true)
            .into_iter()
            .map(|p| {
                let mut page = summary(p);
                page.updated = inner.model.page_updated(p).to_owned();
                let subject = subjects::known_page_subject(state, p.id()).unwrap_or_default();
                let text = page.kind == PageKind::Note && page.pdf_id.is_none();
                HomeSheet {
                    subject: subject.to_owned(),
                    color: impala_fach::subject_color(subject),
                    excerpt: if text { impala_markdown::excerpt(p.title(), p.content()) } else { Vec::new() },
                    heft_pages: state.hefte.get(p.id()).map_or(0, |h| h.pages.len() as u32),
                    page,
                }
            })
            .collect()
    }

    /// Angeheftete Seiten ohne Konfliktkopien, in fester Reihenfolge (nicht nach letzter Änderung, sonst
    /// springen sie).
    pub fn favorite_pages(&self) -> Vec<PageSummary> {
        let inner = self.read();
        let mut pages = inner.model.state().favorite_pages();
        pages.retain(|p| !p.title().starts_with(CONFLICT_PREFIX));
        crate::views::summaries(pages)
    }

    /// Gibt es überhaupt Karteikarten? (Ohne sie bietet die Startseite „Karten anlegen“ an.)
    pub fn has_cards(&self) -> bool {
        !self.read().model.state().active_cards().is_empty()
    }

    /// Karte des Tages; `None`, solange weniger als fünf Karten gelernt sind.
    pub fn home_recall(&self, now_ms: i64, zone: Arc<dyn DeviceZone>) -> Option<HomeRecall> {
        recall::recall(self.read().model.state(), now_ms, &local_zone(zone)).map(|r| HomeRecall {
            card_id: r.id,
            question: r.question,
            answer: r.answer,
        })
    }

    /// Minuten für `open` Karten, geschätzt aus der eigenen Denkzeit.
    pub fn cards_minutes(&self, open: u32) -> u32 {
        impala_home::cards_minutes(open, self.read().model.state().think_median())
    }

    /// Lernphasen der letzten `count` Tage (letzter = heute). Sitzungen ohne Fach bekommen das ihrer
    /// Seite oder ihres Stapels.
    pub fn study_days(&self, now_ms: i64, count: u32, zone: Arc<dyn DeviceZone>) -> Vec<StudyDayInfo> {
        study::study_days(self.read().model.state(), None, now_ms, count, &local_zone(zone))
            .into_iter()
            .map(|d| StudyDayInfo {
                day: d.day,
                minutes: d.minutes,
                phases: d
                    .phases
                    .into_iter()
                    .map(|p| StudyPhaseInfo { start: p.start, end: p.end, minutes: p.minutes, subject: p.subject })
                    .collect(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::study_records::{LearningSessionInput, TimeSegment};
    use crate::{ImpalaCore, home, zone};

    #[test]
    fn startseite() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let text = "# Analysis\nErste Zeile\n\nZweite **Zeile**";
        let note = core.create_page("Analysis".into(), text.into(), None, None).unwrap();
        let sheets = core.home_sheets(7);
        assert_eq!(sheets.len(), 1);
        assert_eq!((sheets[0].subject.as_str(), sheets[0].color, sheets[0].heft_pages), ("Mathematik", 1, 0));
        assert_eq!(sheets[0].excerpt, ["Erste Zeile", "Zweite Zeile"]);
        assert_eq!(core.home_recall(0, zone::utc()), None);
        assert_eq!(core.cards_minutes(9), 3);
        assert!(!core.has_cards());

        let (from, to) = ("2026-12-08T09:00:00.000Z".to_owned(), "2026-12-08T09:30:00.000Z".to_owned());
        core.save_learning_session(LearningSessionInput {
            id: None,
            started_at: from.clone(),
            ended_at: to.clone(),
            duration_seconds: 1800,
            segments: vec![TimeSegment { started_at: from, ended_at: to }],
            category: "notes".into(),
            subject: None,
            subject_source: None,
            source_id: Some(note),
        })
        .unwrap();
        let days = core.study_days(1_796_738_400_000, 56, zone::utc());
        let s = home::study_summary(days.clone(), 55, 55, 0);
        assert_eq!((s.total, s.subjects[0].name.as_str()), (30.0, "Mathematik"));
        assert_eq!(s.hours[9].parts[0].outer, 0.5);
        assert_eq!(home::study_landscape(days)[55].name, "Heute");
    }
}

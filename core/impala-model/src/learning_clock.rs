//! Lernuhr: misst, wie lange an einer Stelle gelernt wird – gemeinsam für PWA, Android und iPad.
//!
//! Die Oberfläche meldet, was sie zeigt ([`LearningClock::show`]), jede Eingabe ([`LearningClock::poke`]) und
//! einen Takt ([`LearningClock::tick`]); zurück kommt, was zu speichern und anzuzeigen ist. Zeiten sind
//! UTC-Millisekunden der App. Leerlauf zählt nie als Lernzeit: Ein Abschnitt endet dann rückwirkend mit der
//! letzten Eingabe, auch wenn der Takt im Ruhezustand stillstand.

use impala_srs::Timestamp;
use serde::{Deserialize, Serialize};

use crate::learning_time::{LearningSessionData, TimeSegment};

/// Nach längerer Pause beginnt eine neue Sitzung.
const SESSION_GAP_MS: i64 = 15 * 60_000;
const IDLE_MS: i64 = 60_000;
/// Notizen liest man oft länger ohne Eingabe.
const NOTES_IDLE_MS: i64 = 3 * 60_000;
/// Lernzeit am Stück bis zur Pausen-Erinnerung.
const REMIND_AFTER_MS: i64 = 40 * 60_000;
/// So lang ist die empfohlene Pause: Danach zählt „am Stück“ von vorn.
const REST_MS: i64 = 5 * 60_000;

/// Wo gerade gelernt wird: Kategorie (`notes`, `notebook`, `cards`, `ai`) und Quelle (Seite, Stapel, Chat).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LearnContext {
    pub category: String,
    pub source_id: Option<String>,
    pub subject: Option<String>,
    pub subject_source: Option<String>,
}

/// Inhalt von `learningSessionUpsert`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRecord {
    pub id: String,
    pub started_at: String,
    pub ended_at: String,
    pub duration_seconds: u64,
    pub segments: Vec<TimeSegment>,
    #[serde(flatten)]
    pub context: LearnContext,
    pub updated: String,
}

/// Was die App nach einem Aufruf tun soll.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ClockStep {
    /// Diese Sitzung speichern (gleiche `id` ersetzt den früheren Stand).
    pub save: Option<SessionRecord>,
    /// Leerlauf-Tier zeigen (nie in Notizen).
    pub animal: bool,
    /// Jetzt an eine Pause erinnern, einmal je Lernblock.
    pub remind: bool,
}

#[derive(Debug, Clone)]
struct Session {
    id: String,
    started: i64,
    segments: Vec<(i64, i64)>,
    /// Beginn des laufenden Abschnitts; `None` = pausiert seit `paused`.
    open: Option<i64>,
    paused: i64,
    context: LearnContext,
}

#[derive(Debug, Clone, Default)]
pub struct LearningClock {
    context: Option<LearnContext>,
    session: Option<Session>,
    last_input: i64,
    /// Pausiert bis zur nächsten Eingabe.
    idle: bool,
    animal: bool,
    /// Lernzeit am Stück ohne den laufenden Abschnitt.
    stretch: i64,
    last_pause: Option<i64>,
    reminded: bool,
}

fn iso(ms: i64) -> String {
    Timestamp::from_millis(ms).to_iso()
}

impl Session {
    fn record(&self, segments: &[(i64, i64)], now: i64) -> Option<SessionRecord> {
        let ms: i64 = segments.iter().map(|(a, b)| b - a).sum();
        let duration_seconds = (ms as f64 / 1000.0).round() as u64;
        let ended = segments.last()?.1;
        (duration_seconds > 0).then(|| SessionRecord {
            id: self.id.clone(),
            started_at: iso(self.started),
            ended_at: iso(ended),
            duration_seconds,
            segments: segments.iter().map(|&(a, b)| TimeSegment { started_at: iso(a), ended_at: iso(b) }).collect(),
            context: self.context.clone(),
            updated: iso(now),
        })
    }
}

impl LearningClock {
    /// Diese Stelle ist jetzt vorn; `None`: nichts zu messen (andere Ansicht, Hintergrund, Lernanalyse aus).
    /// Darf bei jedem Zeichnen erneut gemeldet werden. Der Wechsel an eine andere Stelle zählt als Eingabe.
    pub fn show(&mut self, now: i64, context: Option<LearnContext>, uid: impl FnOnce() -> String) -> ClockStep {
        let place = |c: &LearnContext| (c.category.clone(), c.source_id.clone());
        let mut save = None;
        if self.context.as_ref().map(place) != context.as_ref().map(place) {
            save = self.close(now);
            self.last_input = now;
            (self.idle, self.animal) = (false, false);
        }
        self.context = context;
        if !self.idle {
            save = save.or(self.open(now, uid));
        }
        self.step(save)
    }

    /// Eingabe: hält wach und setzt nach einer Leerlauf-Pause sofort fort.
    pub fn poke(&mut self, now: i64, uid: impl FnOnce() -> String) -> ClockStep {
        let mut save = None;
        if self.is_stale(now) {
            save = self.close(now);
            self.idle = true;
        }
        self.last_input = now;
        if self.idle {
            (self.idle, self.animal) = (false, false);
            save = save.or(self.open(now, uid));
        }
        self.step(save)
    }

    /// Alle paar Sekunden: erkennt Leerlauf und (mit `reminders`) die fällige Pause.
    pub fn tick(&mut self, now: i64, reminders: bool) -> ClockStep {
        if self.is_stale(now) {
            let save = self.close(now);
            self.idle = true;
            self.animal = self.context.as_ref().is_some_and(|c| c.category != "notes");
            return self.step(save);
        }
        let running = self.session.as_ref().and_then(|s| s.open).map(|start| now - start);
        let remind = reminders && !self.reminded && running.is_some_and(|ms| self.stretch + ms >= REMIND_AFTER_MS);
        self.reminded |= remind;
        ClockStep { remind, ..self.step(None) }
    }

    /// Pausieren bis zur nächsten Eingabe, ohne Tier. `rest`: empfohlene Pause, der Lernblock beginnt von vorn.
    pub fn hold(&mut self, now: i64, rest: bool) -> ClockStep {
        let save = self.close(now);
        (self.idle, self.animal) = (true, false);
        if rest {
            (self.stretch, self.reminded) = (0, false);
        }
        self.step(save)
    }

    /// Sitzung samt laufendem Abschnitt, für Summen bis zu diesem Augenblick.
    pub fn live(&self, now: i64) -> Option<LearningSessionData> {
        let s = self.session.as_ref()?;
        let mut segments = s.segments.clone();
        segments.extend(s.open.map(|start| (start, now.max(start))));
        let r = s.record(&segments, now)?;
        let LearnContext { category, source_id, subject, subject_source } = r.context;
        Some(LearningSessionData {
            id: r.id,
            started_at: r.started_at,
            ended_at: Some(r.ended_at),
            duration_seconds: r.duration_seconds,
            segments: r.segments,
            category,
            subject,
            subject_source,
            source_id,
        })
    }

    fn step(&self, save: Option<SessionRecord>) -> ClockStep {
        ClockStep { save, animal: self.animal, remind: false }
    }

    /// Läuft ein Abschnitt, dessen Leerlauf-Frist um ist?
    fn is_stale(&self, now: i64) -> bool {
        self.session.as_ref().is_some_and(|s| {
            let limit = if s.context.category == "notes" { NOTES_IDLE_MS } else { IDLE_MS };
            s.open.is_some() && now - self.last_input >= limit
        })
    }

    /// Abschnitt der gezeigten Stelle öffnen oder fortsetzen; liefert die abgelöste Sitzung.
    fn open(&mut self, now: i64, uid: impl FnOnce() -> String) -> Option<SessionRecord> {
        let context = self.context.clone()?;
        if self.last_pause.is_some_and(|p| now - p >= REST_MS) && !self.is_running() {
            (self.stretch, self.reminded) = (0, false);
        }
        if let Some(s) = self.session.as_mut().filter(|s| s.context == context) {
            if s.open.is_some() {
                return None;
            }
            if now - s.paused <= SESSION_GAP_MS {
                s.open = Some(now);
                return None;
            }
        }
        let save = self.close(now);
        self.session =
            Some(Session { id: uid(), started: now, segments: Vec::new(), open: Some(now), paused: 0, context });
        save
    }

    fn is_running(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.open.is_some())
    }

    /// Laufenden Abschnitt beenden: jetzt, bei abgelaufener Frist rückwirkend mit der letzten Eingabe.
    fn close(&mut self, now: i64) -> Option<SessionRecord> {
        let end = if self.is_stale(now) { self.last_input } else { now };
        let s = self.session.as_mut()?;
        let start = s.open.take()?;
        let end = end.max(start);
        s.segments.push((start, end));
        s.paused = end;
        self.last_pause = Some(end);
        self.stretch += end - start;
        s.record(&s.segments, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;
    const T0: i64 = 1_700_000_000_000;

    fn at(category: &str, source: &str) -> Option<LearnContext> {
        Some(LearnContext { category: category.into(), source_id: Some(source.into()), ..Default::default() })
    }

    /// Eingaben und Takt alle 5 s bis `to`; liefert, ob erinnert wurde.
    fn learn(c: &mut LearningClock, from: i64, to: i64) -> bool {
        let mut reminded = false;
        for now in (from..=to).step_by(5_000) {
            assert_eq!(c.poke(now, || "neu".into()).save, None);
            reminded |= c.tick(now, true).remind;
        }
        reminded
    }

    #[test]
    fn sitzung_pausiert_und_setzt_fort() {
        let mut c = LearningClock::default();
        assert_eq!(c.show(T0, at("cards", "bio"), || "s1".into()), ClockStep::default());
        assert_eq!(c.show(T0 + 10_000, at("cards", "bio"), || "s2".into()), ClockStep::default());
        let saved = c.show(T0 + 30_600, None, || "s2".into()).save.unwrap();
        assert_eq!((saved.id.as_str(), saved.duration_seconds, saved.segments.len()), ("s1", 31, 1));
        assert_eq!(saved.started_at, "2023-11-14T22:13:20.000Z");
        // Binnen 15 Minuten dieselbe Sitzung, danach eine neue.
        c.show(T0 + 2 * MIN, at("cards", "bio"), || "s2".into());
        let saved = c.show(T0 + 2 * MIN + 30_000, None, || "s2".into()).save.unwrap();
        assert_eq!((saved.id.as_str(), saved.segments.len()), ("s1", 2));
        c.show(T0 + 30 * MIN, at("cards", "bio"), || "s2".into());
        // Andere Stelle: die alte Sitzung wird gespeichert, die neue läuft.
        let saved = c.show(T0 + 30 * MIN + 5_000, at("ai", "x"), || "s3".into()).save.unwrap();
        assert_eq!((saved.id.as_str(), saved.duration_seconds), ("s2", 5));
        assert_eq!(c.live(T0 + 30 * MIN + 15_000).unwrap().duration_seconds, 10);
    }

    #[test]
    fn leerlauf_zaehlt_nicht() {
        let mut c = LearningClock::default();
        c.show(T0, at("notebook", "h"), || "s1".into());
        c.poke(T0 + 20_000, || "x".into());
        assert_eq!(c.tick(T0 + 75_000, false), ClockStep::default());
        let step = c.tick(T0 + 80_000, false);
        assert!(step.animal);
        assert_eq!(step.save.unwrap().duration_seconds, 20);
        // Erneutes Zeichnen weckt nicht, eine Eingabe schon.
        assert!(c.show(T0 + 85_000, at("notebook", "h"), || "x".into()).animal);
        assert!(!c.poke(T0 + 90_000, || "x".into()).animal);
        // Ruhezustand ohne Takt: Die Eingabe danach beendet rückwirkend und setzt neu an.
        let saved = c.poke(T0 + 300 * MIN, || "s2".into()).save.unwrap();
        assert_eq!((saved.id.as_str(), saved.duration_seconds), ("s1", 20));
        assert_eq!(c.show(T0 + 300 * MIN + 9_000, None, || "x".into()).save.unwrap().id, "s2");
        // Notizen: längere Frist, kein Tier.
        c.show(T0, at("notes", "n"), || "s3".into());
        assert_eq!(c.tick(T0 + 2 * MIN, false), ClockStep::default());
        let step = c.tick(T0 + 3 * MIN, false);
        assert!(!step.animal && step.save.is_none());
    }

    #[test]
    fn erinnert_einmal_je_lernblock() {
        let mut c = LearningClock::default();
        c.show(T0, at("cards", "bio"), || "s1".into());
        assert!(!learn(&mut c, T0, T0 + 39 * MIN));
        assert!(learn(&mut c, T0 + 39 * MIN, T0 + 41 * MIN));
        assert!(!learn(&mut c, T0 + 41 * MIN, T0 + 90 * MIN));
        // „5 Min Pause“ beginnt den Block von vorn, ohne Tier.
        let step = c.hold(T0 + 90 * MIN, true);
        assert!(step.save.is_some() && !step.animal);
        assert!(!learn(&mut c, T0 + 91 * MIN, T0 + 130 * MIN));
        assert!(learn(&mut c, T0 + 130 * MIN, T0 + 132 * MIN));
        // Eine echte Pause auch.
        c.show(T0 + 132 * MIN, None, || "x".into());
        c.show(T0 + 140 * MIN, at("cards", "bio"), || "x".into());
        assert!(!learn(&mut c, T0 + 140 * MIN, T0 + 179 * MIN));
    }
}

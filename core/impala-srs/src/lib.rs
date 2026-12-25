//! Wiederholungsplanung der Karteikarten: FSRS-7 (Crate `fsrs`) mit Standard- oder persönlichen
//! Gewichten ([`Plan`], [`fit`]), Anki-Lernschritte (1 Min/10 Min, Neu-Lernen 10 Min) und Anki-Fuzz.
//!
//! Der Kartenzustand [`Srs`] hat dieselbe JSON-Form wie `card.srs` im JS (Events `cardReview`,
//! IndexedDB) plus `fsrs7`; unbekannte Zusatzfelder alter Karten bleiben erhalten.

pub mod cloze;
mod fit;
mod math;
mod plan;
mod time;

pub use fit::fit;
use math::{MAX_INTERVAL_DAYS, MIN_STABILITY, fuzz_days, js_round, or, power_curve};
pub use plan::{Answer, Memory, Plan, SETTINGS_KEY, Weights};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
pub use time::{
    CachedZone, LocalZone, MS_PER_DAY, MS_PER_MINUTE, Timestamp, civil_from_days, day_key_of, days_from_civil,
    local_midnight,
};

/// Bewertung einer Wiederholung (JS `grade` 1…4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "u8", try_from = "u8")]
pub enum Rating {
    Again = 1,
    Hard = 2,
    Good = 3,
    Easy = 4,
}

impl Rating {
    pub const ALL: [Rating; 4] = [Rating::Again, Rating::Hard, Rating::Good, Rating::Easy];

    /// Nachsichtig wie JS: gerundet und auf 1…4 begrenzt, NaN → Nochmal.
    pub fn from_grade(grade: f64) -> Rating {
        match js_round(or(grade, 0.0)) {
            g if g >= 4.0 => Rating::Easy,
            g if g >= 3.0 => Rating::Good,
            g if g >= 2.0 => Rating::Hard,
            _ => Rating::Again,
        }
    }

    pub fn grade(self) -> u8 {
        self as u8
    }
}

impl From<Rating> for u8 {
    fn from(r: Rating) -> u8 {
        r.grade()
    }
}

impl TryFrom<u8> for Rating {
    type Error = String;
    fn try_from(g: u8) -> Result<Self, String> {
        match g {
            1..=4 => Ok(Rating::from_grade(f64::from(g))),
            _ => Err(format!("Bewertung {g} außerhalb 1…4")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CardState {
    New,
    Learning,
    Review,
    Relearning,
}

impl<'de> Deserialize<'de> for CardState {
    /// Abweichung: unbekannte Zustände (Altdaten) werden zu `review` – genau so behandelt sie
    /// das JS beim Bewerten, schreibt den fremden Wert aber unverändert zurück.
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match Value::deserialize(d)?.as_str() {
            Some("new") => CardState::New,
            Some("learning") => CardState::Learning,
            Some("relearning") => CardState::Relearning,
            _ => CardState::Review,
        })
    }
}

/// Fuzz der Tages-Intervalle (wie Anki), damit gemeinsam gelernte Karten nicht am selben Tag
/// fällig werden. Die Zufallszahl kommt vom Aufrufer – der Kern bleibt deterministisch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fuzz {
    Off,
    /// Gleichverteilte Zufallszahl in [0, 1).
    Sample(f64),
}

/// Lernstand einer Karte (`card.srs`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Srs {
    #[serde(default = "default_state")]
    pub state: CardState,
    /// Tage, nach denen die Abrufwahrscheinlichkeit auf 90 % fällt (0 bei neuen Karten).
    #[serde(default, deserialize_with = "number")]
    pub stability: f64,
    /// 1 (leicht) … 10 (schwer)
    #[serde(default, deserialize_with = "number")]
    pub difficulty: f64,
    pub due: Timestamp,
    #[serde(default, deserialize_with = "count")]
    pub reps: u32,
    #[serde(default, deserialize_with = "count")]
    pub lapses: u32,
    /// Index des aktuellen Lernschritts
    #[serde(default, deserialize_with = "count")]
    pub step: u32,
    /// Letzte Bewertung; fehlt bei neuen und manchen Altkarten (unlesbar ⇒ fehlt).
    #[serde(default, deserialize_with = "lenient_time")]
    pub last: Option<Timestamp>,
    /// FSRS-7-Zustand; ältere Apps lassen ihn beim Bewerten veraltet stehen ([`Plan::stored`]).
    #[serde(default, deserialize_with = "lenient_memory", skip_serializing_if = "Option::is_none")]
    pub fsrs7: Option<Memory>,
    /// Fremde Felder alter Versionen (z. B. `ease`, `interval`) – bleiben unverändert.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

const LEARN_STEPS: [f64; 2] = [1.0, 10.0]; // Minuten (wie Anki)
const RELEARN_STEPS: [f64; 1] = [10.0];

impl Srs {
    /// Neue Karte, sofort fällig ab `t`.
    pub fn new(t: Timestamp) -> Srs {
        Srs {
            state: CardState::New,
            stability: 0.0,
            difficulty: 5.0,
            due: t,
            reps: 0,
            lapses: 0,
            step: 0,
            last: None,
            fsrs7: None,
            extra: Map::new(),
        }
    }

    /// Neuer Zustand nach einer Bewertung zum Zeitpunkt `now`. `reps` zählt jede Bewertung,
    /// `lapses` jedes Vergessen einer Wiederholungskarte. `history`: siehe [`Plan::memory`].
    pub fn rate(
        &self,
        plan: &Plan,
        history: impl FnOnce() -> Vec<Answer>,
        rating: Rating,
        now: Timestamp,
        fuzz: Fuzz,
    ) -> Srs {
        let next = self.next(plan, history, now);
        self.answered(plan, next, rating, now, fuzz)
    }

    fn next(&self, plan: &Plan, history: impl FnOnce() -> Vec<Answer>, now: Timestamp) -> Next {
        if self.state == CardState::New {
            return plan.next(None, 0.0);
        }
        let (memory, at) = plan.memory(self, history)?;
        // Altkarten ohne `last`: Abstand unbekannt, wie sofort wiederholt.
        let elapsed_days = if self.last.is_some() { now.days_since(at) } else { 0.0 };
        plan.next(Some(memory), elapsed_days)
    }

    fn answered(&self, plan: &Plan, next: Next, rating: Rating, now: Timestamp, fuzz: Fuzz) -> Srs {
        let mut s = self.clone();
        s.reps = s.reps.saturating_add(1);
        s.last = Some(now);
        // Ohne Ergebnis (unlesbare Zahlen) bleibt der alte Stand, nur die Fälligkeit rückt weiter.
        s.stability = self.known_stability();
        s.fsrs7 = None;
        if let Some(next) = next {
            let (memory, days) = next[usize::from(rating.grade()) - 1];
            s.stability = MIN_STABILITY.max(days);
            s.difficulty = f64::from(memory.difficulty);
            s.fsrs7 = Some(plan.save(memory, now));
        }
        if s.state == CardState::New {
            s.state = CardState::Learning;
            s.step = 0;
        }

        match s.state {
            CardState::Learning | CardState::Relearning => {
                let steps: &[f64] = if s.state == CardState::Relearning { &RELEARN_STEPS } else { &LEARN_STEPS };
                // Anki-Lernschritte: Nochmal → Schritt 0; Schwer → bei Schritt 0 Mittel aus
                // den ersten zwei Schritten (nur ein Schritt: 1,5×), sonst Schritt wiederholen;
                // Gut → nächster Schritt bzw. graduieren; Einfach → sofort graduieren.
                match rating {
                    Rating::Again => {
                        s.step = 0;
                        s.due = after_minutes(now, steps[0]);
                    }
                    Rating::Hard => {
                        let i = (s.step as usize).min(steps.len() - 1);
                        let mins = match (steps.len(), i) {
                            (1, _) => steps[0] * 1.5,
                            (_, 0) => (steps[0] + steps[1]) / 2.0,
                            _ => steps[i],
                        };
                        s.due = after_minutes(now, mins);
                    }
                    Rating::Good => {
                        s.step = s.step.saturating_add(1);
                        match steps.get(s.step as usize) {
                            Some(&m) => s.due = after_minutes(now, m),
                            None => s.graduate(now, fuzz),
                        }
                    }
                    Rating::Easy => s.graduate(now, fuzz),
                }
            }
            CardState::Review | CardState::New if rating == Rating::Again => {
                s.lapses = s.lapses.saturating_add(1);
                s.state = CardState::Relearning;
                s.step = 0;
                s.due = after_minutes(now, RELEARN_STEPS[0]);
            }
            CardState::Review | CardState::New => s.due = after_days(now, s.interval_days(), fuzz),
        }
        s
    }

    fn graduate(&mut self, now: Timestamp, fuzz: Fuzz) {
        self.state = CardState::Review;
        self.step = 0;
        self.due = after_days(now, self.interval_days(), fuzz);
    }

    /// Ganze Tage bis zur nächsten Wiederholung.
    fn interval_days(&self) -> i64 {
        (js_round(self.stability) as i64).clamp(1, MAX_INTERVAL_DAYS)
    }

    /// Tage bis 90 %, auch bei Altkarten ohne brauchbaren Wert.
    fn known_stability(&self) -> f64 {
        MIN_STABILITY.max(or(self.stability, 0.5))
    }

    /// Intervall-Vorschau für die vier Antwort-Knöpfe (ohne Fuzz), z. B. `["1 Min", "6 Min", "10 Min", "16 Tage"]`.
    pub fn preview(&self, plan: &Plan, history: impl FnOnce() -> Vec<Answer>, now: Timestamp) -> [String; 4] {
        let next = self.next(plan, history, now);
        Rating::ALL
            .map(|r| format_interval((self.answered(plan, next, r, now, Fuzz::Off).due.millis() - now.millis()) as f64))
    }

    /// Abrufwahrscheinlichkeit jetzt (Wissenslandkarte); `None` bei neuen Karten.
    /// Ohne `last` (Altkarten) aus der Fälligkeit zurückgerechnet.
    pub fn retrievability_at(&self, plan: &Plan, now: Timestamp) -> Option<f64> {
        if self.state == CardState::New {
            return None;
        }
        let stability = self.known_stability();
        let elapsed = match self.last {
            Some(l) => now.days_since(l),
            None => stability - self.due.days_since(now),
        };
        let elapsed = elapsed.max(0.0);
        Some(match plan.stored(self) {
            Some(memory) => plan.retrievability(memory, elapsed),
            None => power_curve(elapsed, stability),
        })
    }
}

/// Zustand und Tage bis 90 % je Antwort; `None` nur bei unlesbaren Zahlen.
type Next = Option<[(fsrs::MemoryState, f64); 4]>;

fn after_minutes(now: Timestamp, minutes: f64) -> Timestamp {
    let m = 0.0167_f64.max(or(minutes, 1.0));
    now.add_millis((m * MS_PER_MINUTE as f64) as i64)
}

fn after_days(now: Timestamp, days: i64, fuzz: Fuzz) -> Timestamp {
    let mut d = days.max(1);
    if let Fuzz::Sample(x) = fuzz {
        d = fuzz_days(d, x);
    }
    now.add_millis(d.clamp(1, MAX_INTERVAL_DAYS) * MS_PER_DAY)
}

/// Intervall als kurzer Text wie in Anki („10 Min“, „3 Std“, „1 Tag“, „16 Tage“, „2 Mon.“,
/// „1.2 Jahre“) – Texte exakt wie im JS.
pub fn format_interval(ms: f64) -> String {
    let min = ms / 60e3;
    if min < 60.0 {
        return format!("{} Min", 1.0_f64.max(js_round(min)));
    }
    let hours = min / 60.0;
    if hours < 23.5 {
        return format!("{} Std", js_round(hours));
    }
    let days = min / 1440.0;
    if days < 1.5 {
        "1 Tag".into()
    } else if days < 31.0 {
        format!("{} Tage", js_round(days))
    } else if days < 365.0 {
        format!("{} Mon.", js_round(days / 30.0))
    } else {
        format!("{} Jahre", js_round(days / 36.5) / 10.0)
    }
}

// ---------- nachsichtiges Lesen alter Karten ----------

fn default_state() -> CardState {
    CardState::New
}

/// Zahl oder 0 (fehlend, null, Text) – das JS ersetzt solche Werte über `|| Standard`.
fn number<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Value::deserialize(d)?.as_f64().unwrap_or(0.0))
}

fn count<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    Ok(match Value::deserialize(d)?.as_f64() {
        Some(f) if f.is_finite() && f > 0.0 => f.min(f64::from(u32::MAX)) as u32,
        _ => 0,
    })
}

fn lenient_time<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Timestamp>, D::Error> {
    Ok(Value::deserialize(d)?.as_str().and_then(Timestamp::parse_iso))
}

fn lenient_memory<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Memory>, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(d)?).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Timestamp {
        Timestamp::parse_iso(s).unwrap()
    }

    fn standard() -> Plan {
        Plan::from_settings(None)
    }

    #[test]
    fn neue_karte_nach_fsrs7() {
        let now = t("2026-01-01T00:00:00.000Z");
        let c = Srs::new(now).rate(&standard(), Vec::new, Rating::Easy, now, Fuzz::Off);
        assert_eq!(c.state, CardState::Review);
        // Referenz der Crate: 53,87 Tage nach „Einfach“.
        assert_eq!(c.due, now.add_millis(54 * MS_PER_DAY));
        let texts = Srs::new(now).preview(&standard(), Vec::new, now);
        assert_eq!(texts, ["1 Min", "6 Min", "10 Min", "2 Mon."].map(String::from));
    }

    /// Umstieg: Fälligkeit und „Tage bis 90 %“ einer alten Karte bleiben, erst die nächste
    /// Bewertung rechnet neu – aus dem Protokoll, sonst aus der Stabilität.
    #[test]
    fn alte_karte_steigt_ohne_verlust_um() {
        let old: Srs = serde_json::from_str(
            r#"{"state":"review","stability":20,"difficulty":5,"due":"2026-01-21T00:00:00.000Z","reps":3,"last":"2026-01-01T00:00:00.000Z"}"#,
        )
        .unwrap();
        assert!(serde_json::to_value(&old).unwrap().get("fsrs7").is_none());
        let (memory, at) = standard().memory(&old, Vec::new).unwrap();
        assert_eq!(Some(at), old.last);
        assert!((standard().retrievability(memory, 20.0) - 0.9).abs() < 1e-3);
        assert!((old.retrievability_at(&standard(), old.due).unwrap() - 0.9).abs() < 1e-9);
        let next = old.rate(&standard(), Vec::new, Rating::Good, old.due, Fuzz::Off);
        assert!(next.stability > 20.0 && next.reps == 4, "{next:?}");
    }

    /// Eine ältere App lässt `fsrs7` stehen und schreibt nur ihren FSRS-5-Stand: Das Protokoll
    /// liefert dann denselben Zustand, als hätte dieses Gerät alles selbst gerechnet.
    #[test]
    fn stand_einer_aelteren_app_wird_nachgerechnet() {
        let plan = standard();
        let mut card = Srs::new(t("2026-01-01T00:00:00.000Z"));
        let mut answers = Vec::new();
        for (at, rating) in [
            ("2026-01-01T00:00:00.000Z", Rating::Good),
            ("2026-01-01T00:10:00.000Z", Rating::Good),
            ("2026-01-05T08:00:00.000Z", Rating::Again),
            ("2026-01-05T08:10:00.000Z", Rating::Good),
            ("2026-01-08T09:00:00.000Z", Rating::Hard),
        ] {
            card = card.rate(&plan, Vec::new, rating, t(at), Fuzz::Off);
            answers.push(Answer { at: t(at), rating });
        }
        let stale = card.rate(&plan, Vec::new, Rating::Good, t("2026-01-01T00:00:00.000Z"), Fuzz::Off).fsrs7;
        let from_old_app = Srs { fsrs7: stale, stability: 3.0, ..card.clone() };
        assert!(plan.stored(&card).is_some() && plan.stored(&from_old_app).is_none());
        let now = t("2026-01-15T09:00:00.000Z");
        let [a, b] = [&card, &from_old_app].map(|c| c.rate(&plan, || answers.clone(), Rating::Good, now, Fuzz::Off));
        assert_eq!(a.due, b.due);
        assert!((a.stability - b.stability).abs() < 1e-2, "{a:?} {b:?}");
        // Gespeichert und wieder gelesen gilt der Zustand weiter.
        let again: Srs = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
        assert_eq!(again, a);
        assert!(plan.stored(&again).is_some());
    }

    /// Wer deutlich mehr vergisst als der Durchschnitt, bekommt kürzere Abstände; zu wenige
    /// Antworten ändern nichts.
    #[test]
    fn persoenliche_gewichte_folgen_den_eigenen_antworten() {
        let start = t("2025-01-01T08:00:00.000Z");
        let mut x = 7u32;
        let mut random = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            f64::from(x) / f64::from(u32::MAX)
        };
        let mut learner = |known: f64, cards: i64| -> Vec<Vec<Answer>> {
            let one = |i: i64| {
                let mut at = start.add_millis(i * MS_PER_DAY / 2);
                let mut days = 1.0;
                let mut h = vec![Answer { at, rating: Rating::Good }];
                for _ in 0..5 {
                    at = at.add_millis((days * MS_PER_DAY as f64) as i64);
                    let knows = random() < known;
                    h.push(Answer { at, rating: if knows { Rating::Good } else { Rating::Again } });
                    days = if knows { days * 2.5 } else { 1.0 };
                }
                h
            };
            (0..cards).map(one).collect()
        };
        let histories = learner(0.65, 400);
        assert_eq!(fit(&histories[..20]), None);
        let w = Weights { w: fit(&histories).unwrap(), reviews: 2400 };
        let saved = w.to_value();
        let own = Plan::from_settings(Some(&saved));
        let easy = |p: &Plan| Srs::new(start).rate(p, Vec::new, Rating::Easy, start, Fuzz::Off).stability;
        assert!(easy(&own) < easy(&standard()) * 0.7, "{} {}", easy(&own), easy(&standard()));
        assert_eq!(Weights::from_value(&saved).unwrap().to_value(), saved);
        // Fast alles gewusst: keine Abstände von Jahrzehnten, dann lieber der Standard.
        let w = fit(&learner(0.995, 800)).unwrap();
        let sure = Plan::from_settings(Some(&Weights { w, reviews: 4800 }.to_value()));
        assert!(easy(&sure) <= easy(&standard()) * 5.0);
        // Unlesbares fällt auf den Standard zurück.
        assert_eq!(easy(&Plan::from_settings(Some(&serde_json::json!({ "w": [1], "reviews": 5 })))), easy(&standard()));
    }

    #[test]
    fn unbekannter_zustand_gilt_als_review_und_zusatzfelder_bleiben() {
        let c: Srs =
            serde_json::from_str(r#"{"state":"alt","due":"2026-01-01T00:00:00.000Z","ease":2500,"fsrs7":"x"}"#)
                .unwrap();
        assert_eq!(c.state, CardState::Review);
        let next = c.rate(&standard(), Vec::new, Rating::Good, t("2026-01-02T00:00:00.000Z"), Fuzz::Off);
        let json = serde_json::to_value(next).unwrap();
        assert_eq!(json["ease"], 2500);
        assert_eq!(json["state"], "review");
        assert!(serde_json::from_str::<Srs>(r#"{"state":"new","due":"gestern"}"#).is_err());
    }

    #[test]
    fn bewertung_nachsichtig() {
        assert_eq!(Rating::from_grade(0.0), Rating::Again);
        assert_eq!(Rating::from_grade(2.5), Rating::Good);
        assert_eq!(Rating::from_grade(9.0), Rating::Easy);
        assert_eq!(Rating::from_grade(f64::NAN), Rating::Again);
        assert!(serde_json::from_str::<Rating>("5").is_err());
    }
}

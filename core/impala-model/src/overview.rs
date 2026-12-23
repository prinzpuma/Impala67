//! Karteikarten-Übersicht: alles, was die Startseite der Karten in PWA, Android und iPad zeigt –
//! der heutige Tag (offen, gelernt, Dauer) und je Stapel Aufgaben, Kenntnisstand und nächster Termin.

use std::collections::{HashMap, HashSet};

use impala_srs::{MS_PER_DAY, Timestamp};
use serde::Serialize;

use crate::js;
use crate::stats::{card_due, card_pace_ms, is_mature};
use crate::study::StudyOptions;
use crate::tree::{DeckTreeEntry, deck_in_tree, deck_label, deck_parent, flatten_tree_entries};
use crate::types::{Card, State};

/// Wie es heute weitergeht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CardsPhase {
    /// Noch keine Karten.
    Empty,
    /// Jetzt etwas zu lernen.
    Open,
    /// Pause: später heute kommen noch Lernschritte.
    Waiting,
    /// Für heute fertig.
    Done,
}

/// Der heutige Lerntag über alle Stapel.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardsToday {
    pub phase: CardsPhase,
    /// Heute noch offen (`review + learn + new`).
    pub open: u64,
    pub review: u64,
    pub learn: u64,
    pub new: u64,
    /// Heute schon gelernte Karten.
    pub learned: u64,
    /// Geschätzte Lernzeit für `open` nach dem eigenen Tempo.
    pub minutes: u64,
    /// Nächster Lernschritt heute (ISO), für die Pause.
    pub next_learn_at: Option<String>,
    /// In wie vielen Lerntagen nach heute wieder etwas ansteht.
    pub next_in_days: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CardsOverview {
    pub today: CardsToday,
    pub decks: Vec<DeckTreeEntry>,
}

/// Karten-Summen eines Stapels bzw. Teilbaums.
#[derive(Default, Clone, Copy)]
struct Stock {
    total: u64,
    suspended: u64,
    new: u64,
    learning: u64,
    young: u64,
    mature: u64,
    learned: u64,
    /// Bis heute Abend fällige Wiederholungen und neue Karten, bevor das Tageslimit greift.
    waiting: u64,
    next: Option<u32>,
}

impl Stock {
    fn add(&mut self, o: &Stock) {
        self.total += o.total;
        self.suspended += o.suspended;
        self.new += o.new;
        self.learning += o.learning;
        self.young += o.young;
        self.mature += o.mature;
        self.learned += o.learned;
        self.waiting += o.waiting;
        self.next = min_day(self.next, o.next);
    }

    /// Nächster Lerntag; was heute am Tageslimit scheitert, kommt morgen.
    fn next_in_days(&self, taken_today: u64) -> Option<u32> {
        if self.waiting > taken_today { Some(1) } else { self.next }
    }
}

fn min_day(a: Option<u32>, b: Option<u32>) -> Option<u32> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        _ => a.or(b),
    }
}

/// Lernzeit in Minuten: mindestens eine, solange etwas offen ist.
fn minutes(cards: u64, pace_ms: f64) -> u64 {
    if cards == 0 { 0 } else { ((cards as f64 * pace_ms / 60_000.0).round() as u64).max(1) }
}

impl State {
    /// IDs aller seit `day_start` bewerteten Karten (auch inzwischen gelöschte).
    fn graded_since(&self, day_start: Timestamp) -> HashSet<&str> {
        let cut = day_start.to_iso();
        self.reviews
            .iter()
            .filter(|r| r.grade.unwrap_or(0.0) > 0.0 && !js::lt(r.t(), &cut))
            .filter_map(|r| r.card_id.as_deref())
            .collect()
    }

    /// Heute gelernte Karten eines Stapels samt Unterstapeln (`None`: alle), ohne ausgesetzte.
    pub fn learned_today(&self, deck: Option<&str>, day_start: Timestamp) -> Vec<&Card> {
        let graded = self.graded_since(day_start);
        self.active_cards()
            .into_iter()
            .filter(|c| !c.is_suspended() && graded.contains(c.id()))
            .filter(|c| deck.is_none_or(|d| deck_in_tree(c.deck_name(), d)))
            .collect()
    }

    /// Summen je Stapel samt Vorfahren und (zuletzt) über alle Karten; ein Durchlauf über die Karten.
    fn deck_stock(&self, o: &StudyOptions<'_>) -> (HashMap<&str, Stock>, Stock) {
        let graded = self.graded_since(o.day_start);
        // Ein Tageslimit von 0 schaltet Karten ab: sie kommen auch morgen nicht.
        let mut limits: HashMap<&str, (bool, bool)> = HashMap::new();
        let mut own: HashMap<&str, Stock> = HashMap::new();
        for c in self.active_cards() {
            let deck = c.deck_name();
            let s = own.entry(deck).or_default();
            s.total += 1;
            if c.is_suspended() {
                s.suspended += 1;
                continue;
            }
            s.learned += u64::from(graded.contains(c.id()));
            let (new_on, rev_on) = *limits.entry(deck).or_insert_with(|| {
                let conf = self.deck_conf(deck);
                let on = |v| js::to_number(Some(v)) > 0.0;
                (on(conf.new_per_day()), on(conf.rev_per_day()))
            });
            let state = c.srs_state();
            let planned = match state {
                Some("review") => {
                    if is_mature(c) {
                        s.mature += 1;
                    } else {
                        s.young += 1;
                    }
                    rev_on
                }
                Some("learning" | "relearning") => {
                    s.learning += 1;
                    true
                }
                _ => {
                    s.new += 1;
                    new_on && rev_on
                }
            };
            let Some(due) = card_due(c).filter(|_| planned) else { continue };
            if due >= o.day_end {
                let day = (due.millis() - o.day_start.millis()) / MS_PER_DAY;
                s.next = min_day(s.next, Some(day.clamp(1, 36_500) as u32));
            } else if !matches!(state, Some("learning" | "relearning")) {
                s.waiting += 1;
            }
        }
        let mut all = Stock::default();
        let mut tree: HashMap<&str, Stock> = HashMap::with_capacity(own.len() * 2);
        for (deck, s) in own {
            all.add(&s);
            let mut cur = (!deck.is_empty()).then_some(deck);
            while let Some(name) = cur {
                tree.entry(name).or_default().add(&s);
                cur = deck_parent(name);
            }
        }
        (tree, all)
    }

    /// Übersicht jetzt. `o.deck` spielt keine Rolle; `collapsed` blendet Unterstapel aus.
    pub fn cards_overview(&self, o: &StudyOptions<'_>, collapsed: &HashSet<String>) -> CardsOverview {
        let pace = card_pace_ms(&self.telemetry);
        let (tree, all) = self.deck_stock(o);
        let names = self.active_deck_names(None);
        let counts = self.deck_tree_counts(&names, o);
        let entries = names
            .into_iter()
            .zip(counts)
            .map(|(name, (n, done))| {
                let s = tree.get(name.as_str()).copied().unwrap_or_default();
                let (new, learn, learn_now, review) =
                    (n.new as u64, n.learn as u64, n.learn_now as u64, n.review as u64);
                let today = review + learn + new;
                DeckTreeEntry {
                    label: deck_label(&name).to_owned(),
                    parent: deck_parent(&name).map(str::to_owned),
                    order: self.decks.get(&name).and_then(|d| d.order),
                    name,
                    total: s.total,
                    suspended: s.suspended,
                    new,
                    learn,
                    learn_now,
                    review,
                    due: review + learn,
                    due_now: review + learn_now,
                    open: !done,
                    today,
                    minutes: minutes(today, pace),
                    learned_today: s.learned,
                    stock_new: s.new,
                    stock_learning: s.learning,
                    stock_young: s.young,
                    stock_mature: s.mature,
                    next_in_days: s.next_in_days(review + new),
                    ..Default::default()
                }
            })
            .collect();

        let snap = self.study_snapshot(&StudyOptions { deck: None, ..*o });
        let (review, learn, new) = (snap.counts.review as u64, snap.counts.learn as u64, snap.counts.new as u64);
        let open = review + learn + new;
        let phase = match () {
            () if all.total == 0 => CardsPhase::Empty,
            () if snap.available => CardsPhase::Open,
            () if !snap.done => CardsPhase::Waiting,
            () => CardsPhase::Done,
        };
        CardsOverview {
            today: CardsToday {
                phase,
                open,
                review,
                learn,
                new,
                learned: all.learned,
                minutes: minutes(open, pace),
                next_learn_at: snap.next_learn_at,
                next_in_days: all.next_in_days(review + new),
            },
            decks: flatten_tree_entries(entries, collapsed),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::types::{Review, Telemetry};

    const NOW: &str = "2026-11-04T12:00:00Z";

    fn card(st: &mut State, id: &str, deck: &str, state: &str, due: &str, stability: f64) {
        let mut c = Card { id: Some(id.into()), deck: Some(deck.into()), ..Default::default() };
        c.extra.insert("srs".into(), json!({ "state": state, "due": due, "stability": stability }));
        st.cards.insert(id.into(), c);
    }

    fn overview(st: &State) -> CardsOverview {
        let now = Timestamp::parse_iso(NOW).unwrap();
        st.cards_overview(&StudyOptions::with_offset(None, now, 60), &HashSet::new())
    }

    #[test]
    fn leer_offen_pause_fertig() {
        let mut st = State::default();
        assert_eq!(overview(&st).today.phase, CardsPhase::Empty);

        // Sicher und erst übermorgen wieder dran: heute fertig.
        card(&mut st, "a", "Bio", "review", "2026-11-06T10:00:00Z", 30.0);
        let o = overview(&st);
        assert_eq!((o.today.phase, o.today.minutes, o.today.next_in_days), (CardsPhase::Done, 0, Some(2)));

        // Lernschritt in zwei Stunden: Pause.
        card(&mut st, "b", "Bio::Zelle", "learning", "2026-11-04T14:00:00Z", 1.0);
        let o = overview(&st);
        assert_eq!((o.today.phase, o.today.open), (CardsPhase::Waiting, 1));
        assert_eq!(o.today.next_learn_at.as_deref(), Some("2026-11-04T14:00:00Z"));

        card(&mut st, "c", "Bio::Zelle", "review", "2026-11-04T09:00:00Z", 5.0);
        let o = overview(&st);
        assert_eq!((o.today.phase, o.today.open, o.today.minutes), (CardsPhase::Open, 2, 1));
        let bio = o.decks.iter().find(|d| d.name == "Bio").unwrap();
        assert_eq!((bio.total, bio.today, bio.stock_mature, bio.stock_young, bio.stock_learning), (3, 2, 1, 1, 1));
    }

    #[test]
    fn heute_gelernt_und_tageslimit() {
        let mut st = State::default();
        for i in 0..25 {
            card(&mut st, &format!("n{i}"), "Vokabeln", "new", "2026-11-01T10:00:00Z", 0.0);
        }
        card(&mut st, "g", "Vokabeln", "review", "2026-11-10T10:00:00Z", 6.0);
        let review = |t: &str| Review {
            card_id: Some("g".into()),
            grade: Some(3.0),
            learning: Some(true),
            t: Some(t.into()),
            ..Default::default()
        };
        // Zweimal heute zählt einmal; gestern gar nicht.
        st.reviews =
            vec![review("2026-11-04T08:00:00Z"), review("2026-11-04T09:00:00Z"), review("2026-11-03T09:00:00Z")].into();
        let o = overview(&st);
        // 20 neue Karten am Tag, die übrigen fünf kommen morgen.
        assert_eq!((o.today.new, o.today.learned, o.today.next_in_days), (20, 1, Some(1)));
        assert_eq!(o.today.minutes, 8);
        assert_eq!(o.decks.iter().find(|d| d.name == "Vokabeln").unwrap().learned_today, 1);
        let day_start = Timestamp::parse_iso("2026-11-04T03:00:00Z").unwrap();
        assert_eq!(st.learned_today(Some("Vokabeln"), day_start).len(), 1);
        assert!(st.learned_today(Some("Bio"), day_start).is_empty());
    }

    #[test]
    fn eigenes_tempo() {
        let entry = |think: i64, typed: bool| {
            let mut t = Telemetry { kind: Some("review".into()), ..Default::default() };
            t.extra.insert("data".into(), json!({ "grade": 3, "thinkMs": think, "gradeMs": 2000, "typed": typed }));
            t
        };
        let mut log: Vec<Telemetry> = (0..11).map(|_| entry(8000, false)).collect();
        log.extend((0..20).map(|_| entry(90_000, true)));
        assert_eq!(card_pace_ms(&log), crate::stats::DEFAULT_CARD_MS);
        log.push(entry(8000, false));
        assert_eq!(card_pace_ms(&log), 10_000.0);
    }
}

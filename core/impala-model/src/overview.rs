//! Karteikarten-Übersicht: alles, was die Startseite der Karten in PWA, Android und iPad zeigt –
//! der heutige Tag (offen, gelernt, Dauer) und je Stapel Aufgaben, Kenntnisstand und nächster Termin.

use std::collections::{HashMap, HashSet};

use impala_srs::{MS_PER_DAY, Timestamp};
use serde::Serialize;

use crate::js;
use crate::stats::{card_due, card_pace_ms, is_mature};
use crate::study::{StudyCounts, StudyOptions, StudySnapshot};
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
    /// Heute noch lernbar, aber über der Tagesportion („Noch ein paar“).
    pub more: u64,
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
    pub(crate) fn graded_since(&self, day_start: Timestamp) -> HashSet<&str> {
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

    /// Anzahl von [`Self::learned_today`] zu schon gelesenen Bewertungen (`graded_since`).
    pub(crate) fn learned_count(&self, graded: &HashSet<&str>, deck: Option<&str>) -> usize {
        graded
            .iter()
            .filter_map(|id| self.cards.get(id))
            .filter(|c| !c.is_trashed() && !c.is_suspended() && !self.is_card_archived(c))
            .filter(|c| deck.is_none_or(|d| deck_in_tree(c.deck_name(), d)))
            .count()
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

    /// Anteil jedes Stapels samt Unterstapeln an der heutigen Portion.
    fn portion_share(&self, snap: &StudySnapshot) -> HashMap<&str, StudyCounts> {
        let mut out: HashMap<&str, StudyCounts> = HashMap::new();
        let mut add = |ids: &[String], count: fn(&mut StudyCounts)| {
            for c in ids.iter().filter_map(|id| self.cards.get(id)) {
                let mut cur = Some(c.deck_name()).filter(|d| !d.is_empty());
                while let Some(name) = cur {
                    count(out.entry(name).or_default());
                    cur = deck_parent(name);
                }
            }
        };
        add(&snap.reviews_due, |n| n.review += 1);
        add(&snap.new_due, |n| n.new += 1);
        add(&snap.learn_waiting, |n| n.learn += 1);
        add(&snap.learn_due, |n| {
            n.learn += 1;
            n.learn_now += 1;
        });
        out
    }

    /// Übersicht jetzt. `o.deck` spielt keine Rolle; `collapsed` blendet Unterstapel aus.
    pub fn cards_overview(&self, o: &StudyOptions<'_>, collapsed: &HashSet<String>) -> CardsOverview {
        let pace = card_pace_ms(&self.telemetry);
        let (tree, all) = self.deck_stock(o);
        let names = self.active_deck_names(None);
        let counts = self.deck_tree_counts(&names, o);
        let snap = self.study_snapshot(&StudyOptions { deck: None, ..*o });
        let share = o.portion.map(|_| self.portion_share(&snap));
        let entries = names
            .into_iter()
            .zip(counts)
            .map(|(name, (n, done))| {
                let s = tree.get(name.as_str()).copied().unwrap_or_default();
                let (new, learn, learn_now, review) =
                    match share.as_ref().map(|m| m.get(name.as_str()).copied().unwrap_or_default()) {
                        Some(p) => (p.new as u64, p.learn as u64, p.learn_now as u64, p.review as u64),
                        None => (n.new as u64, n.learn as u64, n.learn_now as u64, n.review as u64),
                    };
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
                more: snap.held_back as u64,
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

    #[test]
    fn portion_begrenzt_den_tag_und_haelt_neues_zurueck() {
        let mut st = State::default();
        for i in 0..6 {
            card(&mut st, &format!("alt{i}"), "Mathe::A", "review", "2026-10-01T08:00:00Z", 1.0 + f64::from(i));
        }
        card(&mut st, "liegt", "Mathe::B", "learning", "2026-10-20T08:00:00Z", 0.5);
        for i in 0..5 {
            card(&mut st, &format!("neu{i}"), "Bio", "new", "2026-10-02T08:00:00Z", 0.0);
        }
        let now = Timestamp::parse_iso(NOW).unwrap();
        let opts = |portion| StudyOptions { portion, ..StudyOptions::with_offset(None, now, 60) };
        // Rückstand größer als die Portion: das am ehesten Gemerkte zuerst, nichts Neues.
        let snap = st.study_snapshot(&opts(Some(4)));
        assert_eq!(snap.due_now, ["alt5", "alt4", "alt3", "alt2"]);
        assert_eq!((snap.counts.new, snap.held_back), (0, 8));
        let o = st.cards_overview(&opts(Some(4)), &HashSet::new());
        assert_eq!((o.today.open, o.today.more, o.today.phase), (4, 8, CardsPhase::Open));
        let today = |name: &str| o.decks.iter().find(|d| d.name == name).unwrap().today;
        assert_eq!((today("Mathe"), today("Mathe::B"), today("Bio")), (4, 0, 0));
        // Platz übrig: Liegengebliebenes, dann Neues.
        let snap = st.study_snapshot(&opts(Some(9)));
        assert_eq!((snap.counts.review, snap.counts.learn, snap.counts.new), (6, 1, 2));
        // Portion geschafft: für heute fertig, morgen geht es weiter.
        let snap = st.study_snapshot(&opts(Some(0)));
        assert!(snap.done && snap.due_now.is_empty());
        assert_eq!(st.study_snapshot(&opts(None)).held_back, 0);
        // Einstellung: Standard, eigener Wert, ohne Grenze.
        assert_eq!(st.daily_portion(), Some(crate::study::DEFAULT_PORTION));
        st.settings.extra.insert("cardsPortion".into(), json!(25));
        assert_eq!(st.daily_portion(), Some(25));
        st.settings.extra.insert("cardsPortion".into(), json!(0));
        assert_eq!(st.daily_portion(), None);
    }
}

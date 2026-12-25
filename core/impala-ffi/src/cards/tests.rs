use crate::ImpalaCore;

use super::*;

#[test]
fn karten_anlegen_lernen_bewerten() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let a = core.create_card("Was ist 2+2?".into(), "4".into(), Some("Mathe::Grundlagen".into()), None).unwrap();
    let b = core.create_card("Hauptstadt?".into(), "Berlin".into(), None, None).unwrap();
    let decks = core.decks();
    assert!(decks.iter().any(|d| d.name == "Mathe::Grundlagen" && d.cards == 1), "{decks:?}");
    assert!(decks.iter().any(|d| d.name == "Standard" && d.cards == 1));

    // Neue Karten sind ab ihrem Event-Zeitpunkt fällig; die monotone Uhr kann 1–2 ms vorauslaufen.
    std::thread::sleep(std::time::Duration::from_millis(10));
    let q = core.study_queue(None, 60, false);
    assert_eq!(q.new, 2);
    assert_eq!(q.due_now.len(), 2);
    assert_eq!(core.study_queue(Some("Mathe".into()), 60, false).due_now[0].id, a);

    assert_eq!(core.review_preview(b.clone()).unwrap().len(), 4);
    core.review_card(b.clone(), 3, Default::default(), false, 0).unwrap();
    let card = core.card(b.clone()).unwrap();
    assert_ne!(card.stage, CardStage::New);
    assert!(card.due > wall_now().to_iso());
    // Zweite Bewertung kennt die erste (Abstand in Tagen).
    core.review_card(b.clone(), 1, Default::default(), false, 0).unwrap();
    let inner = core.lock();
    let reviews = &inner.model.state().reviews;
    assert_eq!(reviews.len(), 2);
    assert!(reviews[1].interval_days.is_some());
    drop(inner);
    assert!(matches!(core.review_card(b.clone(), 5, Default::default(), false, 0), Err(CoreError::Invalid { .. })));

    core.update_card(a.clone(), None, Some("vier".into()), Some("Mathe".into())).unwrap();
    let card = core.card(a.clone()).unwrap();
    assert_eq!((card.back.as_str(), card.deck.as_str()), ("vier", "Mathe"));
    core.trash_card(a).unwrap();
    assert!(core.cards_in_deck("Mathe".into()).is_empty());
}

#[test]
fn tagesportion_noch_zehn_und_uebungsrunden() {
    let core = ImpalaCore::open_in_memory().unwrap();
    for i in 0..15 {
        core.create_card(format!("Frage {i}"), "A".into(), Some("Bio".into()), None).unwrap();
    }
    std::thread::sleep(std::time::Duration::from_millis(20));
    let bio = || Some("Bio".to_owned());
    assert_eq!(core.daily_portion(), 10);
    let q = core.study_queue(bio(), 60, false);
    assert_eq!((q.due_now.len(), q.held_back), (10, 5));
    let first = q.due_now[0].clone();
    assert!(!first.created.is_empty());
    assert_eq!(first.reps, 0);

    core.set_daily_portion(1).unwrap();
    core.review_card(first.id.clone(), 4, Default::default(), false, 0).unwrap();
    assert_eq!(core.card(first.id.clone()).unwrap().reps, 1);
    let q = core.study_queue(bio(), 60, false);
    assert!(q.done && q.due_now.is_empty() && q.held_back == 14, "{q:?}");
    let today = core.cards_overview(60).today;
    assert_eq!((today.phase, today.more), (crate::decks::CardsPhase::Done, 14));

    // „Noch 10“ gilt nur für den gewählten Stapel.
    core.study_more(bio(), 60).unwrap();
    assert_eq!(core.study_queue(bio(), 60, false).due_now.len(), 10);
    assert!(core.study_queue(None, 60, false).done);

    core.set_daily_portion(0).unwrap();
    assert_eq!(core.daily_portion(), 0);
    assert_eq!(core.study_queue(None, 60, false).due_now.len(), 14);

    use crate::study::PracticeKind;
    assert_eq!(core.practice_round(bio(), PracticeKind::LearnedToday, 60), vec![first.id]);
    assert_eq!(core.practice_round(None, PracticeKind::All, 60).len(), 15);
}

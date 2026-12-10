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
    core.review_card(b.clone(), 3).unwrap();
    let card = core.card(b.clone()).unwrap();
    assert_ne!(card.stage, CardStage::New);
    assert!(card.due > wall_now().to_iso());
    // Zweite Bewertung kennt die erste (Abstand in Tagen).
    core.review_card(b.clone(), 1).unwrap();
    let inner = core.lock();
    let reviews = &inner.model.state().reviews;
    assert_eq!(reviews.len(), 2);
    assert!(reviews[1].interval_days.is_some());
    drop(inner);
    assert!(matches!(core.review_card(b.clone(), 5), Err(CoreError::Invalid { .. })));

    core.update_card(a.clone(), None, Some("vier".into()), Some("Mathe".into())).unwrap();
    let card = core.card(a.clone()).unwrap();
    assert_eq!((card.back.as_str(), card.deck.as_str()), ("vier", "Mathe"));
    core.trash_card(a).unwrap();
    assert!(core.cards_in_deck("Mathe".into()).is_empty());
}

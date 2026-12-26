use super::*;

#[test]
fn noten() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let a = core.add_grade(" Mathe ".into(), 2.0, Some(2.0), "2026-05-01".into(), Some(" Klausur ".into())).unwrap();
    core.add_grade("Mathe".into(), 3.0, None, "2026-06-01".into(), None).unwrap();
    core.add_grade("Bio".into(), 1.0, Some(0.0), "2026-06-02".into(), None).unwrap();
    assert!(core.add_grade("".into(), 2.0, None, "2026-06-02".into(), None).is_err());
    assert!(core.add_grade("Mathe".into(), 7.0, None, "2026-06-02".into(), None).is_err());
    assert!(core.add_grade("Mathe".into(), f64::NAN, None, "2026-06-02".into(), None).is_err());
    // Ohne Datum gäbe es nachts den UTC-Vortag: das Datum kommt deshalb immer von der App.
    assert!(core.add_grade("Mathe".into(), 2.0, None, " ".into(), None).is_err());

    let by = core.grades_by_subject();
    assert_eq!(by.iter().map(|s| s.subject.as_str()).collect::<Vec<_>>(), ["Bio", "Mathe"]);
    let mathe = &by[1];
    assert_eq!(mathe.average, Some(2.33)); // (2*2 + 3*1) / 3
    assert_eq!(mathe.grades[0].date, "2026-06-01");
    assert_eq!((mathe.grades[1].weight, mathe.grades[1].comment.as_str()), (2.0, "Klausur"));
    assert_eq!(by[0].grades[0].weight, 1.0);
    assert_eq!(by[0].grades[0].date, "2026-06-02");

    core.delete_grade(a).unwrap();
    assert_eq!(core.grades().len(), 2);
    assert!(core.delete_grade("x".into()).is_err());
    assert_eq!(core.grades_by_subject()[1].average, Some(3.0));
}

fn input(id: Option<String>, secs: u64) -> LearningSessionInput {
    LearningSessionInput {
        id,
        started_at: "2026-05-01T10:00:00.000Z".into(),
        ended_at: "2026-05-01T10:30:00.000Z".into(),
        duration_seconds: secs,
        segments: vec![
            TimeSegment { started_at: "2026-05-01T10:00:00.000Z".into(), ended_at: "2026-05-01T10:20:00.000Z".into() },
            TimeSegment { started_at: String::new(), ended_at: "x".into() },
        ],
        category: "cards".into(),
        subject: Some("Mathe".into()),
        subject_source: Some("deck".into()),
        source_id: Some("Mathe".into()),
    }
}

#[test]
fn lernsitzungen() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let id = core.save_learning_session(input(None, 1500)).unwrap();
    let s = core.learning_session(id.clone()).unwrap();
    assert_eq!((s.duration_seconds, s.category.as_str(), s.subject.as_deref()), (1500, "cards", Some("Mathe")));
    assert_eq!(s.segments.len(), 1); // leerer Abschnitt fällt weg
    assert!(!s.updated.is_empty());

    // Aktualisieren behält Felder, die fehlen.
    let mut again = input(Some(id.clone()), 1700);
    again.subject = None;
    core.save_learning_session(again).unwrap();
    let s = core.learning_session(id.clone()).unwrap();
    assert_eq!((s.duration_seconds, s.subject.as_deref()), (1700, Some("Mathe")));
    assert_eq!(core.learning_seconds_total(), 1700);

    let mut bad = input(None, 1);
    bad.ended_at.clear();
    assert!(core.save_learning_session(bad).is_err());

    core.delete_learning_session(id.clone()).unwrap();
    assert!(core.learning_sessions().is_empty() && core.learning_session(id).is_none());
    assert!(core.delete_learning_session("x".into()).is_err());
}

#[test]
fn tagesartikel() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let mk = |day: &str| HomeArticleInput {
        id: None,
        day: day.into(),
        title: format!("Artikel {day}"),
        body: "## Text\n\nInhalt".into(),
        topics: vec!["Mathe".into()],
        focus: Some("Analysis".into()),
        sources: vec![
            ArticleSource { id: "p1".into(), title: "Notiz".into(), archived: false },
            ArticleSource { id: "p2".into(), title: "Alt".into(), archived: true },
        ],
    };
    let a = core.save_home_article(mk("2026-05-01")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    let b = core.save_home_article(mk("2026-05-02")).unwrap();
    let list = core.home_articles(0);
    assert_eq!((list[0].id.as_str(), list[1].id.as_str()), (b.as_str(), a.as_str()));
    assert_eq!(core.home_articles(1).len(), 1);
    let first = core.home_article(a.clone()).unwrap();
    assert_eq!((first.topics.as_slice(), first.focus.as_deref()), (["Mathe".to_owned()].as_slice(), Some("Analysis")));
    assert!(first.sources[1].archived && !first.sources[0].archived);
    assert_eq!(first.read_at, None);

    core.mark_home_article_read(a.clone()).unwrap();
    let read = core.home_article(a.clone()).unwrap();
    assert!(read.read_at.is_some());
    assert_eq!(read.created, first.created);
    assert!(read.updated > first.updated);
    // Bearbeiten behält Anlagezeit und Gelesen-Stempel.
    let mut edit = mk("2026-05-01");
    edit.id = Some(a.clone());
    edit.title = "Neu".into();
    core.save_home_article(edit).unwrap();
    let edited = core.home_article(a).unwrap();
    assert_eq!((edited.title.as_str(), edited.created.as_str()), ("Neu", first.created.as_str()));
    assert_eq!(edited.read_at, read.read_at);
    assert!(core.mark_home_article_read("x".into()).is_err());
    let mut empty = mk("2026-05-03");
    empty.body = "  ".into();
    assert!(core.save_home_article(empty).is_err());
}

#[test]
fn lernzeit_auswertung() {
    let core = ImpalaCore::open_in_memory().unwrap();

    let sid = core
        .save_learning_session(LearningSessionInput {
            id: None,
            started_at: "2026-11-04T10:00:00.000Z".into(),
            ended_at: "2026-11-04T10:30:00.000Z".into(),
            duration_seconds: 1800,
            segments: vec![TimeSegment {
                started_at: "2026-11-04T10:00:00.000Z".into(),
                ended_at: "2026-11-04T10:30:00.000Z".into(),
            }],
            category: "cards".into(),
            subject: Some("Mathe".into()),
            subject_source: None,
            source_id: None,
        })
        .unwrap();

    assert_eq!(core.learning_seconds_total(), 1800);
    let sessions = core.learning_sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].id, sid);

    let merged = learning_time_merged_seconds(sessions.clone());
    assert_eq!(merged, 1800);

    let ref_ms = impala_srs::Timestamp::parse_iso("2026-11-04T12:00:00.000Z").unwrap().millis();
    let totals = core.learning_totals(ref_ms, crate::zone::utc());
    assert_eq!(totals.get("2026-11-04").copied(), Some(1800));

    let start = impala_srs::Timestamp::parse_iso("2026-11-04T10:00:00.000Z").unwrap().millis();
    let areas = core.learning_category_seconds(start, start + 1);
    assert_eq!(areas.into_iter().collect::<Vec<_>>(), [("cards".to_owned(), 1800)]);
    assert!(core.learning_category_seconds(start - 1, start).is_empty());

    let week = learning_time_week_data(totals.clone(), ref_ms, 0, crate::zone::utc());
    assert_eq!(week.len(), 7);
    // Mittwoch ist Index 2 (Mo=0, Di=1, Mi=2)
    assert_eq!(week[2], 1800);

    let streak = learning_time_streak_days(totals, ref_ms, crate::zone::utc());
    assert_eq!(streak, 1);

    assert_eq!(learning_time_normalize_goal(20), 300);
    assert_eq!(learning_time_normalize_goal(120), 120);
    assert_eq!(learning_time_cycle_goal(120), 300);

    let nudge = learning_time_home_nudge(1, 1800, 1800, 300, 15);
    assert_eq!(nudge, HomeNudgeInfo::TodayProgress { minutes: 30 });
    let text = learning_time_home_nudge_text(1, 1800, 1800, 300, 15);
    assert_eq!(text, " Heute schon 30 Min gelernt.");
}

#[test]
fn tagesartikel_prompt_und_parser() {
    use super::extras::{ArticleNoteItem, build_article_prompt, parse_article_response};
    let notes = vec![
        ArticleNoteItem { id: "p1".into(), title: "Zeigerdiagramm".into(), text: "Komplexe Amplitude.".into(), archived: false },
        ArticleNoteItem { id: "p2".into(), title: "Alte Mitschrift".into(), text: "Grundlagen.".into(), archived: true },
    ];
    let built = build_article_prompt(
        Some("Elektrotechnik".into()),
        Some("Sonstiges".into()),
        vec!["Ohmscher Widerstand".into()],
        notes,
    );
    assert_eq!(built.system, impala_model::kleinteile::ARTICLE_SYSTEM_PROMPT);
    assert_eq!(built.topics, vec!["Elektrotechnik"]);
    assert!(built.prompt.contains("über: Elektrotechnik.\n"));
    assert!(built.prompt.contains("--- Notiz: Zeigerdiagramm ---\nKomplexe Amplitude."));
    assert!(built.prompt.contains("--- Archivierte Notiz: Alte Mitschrift ---\nGrundlagen."));
    assert!(built.prompt.contains("Frühere Artikel hießen „Ohmscher Widerstand“"));

    let parsed = parse_article_response("# Wechselstrom\n\nText body.\n".into(), "Fallback".into()).unwrap();
    assert_eq!(parsed.title, "Wechselstrom");
    assert_eq!(parsed.body, "Text body.");

    let no_heading = parse_article_response("Nur Text ohne Titel.".into(), "Fallback".into()).unwrap();
    assert_eq!(no_heading.title, "Fallback");
    assert_eq!(no_heading.body, "Nur Text ohne Titel.");

    assert!(parse_article_response("   \n\t ".into(), "Fallback".into()).is_none());
}

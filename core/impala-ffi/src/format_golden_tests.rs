//! Formatbeleg für den Umbau der Hülle (docs/FFI-ZIELBILD.md): Ein fester Ablauf ruft möglichst
//! jede schreibende Methode einmal auf; die entstandenen Events (Art + Payload) müssen Byte für Byte
//! der Datei `tests/golden/ffi-events.json` entsprechen. Zufällige IDs und Zeitstempel werden dafür
//! durch Platzhalter ersetzt (`<id:N>` in Reihenfolge des ersten Auftretens, `<zeit>`).
//!
//! Neu schreiben (nur bei gewollter Formatänderung): `IMPALA_GOLDEN=schreiben cargo test -p impala-ffi format_golden`.

use std::collections::HashMap;

use impala_storage::StorageExt;
use serde_json::Value;

use crate::ImpalaCore;
use crate::chats::{ChatData, ChatMessage};
use crate::database::DbColumn;
use crate::decks::{DeckConfig, LeechAction};
use crate::heft::{HeftShape, HeftStroke, HeftText};
use crate::heft_items::{HeftChange, HeftSelection};
use crate::study_records::{ArticleSource, HomeArticleInput, LearningSessionInput, TimeSegment};

const GOLDEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/ffi-events.json");

fn stroke(id: &str, x: f32) -> HeftStroke {
    HeftStroke {
        id: id.into(),
        tool: "pen".into(),
        color: "#1f2937".into(),
        size: 3.0,
        points: vec![x, 10.0, 0.5, x + 5.0, 12.0, 0.6, x + 10.0, 15.0, 0.7],
        shape: None,
    }
}

/// Der Ablauf: Seiten, Workspaces, Einstellungen, Karten, Stapel, Lernstand, Chats, Oberfläche,
/// Daily Notes, Datenbank-Seiten, Fächer, Heft-Regal und Heft-Bearbeitung.
fn run_workflow(core: &ImpalaCore) {
    let ok = |r: Result<(), crate::CoreError>| r.unwrap();

    // Seiten
    let root = core.create_page("Mathe".into(), "Analysis ==Grenzwert==".into(), None, None).unwrap();
    let child = core.create_page("Integrale".into(), "Riemann".into(), Some(root.clone()), None).unwrap();
    ok(core.update_page(child.clone(), Some("Integrale II".into()), Some("Riemann-Summe".into())));
    let ws = core.create_workspace("Uni".into()).unwrap();
    let dup = core.duplicate_page(child.clone(), None, None).unwrap();
    ok(core.move_page(dup.clone(), Some(root.clone()), Some(0)));
    ok(core.move_page_to_workspace(dup.clone(), ws));
    ok(core.archive_page(dup.clone()));
    ok(core.unarchive_page(dup.clone()));
    ok(core.trash_page(dup.clone()));
    ok(core.restore_page(dup.clone()));
    ok(core.trash_page(dup.clone()));
    core.empty_page_trash().unwrap();
    let gone = core.create_page("Weg".into(), String::new(), None, None).unwrap();
    ok(core.delete_page_forever(gone));
    ok(core.update_settings(r#"{"theme":"dark","relatedPages":false}"#.into()));
    ok(core.set_page_subject(root.clone(), Some("Mathematik".into())));
    ok(core.set_page_db(root.clone(), Some(vec![DbColumn { name: "Status".into(), kind: "text".into() }])));
    ok(core.set_page_prop(child.clone(), "Status".into(), "offen".into()));
    core.open_daily_note("2026-12-10".into(), "10. Dezember".into()).unwrap();
    ok(core.set_ui_tabs(vec![root.clone(), child.clone()], Some(child.clone())));
    ok(core.set_tree_open(root.clone(), true));

    // Karten und Stapel
    let deck = core.create_deck("Mathe".into()).unwrap();
    core.create_deck("Mathe::Analysis".into()).unwrap();
    let c1 = core
        .create_card("Was ist ein Integral?".into(), "Fläche".into(), Some(deck.clone()), Some(root.clone()))
        .unwrap();
    let c2 = core.create_card("Ableitung von x²".into(), "2x".into(), Some("Mathe::Analysis".into()), None).unwrap();
    ok(core.update_card(c1.clone(), None, Some("Fläche unter der Kurve".into()), None));
    ok(core.review_card(c1.clone(), 3, Default::default(), false, 0).map(|_| ()));
    core.undo_review().unwrap();
    ok(core.review_card(c2.clone(), 4, Default::default(), false, 0).map(|_| ()));
    ok(core.set_card_suspended(c2.clone(), true));
    ok(core.set_card_suspended(c2.clone(), false));
    ok(core.reset_card(c2.clone()));
    ok(core.archive_card(c2.clone()));
    ok(core.unarchive_card(c2.clone()));
    ok(core.trash_card(c2.clone()));
    ok(core.restore_card(c2.clone()));
    ok(core.trash_card(c2.clone()));
    core.empty_card_trash().unwrap();
    core.create_cloze_cards("Die {{c1::Ableitung}} von {{c2::x²}}".into(), Some(deck.clone()), None).unwrap();
    core.cards_from_highlights(root.clone(), Some(deck.clone())).unwrap();
    let renamed = core.rename_deck("Mathe::Analysis".into(), "Mathe::Ana".into()).unwrap();
    let copy = core.duplicate_deck(renamed.clone()).unwrap();
    let copy = core.move_deck(copy, None).unwrap();
    ok(core.reorder_decks(vec![copy.clone(), deck.clone()]));
    ok(core.archive_deck(copy.clone()));
    ok(core.unarchive_deck(copy.clone()));
    ok(core.trash_deck(copy.clone()));
    ok(core.restore_deck(copy.clone()));
    ok(core.trash_deck(copy.clone()));
    ok(core.delete_deck(copy));
    let conf = DeckConfig { new_per_day: 15, rev_per_day: 150, leech_threshold: 6, leech_action: LeechAction::Mark };
    ok(core.set_deck_config(Some(deck.clone()), conf));
    ok(core.reset_deck_config(Some(deck)));

    // Lernstand, Startseite, Chats
    let grade = core.add_grade("Mathe".into(), "1,7".into(), "2".into(), "2026-12-01".into(), "Klausur".into()).unwrap();
    ok(core.delete_grade(grade));
    let session = core
        .save_learning_session(LearningSessionInput {
            id: None,
            started_at: "2026-12-10T08:00:00.000Z".into(),
            ended_at: "2026-12-10T08:30:00.000Z".into(),
            duration_seconds: 1800,
            segments: vec![TimeSegment {
                started_at: "2026-12-10T08:00:00.000Z".into(),
                ended_at: "2026-12-10T08:30:00.000Z".into(),
            }],
            category: "lernen".into(),
            subject: Some("Mathematik".into()),
            subject_source: Some("manual".into()),
            source_id: None,
        })
        .unwrap();
    ok(core.delete_learning_session(session));
    let article = core
        .save_home_article(HomeArticleInput {
            id: None,
            day: "2026-12-10".into(),
            title: "Grenzwerte".into(),
            body: "Ein kurzer Artikel.".into(),
            topics: vec!["Analysis".into()],
            focus: Some("Wiederholung".into()),
            sources: vec![ArticleSource { id: root.clone(), title: "Mathe".into(), archived: false }],
        })
        .unwrap();
    ok(core.mark_home_article_read(article));
    let msg = |role: &str, content: &str| ChatMessage {
        mid: None,
        role: role.into(),
        content: Some(content.into()),
        model: None,
        reasoning: None,
        name: None,
        detail: None,
        error: None,
        summary: None,
        undone: None,
        question: None,
        options: None,
        answered: None,
        answer: None,
        image: None,
        extra_json: "{}".into(),
    };
    let chat = core
        .save_chat(ChatData {
            id: "chat-1".into(),
            title: "Frage".into(),
            created: "2026-12-10T09:00:00.000Z".into(),
            updated: "2026-12-10T09:00:00.000Z".into(),
            messages: vec![msg("user", "Was ist ein Integral?"), msg("assistant", "Eine Fläche.")],
        })
        .unwrap();
    ok(core.delete_chat(chat));

    // Heft-Regal
    let heft = core.create_heft("Analysis".into(), None, None).unwrap();
    let folder = core.heft_folder_create("Semester 3".into(), None).unwrap();
    let sub = core.heft_folder_create("Woche 1".into(), Some(folder.clone())).unwrap();
    ok(core.heft_folder_move(sub.clone(), None, Some(1.0)));
    ok(core.heft_move_to_folder(heft.clone(), Some(folder), Some(0.0)));
    ok(core.heft_folder_delete(sub));

    // Heft bearbeiten
    let p0 = core.heft_page_ids(heft.clone())[0].clone();
    let p1 = core.heft_add_page(heft.clone(), None, Some("grid".into())).unwrap();
    core.heft_commit_strokes(heft.clone(), p0.clone(), vec![stroke("s1", 10.0), stroke("s2", 40.0)], vec![]).unwrap();
    core.heft_commit_strokes(heft.clone(), p0.clone(), vec![stroke("s3", 80.0)], vec!["s2".into()]).unwrap();
    core.heft_set_strokes(heft.clone(), p0.clone(), vec![stroke("s1", 12.0)]).unwrap();
    let rect = HeftShape::Rect { x1: 100.0, y1: 100.0, x2: 200.0, y2: 160.0, angle: 0.0 };
    core.heft_add_shape(heft.clone(), p0.clone(), "#dc2626".into(), 2.0, rect).unwrap();
    core.heft_move_strokes(heft.clone(), p0.clone(), vec!["s1".into()], 5.0, 5.0).unwrap();
    core.heft_style_strokes(heft.clone(), p0.clone(), vec!["s3".into()], Some("#2563eb".into()), Some(4.0)).unwrap();
    let text = core
        .heft_add_text(heft.clone(), p0.clone(), "Notiz".into(), 300.0, 50.0, Some(120.0), None, Some(16.0))
        .unwrap()
        .ids[0]
        .clone();
    core.heft_set_text(
        heft.clone(),
        p0.clone(),
        HeftText {
            id: text.clone(),
            text: "Notiz 2".into(),
            x: 310.0,
            y: 55.0,
            w: Some(120.0),
            h: None,
            color: Some("#111827".into()),
            size: Some(18.0),
        },
    )
    .unwrap();
    let image = core
        .heft_add_image(
            heft.clone(),
            p0.clone(),
            vec![137, 80, 78, 71, 1],
            "image/png".into(),
            20.0,
            200.0,
            100.0,
            80.0,
        )
        .unwrap()
        .ids[0]
        .clone();
    core.heft_set_image_frame(heft.clone(), p0.clone(), image.clone(), 25.0, 205.0, 110.0, 90.0).unwrap();
    core.heft_set_image_text(heft.clone(), p0.clone(), image.clone(), "Skizze".into()).unwrap();
    let sel = HeftSelection {
        strokes: vec!["s1".to_owned(), "s3".to_owned()],
        images: vec![image.clone()],
        texts: vec![text.clone()],
    };
    core.heft_move_lasso(heft.clone(), p0.clone(), sel.clone(), 3.0, 4.0).unwrap();
    core.heft_scale_lasso(heft.clone(), p0.clone(), sel.clone(), 0.0, 0.0, 1.5).unwrap();
    let rotated = core.heft_rotate_lasso(heft.clone(), p0.clone(), sel.clone(), 50.0, 50.0, 0.5).unwrap();
    core.heft_apply_ops(heft.clone(), rotated.undo).unwrap();
    let copies = core.heft_duplicate_lasso(heft.clone(), p0.clone(), sel).unwrap();
    core.heft_delete_lasso(heft.clone(), p0.clone(), copies.selection).unwrap();
    core.heft_apply(
        heft.clone(),
        vec![
            HeftChange::AddStroke { page: p1.clone(), stroke: stroke("s9", 60.0) },
            HeftChange::SetPaper { page: p1.clone(), paper: "dots".into() },
        ],
    )
    .unwrap();
    core.heft_set_paper(heft.clone(), p1.clone(), "lined".into()).unwrap();
    core.heft_set_page_text(heft.clone(), p1.clone(), "Handschrift".into()).unwrap();
    core.heft_record_ocr(heft.clone(), p0.clone(), "s1 s3".into(), None, "test".into(), None).unwrap();
    let snapshot = core.heft_snapshot(heft.clone()).unwrap();
    core.heft_move_page(heft.clone(), p1.clone(), 0).unwrap();
    core.heft_restore(heft.clone(), snapshot).unwrap();
    core.heft_remove_texts(heft.clone(), p0.clone(), vec![text]).unwrap();
    core.heft_remove_images(heft.clone(), p0.clone(), vec![image]).unwrap();
    core.heft_add_background_page(
        heft.clone(),
        Some(1),
        vec![137, 80, 78, 71, 2],
        "image/png".into(),
        800.0,
        1100.0,
        Some("Blatt 1".into()),
    )
    .unwrap();
    ok(core.heft_remove_page(heft, p1));
    core.delete_all_cards().unwrap();
}

/// Ersetzt UUIDs (auch in `img:…`, `cover:…`) durch `<id:N>` und ISO-Zeitstempel durch `<zeit>`.
struct Norm(HashMap<String, usize>);

fn is_uuid(s: &[u8]) -> bool {
    s.len() == 36
        && s.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

fn is_time(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 19
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b'T'
        && b[13] == b':'
        && b[..4].iter().all(u8::is_ascii_digit)
}

impl Norm {
    fn text(&mut self, s: &str) -> String {
        if is_time(s) {
            return "<zeit>".into();
        }
        let b = s.as_bytes();
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        while i < b.len() {
            if i + 36 <= b.len() && is_uuid(&b[i..i + 36]) {
                let next = self.0.len();
                let n = *self.0.entry(s[i..i + 36].to_owned()).or_insert(next);
                out.push_str(&format!("<id:{n}>"));
                i += 36;
            } else {
                let ch = s[i..].chars().next().unwrap_or_default();
                out.push(ch);
                i += ch.len_utf8().max(1);
            }
        }
        out
    }

    fn value(&mut self, v: &Value) -> Value {
        match v {
            Value::String(s) => Value::String(self.text(s)),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.value(x)).collect()),
            // `key` der Handschrift-Erkennung ist ein Prüfwert über Strich-IDs (zufällig).
            Value::Object(o) => Value::Object(
                o.iter()
                    .map(|(k, x)| {
                        let x = if k == "key" && x.is_string() { Value::from("<schlüssel>") } else { self.value(x) };
                        (self.text(k), x)
                    })
                    .collect(),
            ),
            // Millisekunden-Zeitstempel (z. B. `order` = Date.now()).
            Value::Number(n) if n.as_f64().is_some_and(|f| f >= 1e12) => Value::from("<ms>"),
            other => other.clone(),
        }
    }
}

/// Events des Kerns als normalisierter, stabiler JSON-Text (`[{ kind, payload }, …]` in Log-Reihenfolge).
fn recorded(core: &ImpalaCore) -> String {
    // Rohes Log (nicht der Export: der verdichtet ersetzte Events weg).
    let log = core.lock().storage.all_events().unwrap();
    let mut norm = Norm(HashMap::new());
    let events: Vec<Value> = log
        .iter()
        .map(|ev| {
            let kind = ev.get("type").or_else(|| ev.get("kind")).cloned().unwrap_or(Value::Null);
            let payload = norm.value(ev.get("payload").unwrap_or(&Value::Null));
            serde_json::json!({ "kind": kind, "payload": payload })
        })
        .collect();
    serde_json::to_string_pretty(&events).unwrap() + "\n"
}

#[test]
fn format_golden_ereignisse_bleiben_gleich() {
    let core = ImpalaCore::open_in_memory().unwrap();
    run_workflow(&core);
    let got = recorded(&core);
    if std::env::var("IMPALA_GOLDEN").as_deref() == Ok("schreiben") {
        std::fs::create_dir_all(std::path::Path::new(GOLDEN).parent().unwrap()).unwrap();
        std::fs::write(GOLDEN, &got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(GOLDEN)
        .expect("tests/golden/ffi-events.json fehlt: mit IMPALA_GOLDEN=schreiben erzeugen")
        .replace("\r\n", "\n");
    if got != want {
        let line = got.lines().zip(want.lines()).position(|(a, b)| a != b).map_or(0, |i| i + 1);
        let neu = concat!(env!("CARGO_MANIFEST_DIR"), "/../target/ffi-events.neu.json");
        let _ = std::fs::write(neu, &got);
        panic!(
            "Event-Format weicht ab (erste Abweichung in Zeile {line}); neuer Stand: core/target/ffi-events.neu.json"
        );
    }
}

#[test]
fn format_golden_ist_deterministisch() {
    let a = ImpalaCore::open_in_memory().unwrap();
    let b = ImpalaCore::open_in_memory().unwrap();
    run_workflow(&a);
    run_workflow(&b);
    assert_eq!(recorded(&a), recorded(&b));
}

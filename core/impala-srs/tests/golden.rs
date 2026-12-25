//! Vergleich mit dem letzten JS-Stand (eingefrorene Golden-Files; die PWA rechnet seit dem Umbau nur noch in Rust).

use impala_srs::*;
use serde_json::Value;

fn load(name: &str) -> Value {
    let path = format!("{}/tests/golden/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Alte Lernstände (FSRS-5, letzte JS-Fassung) bleiben lesbar, Lernschritte und Zähler laufen wie
/// früher. Abweichung: Stabilität, Schwierigkeit und Tages-Abstände rechnet jetzt FSRS-7.
#[test]
fn alte_lernstaende_laufen_mit_fsrs7_weiter() {
    let cases = load("sequences.json");
    let plan = Plan::from_settings(None);
    let mut steps = 0;
    for (n, case) in cases.as_array().unwrap().iter().enumerate() {
        let mut before: Srs = serde_json::from_value(case["start"].clone()).unwrap();
        for (k, step) in case["steps"].as_array().unwrap().iter().enumerate() {
            let now = Timestamp::parse_iso(step["now"].as_str().unwrap()).unwrap();
            let rating = Rating::from_grade(step["grade"].as_f64().unwrap());
            let ours = before.rate(&plan, Vec::new, rating, now, Fuzz::Off);
            let js: Srs = serde_json::from_value(step["after"].clone()).unwrap();
            let at = format!("Folge {n}, Schritt {k}: {ours:?}");
            assert_eq!(
                (ours.state, ours.reps, ours.lapses, ours.step, ours.last),
                (js.state, js.reps, js.lapses, js.step, js.last),
                "{at}"
            );
            assert_eq!(ours.extra, js.extra, "{at}");
            if js.state == CardState::Review {
                let days = ours.due.days_since(now);
                assert!((1.0..=36_500.0).contains(&days) && days.fract() == 0.0, "{at}");
            } else {
                assert_eq!(ours.due, js.due, "{at}");
            }
            assert!(ours.stability >= 0.1 && (1.0..=10.0).contains(&ours.difficulty), "{at}");
            before = js;
            steps += 1;
        }
    }
    assert!(steps > 1500, "{steps}");
}

#[test]
fn intervall_texte_wie_js() {
    for i in load("functions.json")["ivl"].as_array().unwrap() {
        assert_eq!(format_interval(i[0].as_f64().unwrap()), i[1].as_str().unwrap(), "{i}");
    }
}

#[test]
fn cloze_wie_js() {
    let g = load("cloze.json");
    for s in g["sentences"].as_array().unwrap() {
        let text = s["text"].as_str().unwrap();
        let want_indexes: Vec<u32> =
            s["indexes"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u32).collect();
        assert_eq!(cloze::indexes(text), want_indexes, "indexes für {text:?}");

        for (idx_str, want_front) in s["front"].as_object().unwrap() {
            let idx: u32 = idx_str.parse().unwrap();
            assert_eq!(cloze::front(text, idx), want_front.as_str().unwrap(), "front({idx}) für {text:?}");
        }

        for (idx_str, want_back) in s["back"].as_object().unwrap() {
            let idx: u32 = idx_str.parse().unwrap();
            assert_eq!(cloze::back(text, idx), want_back.as_str().unwrap(), "back({idx}) für {text:?}");
        }

        let want_recall = s["recall"].as_object();
        let actual_recall = cloze::cloze_recall(text);
        match (want_recall, actual_recall) {
            (None, None) => {}
            (Some(w), Some(a)) => {
                assert_eq!(a.question, w["question"].as_str().unwrap());
                let want_ans: Vec<&str> =
                    w["answers"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
                assert_eq!(a.answers, want_ans);
            }
            _ => panic!("recall mismatch für {text:?}"),
        }
    }

    for w in g["wraps"].as_array().unwrap() {
        let text = w["text"].as_str().unwrap();
        let a = w["a"].as_u64().unwrap() as u32;
        let b = w["b"].as_u64().unwrap() as u32;
        let exp = &w["expected"];
        let res = cloze::wrap_cloze(text, a, b);
        assert_eq!(res.text, exp["text"].as_str().unwrap());
        assert_eq!(res.cursor, exp["cursor"].as_u64().unwrap() as u32);
    }

    for h in g["highlights"].as_array().unwrap() {
        let input = h["input"].as_str().unwrap();
        let want = h["output"].as_str();
        assert_eq!(cloze::highlights_to_cloze(input).as_deref(), want);
    }

    for st in g["strips"].as_array().unwrap() {
        let input = st["input"].as_str().unwrap();
        let want = st["output"].as_str().unwrap();
        assert_eq!(cloze::strip_line_prefix(input), want);
    }
}

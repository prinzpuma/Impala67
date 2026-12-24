//! Laufzeit der Seitenkarte mit 3000 Seiten: `cargo run -p impala-karte --example bench --profile native`
use std::time::Instant;

use impala_model::{LogEvent, Model};
use serde_json::json;

fn main() {
    let words = ["Analyse", "Funktion", "Reihe", "Matrix", "Vektor", "Kraft", "Energie", "Zelle", "Atom", "Molekül"];
    let events: Vec<LogEvent> = (0..3000usize)
        .map(|i| {
            let parent = match i {
                0..60 => None,
                60..500 => Some(format!("p{}", i % 60)),
                500..2900 => Some(format!("p{}", i % 500)),
                _ => None,
            };
            let text =
                format!("Lorem ipsum {} {} {} {} ", words[i % 10], words[i * 7 % 10], i * 31 % 3000, i).repeat(60);
            let title = format!("{} {} {i}", words[i % 10], words[i * 7 % 10]);
            Model::local_event(
                "pageCreate",
                json!({ "id": format!("p{i}"), "title": title, "parentId": parent, "content": text }),
                &format!("e{i}"),
                "2026-01-01T00:00:00.000Z",
            )
        })
        .collect();
    let mut model = Model::new();
    for ev in events {
        model.apply_local(ev);
    }
    for _ in 0..3 {
        let t = Instant::now();
        let map = impala_karte::page_map(model.state()).expect("Karte");
        println!(
            "{:.1} ms, {} Orte, {} Wege, {:?}",
            t.elapsed().as_secs_f64() * 1e3,
            map.nodes.len(),
            map.edges.len(),
            map.size
        );
    }
}

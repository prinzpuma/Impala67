//! Verweise zwischen Seiten nach der Regel der Rückverweise (`impala_markdown::links_to`): Der Text
//! einer Seite erwähnt den Titel einer anderen.

use impala_markdown::has_backlinks;
use impala_model::Page;

/// Paare `(von, nach)` als Indizes in `pages`, ohne Selbstbezug und je Paar einmal.
///
/// Alle Titel in einem Durchgang je Text, vorgefiltert über die ersten drei Bytes: Jeden Titel einzeln
/// in jedem Text zu suchen dauerte bei 3000 Seiten Sekunden.
pub fn mentions(pages: &[&Page]) -> Vec<(u32, u32)> {
    const SLOTS: usize = 1 << 15;
    let slot = |b: &[u8]| {
        let key = u32::from(b[0]) | u32::from(b[1]) << 8 | u32::from(b[2]) << 16;
        (key.wrapping_mul(0x9e37_79b1) >> 17) as usize % SLOTS
    };
    let titles: Vec<String> = pages.iter().map(|p| p.title().to_lowercase()).collect();
    let mut long: Vec<Vec<u32>> = vec![Vec::new(); SLOTS];
    let mut short = Vec::new();
    for (i, title) in titles.iter().enumerate().filter(|(i, _)| has_backlinks(pages[*i].title())) {
        if title.len() >= 3 {
            long[slot(title.as_bytes())].push(i as u32);
        } else {
            short.push(i as u32);
        }
    }
    let mut found = Vec::new();
    // Letzte Seite, die den Titel erwähnt hat: jedes Paar nur einmal.
    let mut last = vec![u32::MAX; pages.len()];
    for (from, page) in pages.iter().enumerate() {
        let from = from as u32;
        let text = page.content().to_lowercase();
        let mut hit = |to: u32| {
            if to != from && last[to as usize] != from {
                last[to as usize] = from;
                found.push((from, to));
            }
        };
        let bytes = text.as_bytes();
        for (at, window) in bytes.windows(3).enumerate() {
            for &to in &long[slot(window)] {
                if bytes[at..].starts_with(titles[to as usize].as_bytes()) {
                    hit(to);
                }
            }
        }
        for &to in &short {
            if text.contains(&titles[to as usize]) {
                hit(to);
            }
        }
    }
    found
}

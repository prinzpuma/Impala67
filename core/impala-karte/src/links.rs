//! Verweise zwischen Seiten nach der Regel der Rückverweise (`impala_markdown::links_to`): Der Text
//! einer Seite erwähnt den Titel einer anderen.

use impala_markdown::has_backlinks;
use impala_model::Page;
use impala_sort::SortExt;

/// Paare `(von, nach)` als Indizes in `pages`, ohne Selbstbezug und je Paar einmal.
///
/// Alle Titel in einem Durchgang je Text: Jeden Titel einzeln in jedem Text zu suchen dauerte bei
/// 3000 Seiten Sekunden.
pub fn mentions(pages: &[&Page]) -> Vec<(u32, u32)> {
    let titles: Vec<String> = pages.iter().map(|p| p.title().to_lowercase()).collect();
    let named = || (0..pages.len() as u32).filter(|&i| has_backlinks(pages[i as usize].title()));
    let index = Titles::new(&titles, named().filter(|&i| titles[i as usize].len() >= PREFIX));
    let short: Vec<u32> = named().filter(|&i| titles[i as usize].len() < PREFIX).collect();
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
        for at in 0..text.len().saturating_sub(PREFIX - 1) {
            index.starting(&text.as_bytes()[at..], &mut hit);
        }
        short.iter().filter(|&&to| text.contains(&titles[to as usize])).for_each(|&to| hit(to));
    }
    found
}

const PREFIX: usize = 3;
const SLOTS: usize = 1 << 15;

/// Titel nach ihren ersten drei Bytes, je Fach alphabetisch.
struct Titles<'a> {
    slots: Vec<Vec<(&'a [u8], u32)>>,
}

impl<'a> Titles<'a> {
    fn new(titles: &'a [String], ids: impl Iterator<Item = u32>) -> Self {
        let mut slots = vec![Vec::new(); SLOTS];
        for id in ids {
            let title = titles[id as usize].as_bytes();
            slots[slot(title)].push((title, id));
        }
        slots.iter_mut().filter(|s| s.len() > 1).for_each(|s| s.sort_small());
        Self { slots }
    }

    /// Alle Titel, mit denen `text` beginnt.
    fn starting(&self, text: &[u8], hit: &mut impl FnMut(u32)) {
        let mut list = self.slots[slot(text)].as_slice();
        let mut key = text;
        // Der größte Titel ≤ `key` passt, oder jeder passende ist höchstens so lang wie beider gemeinsamer Anfang.
        while key.len() >= PREFIX {
            list = &list[..list.partition_point(|(t, _)| *t <= key)];
            let Some(&(title, id)) = list.last() else { return };
            let same = title.iter().zip(key).take_while(|(a, b)| a == b).count();
            if same == title.len() {
                hit(id);
                list = &list[..list.len() - 1];
            } else {
                key = &key[..same];
            }
        }
    }
}

fn slot(b: &[u8]) -> usize {
    let key = u32::from(b[0]) | u32::from(b[1]) << 8 | u32::from(b[2]) << 16;
    key.wrapping_mul(0x9e37_79b1) as usize >> 17 & (SLOTS - 1)
}

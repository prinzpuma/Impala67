//! Seitenkarte: Oberste Seiten sind Inseln, ihre Unterordner Gebiete, Erwähnungen die Wege.

use std::collections::HashMap;

use impala_model::query::sort_key_of;
use impala_model::{Page, State};
use impala_sort::SortExt;

use crate::layout::{Area, Island, Link, arrange};
use crate::text::wrap;
use crate::topics::color;
use crate::{Kind, LinkKind, Map, Node, links};

/// Alle aktiven Seiten; `None` ohne Seiten.
pub fn page_map(state: &State) -> Option<Map> {
    let mut pages = state.active_pages();
    pages.sort_small_by(|a, b| sort_key_of(a).total_cmp(&sort_key_of(b)));
    if pages.is_empty() {
        return None;
    }
    let index: HashMap<&str, usize> = pages.iter().enumerate().map(|(i, p)| (p.id(), i)).collect();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); pages.len()];
    let mut roots = Vec::new();
    for (i, p) in pages.iter().enumerate() {
        match p.parent().and_then(|id| index.get(id)) {
            Some(&parent) if parent != i => children[parent].push(i),
            _ => roots.push(i),
        }
    }
    let mentions = links::mentions(&pages);
    let mut degree = vec![0u32; pages.len()];
    for &(a, b) in &mentions {
        degree[a as usize] += 1;
        degree[b as usize] += 1;
    }
    let node = |i: usize| page_node(pages[i], degree[i]);
    let area = |head: Option<usize>, id: String, name: String, rest: Vec<usize>| Area {
        id,
        name,
        value: 0.5,
        nodes: head.into_iter().chain(rest).map(node).collect(),
    };

    let mut used = [0; 8];
    let mut islands = Vec::new();
    let mut single = Vec::new();
    for root in roots {
        if children[root].is_empty() {
            single.push(root);
            continue;
        }
        let (folders, leaves): (Vec<usize>, Vec<usize>) =
            children[root].iter().partition(|&&c| !children[c].is_empty());
        let mut areas = vec![area(Some(root), format!("{}:", pages[root].id()), String::new(), leaves)];
        for f in folders {
            areas.push(area(Some(f), pages[f].id().to_owned(), title(pages[f]), below(f, &children)));
        }
        let name = title(pages[root]);
        let color = color(&name, &mut used);
        islands.push(Island { id: pages[root].id().to_owned(), name, color, value: 0.5, areas });
    }
    if !single.is_empty() {
        let (hefte, notes): (Vec<usize>, Vec<usize>) = single.iter().partition(|&&i| pages[i].is_heft());
        islands.push(Island {
            id: "single".into(),
            name: "Einzelne Seiten".into(),
            color: 0,
            value: 0.5,
            areas: vec![
                area(None, "single:notes".into(), "Notizen".into(), notes),
                area(None, "single:hefte".into(), "Hefte".into(), hefte),
            ],
        });
    }
    let links: Vec<Link> = mentions
        .iter()
        .map(|&(a, b)| Link { a: pages[a as usize].id(), b: pages[b as usize].id(), kind: LinkKind::Mention })
        .collect();
    Some(arrange(islands, &links)).filter(|m| !m.nodes.is_empty())
}

/// Alle Seiten unter `root`, je Ebene in ihrer Reihenfolge.
fn below(root: usize, children: &[Vec<usize>]) -> Vec<usize> {
    let mut out = children[root].clone();
    let mut at = 0;
    while at < out.len() {
        out.extend(&children[out[at]]);
        at += 1;
    }
    out
}

fn title(p: &Page) -> String {
    let t = p.title().trim();
    if t.is_empty() { "Ohne Titel".into() } else { t.to_owned() }
}

fn page_node(p: &Page, degree: u32) -> Node {
    let title = title(p);
    Node {
        id: p.id().to_owned(),
        lines: wrap(&title),
        title,
        description: String::new(),
        x: 0.0,
        y: 0.0,
        r: (10.0 + (degree as f32).sqrt() * 2.0).min(22.0),
        kind: if p.is_heft() { Kind::Heft } else { Kind::Note },
        area: 0,
        island: 0,
        value: 0.0,
        cards: 0,
        rated: 0,
        due: 0,
        deck: None,
    }
}

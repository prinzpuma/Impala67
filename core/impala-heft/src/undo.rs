//! Umkehr-Operationen für Rückgängig/Wiederholen – eine Regel für PWA (WASM), Android und iPad
//! (FFI). Der Kern hält keinen Undo-Stapel (das ist Sache der App); er liefert zu jeder Änderung
//! die Operationen, die sie zurücknehmen. Wer diese anwendet und dabei wieder die Umkehr bildet,
//! bekommt die Umkehr der Umkehr – das ist „Wiederholen“.
//!
//! Die Umkehr ist selbst ein gewöhnliches `heftOps`-Event (letzter Schreiber gewinnt), kein
//! Zurückdrehen des Logs: Auch auf einem zweiten Gerät sieht man das Rückgängig wie jede Änderung.
//!
//! `doc` muss nur die Seiten enthalten, die `ops` berühren (bei Seiten-Operationen alle Seiten).

use std::collections::{HashMap, HashSet, VecDeque};

use impala_shared::Shared;

use crate::{HeftDoc, HeftOp, HeftPage, Item, ItemKind};

/// Standard-Grenze für Rückgängig- und Wiederholen-Schritte je Heft.
pub const DEFAULT_UNDO_LIMIT: usize = 100;

/// Ergebnis eines Rückgängig- oder Wiederholen-Schritts.
#[derive(Debug, Clone, PartialEq)]
pub struct UndoStep {
    pub ops: Vec<HeftOp>,
    /// `true`, wenn Seiten hinzugefügt, entfernt oder umgeordnet wurden.
    pub structural: bool,
    /// Eindeutige IDs der berührten Seiten (in Reihenfolge des Auftretens).
    pub touched_pages: Vec<String>,
}

/// Rückgängig-/Wiederholen-Stapel eines offenen Hefts – eine Logik für PWA (WASM), Android und iPad (FFI).
/// Beide Stapel sind auf `limit` begrenzt.
#[derive(Debug, Clone)]
pub struct UndoStack {
    undo: VecDeque<Vec<HeftOp>>,
    redo: VecDeque<Vec<HeftOp>>,
    limit: usize,
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::new(DEFAULT_UNDO_LIMIT)
    }
}

impl UndoStack {
    pub fn new(limit: usize) -> Self {
        Self { undo: VecDeque::new(), redo: VecDeque::new(), limit: limit.max(1) }
    }

    /// Zeichnet eine Änderung anhand des Stands *vor* der Änderung auf (`doc_before`).
    /// Leert den Wiederholen-Stapel, sobald eine nicht-leere Umkehr entsteht.
    pub fn record(&mut self, doc_before: &HeftDoc, ops: &[HeftOp]) -> bool {
        if ops.is_empty() {
            return false;
        }
        self.record_inverse(inverse(doc_before, ops))
    }

    /// Zeichnet eine bereits berechnete Umkehr auf (z. B. je Strich trotz gebündeltem Speichern).
    /// Leert den Wiederholen-Stapel, sobald die Umkehr nicht leer ist.
    pub fn record_inverse(&mut self, inv: Vec<HeftOp>) -> bool {
        if inv.is_empty() {
            return false;
        }
        push_capped(&mut self.undo, inv, self.limit);
        self.redo.clear();
        true
    }

    /// Vorschau auf den nächsten Rückgängig- (`is_redo = false`) oder Wiederholen-Schritt (`true`),
    /// ohne den Stapel zu verändern.
    pub fn peek(&self, is_redo: bool) -> Option<&[HeftOp]> {
        let stack = if is_redo { &self.redo } else { &self.undo };
        stack.back().map(Vec::as_slice)
    }

    /// Entnimmt den nächsten Rückgängig- (`is_redo = false`) oder Wiederholen-Schritt (`true`),
    /// berechnet gegen den aktuellen Stand `doc` die Gegenrichtung und legt sie auf den anderen Stapel.
    pub fn step(&mut self, doc: &HeftDoc, is_redo: bool) -> Option<UndoStep> {
        let (from, to) = if is_redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        let ops = from.pop_back()?;
        let counter = inverse(doc, &ops);
        if !counter.is_empty() {
            push_capped(to, counter, self.limit);
        }
        Some(describe_step(ops))
    }

    /// Schließt einen bereits vorbereiteten Schritt ab, nachdem die Operationen erfolgreich angewandt wurden.
    pub fn commit_step(&mut self, is_redo: bool, counter: Vec<HeftOp>) {
        let (from, to) = if is_redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        let _ = from.pop_back();
        if !counter.is_empty() {
            push_capped(to, counter, self.limit);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}

/// Metadaten (`structural`, `touched_pages`) für eine Liste von Operationen.
pub fn describe_step(ops: Vec<HeftOp>) -> UndoStep {
    let mut structural = false;
    let mut touched_pages = Vec::new();
    for op in &ops {
        let page = match op {
            HeftOp::PageAdd { page, .. } | HeftOp::PageRemove { page } => {
                structural = true;
                Some(page.as_str())
            }
            HeftOp::PageOrder { .. } => {
                structural = true;
                None
            }
            HeftOp::Add { page, .. }
            | HeftOp::Set { page, .. }
            | HeftOp::Remove { page, .. }
            | HeftOp::PagePaper { page, .. }
            | HeftOp::PageBackground { page, .. }
            | HeftOp::Ocr { page, .. } => Some(page.as_str()),
            HeftOp::Other(_) => None,
        };
        if let Some(p) = page
            && !touched_pages.iter().any(|x: &String| x == p)
        {
            touched_pages.push(p.to_owned());
        }
    }
    UndoStep { ops, structural, touched_pages }
}

fn push_capped(stack: &mut VecDeque<Vec<HeftOp>>, entry: Vec<HeftOp>, limit: usize) {
    if stack.len() >= limit {
        stack.pop_front();
    }
    stack.push_back(entry);
}

/// Operationen, die `ops` auf `doc` zurücknehmen (in der Reihenfolge, in der sie anzuwenden sind).
///
/// Grenze: Entfernte Elemente kommen ans Ende ihrer Liste zurück – die Stapelreihenfolge
/// der Striche (z. B. Marker über Stift) kann sich dadurch ändern.
pub fn inverse(doc: &HeftDoc, ops: &[HeftOp]) -> Vec<HeftOp> {
    // Eine Operation (der Normalfall: ein Strich) braucht keine Arbeitskopie des ganzen Hefts.
    if let [op] = ops {
        return inverse_one(doc, op);
    }
    // Schneller Pfad: Alle Operationen betreffen nur Elemente derselben Seite (Lasso verschieben,
    // skalieren, drehen, umfärben, duplizieren, löschen, Undo/Redo) ohne doppelte Ziele.
    // Kein Klon des ganzen Hefts und O(N + K) statt O(TotalDoc + K·N).
    if let Some(inv) = inverse_single_page_disjoint(doc, ops) {
        return inv;
    }
    // Einzelne Seite mit überlappenden Operationen: nur diese Seite klonen, nicht alle Seiten.
    if let Some(page_id) = single_page_item_ops(ops) {
        let Some(pg) = doc.page(page_id) else { return Vec::new() };
        let mut scratch = HeftDoc { pages: vec![Shared::new(pg.clone())], ..Default::default() };
        let mut groups = Vec::with_capacity(ops.len());
        for op in ops {
            groups.push(inverse_one(&scratch, op));
            scratch.apply_op(op.clone());
        }
        return groups.into_iter().rev().flatten().collect();
    }
    let mut scratch = doc.clone();
    let mut groups = Vec::with_capacity(ops.len());
    for op in ops {
        groups.push(inverse_one(&scratch, op));
        scratch.apply_op(op.clone());
    }
    groups.into_iter().rev().flatten().collect()
}

/// Liefert die Seiten-ID, wenn alle Operationen nur Inhalte einer einzigen Seite ändern
/// (keine Seiten-Struktur-Ops `pg+`/`pg-`/`pgo`).
fn single_page_item_ops(ops: &[HeftOp]) -> Option<&str> {
    let mut page: Option<&str> = None;
    for op in ops {
        match op {
            HeftOp::Add { page: p, .. }
            | HeftOp::Set { page: p, .. }
            | HeftOp::Remove { page: p, .. }
            | HeftOp::PagePaper { page: p, .. }
            | HeftOp::PageBackground { page: p, .. }
            | HeftOp::Ocr { page: p, .. } => match page {
                None => page = Some(p.as_str()),
                Some(cur) if cur == p.as_str() => {}
                Some(_) => return None,
            },
            _ => return None,
        }
    }
    page
}

/// Schneller Pfad ohne Klon von `HeftDoc` oder `HeftPage` für disjunkte `Add`/`Set`/`Remove`-Batches
/// auf einer Seite. Gibt `None` zurück, wenn dasselbe Element mehrfach angefasst wird.
fn inverse_single_page_disjoint(doc: &HeftDoc, ops: &[HeftOp]) -> Option<Vec<HeftOp>> {
    let mut page_id: Option<&str> = None;
    let mut seen: HashSet<(ItemKind, &str)> = HashSet::with_capacity(ops.len());
    let (mut need_s, mut need_i, mut need_t) = (false, false, false);
    for op in ops {
        match op {
            HeftOp::Add { page, item } | HeftOp::Set { page, item } => {
                if item.id().is_empty() {
                    continue;
                }
                match page_id {
                    None => page_id = Some(page.as_str()),
                    Some(cur) if cur == page.as_str() => {}
                    Some(_) => return None,
                }
                if !seen.insert((item.kind(), item.id())) {
                    return None;
                }
                match item.kind() {
                    ItemKind::Stroke => need_s = true,
                    ItemKind::Image => need_i = true,
                    ItemKind::Text => need_t = true,
                }
            }
            HeftOp::Remove { page, kind, ids } => {
                match page_id {
                    None => page_id = Some(page.as_str()),
                    Some(cur) if cur == page.as_str() => {}
                    Some(_) => return None,
                }
                for id in ids {
                    if !seen.insert((*kind, id.as_str())) {
                        return None;
                    }
                }
            }
            _ => return None,
        }
    }
    let page_id = page_id?;
    let Some(pg) = doc.page(page_id) else {
        return Some(Vec::new());
    };
    let s_idx: HashMap<&str, usize> =
        if need_s { pg.strokes.iter().enumerate().map(|(i, s)| (s.id.as_str(), i)).collect() } else { HashMap::new() };
    let i_idx: HashMap<&str, usize> =
        if need_i { pg.images.iter().enumerate().map(|(i, s)| (s.id.as_str(), i)).collect() } else { HashMap::new() };
    let t_idx: HashMap<&str, usize> =
        if need_t { pg.texts.iter().enumerate().map(|(i, s)| (s.id.as_str(), i)).collect() } else { HashMap::new() };
    let bg_note_id = if need_t { pg.bg_note.as_ref().map(|n| n.id.as_str()) } else { None };

    let lookup = |kind: ItemKind, id: &str| -> Option<Item> {
        match kind {
            ItemKind::Stroke => s_idx.get(id).map(|&i| Item::Stroke(pg.strokes[i].clone())),
            ItemKind::Image => i_idx.get(id).map(|&i| Item::Image(pg.images[i].clone())),
            ItemKind::Text => t_idx
                .get(id)
                .map(|&i| Item::Text(pg.texts[i].clone()))
                .or_else(|| pg.bg_note.as_ref().filter(|n| n.id == id).cloned().map(Item::Text)),
        }
    };

    let mut out = Vec::with_capacity(ops.len());
    for op in ops.iter().rev() {
        match op {
            HeftOp::Add { page, item } if !item.id().is_empty() => {
                let exists = match item.kind() {
                    ItemKind::Stroke => s_idx.contains_key(item.id()),
                    ItemKind::Image => i_idx.contains_key(item.id()),
                    ItemKind::Text => t_idx.contains_key(item.id()) || bg_note_id == Some(item.id()),
                };
                if !exists {
                    out.push(HeftOp::Remove { page: page.clone(), kind: item.kind(), ids: vec![item.id().to_owned()] });
                }
            }
            HeftOp::Set { page, item } if !item.id().is_empty() => match lookup(item.kind(), item.id()) {
                Some(old) => out.push(HeftOp::Set { page: page.clone(), item: old }),
                None => {
                    out.push(HeftOp::Remove { page: page.clone(), kind: item.kind(), ids: vec![item.id().to_owned()] })
                }
            },
            HeftOp::Remove { page, kind, ids } => {
                append_removed(&mut out, pg, page, *kind, ids);
            }
            _ => {}
        }
    }
    Some(out)
}

fn find(pg: &HeftPage, kind: ItemKind, id: &str) -> Option<Item> {
    match kind {
        ItemKind::Stroke => pg.strokes.iter().find(|x| x.id == id).cloned().map(Item::Stroke),
        ItemKind::Image => pg.images.iter().find(|x| x.id == id).cloned().map(Item::Image),
        ItemKind::Text => pg
            .texts
            .iter()
            .find(|x| x.id == id)
            .or_else(|| pg.bg_note.as_ref().filter(|n| n.id == id))
            .cloned()
            .map(Item::Text),
    }
}

/// Fügt `Add`-Umkehroperationen für entfernte Elemente in Seitenreihenfolge an – klont nur Treffer.
fn append_removed(out: &mut Vec<HeftOp>, pg: &HeftPage, page: &str, kind: ItemKind, ids: &[String]) {
    if ids.is_empty() {
        return;
    }
    let want: HashSet<&str> = ids.iter().map(String::as_str).collect();
    match kind {
        ItemKind::Stroke => {
            for s in pg.strokes.iter().filter(|x| want.contains(x.id.as_str())) {
                out.push(HeftOp::Add { page: page.to_owned(), item: Item::Stroke(s.clone()) });
            }
        }
        ItemKind::Image => {
            for i in pg.images.iter().filter(|x| want.contains(x.id.as_str())) {
                out.push(HeftOp::Add { page: page.to_owned(), item: Item::Image(i.clone()) });
            }
        }
        ItemKind::Text => {
            for t in pg.texts.iter().chain(pg.bg_note.iter()).filter(|x| want.contains(x.id.as_str())) {
                out.push(HeftOp::Add { page: page.to_owned(), item: Item::Text(t.clone()) });
            }
        }
    }
}

fn restore_page(at: usize, pg: &HeftPage) -> Vec<HeftOp> {
    let page = || pg.id.clone();
    let mut ops =
        vec![HeftOp::PageAdd { at: Some(at as f64), page: page(), paper: Some(pg.paper.clone()), height: pg.height }];
    if !pg.ocr_text.is_empty() || !pg.ocr_key.is_empty() {
        ops.push(HeftOp::Ocr {
            page: page(),
            text: pg.ocr_text.clone(),
            src: pg.ocr_src.clone(),
            key: pg.ocr_key.clone(),
        });
    }
    ops.extend(pg.strokes.iter().map(|s| HeftOp::Add { page: page(), item: Item::Stroke(s.clone()) }));
    ops.extend(pg.images.iter().map(|s| HeftOp::Add { page: page(), item: Item::Image(s.clone()) }));
    ops.extend(pg.texts.iter().map(|s| HeftOp::Add { page: page(), item: Item::Text(s.clone()) }));
    if pg.background.is_some() {
        ops.push(HeftOp::PageBackground { page: page(), bg: pg.background.clone() });
    }
    ops.extend(pg.bg_note.iter().map(|n| HeftOp::Add { page: page(), item: Item::Text(n.clone()) }));
    ops
}

fn inverse_one(doc: &HeftDoc, op: &HeftOp) -> Vec<HeftOp> {
    match op {
        HeftOp::PageAdd { page, .. } if doc.page(page).is_none() => vec![HeftOp::PageRemove { page: page.clone() }],
        HeftOp::PageRemove { page } => match doc.pages.iter().position(|p| p.id == *page) {
            Some(i) => restore_page(i, &doc.pages[i]),
            None => Vec::new(),
        },
        HeftOp::PageOrder { .. } => {
            vec![HeftOp::PageOrder { order: doc.pages.iter().map(|p| p.id.clone()).collect() }]
        }
        HeftOp::PagePaper { page, .. } => doc
            .page(page)
            .map(|p| HeftOp::PagePaper { page: page.clone(), paper: p.paper.clone() })
            .into_iter()
            .collect(),
        HeftOp::PageBackground { page, .. } => doc
            .page(page)
            .map(|p| HeftOp::PageBackground { page: page.clone(), bg: p.background.clone() })
            .into_iter()
            .collect(),
        HeftOp::Ocr { page, .. } => doc
            .page(page)
            .map(|p| HeftOp::Ocr {
                page: page.clone(),
                text: p.ocr_text.clone(),
                src: p.ocr_src.clone(),
                key: p.ocr_key.clone(),
            })
            .into_iter()
            .collect(),
        HeftOp::Add { page, item } if !item.id().is_empty() => match doc.page(page) {
            Some(pg) if find(pg, item.kind(), item.id()).is_none() => {
                vec![HeftOp::Remove { page: page.clone(), kind: item.kind(), ids: vec![item.id().to_owned()] }]
            }
            _ => Vec::new(),
        },
        HeftOp::Set { page, item } if !item.id().is_empty() => match doc.page(page) {
            Some(pg) => vec![match find(pg, item.kind(), item.id()) {
                Some(old) => HeftOp::Set { page: page.clone(), item: old },
                None => HeftOp::Remove { page: page.clone(), kind: item.kind(), ids: vec![item.id().to_owned()] },
            }],
            None => Vec::new(),
        },
        HeftOp::Remove { page, kind, ids } => {
            let Some(pg) = doc.page(page) else { return Vec::new() };
            let mut out = Vec::with_capacity(ids.len());
            append_removed(&mut out, pg, page, *kind, ids);
            out
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Paper, Point, Stroke};

    fn stroke(id: &str, x: f64) -> Item {
        Item::Stroke(Stroke { id: id.into(), pts: vec![Point { x, y: 0.0, p: None, t: None }], ..Stroke::default() })
    }

    fn doc() -> HeftDoc {
        let mut d = HeftDoc::default();
        d.apply_op(HeftOp::PageAdd { at: None, page: "a".into(), paper: None, height: None });
        d.apply_op(HeftOp::PageAdd { at: None, page: "b".into(), paper: Some(Paper::default()), height: None });
        d.apply_op(HeftOp::Add { page: "a".into(), item: stroke("s1", 1.0) });
        d
    }

    /// Anwenden, Umkehr anwenden, Umkehr der Umkehr anwenden: zurück am Anfang bzw. am Ziel.
    fn round_trip(ops: Vec<HeftOp>) {
        let start = doc();
        let undo = inverse(&start, &ops);
        let mut after = start.clone();
        for op in ops {
            after.apply_op(op);
        }
        let redo = inverse(&after, &undo);
        let mut back = after.clone();
        for op in undo {
            back.apply_op(op);
        }
        assert_eq!(back.pages, start.pages);
        for op in redo {
            back.apply_op(op);
        }
        assert_eq!(back.pages, after.pages);
    }

    #[test]
    fn strich_hinzu_aendern_weg_und_zurueck() {
        round_trip(vec![HeftOp::Add { page: "a".into(), item: stroke("s2", 2.0) }]);
        round_trip(vec![HeftOp::Set { page: "a".into(), item: stroke("s1", 5.0) }]);
        round_trip(vec![HeftOp::Remove { page: "a".into(), kind: ItemKind::Stroke, ids: vec!["s1".into()] }]);
        // Radieren: Original weg, Reste dazu (mehrere Operationen auf einer Seite).
        round_trip(vec![
            HeftOp::Remove { page: "a".into(), kind: ItemKind::Stroke, ids: vec!["s1".into()] },
            HeftOp::Add { page: "a".into(), item: stroke("r1", 1.0) },
            HeftOp::Add { page: "a".into(), item: stroke("r2", 1.5) },
        ]);
    }

    #[test]
    fn seite_weg_kommt_mit_inhalt_an_ihren_platz_zurueck() {
        round_trip(vec![HeftOp::PageRemove { page: "a".into() }]);
        round_trip(vec![HeftOp::PageAdd { at: Some(1.0), page: "n".into(), paper: None, height: None }]);
        round_trip(vec![HeftOp::PageOrder { order: vec!["b".into(), "a".into()] }]);
    }

    #[test]
    fn bg_note_wird_beim_rueckgaengig_wiederhergestellt() {
        let mut d = doc();
        let note = crate::doc::bg_note("a");
        let note_id = note.id.clone();
        let mut pg = (*d.pages[0]).clone();
        pg.bg_note = Some(note.clone());
        d.pages[0] = Shared::new(pg);

        let rem = vec![HeftOp::Remove { page: "a".into(), kind: ItemKind::Text, ids: vec![note_id] }];
        let inv = inverse(&d, &rem);
        assert_eq!(inv, vec![HeftOp::Add { page: "a".into(), item: Item::Text(note.clone()) }]);
        for op in rem {
            d.apply_op(op);
        }
        assert!(d.pages[0].bg_note.is_none());
        for op in inv {
            d.apply_op(op);
        }
        assert_eq!(d.pages[0].bg_note.as_ref(), Some(&note));
        assert!(d.pages[0].texts.is_empty());
    }

    #[test]
    fn stapel_begrenzt_beide_seiten_und_meldet_struktur() {
        let mut d = doc();
        let mut stack = UndoStack::new(2);
        for i in 0..3 {
            let op = vec![HeftOp::Add { page: "a".into(), item: stroke(&format!("n{i}"), f64::from(i)) }];
            assert!(stack.record(&d, &op));
            for o in op {
                d.apply_op(o);
            }
        }
        assert!(stack.can_undo());
        assert!(!stack.can_redo());

        // Nur die letzten 2 Schritte sind rücknehmbar.
        let s1 = stack.step(&d, false).unwrap();
        assert!(!s1.structural);
        assert_eq!(s1.touched_pages, vec!["a"]);
        for o in s1.ops {
            d.apply_op(o);
        }
        let s2 = stack.step(&d, false).unwrap();
        for o in s2.ops {
            d.apply_op(o);
        }
        assert!(!stack.can_undo());
        assert!(stack.can_redo());

        // Redo-Limit gilt ebenfalls.
        let r1 = stack.step(&d, true).unwrap();
        for o in r1.ops {
            d.apply_op(o);
        }
        assert!(stack.can_undo());
        assert!(stack.can_redo());

        // Strukturelle Änderung setzt Flag.
        let pg_op = vec![HeftOp::PageAdd { at: Some(1.0), page: "c".into(), paper: None, height: None }];
        assert!(stack.record(&d, &pg_op));
        assert!(!stack.can_redo());
        for o in pg_op {
            d.apply_op(o);
        }
        let ps = stack.step(&d, false).unwrap();
        assert!(ps.structural);
        assert_eq!(ps.touched_pages, vec!["c"]);
    }
}

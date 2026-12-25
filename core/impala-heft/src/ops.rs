//! Heft-Operationen (`heftOps`) und ihr Anwenden – wie der Reducer in `state.js`
//! (`applyHeftOps`, `heftSnap`, `heftBlob`).
//!
//! Die Form der Operationen macht das Zusammenführen konfliktfrei: Hinzufügen ist
//! idempotent (gleiche ID = einmal), Entfernen ebenso (fehlt schon = nichts zu tun),
//! Ersetzen ist Last-Write-Wins über die Log-Reihenfolge.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};

use impala_shared::Shared;
use impala_sort::SortExt;
use serde::de::{Deserialize, Deserializer};
use serde::ser::{Serialize, SerializeMap, Serializer};
use serde_json::Value;

use crate::doc::{HeftDoc, HeftPage, Image, Paper, Stroke, TextBox, truthy};
use crate::json::{id_str, non_empty, str_list};

/// Art eines Seiten-Elements: Buchstabe in `s+`, `i=`, `x-` …
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemKind {
    Stroke,
    Image,
    Text,
}

impl ItemKind {
    fn letter(self) -> char {
        match self {
            ItemKind::Stroke => 's',
            ItemKind::Image => 'i',
            ItemKind::Text => 'x',
        }
    }
    fn from_letter(c: u8) -> Option<Self> {
        Some(match c {
            b's' => ItemKind::Stroke,
            b'i' => ItemKind::Image,
            b'x' => ItemKind::Text,
            _ => return None,
        })
    }
}

/// Ein Seiten-Element.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Stroke(Stroke),
    Image(Image),
    Text(TextBox),
}

impl Item {
    pub fn id(&self) -> &str {
        match self {
            Item::Stroke(s) => &s.id,
            Item::Image(i) => &i.id,
            Item::Text(t) => &t.id,
        }
    }
    pub fn kind(&self) -> ItemKind {
        match self {
            Item::Stroke(_) => ItemKind::Stroke,
            Item::Image(_) => ItemKind::Image,
            Item::Text(_) => ItemKind::Text,
        }
    }
    fn parse(kind: ItemKind, v: Value) -> Option<Self> {
        Some(match kind {
            ItemKind::Stroke => Item::Stroke(Stroke::from_value(v)?),
            ItemKind::Image => Item::Image(Image::from_value(v)?),
            ItemKind::Text => Item::Text(TextBox::from_value(v)?),
        })
    }
}

impl Serialize for Item {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Item::Stroke(x) => x.serialize(s),
            Item::Image(x) => x.serialize(s),
            Item::Text(x) => x.serialize(s),
        }
    }
}

/// Eine Heft-Operation. `page` ist die ID der Heftseite (`p` im JSON).
#[derive(Debug, Clone, PartialEq)]
pub enum HeftOp {
    /// `pg+`: neue leere Seite an Position `at` (fehlt: hinten).
    /// `height`: Seitenhöhe (`page.h`, siehe [`HeftPage::height`]); ältere Apps übergehen sie.
    PageAdd { at: Option<f64>, page: String, paper: Option<Paper>, height: Option<f64> },
    /// `pg-`
    PageRemove { page: String },
    /// `pgo`: neue Reihenfolge; unbekannte Seiten hängen hinten an.
    PageOrder { order: Vec<String> },
    /// `pgp`
    PagePaper { page: String, paper: Paper },
    /// `pgb`: Seitenhintergrund setzen (`bg`) oder entfernen (`None`). Ältere Apps überspringen die
    /// Operation; sie sehen stattdessen den Update-Hinweis ([`crate::doc::bg_note`]).
    PageBackground { page: String, bg: Option<Image> },
    /// `ocr`: Handschrift-Text der Seite, mit Quelle (`src`) und Fingerabdruck (`key`) der
    /// Erkennung; ältere Operationen haben beide nicht (leer). Regel: [`crate::ocr::accepts`].
    Ocr { page: String, text: String, src: String, key: String },
    /// `s+`/`i+`/`x+`: fügt hinzu, wenn die ID noch fehlt.
    Add { page: String, item: Item },
    /// `s=`/`i=`/`x=`: ersetzt den Inhalt (Position bleibt) oder hängt an.
    Set { page: String, item: Item },
    /// `s-`/`i-`/`x-`
    Remove { page: String, kind: ItemKind, ids: Vec<String> },
    /// Unbekannte oder unvollständige Operation: wird übersprungen, bleibt aber erhalten.
    Other(Value),
}

impl HeftOp {
    /// Liest eine Operation aus dem Log. Was der Reducer überspringen würde, wird [`HeftOp::Other`].
    pub fn from_value(v: Value) -> Self {
        Self::parse(v).unwrap_or_else(HeftOp::Other)
    }

    /// Konsumiert `v` (spart das Klonen großer Striche); im Fehlerfall kommt das Original zurück.
    fn parse(v: Value) -> Result<Self, Value> {
        let Some(t) = v.get("t").and_then(Value::as_str) else { return Err(v) };
        let page = || non_empty(v.get("p"));
        Ok(match t {
            "pg+" => {
                let Some(pg) = v.get("page") else { return Err(v) };
                let Some(id) = pg.get("id").filter(|i| truthy(i)).and_then(id_str) else { return Err(v) };
                let paper = pg.get("paper").filter(|p| truthy(p)).map(|p| Paper::parse(Some(p)));
                let height = pg.get("h").and_then(crate::doc::page_height);
                HeftOp::PageAdd { at: v.get("at").and_then(Value::as_f64), page: id, paper, height }
            }
            "pg-" => {
                let Some(page) = page() else { return Err(v) };
                HeftOp::PageRemove { page }
            }
            "pgo" => HeftOp::PageOrder { order: str_list(v.get("order")) },
            "pgp" => {
                let Some(page) = page() else { return Err(v) };
                HeftOp::PagePaper { page, paper: Paper::parse(v.get("paper")) }
            }
            "pgb" => {
                let Some(page) = page() else { return Err(v) };
                let bg = v.get("bg").and_then(|b| Image::from_value(b.clone())).filter(Image::has_source);
                HeftOp::PageBackground { page, bg }
            }
            "ocr" => {
                let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
                let Some(page) = page() else { return Err(v) };
                HeftOp::Ocr { page, text: s("text"), src: s("src"), key: s("key") }
            }
            _ => {
                let b = t.as_bytes();
                if b.len() != 2 {
                    return Err(v);
                }
                let Some(kind) = ItemKind::from_letter(b[0]) else { return Err(v) };
                let op = b[1];
                let Some(page) = page() else { return Err(v) };
                match op {
                    b'-' => HeftOp::Remove { page, kind, ids: str_list(v.get("ids")) },
                    b'+' | b'=' => {
                        if !v.get("o").is_some_and(|o| o.get("id").is_some_and(truthy)) {
                            return Err(v);
                        }
                        // `o` ist ein Objekt (die ID ließ sich lesen): übernehmen statt klonen.
                        let Value::Object(mut m) = v else { unreachable!("v war ein Objekt") };
                        let o = m.remove("o").expect("o existiert");
                        let item = Item::parse(kind, o).expect("o ist ein Objekt");
                        if op == b'+' { HeftOp::Add { page, item } } else { HeftOp::Set { page, item } }
                    }
                    _ => return Err(v),
                }
            }
        })
    }

    /// Seiten-ID, auf die sich die Operation bezieht (nicht bei `pg+`/`pgo`).
    pub fn page(&self) -> Option<&str> {
        match self {
            HeftOp::PageRemove { page }
            | HeftOp::PagePaper { page, .. }
            | HeftOp::PageBackground { page, .. }
            | HeftOp::Ocr { page, .. }
            | HeftOp::Add { page, .. }
            | HeftOp::Set { page, .. }
            | HeftOp::Remove { page, .. } => Some(page),
            _ => None,
        }
    }
}

impl Serialize for HeftOp {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if let HeftOp::Other(v) = self {
            return v.serialize(s);
        }
        let mut m = s.serialize_map(None)?;
        match self {
            HeftOp::Other(_) => {}
            HeftOp::PageAdd { at, page, paper, height } => {
                m.serialize_entry("t", "pg+")?;
                if let Some(at) = at {
                    m.serialize_entry("at", &crate::json::JsNum(*at))?;
                }
                m.serialize_entry("page", &PageRef(page, paper.as_ref(), *height))?;
            }
            HeftOp::PageRemove { page } => {
                m.serialize_entry("t", "pg-")?;
                m.serialize_entry("p", page)?;
            }
            HeftOp::PageOrder { order } => {
                m.serialize_entry("t", "pgo")?;
                m.serialize_entry("order", order)?;
            }
            HeftOp::PagePaper { page, paper } => {
                m.serialize_entry("t", "pgp")?;
                m.serialize_entry("p", page)?;
                m.serialize_entry("paper", paper)?;
            }
            HeftOp::PageBackground { page, bg } => {
                m.serialize_entry("t", "pgb")?;
                m.serialize_entry("p", page)?;
                m.serialize_entry("bg", bg)?;
            }
            HeftOp::Ocr { page, text, src, key } => {
                m.serialize_entry("t", "ocr")?;
                m.serialize_entry("p", page)?;
                m.serialize_entry("text", text)?;
                if !src.is_empty() {
                    m.serialize_entry("src", src)?;
                }
                if !key.is_empty() {
                    m.serialize_entry("key", key)?;
                }
            }
            HeftOp::Add { page, item } | HeftOp::Set { page, item } => {
                let c = if matches!(self, HeftOp::Add { .. }) { '+' } else { '=' };
                m.serialize_entry("t", &OpCode(item.kind(), c))?;
                m.serialize_entry("p", page)?;
                m.serialize_entry("o", item)?;
            }
            HeftOp::Remove { page, kind, ids } => {
                m.serialize_entry("t", &OpCode(*kind, '-'))?;
                m.serialize_entry("p", page)?;
                m.serialize_entry("ids", ids)?;
            }
        }
        m.end()
    }
}

/// `s+`, `i=` … als Zwei-Zeichen-Text ohne Zwischen-String.
struct OpCode(ItemKind, char);

impl Serialize for OpCode {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let buf = [self.0.letter() as u8, self.1 as u8];
        s.serialize_str(std::str::from_utf8(&buf).expect("ASCII-Code"))
    }
}

/// `{ id, paper?, h? }` in `pg+`.
struct PageRef<'a>(&'a String, Option<&'a Paper>, Option<f64>);

impl Serialize for PageRef<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(None)?;
        m.serialize_entry("id", self.0)?;
        if let Some(p) = self.1 {
            m.serialize_entry("paper", p)?;
        }
        if let Some(h) = self.2 {
            m.serialize_entry("h", &crate::json::JsNum(h))?;
        }
        m.end()
    }
}

impl<'de> Deserialize<'de> for HeftOp {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Value::deserialize(d).map(HeftOp::from_value)
    }
}

/// Liest eine Op-Liste; Nicht-Listen sind leer.
pub fn parse_ops(v: Value) -> Vec<HeftOp> {
    match v {
        Value::Array(a) => a.into_iter().map(HeftOp::from_value).collect(),
        _ => Vec::new(),
    }
}

/// Tragen die Operationen nur erkannten Text nach (Handschrift, Scan-Bilder)? Das läuft im Hintergrund und
/// ist keine Bearbeitung des Hefts. `doc`: Stand davor – die Erkennung schickt ein Scan-Bild samt Text
/// ganz mit, hat es der Nutzer zugleich verschoben, ist es eine Bearbeitung.
pub fn is_recognition_only<'d>(ops: &[HeftOp], doc: impl FnOnce() -> Option<&'d HeftDoc>) -> bool {
    let known = |op: &HeftOp| {
        matches!(
            op,
            HeftOp::Ocr { .. }
                | HeftOp::Set { item: Item::Image(_), .. }
                | HeftOp::PageBackground { bg: Some(_), .. }
        )
    };
    if !ops.iter().any(|op| matches!(op, HeftOp::Ocr { .. })) || !ops.iter().all(known) {
        return false;
    }
    if ops.iter().all(|op| matches!(op, HeftOp::Ocr { .. })) {
        return true;
    }
    let Some(doc) = doc() else { return false };
    let page = |id: &str| doc.pages.iter().find(|p| p.id == id);
    let same = |old: Option<&Image>, new: &Image| {
        old.is_some_and(|old| Image { ocr: None, ..old.clone() } == Image { ocr: None, ..new.clone() })
    };
    ops.iter().all(|op| match op {
        HeftOp::Set { page: id, item: Item::Image(im) } => {
            same(page(id).and_then(|p| p.images.iter().find(|x| x.id == im.id)), im)
        }
        HeftOp::PageBackground { page: id, bg: Some(im) } => same(page(id).and_then(|p| p.background.as_ref()), im),
        _ => true,
    })
}

/// Stabile Umsortierung nach `order` (erster Treffer zählt, Unbekannte hinten).
pub(crate) fn reorder<T>(items: &mut Vec<T>, order: &[String], id: impl Fn(&T) -> &str) {
    let mut pos: HashMap<&str, usize> = HashMap::with_capacity(order.len());
    for (i, o) in order.iter().enumerate() {
        pos.entry(o.as_str()).or_insert(i);
    }
    let mut keyed: Vec<(usize, T)> =
        items.drain(..).map(|t| (pos.get(id(&t)).copied().unwrap_or(usize::MAX), t)).collect();
    keyed.sort_small_by_key(|(rank, _)| *rank);
    items.extend(keyed.into_iter().map(|(_, t)| t));
}

/// Einfügeposition wie `Math.max(0, Math.min(at ?? len, len))` samt `splice`-Abrundung.
pub(crate) fn insert_index(at: Option<f64>, len: usize) -> usize {
    let at = at.unwrap_or(len as f64);
    if at.is_nan() { 0 } else { at.clamp(0.0, len as f64) as usize }
}

fn replace_or_push<T>(list: &mut Vec<T>, item: T, id: impl Fn(&T) -> &str) {
    match list.iter_mut().find(|x| id(x) == id(&item)) {
        Some(slot) => *slot = item,
        None => list.push(item),
    }
}

impl HeftPage {
    fn add(&mut self, item: Item) {
        match item {
            Item::Stroke(s) if !self.strokes.iter().any(|x| x.id == s.id) => self.strokes.push(s),
            Item::Image(i) if !self.images.iter().any(|x| x.id == i.id) => self.images.push(i),
            // Update-Hinweis für ältere Apps: hier kein Element ([`crate::doc::bg_note`]).
            Item::Text(t) if t.is_bg_note() => {
                self.bg_note.get_or_insert(t);
            }
            Item::Text(t) if !self.texts.iter().any(|x| x.id == t.id) => self.texts.push(t),
            _ => {}
        }
    }
    fn set(&mut self, item: Item) {
        match item {
            Item::Stroke(s) => replace_or_push(&mut self.strokes, s, |x| &x.id),
            Item::Image(i) => replace_or_push(&mut self.images, i, |x| &x.id),
            Item::Text(t) if t.is_bg_note() => self.bg_note = Some(t),
            Item::Text(t) => replace_or_push(&mut self.texts, t, |x| &x.id),
        }
    }
    fn remove(&mut self, kind: ItemKind, ids: &[String]) {
        let gone: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
        match kind {
            ItemKind::Stroke => self.strokes.retain(|x| !gone.contains(x.id.as_str())),
            ItemKind::Image => self.images.retain(|x| !gone.contains(x.id.as_str())),
            ItemKind::Text => {
                self.texts.retain(|x| !gone.contains(x.id.as_str()));
                if self.bg_note.as_ref().is_some_and(|n| gone.contains(n.id.as_str())) {
                    self.bg_note = None;
                }
            }
        }
    }
}

impl HeftDoc {
    /// Wendet eine Operation an (ohne `rev` zu zählen).
    pub fn apply_op(&mut self, op: HeftOp) {
        match op {
            HeftOp::PageAdd { at, page, paper, height } => {
                // Zwei Geräte hängen gleichzeitig eine Seite an: beide bleiben erhalten.
                if self.page(&page).is_none() {
                    let i = insert_index(at, self.pages.len());
                    let mut pg = HeftPage::empty(page, paper.unwrap_or_default());
                    pg.height = height;
                    self.pages.insert(i, Shared::new(pg));
                }
            }
            HeftOp::PageRemove { page } => {
                if let Some(i) = self.pages.iter().position(|p| p.id == page) {
                    self.pages.remove(i);
                }
            }
            HeftOp::PageOrder { order } => reorder(&mut self.pages, &order, |p| &p.id),
            HeftOp::PagePaper { page, paper } => {
                if let Some(pg) = self.page_mut(&page) {
                    pg.paper = paper;
                }
            }
            HeftOp::PageBackground { page, bg } => {
                if let Some(pg) = self.page_mut(&page) {
                    if bg.is_some() && pg.bg_note.is_none() {
                        pg.bg_note = Some(crate::doc::bg_note(&page));
                    }
                    pg.background = bg;
                }
            }
            HeftOp::Ocr { page, text, src, key } => {
                if let Some(pg) = self.page_mut(&page)
                    && crate::ocr::accepts(&pg.ocr_src, &pg.ocr_key, &src, &key)
                {
                    pg.ocr_text = text;
                    pg.ocr_src = src;
                    pg.ocr_key = key;
                }
            }
            HeftOp::Add { page, item } if !item.id().is_empty() => {
                if let Some(pg) = self.page_mut(&page) {
                    pg.add(item);
                }
            }
            HeftOp::Set { page, item } if !item.id().is_empty() => {
                if let Some(pg) = self.page_mut(&page) {
                    pg.set(item);
                }
            }
            HeftOp::Remove { page, kind, ids } => {
                if let Some(pg) = self.page_mut(&page) {
                    pg.remove(kind, &ids);
                }
            }
            _ => {}
        }
    }

    /// Wendet ein `heftOps`-Event an wie der Reducer: alle Operationen in Reihenfolge, danach
    /// `rev + 1`. Eine leere Liste ändert nichts (auch `rev` nicht) und liefert `false`.
    pub fn apply_ops(&mut self, ops: impl IntoIterator<Item = HeftOp>) -> bool {
        let mut iter = ops.into_iter();
        let Some(first) = iter.next() else {
            return false;
        };
        let Some(second) = iter.next() else {
            self.apply_op(first);
            self.rev += 1;
            return true;
        };
        // Mehrere Operationen (z. B. Lasso mit 300 Strichen oder großer Replay): auf großen
        // Seiten Strich-IDs einmalig indizieren, damit `s+`/`s=` in O(1) statt O(N) laufen.
        let mut idx: Option<(String, HashMap<String, usize>)> = None;
        for op in [first, second].into_iter().chain(iter) {
            match op {
                HeftOp::Add { page, item: Item::Stroke(s) } if !s.id.is_empty() => {
                    let Some(pg) = self.page_mut(&page) else { continue };
                    if pg.strokes.len() >= 32 {
                        let map = match &mut idx {
                            Some((p, m)) if p == &page => m,
                            slot => {
                                let m = pg.strokes.iter().enumerate().map(|(i, x)| (x.id.clone(), i)).collect();
                                &mut slot.insert((page, m)).1
                            }
                        };
                        if !map.contains_key(&s.id) {
                            let pos = pg.strokes.len();
                            map.insert(s.id.clone(), pos);
                            pg.strokes.push(s);
                        }
                    } else if !pg.strokes.iter().any(|x| x.id == s.id) {
                        pg.strokes.push(s);
                    }
                }
                HeftOp::Set { page, item: Item::Stroke(s) } if !s.id.is_empty() => {
                    let Some(pg) = self.page_mut(&page) else { continue };
                    if pg.strokes.len() >= 32 {
                        let map = match &mut idx {
                            Some((p, m)) if p == &page => m,
                            slot => {
                                let m = pg.strokes.iter().enumerate().map(|(i, x)| (x.id.clone(), i)).collect();
                                &mut slot.insert((page, m)).1
                            }
                        };
                        if let Some(&pos) = map.get(&s.id) {
                            pg.strokes[pos] = s;
                        } else {
                            let pos = pg.strokes.len();
                            map.insert(s.id.clone(), pos);
                            pg.strokes.push(s);
                        }
                    } else {
                        replace_or_push(&mut pg.strokes, s, |x| &x.id);
                    }
                }
                other => {
                    if matches!(other, HeftOp::Remove { kind: ItemKind::Stroke, .. } | HeftOp::PageRemove { .. }) {
                        idx = None;
                    }
                    self.apply_op(other);
                }
            }
        }
        self.rev += 1;
        true
    }

    /// Operationen, die ein leeres Heft in dieses überführen (`heftBaselineOps`, Sync-Basis).
    pub fn baseline_ops(&self) -> Vec<HeftOp> {
        let mut ops: Vec<HeftOp> = self
            .pages
            .iter()
            .enumerate()
            .map(|(at, p)| HeftOp::PageAdd {
                at: Some(at as f64),
                page: p.id.clone(),
                paper: Some(p.paper.clone()),
                height: p.height,
            })
            .collect();
        if !self.pages.is_empty() {
            ops.push(HeftOp::PageOrder { order: self.pages.iter().map(|p| p.id.clone()).collect() });
        }
        for p in &self.pages {
            let page = || p.id.clone();
            if !p.ocr_text.is_empty() || !p.ocr_key.is_empty() {
                ops.push(HeftOp::Ocr {
                    page: page(),
                    text: p.ocr_text.clone(),
                    src: p.ocr_src.clone(),
                    key: p.ocr_key.clone(),
                });
            }
            ops.extend(p.strokes.iter().map(|s| HeftOp::Add { page: page(), item: Item::Stroke(s.clone()) }));
            ops.extend(p.images.iter().map(|s| HeftOp::Add { page: page(), item: Item::Image(s.clone()) }));
            ops.extend(p.texts.iter().map(|s| HeftOp::Add { page: page(), item: Item::Text(s.clone()) }));
            if p.background.is_some() {
                ops.push(HeftOp::PageBackground { page: page(), bg: p.background.clone() });
            }
            if let Some(n) = &p.bg_note {
                ops.push(HeftOp::Add { page: page(), item: Item::Text(n.clone()) });
            }
        }
        ops
    }
}

/// Ein Heft-Event des Logs, so weit der Reducer es auswertet.
#[derive(Debug, Clone, PartialEq)]
pub enum HeftEvent {
    /// `heftOps { pageId, ops }`
    Ops { page_id: String, ops: Vec<HeftOp> },
    /// `heftSnap { pageId, doc }`: ersetzt das ganze Heft (Verdichtung).
    Snap { page_id: String, doc: HeftDoc },
    /// `heftBlob { hash, data }`: unveränderliche Bilddaten.
    Blob { hash: String, data: String },
}

impl HeftEvent {
    /// Liest die Payload eines Heft-Events. `None`: anderer Typ oder ein Event, das der
    /// Reducer überspringt (fehlende `pageId`, leere Ops, Snapshot ohne Seitenliste …).
    pub fn from_payload(kind: &str, payload: Value) -> Option<Self> {
        match kind {
            "heftOps" => {
                let page_id = non_empty(payload.get("pageId"))?;
                let Value::Object(mut m) = payload else { return None };
                let Value::Array(ops) = m.remove("ops")? else { return None };
                if ops.is_empty() {
                    return None;
                }
                Some(HeftEvent::Ops { page_id, ops: ops.into_iter().map(HeftOp::from_value).collect() })
            }
            "heftSnap" => {
                let page_id = non_empty(payload.get("pageId"))?;
                let Value::Object(mut m) = payload else { return None };
                let doc = m.remove("doc")?;
                if !truthy(&doc) {
                    return None;
                }
                let Value::Object(mut doc) = doc else { return None };
                let Value::Array(pages) = doc.remove("pages")? else { return None };
                let mut out = Vec::with_capacity(pages.len());
                for pg in pages {
                    // JS liest `pg.id` – bei `null` wirft das, und der Reducer überspringt das Event.
                    if pg.is_null() {
                        return None;
                    }
                    let mut page = HeftPage::from_value(pg);
                    page.extra.clear(); // der Reducer übernimmt nur die bekannten Felder
                    out.push(Shared::new(page));
                }
                Some(HeftEvent::Snap { page_id, doc: HeftDoc { pages: out, ..Default::default() } })
            }
            "heftBlob" => {
                let hash = non_empty(payload.get("hash"))?;
                let data = non_empty(payload.get("data"))?;
                Some(HeftEvent::Blob { hash, data })
            }
            _ => None,
        }
    }
}

/// Ein Heft im Speicher: gelesen oder – nach dem Start aus einem Checkpoint – noch als gespeicherter
/// JSON-Text, der erst beim ersten Zugriff gelesen wird. Ein großes Heft kostet so beim Start
/// fast nichts, und solange es unverändert bleibt, schreibt der nächste Checkpoint es nicht neu.
/// Threadsicher (`OnceLock`), damit die nativen Apps den Zustand unter einer Lesesperre teilen.
#[derive(Debug, Default)]
struct Slot {
    doc: OnceLock<HeftDoc>,
    /// Gespeicherter Text, bis er gelesen wird (danach freigegeben).
    json: Mutex<Option<String>>,
    /// Inhalts-Hash des gespeicherten Stands, solange das Heft seitdem unverändert ist.
    hash: Option<String>,
}

impl Clone for Slot {
    fn clone(&self) -> Self {
        let json = self.json.lock().unwrap_or_else(|e| e.into_inner()).clone();
        Slot { doc: self.doc.clone(), json: Mutex::new(json), hash: self.hash.clone() }
    }
}

impl Slot {
    fn doc(&self) -> &HeftDoc {
        self.doc.get_or_init(|| {
            // Der Text wurde beim Start geprüft; lesbares JSON ergibt immer ein Heft.
            let json = self.json.lock().unwrap_or_else(|e| e.into_inner()).take();
            json.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()
        })
    }

    fn doc_mut(&mut self) -> &mut HeftDoc {
        self.doc();
        self.hash = None;
        self.doc.get_mut().expect("gerade gelesen")
    }
}

/// Bilddaten der Hefte (`S.heftBlobs`): Hash → dataURL. Tabelle und Texte sind geteilt
/// ([`Shared`]): Ein Schnappschuss kopiert keine Bilder, eine Änderung nur die Tabelle.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Blobs(Shared<BTreeMap<String, Shared<String>>>);

impl Blobs {
    pub fn get(&self, hash: &str) -> Option<&String> {
        self.0.get(hash).map(|d| &**d)
    }

    pub fn contains_key(&self, hash: &str) -> bool {
        self.0.contains_key(hash)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.0.keys()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &String)> {
        self.0.iter().map(|(h, d)| (h, &**d))
    }

    /// Setzt (oder ersetzt) ein Bild.
    pub fn insert(&mut self, hash: String, data: String) {
        self.0.insert(hash, Shared::new(data));
    }

    /// Legt ein Bild nur an, wenn der Hash noch fehlt (gleicher Hash = gleicher Inhalt).
    /// `true`, wenn es neu ist.
    pub fn insert_if_absent(&mut self, hash: &str, data: impl FnOnce() -> String) -> bool {
        if self.0.contains_key(hash) {
            return false;
        }
        self.0.insert(hash.to_owned(), Shared::new(data()));
        true
    }

    /// `true`, wenn das Bild da war.
    pub fn remove(&mut self, hash: &str) -> bool {
        self.0.contains_key(hash) && self.0.remove(hash).is_some()
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&String) -> bool) {
        if self.0.keys().all(&mut keep) {
            return;
        }
        self.0.retain(|h, _| keep(h));
    }

    pub fn clear(&mut self) {
        if !self.0.is_empty() {
            self.0.clear();
        }
    }
}

impl std::ops::Index<&str> for Blobs {
    type Output = String;
    fn index(&self, hash: &str) -> &String {
        self.get(hash).expect("Bild vorhanden")
    }
}

impl FromIterator<(String, String)> for Blobs {
    fn from_iter<I: IntoIterator<Item = (String, String)>>(iter: I) -> Self {
        Blobs(Shared::new(iter.into_iter().map(|(h, d)| (h, Shared::new(d))).collect()))
    }
}

impl Serialize for Blobs {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

/// Alle Hefte und ihre Bilddaten (`S.heftDocs`, `S.heftBlobs`). Geteilt wie [`Blobs`]: Ein
/// Schnappschuss kostet nichts, eine Änderung kopiert die Tabelle und das eine Heft (dessen
/// Seiten wiederum geteilt bleiben, bis auf die geänderte).
#[derive(Debug, Clone, Default)]
pub struct Hefte {
    docs: Shared<BTreeMap<String, Shared<Slot>>>,
    /// Hash → dataURL; der erste Eintrag eines Hashes gewinnt (gleicher Hash = gleicher Inhalt).
    pub blobs: Blobs,
}

impl PartialEq for Hefte {
    fn eq(&self, o: &Self) -> bool {
        self.blobs == o.blobs && self.docs.len() == o.docs.len() && self.iter().eq(o.iter())
    }
}

impl Hefte {
    /// Ein Heft (liest es beim ersten Zugriff).
    pub fn get(&self, page_id: &str) -> Option<&HeftDoc> {
        self.docs.get(page_id).map(|s| s.doc())
    }

    /// Ein Heft zum Ändern; es gilt danach nicht mehr als gespeichert.
    pub fn get_mut(&mut self, page_id: &str) -> Option<&mut HeftDoc> {
        // Erst im geteilten Platz lesen: Die Kopie für die Änderung übernimmt dann das gelesene
        // Heft statt den gespeicherten Text, und ein Schnappschuss liest es nicht noch einmal.
        self.docs.get(page_id)?.doc();
        self.docs.get_mut(page_id).map(|s| s.doc_mut())
    }

    pub fn insert(&mut self, page_id: String, doc: HeftDoc) {
        self.docs.insert(page_id, Shared::new(Slot { doc: OnceLock::from(doc), ..Slot::default() }));
    }

    /// Ein gespeichertes Heft (JSON-Text samt Inhalts-Hash) übernehmen, ohne es schon zu lesen.
    /// Der Aufrufer prüft vorher, dass der Text gültiges JSON ist.
    pub fn insert_stored(&mut self, page_id: String, json: String, hash: String) {
        let slot = Slot { doc: OnceLock::new(), json: Mutex::new(Some(json)), hash: Some(hash) };
        self.docs.insert(page_id, Shared::new(slot));
    }

    pub fn remove(&mut self, page_id: &str) -> bool {
        self.docs.contains_key(page_id) && self.docs.remove(page_id).is_some()
    }

    pub fn contains(&self, page_id: &str) -> bool {
        self.docs.contains_key(page_id)
    }

    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    /// Seiten-IDs aller Hefte (ohne sie zu lesen).
    pub fn ids(&self) -> impl Iterator<Item = &String> {
        self.docs.keys()
    }

    /// Alle Hefte (liest jedes beim ersten Zugriff).
    pub fn iter(&self) -> impl Iterator<Item = (&String, &HeftDoc)> {
        self.docs.iter().map(|(k, s)| (k, s.doc()))
    }

    /// Inhalts-Hash des gespeicherten Stands, solange das Heft unverändert ist.
    pub fn stored_hash(&self, page_id: &str) -> Option<&str> {
        self.docs.get(page_id)?.hash.as_deref()
    }

    /// Nach dem Speichern: Das Heft liegt unter `hash` vor (bis zur nächsten Änderung).
    pub fn set_stored_hash(&mut self, page_id: &str, hash: String) {
        if self.docs.get(page_id).is_some_and(|s| s.hash.as_deref() != Some(hash.as_str()))
            && let Some(slot) = self.docs.get_mut(page_id)
        {
            slot.hash = Some(hash);
        }
    }

    /// Ist das Heft schon gelesen?
    pub fn is_loaded(&self, page_id: &str) -> bool {
        self.docs.get(page_id).is_some_and(|s| s.doc.get().is_some())
    }

    /// Wendet ein Event an. `true`, wenn sich ein Heft geändert hat bzw. Bilddaten neu sind.
    pub fn apply(&mut self, ev: HeftEvent) -> bool {
        match ev {
            HeftEvent::Ops { page_id, ops } => {
                if !self.docs.contains_key(&page_id) {
                    self.docs.insert(page_id.clone(), Shared::default());
                }
                self.get_mut(&page_id).is_some_and(|doc| doc.apply_ops(ops))
            }
            HeftEvent::Snap { page_id, mut doc } => {
                doc.rev = 1; // rev 0, danach zählt das Event wie jedes andere
                self.insert(page_id, doc);
                true
            }
            HeftEvent::Blob { hash, data } => self.blobs.insert_if_absent(&hash, || data),
        }
    }

    /// Bildreferenzen aller Hefte (für Aufräumen und Sync).
    pub fn referenced_blobs(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for slot in self.docs.values() {
            // Ungeparstes Heft ohne `"ref"`-Schlüssel im JSON kann keine Bild-Referenz tragen.
            if slot.doc.get().is_none()
                && !slot
                    .json
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_deref()
                    .is_some_and(|j| j.contains("\"ref\""))
            {
                continue;
            }
            out.extend(
                slot.doc()
                    .pages
                    .iter()
                    .flat_map(|p| p.all_images())
                    .filter_map(|i| i.r#ref.as_deref())
                    .filter(|r| !r.is_empty()),
            );
        }
        out.sort_small();
        out.dedup();
        out
    }
}

//! Seite samt Unterseiten duplizieren (früher `duplicatePage` in web/app-dialogs.js, `PageOps` der
//! Apps). Liefert nur die Events (Eltern vor Kindern, Heft-Inhalte nach ihrer Seite); schreiben tun die
//! Oberflächen.
//!
//! Abweichung von den alten Fassungen: Alle übernehmen jetzt dieselben Felder – die PWA ließ `pdfId`
//! weg, die Apps `coverImg` –, und ein Heft behält seinen Inhalt (die Kopie war leer).

use std::collections::HashSet;

use impala_heft::HeftDoc;
use impala_heft::doc::bg_note;
use serde_json::{Map, Value, json};

use crate::command::Out;
use crate::types::{Page, State};

/// Felder, die die Kopie unverändert übernimmt (außer Titel, Eltern, Workspace, Art).
const COPIED: [&str; 8] = ["content", "icon", "cover", "coverImg", "tags", "pdfId", "db", "props"];

/// Kopie von `page_id` und allen sichtbaren Unterseiten. Ohne `new_parent` liegt sie neben dem Original
/// und heißt „… (Kopie)“; `workspace` verschiebt die ganze Kopie dorthin. `new_id` liefert neue IDs.
/// Ergebnis: ID der Kopie und die Events in Schreibreihenfolge; `None`, wenn es die Seite nicht gibt.
pub fn duplicate_page(
    state: &State,
    page_id: &str,
    new_parent: Option<&str>,
    workspace: Option<&str>,
    new_id: &mut dyn FnMut() -> String,
) -> Option<(String, Vec<Out>)> {
    let page = state.pages.get(page_id)?;
    let workspace = workspace.filter(|w| !w.is_empty()).unwrap_or(page.workspace()).to_owned();
    let parent = match new_parent {
        Some(p) => Some(p.to_owned()),
        None => page.parent().map(str::to_owned),
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let root = copy(state, page, parent, &workspace, new_parent.is_none(), new_id, &mut seen, &mut out);
    Some((root, out))
}

#[allow(clippy::too_many_arguments)]
fn copy(
    state: &State,
    page: &Page,
    parent: Option<String>,
    workspace: &str,
    root: bool,
    new_id: &mut dyn FnMut() -> String,
    seen: &mut HashSet<String>,
    out: &mut Vec<Out>,
) -> String {
    seen.insert(page.id().to_owned());
    let id = new_id();
    let title = if root { format!("{} (Kopie)", page.title()) } else { page.title().to_owned() };
    let mut p = Map::new();
    p.insert("id".into(), Value::from(id.as_str()));
    p.insert("title".into(), Value::from(title));
    p.insert("parentId".into(), parent.map_or(Value::Null, Value::from));
    p.insert("workspaceId".into(), Value::from(workspace));
    p.insert("kind".into(), Value::from(if page.is_heft() { "heft" } else { "notion" }));
    for key in COPIED {
        if let Some(v) = page.get(key).filter(|v| !v.is_null()) {
            p.insert(key.into(), v);
        }
    }
    out.push(("pageCreate", Value::Object(p)));
    if let Some(doc) = state.hefte.get(page.id()).filter(|_| page.is_heft()) {
        copy_heft(doc, &id, new_id, out);
    }
    // Sidebar-Reihenfolge im Workspace des Originals; `seen` schützt vor kaputten Eltern-Ringen.
    for kid in state.children_of(Some(page.id()), Some(page.workspace()), None) {
        if !seen.contains(kid.id()) {
            copy(state, kid, Some(id.clone()), workspace, false, new_id, seen, out);
        }
    }
    id
}

/// Inhalt eines Hefts mit neuen Seiten-IDs: erst alle leeren Heftseiten, dann je Seite ein Event (ein Event
/// für alles wäre bei dicken Heften für ein Sync-Paket zu groß). Bilder teilen sich Original und Kopie.
fn copy_heft(doc: &HeftDoc, heft: &str, new_id: &mut dyn FnMut() -> String, out: &mut Vec<Out>) {
    let mut doc = doc.clone();
    for i in 0..doc.pages.len() {
        let mut page = (*doc.pages[i]).clone();
        page.id = new_id();
        page.bg_note = page.bg_note.map(|_| bg_note(&page.id));
        doc.pages[i] = page.into();
    }
    let mut groups: Vec<(Option<String>, Vec<impala_heft::HeftOp>)> = Vec::new();
    for op in doc.baseline_ops() {
        let page = op.page().map(str::to_owned);
        match groups.last_mut() {
            Some((p, ops)) if *p == page => ops.push(op),
            _ => groups.push((page, vec![op])),
        }
    }
    out.extend(groups.into_iter().map(|(_, ops)| ("heftOps", json!({ "pageId": heft, "ops": ops }))));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;

    fn model(events: &[(&str, Value)]) -> Model {
        let mut m = Model::new();
        for (i, (kind, payload)) in events.iter().enumerate() {
            m.apply_local(Model::local_event(
                kind,
                payload.clone(),
                &format!("e{i}"),
                &format!("2026-01-0{}T00:00:00.000Z", i + 1),
            ));
        }
        m
    }

    fn ids() -> impl FnMut() -> String {
        let mut n = 0;
        move || {
            n += 1;
            format!("n{n}")
        }
    }

    #[test]
    fn kopiert_baum_mit_feldern() {
        let m = model(&[
            (
                "pageCreate",
                json!({ "id": "a", "title": "A", "content": "x", "workspaceId": "w", "icon": "📘", "tags": ["t"], "pdfId": "pdf1", "coverImg": "img" }),
            ),
            ("pageCreate", json!({ "id": "b", "title": "B", "parentId": "a", "workspaceId": "w", "kind": "heft" })),
            ("pageCreate", json!({ "id": "c", "title": "C", "parentId": "b", "workspaceId": "w" })),
        ]);
        let (root, out) = duplicate_page(m.state(), "a", None, None, &mut ids()).unwrap();
        assert_eq!(root, "n1");
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].1["title"], "A (Kopie)");
        assert_eq!(out[0].1["parentId"], Value::Null);
        assert_eq!(
            (out[0].1["pdfId"].clone(), out[0].1["coverImg"].clone(), out[0].1["tags"].clone()),
            (json!("pdf1"), json!("img"), json!(["t"]))
        );
        assert_eq!(
            (out[1].1["title"].clone(), out[1].1["parentId"].clone(), out[1].1["kind"].clone()),
            (json!("B"), json!("n1"), json!("heft"))
        );
        assert_eq!((out[2].1["parentId"].clone(), out[2].1["workspaceId"].clone()), (json!("n2"), json!("w")));
    }

    #[test]
    fn heft_behaelt_seinen_inhalt() {
        let stroke = |id: &str| json!({ "id": id, "pts": [[1, 2, 0.5]] });
        let mut m = model(&[
            ("pageCreate", json!({ "id": "h", "title": "Heft", "kind": "heft" })),
            (
                "heftOps",
                json!({ "pageId": "h", "ops": [
                    { "t": "pg+", "page": { "id": "p1", "paper": "grid" } }, { "t": "pg+", "page": { "id": "p2" } },
                    { "t": "s+", "p": "p2", "o": stroke("s1") }, { "t": "i+", "p": "p1", "o": { "id": "i1", "ref": "B" } },
                    { "t": "pgb", "p": "p1", "bg": { "id": "b", "ref": "B" } },
                ] }),
            ),
        ]);
        let (root, out) = duplicate_page(m.state(), "h", None, None, &mut ids()).unwrap();
        for (i, (kind, payload)) in out.into_iter().enumerate() {
            m.apply_local(Model::local_event(kind, payload, &format!("d{i}"), "2026-02-01T00:00:00.000Z"));
        }
        let (old, new) = (m.state().hefte.get("h").unwrap(), m.state().hefte.get(&root).unwrap());
        assert_eq!(new.pages.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["n2", "n3"]);
        assert_eq!((&new.pages[0].images, &new.pages[0].paper), (&old.pages[0].images, &old.pages[0].paper));
        assert_eq!(new.pages[0].background, old.pages[0].background);
        assert_eq!(new.pages[1].strokes, old.pages[1].strokes);
    }

    #[test]
    fn neuer_ort_ohne_kopie_titel_und_unbekannte_seite() {
        let m = model(&[("pageCreate", json!({ "id": "a", "title": "A", "parentId": "p" }))]);
        let (_, out) = duplicate_page(m.state(), "a", Some("q"), Some("w2"), &mut ids()).unwrap();
        assert_eq!(
            (out[0].1["title"].clone(), out[0].1["parentId"].clone(), out[0].1["workspaceId"].clone()),
            (json!("A"), json!("q"), json!("w2"))
        );
        assert!(duplicate_page(m.state(), "fehlt", None, None, &mut ids()).is_none());
    }
}

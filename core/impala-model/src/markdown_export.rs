//! Alle Seiten eines Arbeitsbereichs als Markdown-Dateien samt Medien, gleich für alle Apps. Hier steht nur,
//! welche Datei wo im ZIP liegt; Bytes liest und packt die App.
//!
//! Ordner folgen dem Seitenbaum, Bilder, PDFs und Medien liegen einmal unter `_assets/`.

use std::collections::{HashMap, HashSet};

use impala_heft::export::safe_file_name;
use impala_markdown::{extension_for, media_refs, mime_from_name, percent_encode, rewrite_media};
use serde_json::Value;

use crate::types::{Page, State};

/// Name und Typ einer gespeicherten Datei (leer, wenn unbekannt).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileInfo {
    pub name: String,
    pub mime: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Text(String),
    /// Gespeicherte Datei mit dieser ID.
    File(String),
    /// Heft mit dieser Seiten-ID als PDF.
    Heft(String),
}

/// Eine Datei im ZIP; `path` mit `/`, kein Pfad doppelt (auch nicht nur in Groß/klein verschieden).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub source: Source,
}

type Children<'a> = HashMap<(&'a str, &'a str), Vec<&'a Page>>;

/// Seiten des Arbeitsbereichs, Eltern vor Kindern, mit Tiefe.
fn walk<'a>(children: &Children<'a>, workspace: &'a str, visit: &mut dyn FnMut(&'a Page, usize)) {
    let mut stack: Vec<(&Page, usize)> = Vec::new();
    let mut seen = HashSet::new();
    let push = |stack: &mut Vec<(&'a Page, usize)>, parent: &'a str, depth: usize| {
        stack.extend(children.get(&(parent, workspace)).into_iter().flatten().rev().map(|p| (*p, depth)));
    };
    push(&mut stack, "", 0);
    while let Some((page, depth)) = stack.pop() {
        if seen.insert(page.id()) {
            visit(page, depth);
            push(&mut stack, page.id(), depth + 1);
        }
    }
}

fn stored(page: &Page, key: &str) -> Option<String> {
    page.get(key).as_ref().and_then(Value::as_str).filter(|id| !id.is_empty()).map(str::to_owned)
}

/// Dateien, auf die der Export verweist (für Apps, die Name und Typ erst nachschlagen müssen).
pub fn file_ids(state: &State, workspace: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    walk(&state.sidebar_children(), workspace, &mut |page, _| {
        let refs = media_refs(page.content()).into_iter().map(|r| r.id);
        for id in refs.chain(stored(page, "coverImg")).chain(stored(page, "pdfId")) {
            if seen.insert(id.clone()) {
                out.push(id);
            }
        }
    });
    out
}

/// Hefte des Arbeitsbereichs: Die App zeichnet sie vorab als PDF.
pub fn heft_ids(state: &State, workspace: &str) -> Vec<String> {
    let mut out = Vec::new();
    walk(&state.sidebar_children(), workspace, &mut |page, _| {
        if page.is_heft() {
            out.push(page.id().to_owned());
        }
    });
    out
}

/// Alle Einträge des ZIPs. Fehlt eine Datei (`file` liefert `None`) oder ein Heft-PDF, bleibt der Verweis im
/// Text, wie er ist.
pub fn workspace_entries(
    state: &State,
    workspace: &str,
    file: &dyn Fn(&str) -> Option<FileInfo>,
    has_heft_pdf: &dyn Fn(&str) -> bool,
) -> Vec<Entry> {
    let mut assets = Assets { file, by_id: HashMap::new(), names: HashSet::new(), entries: Vec::new() };
    let mut pages = Vec::new();
    let mut used = HashSet::new();
    // Ordner der offenen Elternseiten, je Tiefe einer.
    let mut folders: Vec<String> = Vec::new();
    walk(&state.sidebar_children(), workspace, &mut |page, depth| {
        folders.truncate(depth);
        let folder = folders.last().map(|f| format!("{f}/")).unwrap_or_default();
        let title = safe_file_name(Some(page.title()), "Ohne Titel");
        let base = unique(&mut used, &format!("{folder}{title}"), "");
        folders.push(base.clone());

        let href = |name: &str| format!("{}_assets/{}", "../".repeat(depth), percent_encode(name));
        let hrefs: HashMap<String, String> = media_refs(page.content())
            .into_iter()
            .filter_map(|r| assets.file(&r.id, &r.name).map(|name| (r.id, href(&name))))
            .collect();
        let mut parts = vec![format!("# {}", page.title())];
        if let Some(name) = stored(page, "coverImg").and_then(|id| assets.file(&id, &format!("{title} Cover"))) {
            parts.push(format!("![Cover]({})", href(&name)));
        }
        if let Some(name) = stored(page, "pdfId").and_then(|id| assets.file(&id, &title)) {
            parts.push(format!("[Original-PDF]({})", href(&name)));
        }
        if page.is_heft() && has_heft_pdf(page.id()) {
            let name = assets.add(&title, ".pdf", Source::Heft(page.id().to_owned()));
            parts.push(format!("[Heft als PDF]({})", href(&name)));
        }
        parts.push(rewrite_media(page.content(), &|id| hrefs.get(id).cloned()));
        pages.push(Entry { path: format!("{base}.md"), source: Source::Text(parts.join("\n\n")) });
    });
    pages.append(&mut assets.entries);
    pages
}

/// Dateien unter `_assets/`, jede nur einmal.
struct Assets<'a> {
    file: &'a dyn Fn(&str) -> Option<FileInfo>,
    by_id: HashMap<String, Option<String>>,
    names: HashSet<String>,
    entries: Vec<Entry>,
}

impl Assets<'_> {
    /// Dateiname zu einer gespeicherten Datei, benannt nach `wanted`, sonst nach dem gespeicherten Namen.
    fn file(&mut self, id: &str, wanted: &str) -> Option<String> {
        if let Some(known) = self.by_id.get(id) {
            return known.clone();
        }
        let name = (self.file)(id).map(|info| {
            let raw = [wanted, &info.name].into_iter().find(|n| !n.trim().is_empty()).unwrap_or("Datei");
            let ext = extension(raw, &info);
            let lower = raw.to_lowercase();
            let stem = if lower.ends_with(&ext) { &raw[..raw.len() - ext.len()] } else { raw };
            self.add(&safe_file_name(Some(stem), "Datei"), &ext, Source::File(id.to_owned()))
        });
        self.by_id.insert(id.to_owned(), name.clone());
        name
    }

    fn add(&mut self, stem: &str, ext: &str, source: Source) -> String {
        let name = unique(&mut self.names, stem, ext);
        self.entries.push(Entry { path: format!("_assets/{name}"), source });
        name
    }
}

/// Endung mit Punkt, kleingeschrieben (leer, wenn unbekannt). Ein Bildtext wie „Versuch 1.2“ ist keine:
/// Der Typ der Datei geht vor, sobald die Endung im Namen nichts Bekanntes ist.
fn extension(name: &str, info: &FileInfo) -> String {
    let of = |name: &str| {
        let (_, ext) = name.rsplit_once('.')?;
        let ok = (1..=8).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric());
        ok.then(|| format!(".{}", ext.to_ascii_lowercase()))
    };
    of(name)
        .filter(|_| mime_from_name(name).is_some())
        .or_else(|| extension_for(&info.mime).map(|e| format!(".{e}")))
        .or_else(|| of(&info.name))
        .or_else(|| of(name))
        .unwrap_or_default()
}

/// Freier Name `stem` + `ext`, sonst mit „ (2)“ …. Ohne Groß/klein: Windows und macOS überschrieben beim
/// Entpacken sonst „Mathe.md“ mit „mathe.md“.
fn unique(used: &mut HashSet<String>, stem: &str, ext: &str) -> String {
    let mut name = format!("{stem}{ext}");
    let mut n = 2;
    while !used.insert(name.to_lowercase()) {
        name = format!("{stem} ({n}){ext}");
        n += 1;
    }
    name
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::model::Model;

    fn model(pages: &[Value]) -> Model {
        let mut m = Model::new();
        for (i, page) in pages.iter().enumerate() {
            let time = format!("2026-01-01T00:00:{i:02}.000Z");
            m.apply_local(Model::local_event("pageCreate", page.clone(), &format!("e{i}"), &time));
        }
        m
    }

    fn sample() -> Model {
        let film = ":::file file:v Film.mp4\n\n![Versuch 1.2](img:a)\n\n![weg](img:fehlt)";
        model(&[
            json!({ "id": "m", "title": "Mathe", "workspaceId": "w", "content": film, "coverImg": "cover:1" }),
            json!({ "id": "k", "title": "Kapitel?", "workspaceId": "w", "parentId": "m", "content": "![x](img:a)" }),
            json!({ "id": "n", "title": "mathe", "workspaceId": "w", "content": "Text", "pdfId": "pdf:1" }),
            json!({ "id": "h", "title": "Übung", "workspaceId": "w", "kind": "heft" }),
            json!({ "id": "x", "title": "Anderswo", "workspaceId": "w2", "content": "![x](img:z)" }),
        ])
    }

    fn info(id: &str) -> Option<FileInfo> {
        let (name, mime) = match id {
            "file:v" => ("Film.mp4", "video/mp4"),
            "img:a" => ("IMG_1.PNG", "image/png"),
            "cover:1" => ("c.jpg", "image/jpeg"),
            "pdf:1" => ("Skript.pdf", "application/pdf"),
            _ => return None,
        };
        Some(FileInfo { name: name.into(), mime: mime.into() })
    }

    #[test]
    fn baum_medien_und_hefte() {
        let m = sample();
        assert_eq!(file_ids(m.state(), "w"), ["file:v", "img:a", "img:fehlt", "cover:1", "pdf:1"]);
        assert_eq!(heft_ids(m.state(), "w"), ["h"]);
        let entries = workspace_entries(m.state(), "w", &info, &|_| true);
        let text = |path: &str| match &entries.iter().find(|e| e.path == path).unwrap().source {
            Source::Text(t) => t.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            text("Mathe.md"),
            "# Mathe\n\n![Cover](_assets/Mathe%20Cover.jpg)\n\n[Film.mp4](_assets/Film.mp4)\n\n\
             ![Versuch 1.2](_assets/Versuch%201.2.png)\n\n![weg](img:fehlt)"
        );
        assert_eq!(text("Mathe/Kapitel_.md"), "# Kapitel?\n\n![x](../_assets/Versuch%201.2.png)");
        assert_eq!(text("mathe (2).md"), "# mathe\n\n[Original-PDF](_assets/mathe.pdf)\n\nText");
        assert!(text("Übung.md").contains("[Heft als PDF](_assets/%C3%9Cbung.pdf)"));
        let assets: Vec<_> = entries.iter().filter(|e| e.path.starts_with("_assets/")).collect();
        assert_eq!(assets.len(), 5);
        assert!(assets.iter().any(|e| e.source == Source::Heft("h".into())));
    }

    #[test]
    fn heft_ohne_pdf_und_leerer_bereich() {
        let m = sample();
        let entries = workspace_entries(m.state(), "w", &|_| None, &|_| false);
        assert!(entries.iter().all(|e| matches!(e.source, Source::Text(_))));
        assert!(workspace_entries(m.state(), "gibtsnicht", &info, &|_| true).is_empty());
    }
}

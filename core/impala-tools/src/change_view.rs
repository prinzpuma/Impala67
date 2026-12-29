//! „Änderungen anzeigen“: eine KI-Änderung lesbar machen, mit denselben Texten in allen Versionen.
//! Grundlage ist der Rückgängig-Satz (`undo.rs`), den die Chat-Nachricht mitspeichert.

use serde::Serialize;
use serde_json::Value;

use crate::{num, truthy_at};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Created,
    Updated,
    Deleted,
}

/// Eine Seite; bei `content_changed` lohnt der Zeilenvergleich von `before` und `after`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageChange {
    pub id: String,
    pub title: String,
    pub kind: ChangeKind,
    /// „Neu“, „Geändert“, „Gelöscht“ oder „Papierkorb“.
    pub badge: String,
    /// „Verschoben · Archiviert“; leer, wenn sich nur der Inhalt geändert hat.
    pub detail: String,
    pub before: String,
    pub after: String,
    pub content_changed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemChange {
    pub label: String,
    pub kind: ChangeKind,
    pub badge: String,
    pub detail: String,
}

/// Karten, Stapel, Hefte …; `icon` ist ein Name aus `web/icons.svg`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChangeSection {
    pub title: String,
    pub icon: String,
    pub items: Vec<ItemChange>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChangeView {
    /// „Neu: 2“, „Geändert: 1“ … (nur, was vorkommt).
    pub counts: Vec<(ChangeKind, String)>,
    pub pages: Vec<PageChange>,
    pub sections: Vec<ChangeSection>,
}

/// Vorher/Nachher eines Eintrags aus dem Rückgängig-Satz.
struct Entry<'a> {
    id: String,
    before: Option<&'a Value>,
    after: Option<&'a Value>,
}

fn object<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.get(key).filter(|o| o.is_object())
}

fn text<'a>(v: Option<&'a Value>, key: &str) -> &'a str {
    v.and_then(|v| v.get(key)).and_then(Value::as_str).unwrap_or_default()
}

fn entries<'a>(set: &'a Value, key: &str) -> Vec<Entry<'a>> {
    let list = set.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    list.iter()
        .enumerate()
        .map(|(i, x)| Entry {
            id: x.get("id").and_then(Value::as_str).map_or_else(|| format!("{key}-{i}"), str::to_owned),
            before: object(x, "before"),
            after: object(x, "after"),
        })
        .collect()
}

impl Entry<'_> {
    /// Neuer, sonst alter Wert; Leerraum zählt nicht.
    fn latest(&self, key: &str) -> Option<&str> {
        [self.after, self.before].into_iter().map(|v| text(v, key).trim()).find(|s| !s.is_empty())
    }

    fn differs(&self, key: &str) -> bool {
        text(self.before, key) != text(self.after, key)
    }

    fn moved_in_order(&self) -> bool {
        let order = |v: Option<&Value>| v.and_then(|v| num(v, "order"));
        order(self.before) != order(self.after)
    }

    /// Ist der Haken `key` dazugekommen (`Some(true)`) oder weggefallen (`Some(false)`)?
    fn flipped(&self, key: &str) -> Option<bool> {
        let set = |v: Option<&Value>| v.is_some_and(|v| truthy_at(v, key));
        (set(self.before) != set(self.after)).then(|| set(self.after))
    }

    /// Art und Plakette; der Weg in den Papierkorb und zurück kommt als Hinweis (`restored`) dazu.
    fn kind(&self, notes: &mut Vec<String>, restored: &str) -> (ChangeKind, String) {
        let (kind, badge) = match (self.before, self.after) {
            (None, Some(_)) => (ChangeKind::Created, "Neu"),
            (Some(_), None) => (ChangeKind::Deleted, "Gelöscht"),
            _ => match self.flipped("trashed") {
                Some(true) => {
                    notes.push("In den Papierkorb verschoben".into());
                    (ChangeKind::Deleted, "Papierkorb")
                }
                back => {
                    notes.extend(back.map(|_| restored.to_owned()));
                    (ChangeKind::Updated, "Geändert")
                }
            },
        };
        (kind, badge.into())
    }

    /// Vorher und nachher vorhanden, also bearbeitet statt angelegt oder gelöscht?
    fn edited(&self) -> bool {
        self.before.is_some() && self.after.is_some()
    }

    fn page(&self) -> PageChange {
        let mut notes = Vec::new();
        let (kind, badge) = self.kind(&mut notes, "Aus dem Papierkorb wiederhergestellt");
        if self.edited() {
            notes.extend(
                self.flipped("archived").map(|on| if on { "Archiviert" } else { "Aus dem Archiv geholt" }.to_owned()),
            );
            if self.differs("title") {
                let (old, new) = (text(self.before, "title"), text(self.after, "title"));
                notes.push(if old.is_empty() {
                    "Titel gesetzt".into()
                } else {
                    format!("Titel: „{old}“ → „{new}“")
                });
            }
            if self.differs("parentId") {
                notes.push("Verschoben".into());
            }
            if self.differs("gnFolderId") {
                notes.push("Heft-Ordner geändert".into());
            }
        }
        PageChange {
            id: self.id.clone(),
            title: self.latest("title").unwrap_or("Unbenannte Seite").into(),
            kind,
            badge,
            detail: notes.join(" · "),
            before: text(self.before, "content").into(),
            after: text(self.after, "content").into(),
            content_changed: self.differs("content"),
        }
    }

    fn card(&self) -> ItemChange {
        let mut notes: Vec<String> = self.latest("deck").map(str::to_owned).into_iter().collect();
        let (kind, badge) = self.kind(&mut notes, "Wiederhergestellt");
        if kind == ChangeKind::Updated {
            let mut changed: Vec<&str> = [("front", "Vorderseite"), ("back", "Rückseite"), ("deck", "Stapel")]
                .into_iter()
                .filter_map(|(key, label)| self.differs(key).then_some(label))
                .collect();
            changed.extend(self.flipped("suspended").map(|on| if on { "Ausgesetzt" } else { "Aktiviert" }));
            if !changed.is_empty() {
                notes.push(changed.join(", "));
            }
        }
        let label = self.latest("front").and_then(|s| s.lines().next()).map_or("Karteikarte", str::trim);
        ItemChange { label: label.into(), kind, badge, detail: notes.join(" · ") }
    }

    fn deck(&self) -> ItemChange {
        let mut notes = Vec::new();
        let (kind, badge) = self.kind(&mut notes, "Wiederhergestellt");
        if kind == ChangeKind::Updated && self.moved_in_order() {
            notes.push("Reihenfolge geändert".into());
        }
        ItemChange { label: self.latest("name").unwrap_or(&self.id).into(), kind, badge, detail: notes.join(" · ") }
    }

    fn heft(&self, pages: &[PageChange]) -> ItemChange {
        let count = |v: Option<&Value>| v.and_then(|v| v["pages"].as_array()).map_or(0, Vec::len);
        let (old, new) = (count(self.before), count(self.after));
        let (kind, badge) = self.kind(&mut Vec::new(), "");
        ItemChange {
            label: pages.iter().find(|p| p.id == self.id).map_or("Heft", |p| &p.title).into(),
            kind,
            badge,
            detail: if old == new { "Handschrift-Seiten geändert".into() } else { format!("Seiten: {old} → {new}") },
        }
    }

    fn folder(&self) -> ItemChange {
        let mut notes = Vec::new();
        let (kind, badge) = self.kind(&mut notes, "Wiederhergestellt");
        if self.edited() {
            let old = text(self.before, "title");
            if self.differs("title") && !old.is_empty() {
                notes.push(format!("Vorher: „{old}“"));
            }
            if self.differs("parentId") {
                notes.push("Verschoben".into());
            }
            if self.moved_in_order() {
                notes.push("Reihenfolge geändert".into());
            }
        }
        ItemChange { label: self.latest("title").unwrap_or("Ordner").into(), kind, badge, detail: notes.join(" · ") }
    }
}

/// Ansicht zu den Zusatzfeldern einer Änderungs-Nachricht: `undo`, bei älteren Nachrichten eine einzelne Seite
/// (`before`/`after`/`pageId`/`pageTitle`/`created`). `None`: nichts zu zeigen.
pub fn change_view(message: &Value) -> Option<ChangeView> {
    let (mut pages, mut sections) = (Vec::new(), Vec::new());
    if let Some(set) = object(message, "undo") {
        pages.extend(entries(set, "pages").iter().map(Entry::page));
        let mut section = |title: &str, icon: &str, items: Vec<ItemChange>| {
            if !items.is_empty() {
                sections.push(ChangeSection { title: title.into(), icon: icon.into(), items });
            }
        };
        section("Karteikarten", "cards", entries(set, "cards").iter().map(Entry::card).collect());
        section("Stapel", "layers", entries(set, "decks").iter().map(Entry::deck).collect());
        section("Hefte", "pen-tool", entries(set, "heftDocs").iter().map(|e| e.heft(&pages)).collect());
        section("Heft-Ordner", "folder", entries(set, "gnFolders").iter().map(Entry::folder).collect());
        let options = object(set, "deckConf").map(|_| ItemChange {
            label: "Lernoptionen".into(),
            kind: ChangeKind::Updated,
            badge: "Geändert".into(),
            detail: "Stapel-Einstellungen geändert".into(),
        });
        section("Einstellungen", "layers", options.into_iter().collect());
    } else {
        let created = truthy_at(message, "created");
        let entry = Entry {
            id: text(Some(message), "pageId").into(),
            before: object(message, "before"),
            after: object(message, "after"),
        };
        if entry.before.is_none() && entry.after.is_none() {
            return None;
        }
        let mut page = entry.page();
        // Diese Nachrichten merkten sich nur Titel und Inhalt; „Titel gesetzt“ u. Ä. wäre geraten.
        page.detail.clear();
        if entry.latest("title").is_none() && !text(Some(message), "pageTitle").is_empty() {
            page.title = text(Some(message), "pageTitle").into();
        }
        if created {
            (page.kind, page.badge) = (ChangeKind::Created, "Neu".into());
        }
        pages.push(page);
    }
    let kinds = || pages.iter().map(|p| p.kind).chain(sections.iter().flat_map(|s| &s.items).map(|i| i.kind));
    let counts: Vec<_> =
        [(ChangeKind::Created, "Neu"), (ChangeKind::Updated, "Geändert"), (ChangeKind::Deleted, "Gelöscht")]
            .into_iter()
            .map(|(kind, label)| (kind, label, kinds().filter(|k| *k == kind).count()))
            .filter(|(_, _, n)| *n > 0)
            .map(|(kind, label, n)| (kind, format!("{label}: {n}")))
            .collect();
    (!counts.is_empty()).then_some(ChangeView { counts, pages, sections })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rueckgaengig_satz_wird_lesbar() {
        let v = change_view(&json!({ "undo": {
            "pages": [
                { "id": "p", "before": { "title": "Alt", "content": "a" }, "after": { "title": "Neu", "content": "b", "parentId": "x", "archived": true } },
                { "id": "t", "before": { "title": "Weg" }, "after": { "title": "Weg", "trashed": true } },
                { "id": "h", "before": null, "after": { "title": "Mein Heft" } },
            ],
            "cards": [
                { "id": "c", "before": { "front": "\n Frage \nmehr", "back": "1", "deck": "Bio" }, "after": { "front": "\n Frage \nmehr", "back": "2", "deck": "Bio", "suspended": true } },
                { "id": "d", "before": { "front": "x", "trashed": true }, "after": { "front": "x" } },
            ],
            "decks": [{ "id": "Bio", "before": { "order": 1 }, "after": { "order": 2.0 } }],
            "heftDocs": [{ "id": "h", "before": { "pages": [1] }, "after": { "pages": [1, 2] } }],
            "gnFolders": [{ "id": "f", "before": { "title": "Uni" }, "after": { "title": "Studium" } }],
            "deckConf": { "before": {}, "after": {} },
        } }))
        .unwrap();
        let counts: Vec<&str> = v.counts.iter().map(|c| c.1.as_str()).collect();
        assert_eq!(counts, ["Neu: 1", "Geändert: 7", "Gelöscht: 1"]);
        assert_eq!(v.pages[0].detail, "Archiviert · Titel: „Alt“ → „Neu“ · Verschoben");
        assert!(v.pages[0].content_changed);
        assert_eq!(
            (v.pages[1].badge.as_str(), v.pages[1].detail.as_str()),
            ("Papierkorb", "In den Papierkorb verschoben")
        );
        assert_eq!((v.pages[2].badge.as_str(), v.pages[2].detail.as_str()), ("Neu", ""));
        let items: Vec<(&str, &str)> =
            v.sections.iter().flat_map(|s| &s.items).map(|i| (i.label.as_str(), i.detail.as_str())).collect();
        assert_eq!(
            items,
            [
                ("Frage", "Bio · Rückseite, Ausgesetzt"),
                ("x", "Wiederhergestellt"),
                ("Bio", "Reihenfolge geändert"),
                ("Mein Heft", "Seiten: 1 → 2"),
                ("Studium", "Vorher: „Uni“"),
                ("Lernoptionen", "Stapel-Einstellungen geändert"),
            ]
        );
    }

    #[test]
    fn aeltere_nachrichten_und_leeres() {
        let v =
            change_view(&json!({ "pageId": "p", "pageTitle": "Seite", "created": true, "after": { "content": "x" } }));
        let page = &v.unwrap().pages[0];
        assert_eq!((page.title.as_str(), page.badge.as_str(), page.after.as_str()), ("Seite", "Neu", "x"));
        assert_eq!(change_view(&json!({ "undo": { "pages": [], "cards": [] } })), None);
        assert_eq!(change_view(&json!({ "pageId": "p" })), None);
        assert_eq!(change_view(&json!("kaputt")), None);
    }
}

//! Bibliothek: Heft-Regal (`organize_library`: Ordner anlegen, umbenennen, löschen, Hefte und Ordner
//! einsortieren) und Cover (`set_cover`). Das Regal ist unabhängig vom Seitenbaum: Ordner liegen in
//! `gnFolders`, Hefte zeigen per `gnFolderId` darauf, die Reihenfolge steht in `order`/`gnOrder`
//! (gemeinsam sortiert, wie `gn_shelf` sie zeigt).

use std::collections::BTreeSet;

use impala_model::library::{COVER_PRESETS, gn_shelf};
use impala_model::{GnFolder, State};
use serde_json::{Value, json};

use crate::{Res, Tools, arg, fail, lower, num, targ};

/// Muster, die es nur als Seiten-Banner gibt (`EXTRA_COVERS` in render.js). Hefte haben kein
/// Banner, nur ihr Regal-Cover: dort gelten allein die Farben aus `COVER_PRESETS`.
const BANNER_ONLY: [&str; 4] = ["aurora", "karo", "linien", "punkte"];

/// Prüft eine Cover-Farbe für Seite oder Heft (Ausführung und Trockenlauf).
pub(crate) fn cover_color_error(color: &str, heft: bool) -> Option<String> {
    let banner: &[&str] = if heft { &[] } else { &BANNER_ONLY };
    let allowed: Vec<&str> = COVER_PRESETS.iter().chain(banner).copied().collect();
    if allowed.contains(&color) {
        return None;
    }
    let why = if heft && BANNER_ONLY.contains(&color) { "Hefte haben kein Banner" } else { "Unbekannte Farbe" };
    Some(format!("{why}: „{color}“. Erlaubt: {}.", allowed.join(", ")))
}
/// Abstand neuer Plätze am Rand (Reihenfolge-Werte sind sonst Zeitstempel in ms).
const ORDER_STEP: f64 = 1000.0;
/// Größe der Regal-Übersicht (Einträge), damit sie ins Ergebnis-Limit passt.
const LIST_MAX: usize = 400;

/// Ordner als Pfad (`Uni/Mathe`).
fn folder_path(state: &State, f: &GnFolder) -> String {
    let mut parts = vec![f.title.clone().unwrap_or_default()];
    let mut cur = f.parent();
    for _ in 0..64 {
        let Some(p) = cur.and_then(|c| state.gn_folders.get(c)) else { break };
        parts.push(p.title.clone().unwrap_or_default());
        cur = p.parent();
    }
    parts.reverse();
    parts.join("/")
}

fn folder_id(f: &GnFolder) -> String {
    f.id.clone().unwrap_or_default()
}

/// Ordner per ID, Pfad (`Uni/Mathe`) oder eindeutigem Namen; `Ok(None)` = oberste Ebene.
fn find_folder(state: &State, name: &str) -> Result<Option<String>, String> {
    let name = name.trim().trim_matches('/');
    if name.is_empty() {
        return Ok(None);
    }
    if state.gn_folders.contains_key(name) {
        return Ok(Some(name.to_owned()));
    }
    let want = lower(name);
    let by_path: Vec<&GnFolder> = state.gn_folders.values().filter(|f| lower(&folder_path(state, f)) == want).collect();
    let hits = if by_path.is_empty() {
        state.gn_folders.values().filter(|f| lower(f.title.as_deref().unwrap_or("")) == want).collect()
    } else {
        by_path
    };
    match hits.as_slice() {
        [one] => Ok(Some(folder_id(one))),
        [] => fail(format!("Ordner nicht gefunden: {name}")),
        many => fail(format!(
            "Ordnername „{name}“ ist mehrdeutig – Pfad angeben: {}",
            many.iter().map(|f| folder_path(state, f)).collect::<Vec<_>>().join(", ")
        )),
    }
}

/// Heft (aktiv) per ID oder Titel.
fn find_heft(state: &State, name: &str) -> Option<String> {
    let name = name.trim();
    if state.pages.get(name).is_some_and(|p| p.is_heft() && !p.is_trashed()) {
        return Some(name.to_owned());
    }
    let want = lower(name);
    let active = state.active_pages();
    active
        .iter()
        .find(|p| p.is_heft() && lower(p.title()) == want)
        .or_else(|| {
            state.find_page(name, false).filter(|p| p.is_heft()).and_then(|p| active.iter().find(|a| a.id() == p.id()))
        })
        .map(|p| p.id().to_owned())
}

/// Reihenfolge-Wert für Platz `position` (1 = vorne, ohne = hinten) im Ordner `folder`, ohne `moving`.
fn order_at(state: &State, folder: Option<&str>, position: Option<f64>, moving: &str, now_ms: i64) -> f64 {
    let orders: Vec<f64> =
        gn_shelf(state, folder, "all", "").items.into_iter().filter(|e| e.id != moving).map(|e| e.order).collect();
    let at = position.filter(|p| p.is_finite() && *p >= 1.0).map(|p| p as usize - 1);
    match (at, orders.first(), orders.last()) {
        (_, None, _) | (_, _, None) => now_ms as f64,
        (Some(0), Some(first), _) => first - ORDER_STEP,
        (Some(i), _, _) if i < orders.len() => (orders[i - 1] + orders[i]) / 2.0,
        (_, _, Some(last)) => last + ORDER_STEP,
    }
}

impl Tools<'_> {
    // ---- Lesen

    /// Regal als Baum (`inspect` kind `library`): Ordner mit Inhalt in Anzeige-Reihenfolge.
    pub(crate) fn library_overview(&self, a: &Value) -> Res {
        let state = self.host.model().state();
        let root = find_folder(state, &arg(a, "folder"))?;
        let mut titles: Vec<String> =
            state.active_pages().iter().filter(|p| p.is_heft()).map(|p| lower(p.title())).collect();
        titles.sort();
        let twins: BTreeSet<String> = titles.windows(2).filter(|w| w[0] == w[1]).map(|w| w[0].clone()).collect();
        let mut budget = LIST_MAX;
        fn walk(
            state: &State,
            folder: Option<&str>,
            twins: &BTreeSet<String>,
            budget: &mut usize,
            depth: usize,
        ) -> Vec<Value> {
            let mut out = vec![];
            for e in gn_shelf(state, folder, "all", "").items {
                if *budget == 0 {
                    out.push(json!({ "more": "… gekürzt – folder angeben" }));
                    break;
                }
                *budget -= 1;
                if e.kind == "folder" {
                    let title = state.gn_folders.get(&e.id).and_then(|f| f.title.clone()).unwrap_or_default();
                    let items = if depth < 12 { walk(state, Some(&e.id), twins, budget, depth + 1) } else { vec![] };
                    out.push(json!({ "folder": title, "items": items }));
                } else if let Some(p) = state.pages.get(&e.id) {
                    let mut h = json!({ "heft": p.title() });
                    if twins.contains(&lower(p.title())) {
                        h["id"] = Value::from(p.id());
                    }
                    out.push(h);
                }
            }
            out
        }
        let shelf = walk(state, root.as_deref(), &twins, &mut budget, 0);
        Ok(json!({
            "folder": root.as_deref().and_then(|r| state.gn_folders.get(r)).map(|f| folder_path(state, f)),
            "shelf": shelf,
            "folders": state.gn_folders.len(),
            "hefte": titles.len(),
            "hint": "Sortieren: moves in gewünschter Reihenfolge (ohne position = hinten anhängen). Ordner mit Pfad (Uni/Mathe) eindeutig machen.",
        }))
    }

    // ---- Trockenlauf

    /// Prüft eine Regal-Operation gegen den Stand plus die Ordner, die frühere Operationen anlegen.
    pub(crate) fn library_dry(&self, op: &Value, new_folders: &mut BTreeSet<String>) -> Result<(), String> {
        let state = self.host.model().state();
        let known = |name: &str, new: &BTreeSet<String>| {
            let n = lower(name.trim().trim_matches('/'));
            n.is_empty() || new.contains(&n) || find_folder(state, name).is_ok()
        };
        let need = |name: &str, new: &BTreeSet<String>| {
            if known(name, new) { Ok(()) } else { find_folder(state, name).map(|_| ()) }
        };
        match op.get("op").and_then(Value::as_str).unwrap_or("") {
            "library.folder_create" => {
                let parent = arg(op, "parent");
                need(&parent, new_folders)?;
                // Jeder Teil des Pfads ist danach bekannt (als Name und als Pfad).
                let mut path = lower(parent.trim().trim_matches('/'));
                for part in arg(op, "folder").split('/').map(str::trim).filter(|p| !p.is_empty()) {
                    path = if path.is_empty() { lower(part) } else { format!("{path}/{}", lower(part)) };
                    new_folders.insert(lower(part));
                    new_folders.insert(path.clone());
                }
            }
            "library.folder_rename" => {
                need(&arg(op, "folder"), new_folders)?;
                new_folders.insert(lower(&targ(op, "to")));
            }
            "library.folder_delete" => need(&arg(op, "folder"), new_folders)?,
            "library.move" => {
                let item = arg(op, "item");
                if find_heft(state, &item).is_none() && !known(&item, new_folders) {
                    return fail(format!("Kein Heft oder Ordner „{}“ im Regal", item.trim()));
                }
                need(&arg(op, "to"), new_folders)?;
            }
            _ => {}
        }
        Ok(())
    }

    // ---- Schreiben

    pub(crate) fn library_folder_create(&mut self, a: &Value) -> Res {
        let mut parent = find_folder(self.host.model().state(), &arg(a, "parent"))?;
        let parts: Vec<String> =
            arg(a, "folder").split('/').map(|p| p.trim().to_owned()).filter(|p| !p.is_empty()).collect();
        if parts.is_empty() {
            return fail("Ordnername fehlt.");
        }
        let mut created = vec![];
        for part in &parts {
            let state = self.host.model().state();
            let existing = state
                .gn_folders
                .values()
                .find(|f| f.parent() == parent.as_deref() && lower(f.title.as_deref().unwrap_or("")) == lower(part))
                .map(folder_id);
            if let Some(id) = existing {
                parent = Some(id);
                continue;
            }
            let id = self.host.new_id();
            let order = order_at(self.host.model().state(), parent.as_deref(), None, &id, self.ctx.now_ms);
            self.ev("gnFolderCreate", json!({ "id": id, "title": part, "parentId": parent, "order": order }))?;
            created.push(part.clone());
            parent = Some(id);
        }
        let state = self.host.model().state();
        let path = parent.as_deref().and_then(|p| state.gn_folders.get(p)).map(|f| folder_path(state, f));
        Ok(json!({ "ok": true, "folder": path, "created": created, "existed": created.is_empty() }))
    }

    pub(crate) fn library_folder_rename(&mut self, a: &Value) -> Res {
        let state = self.host.model().state();
        let Some(id) = find_folder(state, &arg(a, "folder"))? else { return fail("folder fehlt.") };
        let to = targ(a, "to");
        if to.is_empty() || to.contains('/') {
            return fail("to: neuer Name ohne „/“ angeben.");
        }
        let f = state.gn_folders.get(&id).cloned().unwrap_or_default();
        let from = folder_path(state, &f);
        // Kein eigenes Umbenennen-Event: gnFolderCreate mit derselben ID behält Ort und Reihenfolge.
        self.ev("gnFolderCreate", json!({ "id": id, "title": to, "parentId": f.parent(), "order": f.order }))?;
        Ok(json!({ "ok": true, "from": from, "title": to }))
    }

    pub(crate) fn library_move(&mut self, a: &Value) -> Res {
        let state = self.host.model().state();
        let item = arg(a, "item");
        let to = find_folder(state, &arg(a, "to"))?;
        let to_path = to.as_deref().and_then(|t| state.gn_folders.get(t)).map(|f| folder_path(state, f));
        let position = num(a, "position");
        if let Some(heft) = find_heft(state, &item) {
            let order = order_at(state, to.as_deref(), position, &heft, self.ctx.now_ms);
            let title = state.pages.get(&heft).map(|p| p.title().to_owned()).unwrap_or_default();
            self.ev("gnItemMove", json!({ "id": heft, "folderId": to, "order": order }))?;
            return Ok(json!({ "ok": true, "heft": title, "to": to_path }));
        }
        let Some(id) = find_folder(state, &item)? else { return fail("item fehlt.") };
        let mut cur = to.clone();
        for _ in 0..10_000 {
            let Some(c) = cur else { break };
            if c == id {
                return fail("Ein Ordner lässt sich nicht in sich selbst oder einen Unterordner verschieben.");
            }
            cur = state.gn_folders.get(&c).and_then(|f| f.parent()).map(str::to_owned);
        }
        let order = order_at(state, to.as_deref(), position, &id, self.ctx.now_ms);
        let title = state.gn_folders.get(&id).and_then(|f| f.title.clone()).unwrap_or_default();
        self.ev("gnFolderMove", json!({ "id": id, "parentId": to, "order": order }))?;
        Ok(json!({ "ok": true, "folder": title, "to": to_path }))
    }

    pub(crate) fn library_folder_delete(&mut self, a: &Value) -> Res {
        let state = self.host.model().state();
        let Some(id) = find_folder(state, &arg(a, "folder"))? else { return fail("folder fehlt.") };
        let path = state.gn_folders.get(&id).map(|f| folder_path(state, f)).unwrap_or_default();
        let moved_up = impala_model::library::gn_folder_direct_count(state, &id);
        self.ev("gnFolderDelete", json!({ "id": id }))?;
        Ok(json!({ "ok": true, "deleted": path, "movedUp": moved_up }))
    }

    /// Cover setzen: Farbe/Muster, gespeichertes Bild (`cover_img`, legt die App-Hülle an) oder entfernen.
    pub(crate) fn set_cover(&mut self, a: &Value) -> Res {
        let id = self.page_by_title(&arg(a, "page_title"))?;
        let (color, img) = (targ(a, "color"), targ(a, "cover_img"));
        let patch = if !img.is_empty() {
            if !img.starts_with("cover:") {
                return fail("cover_img muss ein gespeichertes Cover-Bild sein.");
            }
            json!({ "cover": null, "coverImg": img })
        } else if !color.is_empty() {
            let heft = self.host.model().state().pages.get(&id).is_some_and(|p| p.is_heft());
            if let Some(e) = cover_color_error(&color, heft) {
                return fail(e);
            }
            json!({ "cover": color, "coverImg": null })
        } else {
            json!({ "cover": null, "coverImg": null })
        };
        let title = self.page_json(&id)["title"].clone();
        self.ev("pageUpdate", json!({ "id": id, "patch": patch }))?;
        Ok(
            json!({ "ok": true, "title": title, "cover": if img.is_empty() { Value::from(color) } else { Value::from("Bild") } }),
        )
    }
}

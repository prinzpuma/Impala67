//! Änderungs-Satz einer KI-Aktion bilden und zurückspielen.

use std::collections::BTreeSet;

use impala_heft::HeftDoc;
use impala_heft::diff::Shadow;
use impala_heft::diff_document;
use impala_model::Model;
use impala_model::tree::deck_in_tree;
use serde_json::{Value, json};

use crate::{Host, Tools, fail, ser, str_of, truthy_at};

// ---------------------------------------------------------------------------
// Änderungs-Satz und Rückgängig

/// Stand vor einer KI-Aktion (nur die potenziell betroffenen Sammlungen und die beschriebenen Hefte).
pub(crate) struct Snapshot {
    pages: Option<impala_model::JsMap<impala_model::Page>>,
    cards: Option<impala_model::JsMap<impala_model::Card>>,
    decks: Option<impala_model::JsMap<impala_model::Deck>>,
    /// Eigene Lernoptionen je Stapel: Sie ziehen beim Umbenennen und Verschieben mit.
    deck_conf: Option<Value>,
    /// Ordner des Heft-Regals (`organize_library`).
    folders: Option<impala_model::JsMap<impala_model::GnFolder>>,
    hefte: Vec<(String, Option<HeftDoc>)>,
}

fn changed<T: PartialEq + serde::Serialize>(
    before: Option<&impala_model::JsMap<T>>,
    after: &impala_model::JsMap<T>,
) -> Value {
    let Some(before) = before else {
        return json!([]);
    };
    let ids: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    Value::Array(
        ids.into_iter()
            .filter(|id| before.get(id) != after.get(id))
            .map(|id| json!({ "id": id, "before": before.get(id).map(ser), "after": after.get(id).map(ser) }))
            .collect(),
    )
}

fn conf_json(state: &impala_model::State) -> Value {
    state.settings.deck_conf.as_ref().map_or_else(|| json!({}), |c| Value::Object(c.clone()))
}

/// Heft-Vergleich ohne `rev` (der Zähler unterscheidet sich zwischen Geräten).
fn heft_json(doc: Option<&HeftDoc>) -> Value {
    doc.map_or(Value::Null, |d| json!({ "pages": ser(&d.pages) }))
}

impl Snapshot {
    pub(crate) fn take(operations: &[Value], tools: &Tools<'_>) -> Snapshot {
        let state = tools.host.model().state();
        let (mut need_pages, mut need_cards, mut need_decks, mut need_folders) = (false, false, false, false);
        let mut hefte: Vec<(String, Option<HeftDoc>)> = vec![];
        for op in operations {
            let kind = op.get("op").and_then(Value::as_str);
            match kind {
                Some(
                    "page.create" | "page.append" | "page.replace" | "page.patch" | "page.props" | "page.rename"
                    | "page.move" | "page.trash" | "page.archive" | "page.unarchive" | "page.cover" | "heft.append",
                ) => need_pages = true,
                // Hefte einsortieren ändert Seiten (gnFolderId), Ordner löschen auch deren Inhalt.
                Some(k) if k.starts_with("library.") => {
                    need_pages = true;
                    need_folders = true;
                }
                Some(
                    "card.create" | "card.update" | "card.move" | "deck.create" | "deck.rename" | "deck.move"
                    | "deck.trash",
                ) => {
                    need_cards = true;
                    need_decks = true;
                }
                Some("card.trash" | "card.suspend" | "card.reset") => need_cards = true,
                _ => {
                    need_pages = true;
                    need_cards = true;
                    need_decks = true;
                    need_folders = true;
                }
            }
            // `page.append` schreibt in ein Heft ebenso ein Textfeld.
            if matches!(kind, Some("heft.append" | "page.append"))
                && let Some(id) = tools.page_id(&str_of(&op["title"]))
                && !hefte.iter().any(|(h, _)| *h == id)
            {
                hefte.push((id.clone(), state.hefte.get(&id).cloned()));
            }
        }
        Snapshot {
            pages: need_pages.then(|| state.pages.clone()),
            cards: need_cards.then(|| state.cards.clone()),
            decks: need_decks.then(|| state.decks.clone()),
            deck_conf: need_decks.then(|| conf_json(state)),
            folders: need_folders.then(|| state.gn_folders.clone()),
            hefte,
        }
    }

    pub(crate) fn undo_set(&self, model: &Model) -> Value {
        let state = model.state();
        let heft: Vec<Value> = self
            .hefte
            .iter()
            .filter_map(|(id, before)| {
                let after = state.hefte.get(id);
                let (b, a) = (heft_json(before.as_ref()), heft_json(after));
                (b != a).then(|| json!({ "id": id, "before": before.as_ref().map(ser), "after": after.map(ser) }))
            })
            .collect();
        let mut set = json!({
            "pages": changed(self.pages.as_ref(), &state.pages),
            "cards": changed(self.cards.as_ref(), &state.cards),
            "decks": changed(self.decks.as_ref(), &state.decks),
            "heftDocs": heft,
            "gnFolders": changed(self.folders.as_ref(), &state.gn_folders),
        });
        let conf = conf_json(state);
        if let Some(before) = self.deck_conf.as_ref().filter(|b| **b != conf) {
            set["deckConf"] = json!({ "before": before, "after": conf });
        }
        set
    }
}

fn now_of(model: &Model, key: &str, id: &str) -> Value {
    let state = model.state();
    match key {
        "pages" => state.pages.get(id).map(ser),
        "cards" => state.cards.get(id).map(ser),
        "decks" => state.decks.get(id).map(ser),
        "gnFolders" => state.gn_folders.get(id).map(ser),
        _ => None,
    }
    .unwrap_or(Value::Null)
}

fn without(v: &Value, keys: &[&str]) -> Value {
    let mut v = v.clone();
    if let Value::Object(o) = &mut v {
        for k in keys {
            o.shift_remove(*k);
        }
    }
    v
}

/// Vergleichsform eines Eintrags. Ein zurückgenommenes Löschen, Aussetzen oder Archivieren hinterlässt `false`
/// bzw. `null`, wo vorher nichts stand, und jede Rücknahme setzt Zeitstempel neu (auch `created` eines wieder
/// angelegten Stapels). Beides zählt nicht, sonst wäre die Aktion davor nie mehr rückgängig zu machen.
fn settled(v: &Value) -> Value {
    let mut v = without(v, &["updated", "created", "trashedAt", "archivedAt"]);
    if let Value::Object(o) = &mut v {
        o.retain(|_, x| !matches!(x, Value::Null | Value::Bool(false)));
    }
    plain_numbers(&mut v);
    v
}

/// Der Satz lief in der PWA durch JavaScript: Aus `3.0` wurde dort `3`, gemeint ist dieselbe Zahl.
fn plain_numbers(v: &mut Value) {
    match v {
        Value::Number(n) => *v = n.as_f64().map_or(Value::Null, |x| json!(x)),
        Value::Array(a) => a.iter_mut().for_each(plain_numbers),
        Value::Object(o) => o.values_mut().for_each(plain_numbers),
        _ => {}
    }
}

fn list<'a>(set: &'a Value, key: &str) -> &'a [Value] {
    set.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

/// Vergleichsform eines Hefts: nur die Seiten (`rev` und `v` unterscheiden sich zwischen Geräten).
/// Über das Dokument gelesen, weil der Satz in der PWA durch JavaScript lief und `2600.0` dort `2600` wird.
fn heft_value(v: &Value) -> Value {
    if v.is_null() { Value::Null } else { heft_json(Some(&HeftDoc::from_value(v.clone()))) }
}

/// Änderungs-Satz zurückspielen (wie `undo` in `web/tools.js`); scheitert, wenn die Daten seitdem
/// erneut geändert wurden. Heft-Dokumente werden per Diff auf den alten Stand gebracht.
pub fn apply(host: &mut dyn Host, set: &Value) -> Result<(), String> {
    for key in ["pages", "cards", "decks", "heftDocs", "gnFolders"] {
        for x in list(set, key) {
            let id = str_of(&x["id"]);
            let after = x.get("after").cloned().unwrap_or(Value::Null);
            let (now, after) = if key == "heftDocs" {
                (heft_json(host.model().state().hefte.get(&id)), heft_value(&after))
            } else {
                (now_of(host.model(), key, &id), after)
            };
            // Ein neu angelegtes Heft, in das seither geschrieben wurde: Den Strichen sieht man es an der Seite nicht
            // an, und `pageDelete` nähme sie endgültig mit.
            let written = key == "pages"
                && x.get("before").is_none_or(Value::is_null)
                && now.get("updated") != after.get("updated")
                && host.model().state().hefte.get(&id).is_some_and(|d| {
                    d.pages.iter().any(|p| !(p.strokes.is_empty() && p.images.is_empty() && p.texts.is_empty()))
                });
            let (now, after) = if key == "heftDocs" { (now, after) } else { (settled(&now), settled(&after)) };
            if now != after || written {
                return fail(
                    "Die betroffenen Daten wurden nach der KI-Aktion erneut geändert. Mache zuerst spätere Änderungen rückgängig.",
                );
            }
        }
    }
    let before_of = |x: &Value| x.get("before").filter(|b| !b.is_null()).cloned();
    // Alte Stapel zuerst, damit Karten nie auf fehlende Ziele zeigen.
    for x in list(set, "decks") {
        let id = str_of(&x["id"]);
        if before_of(x).is_some() && !host.model().state().decks.contains_key(&id) {
            host.dispatch("deckCreate", json!({ "name": id }))?;
        }
    }
    // Regal-Ordner vor den Seiten: Hefte zeigen danach wieder auf vorhandene Ordner. Es gibt kein
    // eigenes Umbenennen-Event – `gnFolderCreate` mit derselben ID setzt Name, Ort und Reihenfolge.
    for x in list(set, "gnFolders") {
        let (id, Some(before)) = (str_of(&x["id"]), before_of(x)) else { continue };
        host.dispatch(
            "gnFolderCreate",
            json!({ "id": id, "title": before["title"], "parentId": before["parentId"], "order": before["order"] }),
        )?;
    }
    // Erst der Papierkorb: pageRestore und pageTrash wirken auf den ganzen Unterbaum. Danach bekommt jede
    // Seite ihre alten Felder (auch das Archiv), sonst überschriebe eine Oberseite den Stand ihrer Unterseiten.
    for x in list(set, "pages") {
        let (id, Some(before)) = (str_of(&x["id"]), before_of(x)) else { continue };
        if !host.model().state().pages.contains_key(&id) {
            host.dispatch("pageCreate", before.clone())?;
        }
        if truthy_at(&before, "trashed") != truthy_at(&x["after"], "trashed") {
            host.dispatch(
                if truthy_at(&before, "trashed") { "pageTrash" } else { "pageRestore" },
                json!({ "id": id }),
            )?;
        }
    }
    for x in list(set, "pages") {
        let (id, Some(before)) = (str_of(&x["id"]), before_of(x)) else { continue };
        // Felder, die erst die Aktion gesetzt hat (z. B. gnFolderId, coverImg), wieder leeren:
        // pageUpdate führt nur zusammen und entfernt nichts.
        let mut patch = without(&before, &["id", "created", "updated"]);
        if let (Value::Object(p), Some(a)) = (&mut patch, x["after"].as_object()) {
            for (k, v) in a {
                if !v.is_null() && !p.contains_key(k) && !matches!(k.as_str(), "id" | "created" | "updated") {
                    p.insert(k.clone(), Value::Null);
                }
            }
        }
        host.dispatch("pageUpdate", json!({ "id": id, "patch": patch }))?;
    }
    for x in list(set, "cards") {
        let (id, Some(before)) = (str_of(&x["id"]), before_of(x)) else { continue };
        if !host.model().state().cards.contains_key(&id) {
            host.dispatch("cardCreate", before.clone())?;
        }
        host.dispatch(
            "cardUpdate",
            json!({ "id": id, "patch": without(&before, &["id", "created", "trashed", "trashedAt"]) }),
        )?;
    }
    for x in list(set, "cards") {
        let id = str_of(&x["id"]);
        if before_of(x).is_none() && host.model().state().cards.contains_key(&id) {
            host.dispatch("cardDelete", json!({ "id": id }))?;
        }
    }
    for x in list(set, "pages") {
        let id = str_of(&x["id"]);
        if before_of(x).is_none() && host.model().state().pages.contains_key(&id) {
            host.dispatch("pageDelete", json!({ "id": id }))?;
        }
    }
    for x in list(set, "gnFolders") {
        let id = str_of(&x["id"]);
        if before_of(x).is_none() && host.model().state().gn_folders.contains_key(&id) {
            host.dispatch("gnFolderDelete", json!({ "id": id }))?;
        }
    }
    // `deckDelete` nimmt Unterstapel und Karten endgültig mit. Neu angelegte Stapel deshalb von unten nach oben
    // und nur leere: „Mathe“ gab es vorher vielleicht bloß als Oberstapel von „Mathe::Analysis“.
    let mut added: Vec<String> =
        list(set, "decks").iter().filter(|x| before_of(x).is_none()).map(|x| str_of(&x["id"])).collect();
    added.sort_by_key(|id| std::cmp::Reverse(id.matches("::").count()));
    for id in added {
        let state = host.model().state();
        let used = state.decks.keys().any(|d| *d != id && deck_in_tree(d, &id))
            || state.cards.values().any(|c| deck_in_tree(c.deck_name(), &id));
        if state.decks.contains_key(&id) && !used {
            host.dispatch("deckDelete", json!({ "name": id }))?;
        }
    }
    for x in list(set, "decks") {
        let (id, Some(before)) = (str_of(&x["id"]), before_of(x)) else { continue };
        if let Some(order) = before.get("order").filter(|o| o.is_number()) {
            host.dispatch("deckReorder", json!({ "name": id, "order": order }))?;
        }
        let trashed = truthy_at(&before, "trashed");
        if host.model().state().decks.get(&id).is_some_and(|d| d.is_trashed()) != trashed {
            host.dispatch(if trashed { "deckTrash" } else { "deckRestore" }, json!({ "name": id }))?;
        }
    }
    // Seitdem geänderte Lernoptionen bleiben, wie sie sind.
    if let Some(conf) = set.get("deckConf").filter(|c| c["after"] == conf_json(host.model().state())) {
        host.dispatch("settingsSet", json!({ "deckConf": conf["before"] }))?;
    }
    // Nach den Stapeln, denn deckRestore holt alle Karten eines Stapels zurück, auch einzeln gelöschte.
    // cardRestore holt auch einen gelöschten Stapel zurück, daher nur bei echtem Wechsel.
    for x in list(set, "cards") {
        let (id, Some(before)) = (str_of(&x["id"]), before_of(x)) else { continue };
        let trashed = truthy_at(&before, "trashed");
        if host.model().state().cards.get(&id).is_some_and(|c| c.is_trashed()) != trashed {
            host.dispatch(if trashed { "cardTrash" } else { "cardRestore" }, json!({ "id": id }))?;
        }
    }
    for x in list(set, "heftDocs") {
        let id = str_of(&x["id"]);
        let pages = x.get("before").and_then(|b| b.get("pages")).cloned().unwrap_or(json!([]));
        let target = HeftDoc::from_value(json!({ "v": 2, "rev": 0, "pages": pages }));
        let current = host.model().state().hefte.get(&id).cloned().unwrap_or_default();
        let (ops, _) = diff_document(Some(&Shadow::of(&current)), &target);
        if !ops.is_empty() {
            let ops = serde_json::to_value(&ops).map_err(|e| e.to_string())?;
            host.dispatch("heftOps", json!({ "pageId": id, "ops": ops }))?;
        }
    }
    Ok(())
}

//! Stapel (Pfade mit `::`): anlegen, umbenennen, verschieben, sortieren, duplizieren, archivieren,
//! Papierkorb, Stapel-Optionen und Überblick – mit den Events und Payloads der PWA
//! (`web/app-click-anki.js`, `web/app-sidebar-events.js`, `web/extras.js`, `web/render-anki.js`).

use impala_model::State;
use impala_model::js;
use impala_model::study::StudyOptions;
use impala_model::tree::deck_in_tree;
use serde_json::{Map, Value, json};

use crate::cards::{DeckInfo, wall_now};
use crate::{CoreError, ImpalaCore, Inner, invalid, not_found};

/// Trennzeichen zwischen Eltern- und Unterstapel.
const SEP: &str = "::";
/// Name des Standard-Stapels (nicht umbenennbar, nicht löschbar).
const DEFAULT_DECK: &str = "Standard";

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LeechAction {
    /// Karte nach zu vielen Fehlern aussetzen.
    Suspend,
    /// Nur markieren.
    Mark,
}

/// Stapel-Optionen mit Vererbung (`"Mathe::Analysis"` → `"Mathe"` → `"*"` → Standardwerte).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeckConfig {
    pub new_per_day: u32,
    pub rev_per_day: u32,
    /// Fehler (Nochmal) bis zur Leech-Markierung.
    pub leech_threshold: u32,
    pub leech_action: LeechAction,
}

/// Eine Zeile der Stapel-Übersicht.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeckOverview {
    /// Voller Name; Unterstapel als `"Eltern::Kind"`.
    pub name: String,
    /// Manuelle Reihenfolge (`reorder_decks`), `None` = alphabetisch.
    pub order: Option<f64>,
    /// Aktive Karten im Stapel samt Unterstapeln.
    pub total: u64,
    /// Davon ausgesetzt.
    pub suspended: u64,
    /// Heute zu lernen (Tageslimits eingerechnet), Stapel samt Unterstapeln.
    pub new: u64,
    pub learn: u64,
    pub review: u64,
}

/// Eine Zeile im Stapelbaum mit Kennzahlen.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeckEntry {
    /// Voller Name; Unterstapel als `"Eltern::Kind"`.
    pub name: String,
    /// Kurzname / letzter Abschnitt („Analysis“ bei „Mathe::Analysis“).
    pub label: String,
    /// Elternstapel (`None` bei oberster Ebene).
    pub parent: Option<String>,
    /// Ebene im Baum (0 = oberste Ebene).
    pub depth: i32,
    /// Hat dieser Stapel sichtbare Unterstapel?
    pub has_kids: bool,
    /// Ist dieser Stapel eingeklappt?
    pub collapsed: bool,
    /// Aktive Karten im Stapel samt Unterstapeln.
    pub total: u64,
    /// Davon ausgesetzt.
    pub suspended: u64,
    /// Neue Karten heute (mit Tageslimit).
    pub new: u64,
    /// Offene Lernschritte heute.
    pub learn: u64,
    /// Jetzt fällige Lernschritte.
    pub learn_now: u64,
    /// Fällige Wiederholungen (mit Tageslimit).
    pub review: u64,
    /// Fällige Karten (`review + learn`).
    pub due: u64,
    /// Jetzt fällige Karten (`review + learn_now`).
    pub due_now: u64,
    /// Karten heute offen (`!done`).
    pub open: bool,
    /// Manuelle Reihenfolge (`reorder_decks`), `None` = alphabetisch.
    pub order: Option<f64>,
    /// Eingebettete Übersicht für direkte Kompatibilität (`entry.deck.xxx`).
    pub deck: DeckOverview,
}

impl From<impala_model::tree::DeckTreeEntry> for DeckEntry {
    fn from(e: impala_model::tree::DeckTreeEntry) -> Self {
        let deck = DeckOverview {
            name: e.name.clone(),
            order: e.order,
            total: e.total,
            suspended: e.suspended,
            new: e.new,
            learn: e.learn,
            review: e.review,
        };
        DeckEntry {
            name: e.name,
            label: e.label,
            parent: e.parent,
            depth: e.depth,
            has_kids: e.has_kids,
            collapsed: e.collapsed,
            total: e.total,
            suspended: e.suspended,
            new: e.new,
            learn: e.learn,
            learn_now: e.learn_now,
            review: e.review,
            due: e.due,
            due_now: e.due_now,
            open: e.open,
            order: e.order,
            deck,
        }
    }
}

/// Kurzname eines Stapels („Mathe::Analysis“ → „Analysis“).
#[uniffi::export]
pub fn deck_label(name: String) -> String {
    impala_model::tree::deck_label(&name).to_owned()
}

/// Elternteil eines Stapels („Mathe::Analysis“ → Some("Mathe"), „Mathe“ → None).
#[uniffi::export]
pub fn deck_parent(name: String) -> Option<String> {
    impala_model::tree::deck_parent(&name).map(str::to_owned)
}

/// Stapel-Übersicht in hierarchische Tiefenreihenfolge bringen; eingeklappte Äste entfallen.
#[uniffi::export]
pub fn flatten_decks(overview: Vec<DeckOverview>, collapsed: Vec<String>) -> Vec<DeckEntry> {
    let collapsed_set: std::collections::HashSet<String> = collapsed.into_iter().collect();
    let entries: Vec<impala_model::tree::DeckTreeEntry> = overview
        .into_iter()
        .map(|d| {
            let label = impala_model::tree::deck_label(&d.name).to_owned();
            let parent = impala_model::tree::deck_parent(&d.name).map(str::to_owned);
            let due = d.review + d.learn;
            let due_now = d.review + d.learn;
            let open = d.new + d.learn + d.review > 0;
            impala_model::tree::DeckTreeEntry {
                name: d.name,
                label,
                parent,
                depth: 0,
                has_kids: false,
                collapsed: false,
                total: d.total,
                suspended: d.suspended,
                new: d.new,
                learn: d.learn,
                learn_now: d.learn,
                review: d.review,
                due,
                due_now,
                open,
                order: d.order,
            }
        })
        .collect();
    impala_model::tree::flatten_tree_entries(entries, &collapsed_set).into_iter().map(DeckEntry::from).collect()
}

/// Name bereinigen: Teile trimmen, leere Teile ablehnen (`"A::"`, `"::B"`, `""`).
fn clean_name(raw: &str) -> Result<String, CoreError> {
    let parts: Vec<&str> = raw.split(SEP).map(js::trim).collect();
    if parts.iter().any(|p| p.is_empty()) {
        return Err(invalid(format!("Ungültiger Stapelname „{raw}“")));
    }
    Ok(parts.join(SEP))
}

/// Stapel gibt es, wenn er selbst oder ein Unterstapel angelegt ist oder Karten trägt (Eltern ohne
/// eigenen Eintrag zeigt die PWA auch).
fn known(state: &State, name: &str) -> bool {
    state.decks.keys().any(|k| deck_in_tree(k, name)) || state.cards.values().any(|c| deck_in_tree(c.deck_name(), name))
}

fn conf_number(v: &Value, default: u32) -> u32 {
    let n = js::to_number(Some(v));
    if n.is_finite() { n.clamp(0.0, f64::from(u32::MAX)) as u32 } else { default }
}

fn to_config(conf: &impala_model::tree::DeckConf) -> DeckConfig {
    DeckConfig {
        new_per_day: conf_number(conf.new_per_day(), 20),
        rev_per_day: conf_number(conf.rev_per_day(), 200),
        leech_threshold: conf_number(conf.leech_threshold(), 8),
        leech_action: if conf.suspends_leeches() { LeechAction::Suspend } else { LeechAction::Mark },
    }
}

impl Inner {
    /// Stapel muss bekannt sein (angelegt oder von Karten benutzt).
    fn known_deck(&self, name: &str) -> Result<(), CoreError> {
        if known(self.model.state(), name) { Ok(()) } else { Err(not_found("deck", name)) }
    }

    fn deck_event(&mut self, kind: &str, name: &str) -> Result<(), CoreError> {
        self.known_deck(name)?;
        self.dispatch(kind, json!({ "name": name }))?;
        Ok(())
    }

    /// `settingsSet { deckConf }` mit dem Abschnitt `key` (None = entfernen).
    fn write_deck_conf(&mut self, key: &str, section: Option<Value>) -> Result<(), CoreError> {
        let mut all: Map<String, Value> = self.model.state().settings.deck_conf.clone().unwrap_or_default();
        match section {
            Some(s) => all.insert(key.to_owned(), s),
            None => all.remove(key),
        };
        self.dispatch("settingsSet", json!({ "deckConf": all }))?;
        Ok(())
    }
}

#[uniffi::export]
impl ImpalaCore {
    /// Stapel anlegen (`"Eltern::Kind"` für Unterstapel); liefert den bereinigten Namen. Existiert er
    /// schon, bleibt er unverändert; lag er im Papierkorb, kommt er zurück.
    pub fn create_deck(&self, name: String) -> Result<String, CoreError> {
        let name = clean_name(&name)?;
        let mut inner = self.lock();
        let trashed = inner.model.state().decks.get(&name).is_some_and(|d| d.is_trashed());
        if trashed {
            inner.dispatch("deckRestore", json!({ "name": name }))?;
        } else if !known(inner.model.state(), &name) {
            inner.dispatch("deckCreate", json!({ "name": name }))?;
        }
        Ok(name)
    }

    /// Stapel samt Unterstapeln und Karten umbenennen. Der neue Name darf weder vergeben noch ein
    /// Teil des eigenen Baums sein (die PWA würde zwei Stapel stillschweigend verschmelzen).
    pub fn rename_deck(&self, from: String, to: String) -> Result<String, CoreError> {
        let to = clean_name(&to)?;
        let mut inner = self.lock();
        inner.known_deck(&from)?;
        if from == DEFAULT_DECK {
            return Err(invalid("Der Standard-Stapel lässt sich nicht umbenennen"));
        }
        if from == to {
            return Ok(to);
        }
        if deck_in_tree(&to, &from) || known(inner.model.state(), &to) {
            return Err(invalid(format!("Der Stapelname „{to}“ ist nicht verfügbar")));
        }
        inner.dispatch("deckRename", json!({ "from": from, "to": to }))?;
        Ok(to)
    }

    /// Stapel samt Unterstapeln unter `target` hängen (`None`: nach oben). Liefert den neuen Namen.
    pub fn move_deck(&self, name: String, target: Option<String>) -> Result<String, CoreError> {
        let target = target.map(|t| clean_name(&t)).transpose()?;
        let mut inner = self.lock();
        inner.known_deck(&name)?;
        if name == DEFAULT_DECK {
            return Err(invalid("Der Standard-Stapel lässt sich nicht verschieben"));
        }
        if target.as_deref().is_some_and(|t| deck_in_tree(t, &name)) {
            return Err(invalid("Ein Stapel lässt sich nicht in sich selbst verschieben"));
        }
        let leaf = name.rsplit(SEP).next().unwrap_or(&name);
        let new_name = target.as_deref().map_or_else(|| leaf.to_owned(), |t| format!("{t}{SEP}{leaf}"));
        if new_name != name && known(inner.model.state(), &new_name) {
            return Err(invalid(format!("Der Stapelname „{new_name}“ ist nicht verfügbar")));
        }
        inner.dispatch("deckMove", json!({ "from": name, "target": target }))?;
        Ok(new_name)
    }

    /// Geschwister-Stapel in die gegebene Reihenfolge bringen (`deckReorder` mit 1000, 2000 …, wie
    /// das Ziehen in der Seitenleiste der PWA).
    pub fn reorder_decks(&self, names: Vec<String>) -> Result<(), CoreError> {
        let mut inner = self.lock();
        for n in &names {
            inner.known_deck(n)?;
        }
        for (i, name) in names.iter().enumerate() {
            inner.dispatch("deckReorder", json!({ "name": name, "order": (i + 1) * 1000 }))?;
        }
        Ok(())
    }

    /// Stapel samt Unterstapeln und aktiven Karten kopieren (Lernstand der Kopie neu); liefert den
    /// Namen der Kopie (`"Name (Kopie)"`).
    pub fn duplicate_deck(&self, name: String) -> Result<String, CoreError> {
        let mut inner = self.lock();
        inner.known_deck(&name)?;
        let leaf = name.rsplit(SEP).next().unwrap_or(&name);
        let prefix = name.rfind(SEP).map_or("", |i| &name[..i + SEP.len()]);
        inner.dispatch("deckDuplicate", json!({ "name": name }))?;
        Ok(format!("{prefix}{leaf} (Kopie)"))
    }

    /// Stapel samt Unterstapeln archivieren (Karten bleiben, werden aber nicht gelernt).
    pub fn archive_deck(&self, name: String) -> Result<(), CoreError> {
        self.lock().deck_event("deckArchive", &name)
    }

    pub fn unarchive_deck(&self, name: String) -> Result<(), CoreError> {
        self.lock().deck_event("deckUnarchive", &name)
    }

    /// Stapel samt Unterstapeln und Karten in den Papierkorb. Den Standard-Stapel gibt es immer:
    /// `NotAllowed` wie die PWA wäre irreführend, darum eine klare Fehlermeldung.
    pub fn trash_deck(&self, name: String) -> Result<(), CoreError> {
        self.lock().deck_event("deckTrash", &name)
    }

    /// Stapel samt Unterstapeln und Karten aus dem Papierkorb holen.
    pub fn restore_deck(&self, name: String) -> Result<(), CoreError> {
        self.lock().deck_event("deckRestore", &name)
    }

    /// Stapel samt Unterstapeln und Karten endgültig löschen. Abweichung von der PWA: nur aus dem
    /// Papierkorb heraus (im Teilbaum liegt ein gelöschter Stapel).
    pub fn delete_deck(&self, name: String) -> Result<(), CoreError> {
        let mut inner = self.lock();
        let state = inner.model.state();
        if !state.decks.iter().any(|(k, d)| d.is_trashed() && deck_in_tree(k, &name)) {
            return Err(invalid("Der Stapel liegt nicht im Papierkorb"));
        }
        inner.dispatch("deckDelete", json!({ "name": name }))?;
        Ok(())
    }

    /// Wurzeln archivierter Stapel-Teilbäume, neueste zuerst; `cards` zählt den ganzen Teilbaum.
    pub fn archived_decks(&self) -> Vec<DeckInfo> {
        let inner = self.lock();
        let state = inner.model.state();
        state.archived_deck_roots().into_iter().map(|name| tree_info(state, name)).collect()
    }

    /// Wurzeln gelöschter Stapel-Teilbäume, neueste zuerst; `cards` zählt den ganzen Teilbaum.
    pub fn trashed_decks(&self) -> Vec<DeckInfo> {
        let inner = self.lock();
        let state = inner.model.state();
        state.trashed_deck_roots().into_iter().map(|name| tree_info(state, name)).collect()
    }

    /// Fertiger Stapelbaum: Hierarchie aus "A::B"-Namen, Tiefe, Elternteil, Kurzname,
    /// aktive Stapel, eingeklappt-Zustand als Eingabe, Zähler je Knoten summiert.
    pub fn deck_tree(&self, collapsed: Vec<String>, utc_offset_minutes: i32, mix: bool) -> Vec<DeckEntry> {
        let inner = self.lock();
        let state = inner.model.state();
        let now = wall_now();
        let collapsed_set: std::collections::HashSet<String> = collapsed.into_iter().collect();
        let entries = state.deck_tree(&collapsed_set, |name| {
            let mut opts = StudyOptions::with_offset(Some(name), now, i64::from(utc_offset_minutes));
            opts.mix = mix;
            opts
        });
        entries.into_iter().map(DeckEntry::from).collect()
    }

    /// Stapel-Übersicht wie der Stapelbaum der PWA: „Standard“ zuerst, dann manuelle Reihenfolge,
    /// dann alphabetisch; Eltern ohne eigenen Eintrag sind ergänzt. `utc_offset_minutes` wie bei
    /// `study_queue`.
    pub fn deck_overview(&self, utc_offset_minutes: i32, mix: bool) -> Vec<DeckOverview> {
        let inner = self.lock();
        let state = inner.model.state();
        let now = wall_now();
        state
            .deck_overview_entries(|name| {
                let mut opts = StudyOptions::with_offset(Some(name), now, i64::from(utc_offset_minutes));
                opts.mix = mix;
                opts
            })
            .into_iter()
            .map(|e| DeckOverview {
                order: e.order,
                total: e.total,
                suspended: e.suspended,
                new: e.new,
                learn: e.learn,
                review: e.review,
                name: e.name,
            })
            .collect()
    }

    /// Stapel-Optionen mit Vererbung. `deck`: `None` = die Standardwerte aller Stapel (`"*"`).
    pub fn deck_config(&self, deck: Option<String>) -> DeckConfig {
        let inner = self.lock();
        to_config(&inner.model.state().deck_conf(deck.as_deref().unwrap_or("")))
    }

    /// Optionen für einen Stapel (samt Unterstapeln, die nichts Eigenes haben) oder – mit `None` –
    /// für alle speichern (`settingsSet { deckConf }`). Schwelle mindestens 1.
    pub fn set_deck_config(&self, deck: Option<String>, conf: DeckConfig) -> Result<(), CoreError> {
        let key = deck.map(|d| clean_name(&d)).transpose()?.unwrap_or_else(|| "*".to_owned());
        let section = json!({
            "newPerDay": conf.new_per_day,
            "revPerDay": conf.rev_per_day,
            "leechThreshold": conf.leech_threshold.max(1),
            "leechAction": match conf.leech_action { LeechAction::Suspend => "suspend", LeechAction::Mark => "mark" },
        });
        self.lock().write_deck_conf(&key, Some(section))
    }

    /// Eigene Optionen eines Stapels entfernen: er erbt wieder von Eltern und `"*"`.
    pub fn reset_deck_config(&self, deck: Option<String>) -> Result<(), CoreError> {
        let key = deck.map(|d| clean_name(&d)).transpose()?.unwrap_or_else(|| "*".to_owned());
        self.lock().write_deck_conf(&key, None)
    }
}

/// Stapel samt Kartenzahl des ganzen Teilbaums (auch Papierkorb/Archiv).
fn tree_info(state: &State, name: String) -> DeckInfo {
    let cards = state.cards_in_deck_tree(&name, true).len() as u64;
    DeckInfo { name, cards }
}

#[cfg(test)]
mod tests;

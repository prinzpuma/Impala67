//! Exportierte Stapel-Methoden: anlegen, umbenennen, verschieben, Einstellungen, Baum.

use super::*;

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

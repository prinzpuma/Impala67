//! Exportierte Stapel-Methoden: anlegen, umbenennen, verschieben, Einstellungen, Baum.

use super::*;
use impala_model::command::deck_moved_name;

#[uniffi::export]
impl ImpalaCore {
    /// Stapel anlegen (`"Eltern::Kind"` für Unterstapel); liefert den bereinigten Namen. Existiert er
    /// schon, bleibt er unverändert; lag er im Papierkorb, kommt er zurück.
    pub fn create_deck(&self, name: String) -> Result<String, CoreError> {
        let name = clean_name(&name)?;
        self.run_command(DeckCommand::Create { name: name.clone() })?;
        Ok(name)
    }

    /// Stapel samt Unterstapeln und Karten umbenennen. Der neue Name darf weder vergeben noch ein
    /// Teil des eigenen Baums sein (die PWA würde zwei Stapel stillschweigend verschmelzen).
    pub fn rename_deck(&self, from: String, to: String) -> Result<String, CoreError> {
        let to = clean_name(&to)?;
        self.run_command(DeckCommand::Rename { from, to: to.clone() })?;
        Ok(to)
    }

    /// Stapel samt Unterstapeln unter `target` hängen (`None`: nach oben). Liefert den neuen Namen.
    pub fn move_deck(&self, name: String, target: Option<String>) -> Result<String, CoreError> {
        let target = target.map(|t| clean_name(&t)).transpose()?;
        let new_name = deck_moved_name(&name, target.as_deref());
        self.run_command(DeckCommand::Move { name, target })?;
        Ok(new_name)
    }

    /// Geschwister-Stapel in die gegebene Reihenfolge bringen (`deckReorder` mit 1000, 2000 …, wie
    /// das Ziehen in der Seitenleiste der PWA).
    pub fn reorder_decks(&self, names: Vec<String>) -> Result<(), CoreError> {
        let mut inner = self.lock();
        // Erst alle prüfen, dann schreiben.
        let events = names
            .into_iter()
            .zip(1u64..)
            .map(|(name, i)| inner.command_event(&DeckCommand::SetOrder { name, order: i * 1000 }))
            .collect::<Result<Vec<_>, _>>()?;
        for (kind, payload) in events.into_iter().flatten() {
            inner.dispatch(kind, payload)?;
        }
        Ok(())
    }

    /// Stapel samt Unterstapeln und aktiven Karten kopieren (Lernstand der Kopie neu); liefert den
    /// Namen der Kopie (`"Name (Kopie)"`).
    pub fn duplicate_deck(&self, name: String) -> Result<String, CoreError> {
        let leaf = name.rsplit(SEP).next().unwrap_or(&name);
        let copy = format!("{}{leaf} (Kopie)", name.rfind(SEP).map_or("", |i| &name[..i + SEP.len()]));
        self.run_command(DeckCommand::Duplicate { name })?;
        Ok(copy)
    }

    /// Stapel samt Unterstapeln archivieren (Karten bleiben, werden aber nicht gelernt).
    pub fn archive_deck(&self, name: String) -> Result<(), CoreError> {
        self.run_command(DeckCommand::Archive { name })
    }

    pub fn unarchive_deck(&self, name: String) -> Result<(), CoreError> {
        self.run_command(DeckCommand::Unarchive { name })
    }

    /// Stapel samt Unterstapeln und Karten in den Papierkorb. Den Standard-Stapel gibt es immer:
    /// `NotAllowed` wie die PWA wäre irreführend, darum eine klare Fehlermeldung.
    pub fn trash_deck(&self, name: String) -> Result<(), CoreError> {
        self.run_command(DeckCommand::Trash { name })
    }

    /// Stapel samt Unterstapeln und Karten aus dem Papierkorb holen.
    pub fn restore_deck(&self, name: String) -> Result<(), CoreError> {
        self.run_command(DeckCommand::Restore { name })
    }

    /// Stapel samt Unterstapeln und Karten endgültig löschen. Abweichung von der PWA: nur aus dem
    /// Papierkorb heraus (im Teilbaum liegt ein gelöschter Stapel).
    pub fn delete_deck(&self, name: String) -> Result<(), CoreError> {
        self.run_command(DeckCommand::Delete { name })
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

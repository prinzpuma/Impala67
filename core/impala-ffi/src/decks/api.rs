//! Exportierte Stapel-Methoden: anlegen, umbenennen, verschieben, Einstellungen, Baum.

use super::*;
use impala_model::command::{DeckConfValues, SettingsCommand, deck_duplicate_name, deck_moved_name, purge_deck};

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
        inner.run_events(events.into_iter().flatten())
    }

    /// Stapel samt Unterstapeln und aktiven Karten kopieren (Lernstand der Kopie neu); liefert den
    /// Namen der Kopie (`"Name (Kopie)"`, `"Name (Kopie 2)"` …).
    pub fn duplicate_deck(&self, name: String) -> Result<String, CoreError> {
        let mut inner = self.lock();
        let copy = deck_duplicate_name(inner.model.state(), &name);
        let event = inner.command_event(&DeckCommand::Duplicate { name })?;
        inner.run_events(event)?;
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

    /// Stapel samt Unterstapeln und Karten endgültig löschen, nur aus dem Papierkorb heraus. Was
    /// inzwischen wieder aktiv darin liegt, bleibt erhalten.
    pub fn delete_deck(&self, name: String) -> Result<(), CoreError> {
        let mut inner = self.lock();
        let events = purge_deck(inner.model.state(), &name).map_err(rule_error)?;
        inner.run_events(events)
    }

    /// Wurzeln archivierter Stapel-Teilbäume, neueste zuerst; `cards` zählt den ganzen Teilbaum.
    pub fn archived_decks(&self) -> Vec<DeckInfo> {
        let inner = self.read();
        let state = inner.model.state();
        state.archived_deck_roots().into_iter().map(|name| tree_info(state, name)).collect()
    }

    /// Wurzeln gelöschter Stapel-Teilbäume, neueste zuerst; `cards` zählt die gelöschten Karten darin.
    pub fn trashed_decks(&self) -> Vec<DeckInfo> {
        let inner = self.read();
        let state = inner.model.state();
        state
            .trashed_deck_roots()
            .into_iter()
            .map(|name| {
                let cards = state.trashed_cards_in_deck_tree(&name);
                DeckInfo { name, cards }
            })
            .collect()
    }

    /// Karteikarten-Übersicht in einem Aufruf: der heutige Tag und alle Stapel in Baumreihenfolge
    /// („Standard“ zuerst, dann manuell, dann alphabetisch). Einklappen: `flatten_decks`.
    /// `utc_offset_minutes` wie bei `study_queue`.
    pub fn cards_overview(&self, utc_offset_minutes: i32) -> CardsOverview {
        let inner = self.read();
        let opts = self.study_options(None, utc_offset_minutes);
        let o = inner.model.state().cards_overview(&opts, &std::collections::HashSet::new());
        CardsOverview { today: o.today.into(), decks: o.decks.into_iter().map(DeckEntry::from).collect() }
    }

    /// Stapel-Optionen mit Vererbung. `deck`: `None` = die Standardwerte aller Stapel (`"*"`).
    pub fn deck_config(&self, deck: Option<String>) -> DeckConfig {
        let inner = self.read();
        to_config(&inner.model.state().deck_conf(deck.as_deref().unwrap_or("")))
    }

    /// Optionen für einen Stapel (samt Unterstapeln, die nichts Eigenes haben) oder – mit `None` –
    /// für alle speichern (`settingsSet { deckConf }`). Schwelle mindestens 1.
    pub fn set_deck_config(&self, deck: Option<String>, conf: DeckConfig) -> Result<(), CoreError> {
        let key = deck.map(|d| clean_name(&d)).transpose()?.unwrap_or_else(|| "*".to_owned());
        let conf = DeckConfValues {
            new_per_day: conf.new_per_day,
            rev_per_day: conf.rev_per_day,
            leech_threshold: conf.leech_threshold,
            suspend_leeches: conf.leech_action == LeechAction::Suspend,
        };
        self.run_command(SettingsCommand::DeckConf { key, conf: Some(conf) })
    }

    /// Eigene Optionen eines Stapels entfernen: er erbt wieder von Eltern und `"*"`.
    pub fn reset_deck_config(&self, deck: Option<String>) -> Result<(), CoreError> {
        let key = deck.map(|d| clean_name(&d)).transpose()?.unwrap_or_else(|| "*".to_owned());
        self.run_command(SettingsCommand::DeckConf { key, conf: None })
    }
}

/// Stapel samt Kartenzahl des ganzen Teilbaums (auch Papierkorb/Archiv).
fn tree_info(state: &State, name: String) -> DeckInfo {
    let cards = state.cards_in_deck_tree(&name, true).len() as u64;
    DeckInfo { name, cards }
}

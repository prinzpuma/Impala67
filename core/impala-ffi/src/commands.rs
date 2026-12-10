//! Befehle des Kerns (`impala_model::command`) ausführen: prüfen, Event schreiben, Regelverstoß als
//! `CoreError` an die Apps.

use impala_model::command::{Command, Out, Rule};

use crate::{CoreError, ImpalaCore, Inner, invalid, not_found};

/// Regelverstoß → Fehler an der Grenze (Texte wie bisher).
pub(crate) fn rule_error(rule: Rule) -> CoreError {
    match rule {
        Rule::PageNotFound(id) => not_found("page", &id),
        Rule::IntoOwnSubtree => invalid("Seite kann nicht in ihren eigenen Teilbaum."),
        Rule::DeckNotFound(name) => not_found("deck", &name),
        Rule::CardNotFound(id) => not_found("card", &id),
        Rule::Invalid(message) => invalid(message),
    }
}

impl Inner {
    /// Befehl prüfen und sein Event bauen, ohne es zu schreiben (`None`: ändert nichts).
    pub(crate) fn command_event(&self, cmd: &impl Command) -> Result<Option<Out>, CoreError> {
        cmd.event(self.model.state()).map_err(rule_error)
    }

    /// Befehl prüfen und sein Event schreiben (keins, wenn sich nichts ändert).
    pub(crate) fn run_command(&mut self, cmd: impl Command) -> Result<(), CoreError> {
        if let Some((kind, payload)) = self.command_event(&cmd)? {
            self.dispatch(kind, payload)?;
        }
        Ok(())
    }
}

impl ImpalaCore {
    pub(crate) fn run_command(&self, cmd: impl Command) -> Result<(), CoreError> {
        self.lock().run_command(cmd)
    }
}

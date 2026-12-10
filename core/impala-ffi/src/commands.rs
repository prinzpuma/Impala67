//! Befehle des Kerns (`impala_model::command`) ausführen: prüfen, Event schreiben, Regelverstoß als
//! `CoreError` an die Apps.

use impala_model::command::{Command, Out, Rule};

use crate::{CoreError, ImpalaCore, Inner, invalid, not_found};

/// Regelverstoß → Fehler an der Grenze (Texte wie bisher).
pub(crate) fn rule_error(rule: Rule) -> CoreError {
    match rule {
        Rule::NotFound { kind, id } => not_found(kind, &id),
        Rule::IntoOwnSubtree => invalid("Seite kann nicht in ihren eigenen Teilbaum."),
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

    /// Fertig gebaute Events des Kerns der Reihe nach schreiben (Massenänderungen, Konflikte).
    pub(crate) fn run_events(&mut self, events: impl IntoIterator<Item = Out>) -> Result<(), CoreError> {
        for (kind, payload) in events {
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

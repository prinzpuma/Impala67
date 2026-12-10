//! Fehler einer Sitzungs-Aktion; die Hülle setzt sie in ihre Fehlerart um.

use std::fmt;

use impala_model::command::Rule;

#[derive(Debug)]
pub enum AppError {
    /// Lesen/Schreiben der Datenbank ist fehlgeschlagen.
    Storage(impala_storage::Error),
    /// Ein Befehl verletzt eine Regel des Modells (unbekannt, ungültig …).
    Rule(Rule),
    /// Eine Regel verbietet die Änderung; nichts wurde verändert. `code` für die Logik der App,
    /// `message` zum Anzeigen.
    Blocked { code: &'static str, message: &'static str },
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            AppError::Storage(e) => e.fmt(f),
            AppError::Rule(Rule::NotFound { kind, id }) => write!(f, "Unbekannt ({kind}): {id}"),
            AppError::Rule(Rule::IntoOwnSubtree) => f.write_str("Seite kann nicht in ihren eigenen Teilbaum."),
            AppError::Rule(Rule::Invalid(message)) => f.write_str(message),
            AppError::Blocked { message, .. } => f.write_str(message),
        }
    }
}

impl std::error::Error for AppError {}

impl From<impala_storage::Error> for AppError {
    fn from(e: impala_storage::Error) -> Self {
        AppError::Storage(e)
    }
}

impl From<Rule> for AppError {
    fn from(r: Rule) -> Self {
        AppError::Rule(r)
    }
}

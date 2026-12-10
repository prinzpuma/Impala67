//! Daily Notes (web/app-dialogs.js `openDailyNote`, render.js `renderDaily`): je Tag eine Seite mit
//! `daily: "JJJJ-MM-TT"` unter einem Sammelordner mit `dailyRoot: true`.

use impala_model::command::{DailyCommand, daily_page};
use serde_json::Value;

use crate::{CoreError, ImpalaCore};

/// Eine vorhandene Tagesseite.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DailyNote {
    /// Tag als `JJJJ-MM-TT`.
    pub key: String,
    pub page_id: String,
    /// Erste nicht leere Zeile des Inhalts (höchstens 70 Zeichen, wie der Kalender der PWA).
    pub snippet: String,
}

fn str_extra(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str).filter(|s| !s.is_empty())
}

#[uniffi::export]
impl ImpalaCore {
    /// Aktive Tagesseiten, deren Tag mit `prefix` beginnt (z. B. `"2026-11"` für einen Monat).
    pub fn daily_notes(&self, prefix: String) -> Vec<DailyNote> {
        let inner = self.lock();
        let mut out: Vec<DailyNote> = inner
            .model
            .state()
            .active_pages()
            .into_iter()
            .filter_map(|p| {
                let key = str_extra(p.extra.get("daily"))?;
                key.starts_with(&prefix).then(|| DailyNote {
                    key: key.to_owned(),
                    page_id: p.id().to_owned(),
                    snippet: p
                        .content()
                        .lines()
                        .map(str::trim)
                        .find(|l| !l.is_empty())
                        .unwrap_or("")
                        .chars()
                        .take(70)
                        .collect(),
                })
            })
            .collect();
        out.sort_by(|a, b| a.key.cmp(&b.key));
        out
    }

    /// Tagesseite zu `key` öffnen: vorhandene ID oder neu anlegen (samt Ordner „Daily Notes“).
    /// `title` ist der lesbare Tag (die Plattform formatiert ihn, z. B. „Dienstag, 03. November 2026“).
    pub fn open_daily_note(&self, key: String, title: String) -> Result<String, CoreError> {
        let mut inner = self.lock();
        if let Some(p) = daily_page(inner.model.state(), &key) {
            return Ok(p.id().to_owned());
        }
        inner.run_command(DailyCommand::Root { id: uuid::Uuid::new_v4().to_string() })?;
        let id = uuid::Uuid::new_v4().to_string();
        inner.run_command(DailyCommand::Day { id: id.clone(), key, title })?;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legt_ordner_und_tag_einmal_an() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let a = core.open_daily_note("2026-11-03".into(), "Dienstag".into()).unwrap();
        let b = core.open_daily_note("2026-11-03".into(), "Dienstag".into()).unwrap();
        assert_eq!(a, b);
        core.open_daily_note("2026-11-04".into(), "Mittwoch".into()).unwrap();
        let notes = core.daily_notes("2026-11".into());
        assert_eq!(notes.iter().map(|n| n.key.as_str()).collect::<Vec<_>>(), ["2026-11-03", "2026-11-04"]);
        assert!(core.daily_notes("2026-12".into()).is_empty());
        let roots: Vec<_> = core.children_of(None, Some("default".into()));
        assert_eq!(roots.iter().filter(|p| p.title == "Daily Notes").count(), 1);
    }
}

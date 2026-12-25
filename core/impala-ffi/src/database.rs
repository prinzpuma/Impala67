//! Datenbank-Seiten (web/db-view.js): `db.schema` der Elternseite beschreibt die Spalten, jede
//! Unterseite trägt ihre Werte in `props`. Geschrieben wird wie in der PWA über `pageUpdate`.

use std::collections::HashMap;

use impala_model::command::{self, PageCommand, prop_text};
use impala_model::db_view::{self, LECTURE_COLUMNS, Width};
use serde_json::Value;

use crate::{CoreError, ImpalaCore};

/// Eine Spalte; `kind` ist der Notion-Typ (`title`, `text`, `number`, `date`, `select`, `status`,
/// `multi_select`, `url` …).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DbColumn {
    pub name: String,
    pub kind: String,
}

/// Breite eines Felds im Raster: eine Spalte, zwei Spalten oder die ganze Zeile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DbWidth {
    Single,
    Double,
    Full,
}

/// Auswahlwert; `tone` ist ein Farbname der App-Palette (`red`, `gray`, …).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DbPill {
    pub text: String,
    pub tone: String,
}

/// Anzeige und Bedienung eines Werts (web/db-view.js).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DbCell {
    pub width: DbWidth,
    pub read_only: bool,
    /// Kalender statt Textfeld.
    pub date_field: bool,
    /// Angezeigter Text; leer bei Auswahlwerten und leeren Feldern.
    pub text: String,
    pub pills: Vec<DbPill>,
}

/// Wie der Wert `raw` in einer Spalte der Art `kind` aussieht.
#[uniffi::export]
pub fn db_cell(kind: String, raw: String) -> DbCell {
    let c = db_view::cell(&kind, &raw);
    DbCell {
        width: match c.width {
            Width::Single => DbWidth::Single,
            Width::Double => DbWidth::Double,
            Width::Full => DbWidth::Full,
        },
        read_only: c.read_only,
        date_field: c.date_field,
        text: c.text,
        pills: c.pills.into_iter().map(|(text, tone)| DbPill { text, tone: tone.to_owned() }).collect(),
    }
}

/// Farbe eines Auswahlwerts (Vorschläge beim Tippen).
#[uniffi::export]
pub fn db_tone(value: String) -> String {
    db_view::tone(&value).to_owned()
}

/// Spalten für „Als Vorlesungsübersicht“ ([`ImpalaCore::set_page_db`]).
#[uniffi::export]
pub fn lecture_columns() -> Vec<DbColumn> {
    LECTURE_COLUMNS.iter().map(|(name, kind)| DbColumn { name: (*name).into(), kind: (*kind).into() }).collect()
}

#[uniffi::export]
impl ImpalaCore {
    /// Spalten der Datenbank-Seite `id`; `None`, wenn die Seite keine Datenbank ist.
    pub fn page_db(&self, id: String) -> Option<Vec<DbColumn>> {
        let inner = self.read();
        let schema = inner.model.state().pages.get(&id)?.extra.get("db")?.get("schema")?.as_array()?.clone();
        Some(
            schema
                .iter()
                .filter_map(|c| {
                    let name = c.get("name")?.as_str()?.to_owned();
                    let kind = c.get("type").and_then(Value::as_str).unwrap_or("text").to_owned();
                    Some(DbColumn { name, kind })
                })
                .collect(),
        )
    }

    /// Eigenschaften (`props`) einer Seite als Text.
    pub fn page_props(&self, id: String) -> HashMap<String, String> {
        let inner = self.read();
        let Some(props) = inner.model.state().pages.get(&id).and_then(|p| p.extra.get("props")) else {
            return HashMap::new();
        };
        props
            .as_object()
            .map_or_else(HashMap::new, |o| o.iter().filter_map(|(k, v)| Some((k.clone(), prop_text(v)?))).collect())
    }

    /// „Als Vorlesungsübersicht“ (`Some(spalten)`) bzw. „Übersicht aufheben“ (`None`).
    pub fn set_page_db(&self, id: String, schema: Option<Vec<DbColumn>>) -> Result<(), CoreError> {
        let schema =
            schema.map(|cols| cols.into_iter().map(|c| command::DbColumn { name: c.name, kind: c.kind }).collect());
        self.run_command(PageCommand::SetDb { id, schema })
    }

    /// Einen Zellwert setzen; die übrigen Eigenschaften bleiben (app.js, `.db-cell`).
    pub fn set_page_prop(&self, id: String, name: String, value: String) -> Result<(), CoreError> {
        self.run_command(PageCommand::SetProp { id, name, value })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_und_werte() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let parent = core.create_page("VL".into(), String::new(), None, None).unwrap();
        assert_eq!(core.page_db(parent.clone()), None);
        let cols = vec![
            DbColumn { name: "Nr".into(), kind: "number".into() },
            DbColumn { name: "Status".into(), kind: "select".into() },
        ];
        core.set_page_db(parent.clone(), Some(cols.clone())).unwrap();
        assert_eq!(core.page_db(parent.clone()), Some(cols));
        let row = core.create_page("Neue Zeile".into(), String::new(), Some(parent.clone()), None).unwrap();
        core.set_page_prop(row.clone(), "Nr".into(), "3".into()).unwrap();
        core.set_page_prop(row.clone(), "Status".into(), "offen".into()).unwrap();
        let props = core.page_props(row);
        assert_eq!(props.get("Nr").map(String::as_str), Some("3"));
        assert_eq!(props.get("Status").map(String::as_str), Some("offen"));
        core.set_page_db(parent.clone(), None).unwrap();
        assert_eq!(core.page_db(parent), None);
    }
}

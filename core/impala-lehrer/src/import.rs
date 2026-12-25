//! Sicherung einspielen (`plan_import`): Ein älterer Stand aus der Datei darf einen neueren
//! Lernstand nicht still überschreiben.

use serde::Serialize;
use serde_json::Value;

use crate::css::sanitize_css;
use crate::model::Timeline;
use crate::text::slug;

#[derive(Debug, Clone, Default, Serialize)]
pub struct ImportPlan {
    /// Diese Zeitstrahlen soll die App speichern.
    pub put: Vec<Value>,
    pub added: usize,
    pub updated: usize,
    /// Schon auf demselben Stand.
    pub same: usize,
    /// Titel, deren lokaler Stand neuer ist als der aus der Datei (nicht in `put`).
    pub older: Vec<String>,
}

/// Vergleicht die Zeitstrahlen einer Sicherung mit den vorhandenen. `force` spielt auch ältere Stände ein.
pub fn plan_import(existing: &Value, file: &Value, force: bool, now: &str) -> Result<ImportPlan, String> {
    let items: Vec<&Value> = match file.get("timelines").and_then(Value::as_array) {
        Some(list) => list.iter().collect(),
        None if file.get("title").is_some() => vec![file],
        None => Vec::new(),
    };
    if items.is_empty() {
        return Err("Keine Zeitstrahlen in der Datei gefunden.".into());
    }
    let local: Vec<Timeline> =
        existing.as_array().into_iter().flatten().filter_map(|v| Timeline::parse(v).ok()).collect();
    let mut plan = ImportPlan::default();
    for raw in items {
        let Some(mut t) = Timeline::parse(raw).ok().filter(|t| !t.title.trim().is_empty()) else { continue };
        t.v = 1;
        t.theme.css = sanitize_css(&t.theme.css);
        if t.id.trim().is_empty() {
            let title = t.title.trim().to_lowercase();
            t.id = match local.iter().find(|l| l.title.trim().to_lowercase() == title) {
                Some(l) => l.id.clone(),
                None => format!("zs-{}", Some(slug(&t.title)).filter(|s| !s.is_empty()).unwrap_or_else(|| "neu".into())),
            };
        }
        // Zeiten kommen immer als ISO-Text in UTC, sind also als Text vergleichbar. Ohne Zeit gilt die Datei als älter.
        match local.iter().find(|l| l.id == t.id) {
            None => plan.added += 1,
            Some(l) if *l == t => {
                plan.same += 1;
                continue;
            }
            Some(l) if !force && t.updated <= l.updated => {
                plan.older.push(l.title.clone());
                continue;
            }
            Some(_) => plan.updated += 1,
        }
        if t.updated.is_empty() {
            t.updated = now.to_string();
        }
        plan.put.push(t.to_value());
    }
    if plan.put.is_empty() && plan.older.is_empty() && plan.same == 0 {
        return Err("Keine gültigen Zeitstrahlen gefunden.".into());
    }
    Ok(plan)
}

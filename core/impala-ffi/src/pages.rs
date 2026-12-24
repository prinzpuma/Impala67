//! Seiten über das Anlegen/Ändern hinaus: Verschieben, Archiv, Papierkorb, endgültig löschen,
//! Rückverweise, Verlauf, Workspaces und Einstellungen – mit denselben Events wie die PWA.

use std::collections::HashSet;

use aho_corasick::AhoCorasick;
use impala_model::command::{NewWorkspace, PageCommand, SettingsCommand};
use impala_model::query::{page_history, sort_key_of};
use impala_model::{LogEvent, Page};
use serde_json::Value;

use crate::{CoreError, ImpalaCore, Inner, PageSummary, invalid, not_found, summaries, summary};

/// Abstand neuer Sortierschlüssel am Rand der Geschwister (wie die Seitenleiste der PWA).
const ORDER_STEP: f64 = 60_000.0;

/// Kante des Wissensgraphen: `from` erwähnt den Titel von `to` (Regel der Rückverweise) bzw. ist
/// bei `child` deren Elternseite.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PageLink {
    pub from: String,
    pub to: String,
    pub child: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PageVersion {
    /// Zeitpunkt der Version (ISO).
    pub time: String,
    pub title: String,
    pub content: String,
}

fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

impl Inner {
    fn page_ref(&self, id: &str) -> Result<&Page, CoreError> {
        self.model.state().pages.get(id).ok_or_else(|| not_found("page", id))
    }

    /// `workspaceId` des ganzen Teilbaums nachziehen (`movePageSubtreeToWorkspace`).
    fn move_subtree_to_workspace(&mut self, id: &str, workspace: &str) -> Result<(), CoreError> {
        for sub in self.model.state().page_subtree(id) {
            self.run_command(PageCommand::SetWorkspace { id: sub, workspace: workspace.to_owned() })?;
        }
        Ok(())
    }
}

#[uniffi::export]
impl ImpalaCore {
    /// Seite samt Unterseiten duplizieren (`impala_model::duplicate`): ohne `new_parent` neben dem
    /// Original mit „(Kopie)“. Liefert die ID der Kopie.
    // funktion: seite.duplizieren
    pub fn duplicate_page(
        &self,
        id: String,
        new_parent: Option<String>,
        workspace: Option<String>,
    ) -> Result<String, CoreError> {
        let mut inner = self.lock();
        let (root, payloads) = impala_model::duplicate::duplicate_page(
            inner.model.state(),
            &id,
            new_parent.as_deref().filter(|p| !p.is_empty()),
            workspace.as_deref(),
            &mut || uuid::Uuid::new_v4().to_string(),
        )
        .ok_or_else(|| not_found("page", &id))?;
        inner.run_events(payloads.into_iter().map(|p| ("pageCreate", p)))?;
        Ok(root)
    }

    /// Seite unter `parent_id` (`None`: Wurzel) an Position `index` der sichtbaren Geschwister
    /// (`None`: ans Ende ohne eigene Reihenfolge, wie „hineinziehen“ in der PWA). Der Teilbaum
    /// wechselt in den Workspace des Ziels; ohne Ziel bleibt er in seinem.
    pub fn move_page(&self, id: String, parent_id: Option<String>, index: Option<u32>) -> Result<(), CoreError> {
        let mut inner = self.lock();
        let moved_ws = inner.page_ref(&id)?.workspace().to_owned();
        let parent = parent_id.filter(|p| !p.is_empty());
        let workspace = match &parent {
            Some(p) => inner.page_ref(p)?.workspace().to_owned(),
            None => moved_ws,
        };
        let order = index.map(|index| {
            let state = inner.model.state();
            let sibs: Vec<&Page> = state
                .children_of(parent.as_deref(), Some(&workspace), None)
                .into_iter()
                .filter(|p| p.id() != id)
                .collect();
            let pos = (index as usize).min(sibs.len());
            let prev = pos.checked_sub(1).and_then(|i| sibs.get(i)).map(|p| sort_key_of(p));
            let next = sibs.get(pos).map(|p| sort_key_of(p));
            match (prev, next) {
                (Some(a), Some(b)) => (a + b) / 2.0,
                (Some(a), None) => a + ORDER_STEP,
                (None, Some(b)) => b - ORDER_STEP,
                (None, None) => std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0.0, |d| d.as_millis() as f64),
            }
        });
        inner.run_command(PageCommand::Move { id: id.clone(), parent, order })?;
        inner.move_subtree_to_workspace(&id, &workspace)
    }

    /// Seite samt Unterseiten in einen anderen Workspace (als Wurzel).
    pub fn move_page_to_workspace(&self, id: String, workspace_id: String) -> Result<(), CoreError> {
        let mut inner = self.lock();
        if inner.page_ref(&id)?.parent().is_some() {
            inner.run_command(PageCommand::Move { id: id.clone(), parent: None, order: None })?;
        }
        inner.move_subtree_to_workspace(&id, &workspace_id)
    }

    /// Aus dem Papierkorb zurückholen.
    pub fn restore_page(&self, id: String) -> Result<(), CoreError> {
        self.run_command(PageCommand::Restore { id })
    }

    /// Endgültig löschen (nur aus dem Papierkorb anbieten).
    pub fn delete_page_forever(&self, id: String) -> Result<(), CoreError> {
        self.run_command(PageCommand::Delete { id })
    }

    /// Papierkorb leeren.
    pub fn empty_page_trash(&self) -> Result<u32, CoreError> {
        let mut inner = self.lock();
        let ids: Vec<String> = inner.model.state().trashed_pages().iter().map(|p| p.id().to_owned()).collect();
        for id in &ids {
            inner.run_command(PageCommand::Delete { id: id.clone() })?;
        }
        Ok(ids.len() as u32)
    }

    /// Seite samt Unterseiten ins Archiv.
    pub fn archive_page(&self, id: String) -> Result<(), CoreError> {
        self.run_command(PageCommand::Archive { id })
    }

    pub fn unarchive_page(&self, id: String) -> Result<(), CoreError> {
        self.run_command(PageCommand::Unarchive { id })
    }

    /// Wurzeln archivierter Teilbäume, zuletzt archivierte zuerst.
    pub fn archived_pages(&self) -> Vec<PageSummary> {
        summaries(self.read().model.state().archived_page_roots())
    }

    /// Alle Seiten-IDs des Teilbaums (die Seite selbst zuerst).
    pub fn page_subtree(&self, id: String) -> Vec<String> {
        self.read().model.state().page_subtree(&id)
    }

    /// Seiten, die per `[[Titel]]` auf diese verweisen.
    pub fn backlinks(&self, id: String) -> Vec<PageSummary> {
        let inner = self.read();
        let ids = inner.backlinks(&id);
        let state = inner.model.state();
        summaries(ids.iter().filter_map(|i| state.pages.get(i)).collect())
    }

    /// Alle Verweise zwischen aktiven Seiten auf einmal (für den Graphen): dieselbe Regel wie
    /// `backlinks`, dazu Eltern → Kind. Jede Kante höchstens einmal; Inhalte werden nur einmal klein
    /// geschrieben. Bei vielen Seiten aus einem Hintergrund-Thread rufen.
    pub fn page_links(&self) -> Vec<PageLink> {
        let inner = self.read();
        let state = inner.model.state();
        let pages = state.active_pages();
        let targets: Vec<usize> = (0..pages.len()).filter(|&i| impala_markdown::has_backlinks(pages[i].title())).collect();
        // Alle Titel in einem Durchgang je Text suchen: Jeden Titel einzeln in jedem Text zu suchen dauerte bei
        // 3000 Seiten rund 3 s. Überlappende Treffer, denn „Tor“ steckt auch in „Rotor“.
        let Ok(titles) = AhoCorasick::new(targets.iter().map(|&i| pages[i].title().to_lowercase())) else { return Vec::new() };
        let mut mentions: Vec<Vec<usize>> = vec![Vec::new(); targets.len()];
        for (i, src) in pages.iter().enumerate() {
            for hit in titles.find_overlapping_iter(&src.content().to_lowercase()) {
                let t = hit.pattern().as_usize();
                if targets[t] != i && mentions[t].last() != Some(&i) {
                    mentions[t].push(i);
                }
            }
        }
        let link = |from: &str, to: &str, child| PageLink { from: from.to_owned(), to: to.to_owned(), child };
        let mut out = Vec::new();
        let mut seen: HashSet<(&str, &str)> = HashSet::new();
        for (t, sources) in mentions.iter().enumerate() {
            let to = pages[targets[t]].id();
            for &i in sources {
                seen.insert((pages[i].id(), to));
                out.push(link(pages[i].id(), to, false));
            }
        }
        let active: HashSet<&str> = pages.iter().map(|p| p.id()).collect();
        for p in &pages {
            if let Some(parent) = p.parent().filter(|id| active.contains(id))
                && !seen.contains(&(parent, p.id()))
            {
                out.push(link(parent, p.id(), true));
            }
        }
        out
    }

    /// `[[Wiki-Link]]` auflösen: exakter Titel vor Teilstring, aktive vor archivierten.
    pub fn find_page_by_title(&self, title: String) -> Option<PageSummary> {
        self.read().model.state().find_page(&title, true).map(summary)
    }

    /// Alle Versionen (Titel/Inhalt) aus dem Log, älteste zuerst. Liest das ganze Log: im Hintergrund rufen.
    pub fn page_history(&self, id: String) -> Result<Vec<PageVersion>, CoreError> {
        let events = self.with_storage(|st| st.events_mentioning(&id))?;
        let events: Vec<LogEvent> = events.iter().filter_map(LogEvent::from_object).collect();
        Ok(page_history(events, &id)
            .into_iter()
            .map(|v| PageVersion { time: v.t, title: text_of(&v.title), content: text_of(&v.content) })
            .collect())
    }

    /// Neuer Workspace; liefert seine ID.
    pub fn create_workspace(&self, name: String) -> Result<String, CoreError> {
        let id = uuid::Uuid::new_v4().to_string();
        self.run_command(NewWorkspace { id: id.clone(), name })?;
        Ok(id)
    }

    /// Alle Einstellungen als JSON-Objekt (dieselben Schlüssel wie in der PWA, z. B. `aiProviders`,
    /// `deckConf`, `driveAutoSyncMinutes`). Geheimnisse (`cfSyncKey`, KI-Schlüssel) sind enthalten.
    pub fn settings_json(&self) -> String {
        serde_json::to_string(&self.read().model.state().settings).unwrap_or_else(|_| "{}".into())
    }

    /// Einstellungen ändern: `patch_json` ist ein Objekt mit den neuen Werten (`settingsSet`).
    pub fn update_settings(&self, patch_json: String) -> Result<(), CoreError> {
        let patch: Value = serde_json::from_str(&patch_json).map_err(|e| invalid(format!("Einstellungen: {e}")))?;
        let Value::Object(patch) = patch else {
            return Err(invalid("Einstellungen: Objekt erwartet"));
        };
        self.run_command(SettingsCommand::Patch(patch))
    }
}

#[cfg(test)]
mod tests {
    use crate::ImpalaCore;

    #[test]
    fn verschieben_und_reihenfolge() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let a = core.create_page("A".into(), "".into(), None, None).unwrap();
        let b = core.create_page("B".into(), "".into(), None, None).unwrap();
        let c = core.create_page("C".into(), "".into(), None, None).unwrap();
        let titles = |core: &ImpalaCore| core.children_of(None, None).into_iter().map(|p| p.title).collect::<Vec<_>>();
        assert_eq!(titles(&core), ["A", "B", "C"]);
        core.move_page(c.clone(), None, Some(0)).unwrap();
        assert_eq!(titles(&core), ["C", "A", "B"]);
        core.move_page(c.clone(), None, Some(1)).unwrap();
        assert_eq!(titles(&core), ["A", "C", "B"]);
        core.move_page(b.clone(), Some(a.clone()), None).unwrap();
        assert_eq!(core.children_of(Some(a.clone()), None)[0].id, b);
        assert!(core.move_page(a.clone(), Some(b.clone()), None).is_err());

        let ws = core.create_workspace("Uni".into()).unwrap();
        core.move_page_to_workspace(a.clone(), ws.clone()).unwrap();
        assert_eq!(core.page(b).unwrap().summary.workspace_id, ws);
        assert!(core.workspaces().iter().any(|w| w.id == ws && w.name == "Uni"));
    }

    #[test]
    fn archiv_papierkorb_verlauf() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let a = core.create_page("Ziel".into(), "x".into(), None, None).unwrap();
        let b = core.create_page("Quelle".into(), "siehe [[Ziel]]".into(), None, None).unwrap();
        assert_eq!(core.backlinks(a.clone())[0].id, b);
        let c = core.create_page("Kind".into(), "".into(), Some(a.clone()), None).unwrap();
        let links = core.page_links();
        assert!(links.iter().any(|l| l.from == b && l.to == a && !l.child));
        assert!(links.iter().any(|l| l.from == a && l.to == c && l.child));
        assert_eq!(links.len(), 2);
        assert_eq!(core.find_page_by_title("zie".into()).unwrap().id, a);

        core.archive_page(a.clone()).unwrap();
        assert_eq!(core.archived_pages()[0].id, a);
        assert!(core.page(a.clone()).unwrap().archived);
        core.unarchive_page(a.clone()).unwrap();
        assert!(core.archived_pages().is_empty());

        core.update_page(a.clone(), Some("Ziel 2".into()), None).unwrap();
        let hist = core.page_history(a.clone()).unwrap();
        assert_eq!(hist.iter().map(|v| v.title.as_str()).collect::<Vec<_>>(), ["Ziel", "Ziel 2"]);

        core.trash_page(b.clone()).unwrap();
        core.restore_page(b.clone()).unwrap();
        assert!(!core.page(b.clone()).unwrap().trashed);
        core.trash_page(b.clone()).unwrap();
        assert_eq!(core.empty_page_trash().unwrap(), 1);
        assert!(core.page(b).is_none());
    }

    #[test]
    fn einstellungen() {
        let core = ImpalaCore::open_in_memory().unwrap();
        core.update_settings(r#"{"driveAutoSyncMinutes": 15}"#.into()).unwrap();
        let s: serde_json::Value = serde_json::from_str(&core.settings_json()).unwrap();
        assert_eq!(s["driveAutoSyncMinutes"], 15);
        assert!(core.update_settings("[1]".into()).is_err());
    }
}

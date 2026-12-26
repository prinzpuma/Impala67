//! Fremde Events übernehmen (gemeinsam für alle Transporte: Cloudflare, Drive): Import mit
//! Konflikt-Prüfung, Zugangsdaten-Regel, sortiertes Nachladen.

use std::collections::HashSet;

use impala_model::{LoadReport, LogEvent, Model};
use impala_model::conflict::{self, Conflict, ImportContext, Merged};
use impala_storage::{Error, ImportOptions, SqliteStorage, Storage, StorageExt};
use serde_json::Value;

use crate::Session;

/// Ergebnis von [`Session::import_remote`].
#[derive(Debug, Default)]
pub struct RemoteImport {
    /// Zahl neu geschriebener Events.
    pub imported_count: usize,
    pub conflicts: Vec<Conflict>,
    pub merged: Vec<Merged>,
}

impl Session {
    /// `settings.syncSecrets !== false`.
    pub fn allow_secrets(&self) -> bool {
        self.model.state().settings.get("syncSecrets") != Some(Value::Bool(false))
    }

    /// Wie `DB.importAll` mit Konflikt-Prüfung, danach `applyRemoteEvents`. `payload` hat das
    /// `exportAll`-Format (`events`, optional `blobs`); `allow_secrets` aus der Einstellung
    /// `syncSecrets` ([`Session::allow_secrets`]).
    ///
    /// Abweichung von der PWA: Kollidiert ein verspätetes Fremd-Event mit neueren Events (z. B. eine
    /// ältere fremde Änderung derselben Seite nach einer neueren eigenen), überschrieb es dort den
    /// neueren Stand bis zum nächsten Start. Hier wird der Zustand dann sortiert neu geladen
    /// ([`Session::settle_remote`], einmal je Durchgang).
    pub fn import_remote(
        &mut self,
        payload: &Value,
        unsynced_after_seq: u64,
        source: &str,
        allow_secrets: bool,
    ) -> Result<RemoteImport, Error> {
        let opts = ImportOptions { remote: Some(source.to_owned()), deny_secrets: !allow_secrets };
        let Session { storage, model, clock, .. } = self;
        let mut prepared = storage.prepare_import(payload, &opts)?;
        let has_blobs = payload.get("blobs").and_then(Value::as_object).is_some_and(|b| !b.is_empty());
        if prepared.fresh.is_empty() && !has_blobs {
            return Ok(RemoteImport::default());
        }
        // Uhr vor den abgeleiteten Events nachziehen (Merge/Konfliktkopien müssen später datiert sein).
        for t in prepared.fresh.iter().filter_map(|ev| ev.get("t").and_then(Value::as_str)) {
            clock.observe(t);
        }
        let local = storage.own_events_after(unsynced_after_seq)?;
        let fresh_ids: HashSet<String> =
            prepared.fresh.iter().filter_map(|ev| ev.get("id").and_then(impala_storage::event::id_key)).collect();
        // Die Prüfung braucht nur die Geschichte der betroffenen Seiten (wie `importAll` der PWA). Das
        // ganze Log samt aller Heft-Bilder zu laden kostete je Portion Sekunden und viel Speicher.
        let page_ids: HashSet<String> = prepared
            .fresh
            .iter()
            .filter_map(|ev| ev.get("payload"))
            .flat_map(|p| [p.get("id"), p.get("pageId")])
            .filter_map(|id| id.and_then(Value::as_str).map(str::to_owned))
            .collect();
        // Eine nicht lesbare Historie ist ein Fehler, keine leere (sonst falsche Merge-Entscheidungen);
        // dann wird nichts übernommen und der nächste Durchgang versucht es erneut.
        let mut history_err = None;
        let found = {
            let sqlite = &*storage;
            let storage: &dyn Storage = sqlite;
            let known = |id: &str| {
                fresh_ids.contains(id) || storage.known_ids(&[id.to_owned()]).is_ok_and(|ids| !ids.is_empty())
            };
            let mut history = || {
                sqlite.events_mentioning_any(&page_ids).unwrap_or_else(|e| {
                    history_err = Some(e);
                    Vec::new()
                })
            };
            let state = model.state();
            let page_info = |id: &str| state.page_info(id);
            let mut now = || clock.now();
            conflict::detect_import_conflicts(
                &mut prepared.fresh,
                ImportContext {
                    local: &local,
                    unsynced_after_seq,
                    known: &known,
                    history: &mut history,
                    page_info: &page_info,
                    now: &mut now,
                },
            )
        };
        if let Some(e) = history_err {
            return Err(e);
        }
        let imported = storage.commit_import(prepared)?.imported;
        let imported_count = imported.len();
        self.remote_imported |= imported_count > 0;
        // Außer der Reihe angewandt (`replay_ordered`): neu geladen wird erst in `settle_remote`.
        self.apply_remote(imported.into_iter().filter_map(LogEvent::from_object_owned).collect());
        // Die Events sind übernommen; scheitert nur das Vormerken, findet `open_conflicts()` die
        // Konfliktkopien trotzdem (als gerettete Alt-Kopien).
        let _ = self.remember_conflicts(found.conflicts.clone());
        Ok(RemoteImport { imported_count, conflicts: found.conflicts, merged: found.merged })
    }

    /// Nach einem Durchgang mit Importen: falls Events außer der Reihe angewandt wurden, den Zustand
    /// sortiert neu laden – einmal je Durchgang, nicht je Portion. Einen Checkpoint schreibt diese
    /// Funktion nicht: Er serialisiert den ganzen Zustand, und Änderungen warten so lange (wie
    /// `checkpoint-scheduler.js` der PWA nicht nach jedem Sync); das übernimmt die App beim Wechsel
    /// in den Hintergrund. Liefert, ob neu geladen wurde.
    pub fn settle_remote(&mut self) -> bool {
        if !std::mem::take(&mut self.remote_imported) || self.model.replay_ordered() {
            return false;
        }
        let reloaded = self.reload().is_ok();
        if reloaded {
            self.note_everything(true);
        }
        reloaded
    }

    /// Muss nach Importen sortiert neu geladen werden? Fragt einmal je Durchgang (Merker wird gelöscht).
    pub fn take_unsettled(&mut self) -> bool {
        std::mem::take(&mut self.remote_imported) && !self.model.replay_ordered()
    }

    /// Einen daneben geladenen Stand ([`load_aside`]) übernehmen, samt der Events, die seither ins Log
    /// kamen. `Err`: Das Log wurde inzwischen verdichtet oder ersetzt, der Stand passt nicht mehr.
    /// Liefert das alte Modell, damit der Aufrufer es außerhalb der Sperre freigibt.
    pub fn adopt(&mut self, (mut model, report): (Model, LoadReport)) -> Result<Model, Error> {
        let tail = self.storage.events_after(report.max_seq, None, None)?;
        if report.count + tail.len() as u64 != self.storage.log_info()?.count {
            return Err(Error::Backend("Log inzwischen geändert".into()));
        }
        model.apply_remote(tail.into_iter().filter_map(LogEvent::from_object_owned).collect());
        // Verworfener Checkpoint: Der Stand daneben durfte nur lesen, also hier wegräumen.
        if !report.checkpoint_used {
            let _ = self.storage.clear_checkpoint(true);
        }
        // Kam währenddessen wieder etwas außer der Reihe, bleibt ein weiterer Durchgang nötig.
        self.remote_imported |= !model.replay_ordered();
        let old = self.replace_model(model, report);
        self.note_everything(true);
        Ok(old)
    }
}

/// Zustand sortiert aus dem Log laden, ohne die Sitzung zu berühren (eigene Verbindung).
pub fn load_aside(mut storage: SqliteStorage, now: &str) -> Result<(Model, LoadReport), Error> {
    storage.on_snapshot(|st| Model::load(st, now))
}

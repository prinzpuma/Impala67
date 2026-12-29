//! KI-Werkzeuge (`impala-tools`) an der Sitzung: Jedes Werkzeug-Event wird wie jede andere
//! Änderung sofort gespeichert, vorgemerkt und an den Sync gegeben.

use impala_model::Model;
use impala_model::search::NoteHit;
use impala_tools::Host;
use serde_json::Value;

use crate::Session;

impl Host for Session {
    fn model(&self) -> &Model {
        &self.model
    }
    fn search(&mut self, query: &str, include_archived: bool) -> Vec<NoteHit> {
        Session::search(self, query, include_archived)
    }
    fn backlinks(&mut self, id: &str) -> Vec<String> {
        Session::backlinks(self, id)
    }
    fn dispatch(&mut self, kind: &str, payload: Value) -> Result<(), String> {
        Session::dispatch(self, kind, payload).map_err(|e| e.to_string())?;
        self.note_tools();
        Ok(())
    }
    fn new_id(&mut self) -> String {
        uuid::Uuid::new_v4().to_string()
    }
}

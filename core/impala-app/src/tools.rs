//! KI-Werkzeuge (`impala-tools`) an der Sitzung: Jedes Werkzeug-Event wird wie jede andere
//! Änderung sofort gespeichert, vorgemerkt und an den Sync gegeben.

use impala_model::Model;
use impala_model::search::NoteSearch;
use impala_tools::Host;
use serde_json::Value;

use crate::Session;

impl Host for Session {
    fn model(&self) -> &Model {
        &self.model
    }
    fn model_search(&mut self) -> (&Model, &mut NoteSearch) {
        (&self.model, self.search.get_mut().unwrap_or_else(|e| e.into_inner()))
    }
    fn dispatch(&mut self, kind: &str, payload: Value) -> Result<(), String> {
        Session::dispatch(self, kind, payload).map(drop).map_err(|e| e.to_string())
    }
    fn new_id(&mut self) -> String {
        uuid::Uuid::new_v4().to_string()
    }
}

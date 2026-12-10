//! Lern-Telemetrie (`teleEvent`, wie `TELE.log` der PWA): nur lokal ausgewertet, z. B. für die
//! Lernstatistik. Der Inhalt (`data`) ist je Art frei; die ID vergibt der Kern.

use impala_model::command::Telemetry;
use serde_json::Value;

use crate::{CoreError, ImpalaCore, invalid};

#[uniffi::export]
impl ImpalaCore {
    /// Telemetrie-Eintrag der Art `kind` (z. B. `review`, `expEvent`); `data_json` ist ein JSON-Objekt.
    pub fn log_telemetry(&self, kind: String, data_json: String) -> Result<(), CoreError> {
        let data: Value = serde_json::from_str(&data_json).map_err(|e| invalid(format!("Telemetrie: {e}")))?;
        let Value::Object(data) = data else {
            return Err(invalid("Telemetrie: data muss ein Objekt sein"));
        };
        self.run_command(Telemetry { id: uuid::Uuid::new_v4().to_string(), kind, data })
    }
}

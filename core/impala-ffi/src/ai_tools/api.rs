//! Exportierte KI-Werkzeuge: MCP-Werkzeuge ausführen, Rückgängig.

use super::*;
use crate::view::StateReads;

#[uniffi::export]
impl ImpalaCore {
    /// Eine KI-Änderung (Karte `edit` im Chat) zurücknehmen und die Karte als `undone` markieren.
    /// Scheitert mit `Invalid`, wenn die betroffenen Daten seitdem erneut geändert wurden.
    pub fn undo_ai_change(&self, chat_id: String, message_id: String) -> Result<(), CoreError> {
        let mut inner = self.lock();
        let (title, created, _, mut messages) = inner.chat_raw(&chat_id).ok_or_else(|| not_found("chat", &chat_id))?;
        let msg = messages
            .iter_mut()
            .find(|m| m["mid"] == message_id.as_str() && m["role"] == "edit")
            .ok_or_else(|| invalid(format!("Keine Änderungs-Karte {message_id}")))?;
        if truthy_at(msg, "undone") {
            return Ok(());
        }
        let undo =
            msg.get("undo").filter(|u| u.is_object()).cloned().ok_or_else(|| invalid("Keine Rückgängig-Daten."))?;
        impala_tools::undo(&mut inner.session, &undo).map_err(invalid)?;
        // Die Karte neu aus dem Chat holen (das Zurückspielen hat den Chat nicht verändert).
        if let Some(m) = messages.iter_mut().find(|m| m["mid"] == message_id.as_str()) {
            m["undone"] = Value::Bool(true);
        }
        inner.save_chat_raw(&chat_id, &title, &created, messages)
    }

    /// Inhalts-Werkzeug der MCP-Bridge (iPad, `DevBridge.swift`): dieselben flachen Werkzeuge wie
    /// die App-KI (`impala_ai::flat`, z. B. `read_pages`, `edit_page`), Name ohne `impala_`-Präfix,
    /// Argumente und Ergebnis als JSON. Ohne Rückfrage und ohne Änderungs-Karte im Chat;
    /// `dry_run: true` prüft Schreibwünsche nur. Unbekannter Name → `{ "error" }`.
    pub fn run_mcp_tool(&self, name: String, args_json: String, utc_offset_minutes: i32) -> String {
        let mut args: Value = serde_json::from_str(&args_json).unwrap_or_else(|_| json!({}));
        let transcript = RefCell::new(vec![]);
        let notify = |_: &Value| {};
        let env = Env {
            core: &self.inner,
            search: None,
            platform: None,
            active_page: None,
            heft_index: 0,
            now: crate::ai::local_time(wall_ms(), utc_offset_minutes),
            utc_offset: utc_offset_minutes,
            transcript: &transcript,
            notify: &notify,
            http: None,
        };
        if let Some(out) =
            impala_net::block_on(impala_ai::quellen::run(&name, &impala_net::UreqClient::default(), &args))
        {
            return out.to_string();
        }
        if name == "calculate" {
            return impala_ai::rechnen::calculate(&args).to_string();
        }
        if name == "search" && truthy_at(&args, "semantic") {
            return env.semantic(&query_of(&args)).to_string();
        }
        let ctx = env.ctx();
        // set_cover mit Bildmotiv wie im Agenten: erst trocken prüfen, dann Bild laden und speichern.
        let image = args.get("image").and_then(Value::as_str).unwrap_or("").trim().to_owned();
        if name == "set_cover" && !image.is_empty() && !truthy_at(&args, "cover_img") {
            let mut check = args.clone();
            check["cover_img"] = Value::from("cover:pruefung");
            check["dry_run"] = Value::Bool(true);
            // Sperre nur für die Prüfung: `save_best` sperrt selbst.
            let checked = impala_tools::run_flat(&mut guard(&self.inner).session, &ctx, &name, &check);
            if let Some((out, _)) = checked
                && (out.get("error").is_some() || truthy_at(&args, "dry_run"))
            {
                return out.to_string();
            }
            let saved = impala_net::block_on(crate::cover_web::save_best(
                &self.inner,
                &impala_net::UreqClient::default(),
                &image,
            ));
            match saved {
                Ok(id) => args["cover_img"] = Value::from(id),
                Err(e) => return json!({ "error": format!("set_cover: Bild zu „{image}“: {e}") }).to_string(),
            }
        }
        match impala_tools::run_flat(&mut guard(&self.inner).session, &ctx, &name, &args) {
            Some((out, _)) => out.to_string(),
            None => json!({ "error": format!("Unbekanntes Werkzeug: impala_{name}") }).to_string(),
        }
    }

    /// Änderungs-Satz (`undo` einer Änderungs-Karte, JSON) direkt zurückspielen.
    pub fn undo_ai_changes(&self, undo_json: String) -> Result<(), CoreError> {
        let set: Value = serde_json::from_str(&undo_json).map_err(|e| invalid(format!("Rückgängig-Daten: {e}")))?;
        impala_tools::undo(&mut self.lock().session, &set).map_err(invalid)
    }
}

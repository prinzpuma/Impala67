//! KI-Werkzeuge der nativen Apps. `inspect` und `change` (samt Rückgängig) führt das Kern-Crate
//! `impala-tools` aus – dieselbe Implementierung wie in der PWA; hier nur die Anbindung an den
//! Kern ([`Host`] für [`Inner`]) und was nur die Plattform kann (`calculate`, Heftseite als Bild,
//! Rückfragen, Bedeutungssuche) über [`AiPlatform`].

use std::cell::RefCell;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use impala_ai::{HeftPage, HeftPageContent, LocalTime, ToolExecutor, ToolOutput};
use impala_model::Model;
use impala_model::search::NoteSearch;
use impala_tools::{Context, Host};
use serde_json::{Value, json};

use crate::ai::{AiPlatform, HttpHandle};
use crate::rag::SemanticSearch;
use crate::{CoreError, ImpalaCore, Inner, Shared, guard, invalid, not_found};

mod api;

fn wall_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn truthy_at(v: &Value, k: &str) -> bool {
    v.get(k).is_some_and(|x| match x {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    })
}

fn query_of(a: &Value) -> String {
    a.get("query").and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Jedes Werkzeug-Event wird wie jede andere Änderung sofort gespeichert und an den Sync gemeldet.
impl Host for Inner {
    fn model(&self) -> &Model {
        &self.model
    }
    fn model_search(&mut self) -> (&Model, &mut NoteSearch) {
        (&self.model, &mut self.search)
    }
    fn dispatch(&mut self, kind: &str, payload: Value) -> Result<(), String> {
        Inner::dispatch(self, kind, payload).map(drop).map_err(|e| e.to_string())
    }
    fn new_id(&mut self) -> String {
        new_id()
    }
}

/// Umgebung eines KI-Laufs: führt die Werkzeuge aus und stellt Rückfragen über die Plattform.
pub(crate) struct Env<'a> {
    pub core: &'a Shared,
    pub search: Option<&'a SemanticSearch>,
    pub platform: Option<&'a Arc<dyn AiPlatform>>,
    pub active_page: Option<String>,
    /// Angezeigte Heftseite (ab 0) des geöffneten Hefts.
    pub heft_index: u32,
    pub now: LocalTime,
    pub utc_offset: i32,
    /// Chat des Laufs (Rückfrage-Karten werden hier angelegt und beantwortet).
    pub transcript: &'a RefCell<Vec<Value>>,
    /// Neue Nachricht im Chat.
    pub notify: &'a dyn Fn(&Value),
    /// Netz für Werkzeuge mit Abruf (`wikipedia`); `None` = eigener Standard-Client.
    pub http: Option<HttpHandle>,
}

fn error_value(e: &str) -> Value {
    json!({ "error": e })
}

impl Env<'_> {
    fn ctx(&self) -> Context {
        Context {
            active_page: self.active_page.clone(),
            workspace: None,
            now: self.now,
            now_ms: wall_ms(),
            utc_offset: self.utc_offset,
            current_card: Value::Null,
            chats: None,
        }
    }

    // Ohne Embedding-Modell oder ohne Treffer (Index leer/noch im Aufbau) die Stichwortsuche des Kerns.
    fn semantic(&self, query: &str) -> Value {
        let info = match self.search {
            None => "Kein Embedding-Modell konfiguriert — Stichwortsuche verwendet.",
            Some(search) => match search.search(query.to_owned(), 6) {
                Ok(hits) if !hits.is_empty() => {
                    let list: Vec<Value> = hits
                        .iter()
                        .map(|h| json!({
                            "pageId": h.page_id, "title": h.title, "snippet": h.snippet, "score": h.score,
                            "semanticScore": h.semantic_score, "lexicalScore": h.lexical_score, "archived": h.archived,
                        }))
                        .collect();
                    return json!({ "results": list });
                }
                Ok(_) => "Bedeutungssuche ohne Treffer — Stichwortsuche verwendet.",
                Err(e) => return error_value(&e.to_string()),
            },
        };
        let args = json!({ "kind": "search", "query": query });
        let mut out = json!({ "info": info });
        if let Some((Value::Object(k), _)) = impala_tools::run(&mut *guard(self.core), &self.ctx(), "inspect", &args)
            && let Some(o) = out.as_object_mut()
        {
            o.extend(k);
        }
        out
    }

    fn exec(&mut self, name: &str, a: &Value) -> (Value, Option<Value>) {
        match name {
            "inspect" if a.get("kind").and_then(Value::as_str) == Some("search") && truthy_at(a, "semantic") => {
                (self.semantic(&query_of(a)), None)
            }
            "inspect" | "change" => {
                let ctx = self.ctx();
                // `change` schreibt: Sperre mit Änderungsmeldung, damit die Oberfläche sofort nachzieht.
                impala_tools::run(&mut *guard(self.core), &ctx, name, a).unwrap_or((Value::Null, None))
            }
            other => {
                let text = self.platform.and_then(|p| p.run_tool(other.to_owned(), a.to_string()));
                match text {
                    Some(t) => (serde_json::from_str(&t).unwrap_or_else(|_| json!({ "result": t })), None),
                    None => (error_value(&format!("Werkzeug nicht verfügbar: {other}")), None),
                }
            }
        }
    }

    fn heft_page_of(&self, title: Option<&str>, page: Option<f64>) -> Result<(u32, HeftPageContent), (u32, String)> {
        let (id, index) = {
            let inner = guard(self.core);
            let state = inner.model.state();
            let id = match title {
                Some(t) => {
                    let pg = state
                        .find_page(t, true)
                        .ok_or_else(|| (0, format!("Keine Seite mit Titel „{t}“ gefunden.")))?;
                    if !pg.is_heft() {
                        return Err((0, format!("„{}“ ist kein Handschrift-Heft.", pg.title())));
                    }
                    pg.id().to_owned()
                }
                None => self
                    .active_page
                    .clone()
                    .filter(|p| state.pages.get(p).is_some_and(|x| x.is_heft()))
                    .ok_or_else(|| (0, "Es ist gerade kein Heft geöffnet — bitte page_title angeben.".to_owned()))?,
            };
            let index = match page.filter(|p| *p != 0.0) {
                Some(p) => (p.floor() as i64 - 1).max(0) as u32,
                None if self.active_page.as_deref() == Some(id.as_str()) => self.heft_index,
                None => 0,
            };
            (id, index)
        };
        let page_no = index + 1;
        let (texts, ocr_text) = {
            let inner = guard(self.core);
            let pg = inner
                .model
                .state()
                .hefte
                .get(&id)
                .and_then(|d| d.pages.get(index as usize))
                .ok_or_else(|| (page_no, format!("Heftseite {page_no} gibt es nicht.")))?;
            (pg.texts.iter().filter_map(|t| t.text.clone()).filter(|t| !t.is_empty()).collect(), pg.ocr_text.clone())
        };
        let image = self.platform.and_then(|p| p.heft_page_image(id, index));
        let image_url =
            image.ok_or_else(|| (page_no, "Die Heftseite konnte nicht als Bild geladen werden.".to_owned()))?;
        Ok((page_no, HeftPageContent { texts, ocr_text, image_url }))
    }
}

impl ToolExecutor for Env<'_> {
    async fn run(&mut self, name: &str, args: &Value) -> Result<ToolOutput, String> {
        let source = match &self.http {
            Some(h) => impala_ai::quellen::run(name, h, args).await,
            None => impala_ai::quellen::run(name, &impala_net::UreqClient::default(), args).await,
        };
        if let Some(value) = source {
            return Ok(ToolOutput { json: value.to_string(), undo: None });
        }
        let (value, undo) = self.exec(name, args);
        Ok(ToolOutput { json: value.to_string(), undo })
    }

    async fn ask(&mut self, question: &str, options: &[String]) -> Option<String> {
        let mid = new_id();
        let card =
            json!({ "mid": mid, "role": "question", "question": question, "options": options, "answered": false });
        self.transcript.borrow_mut().push(card.clone());
        (self.notify)(&card);
        // Ohne Plattform gibt es niemanden zum Fragen: Bestätigungen gelten dann als abgelehnt.
        let answer = match self.platform {
            Some(p) => p.ask(question.to_owned(), options.to_vec()),
            None => options.last().cloned(),
        };
        if let Some(c) = self.transcript.borrow_mut().iter_mut().find(|m| m["mid"] == mid.as_str()) {
            c["answered"] = Value::Bool(true);
            c["answer"] = Value::from(answer.clone().unwrap_or_else(|| "Abgebrochen".into()));
        }
        answer
    }

    async fn heft_page(&mut self, title: Option<&str>, page: Option<f64>) -> HeftPage {
        match self.heft_page_of(title, page) {
            Ok((page_no, content)) => HeftPage { page_no, result: Ok(content) },
            Err((page_no, e)) => HeftPage { page_no, result: Err(e) },
        }
    }
}

#[cfg(test)]
mod tests;

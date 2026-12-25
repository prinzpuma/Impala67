//! KI-Assistent: Lauf vorbereiten, Agent ausführen, Verlauf speichern.

use super::*;

mod prepare;

use crate::changes::CoreGuard;
use crate::view::StateReads;
use prepare::*;

/// Der KI-Assistent eines Kerns. Ein Lauf zur Zeit; `run` blockiert bis zum Ende.
#[derive(uniffi::Object)]
pub struct AiAssistant {
    core: Shared,
    http: Arc<dyn DynHttp>,
    options: AiOptions,
    platform: Option<Arc<dyn AiPlatform>>,
    search: Option<Arc<SemanticSearch>>,
    /// Zustand je Chat, der Läufe überdauert (Zusammenfassung, freigeschaltete Werkzeuge).
    sessions: Mutex<HashMap<String, AgentSession>>,
    pub(super) cancel: Mutex<CancelToken>,
    pub(super) busy: Mutex<()>,
}

impl AiAssistant {
    pub(crate) fn start<H: HttpClient + Send + Sync + 'static>(
        core: &ImpalaCore,
        http: H,
        options: AiOptions,
        platform: Option<Arc<dyn AiPlatform>>,
        search: Option<Arc<SemanticSearch>>,
    ) -> Arc<Self> {
        Arc::new(AiAssistant {
            core: core.shared(),
            http: Arc::new(http),
            options,
            platform,
            search,
            sessions: Mutex::new(HashMap::new()),
            cancel: Mutex::new(CancelToken::default()),
            busy: Mutex::new(()),
        })
    }

    #[track_caller]
    pub(crate) fn core(&self) -> CoreGuard<'_> {
        guard(&self.core)
    }

    fn prepare(&self, req: &AiRunRequest, text: &str) -> Result<Prepared, AiFailure> {
        let mut inner = guard(&self.core);
        let chat_id =
            if req.chat_id.trim().is_empty() { uuid::Uuid::new_v4().to_string() } else { req.chat_id.clone() };
        let (title, created, _, mut messages) = inner.chat_raw(&chat_id).unwrap_or_default();
        messages.push(user_message(req, text));
        let (workspace, heft, active) = workspace_of(&inner, req);
        let resolved = resolve(&mut inner, &self.options);
        Ok(Prepared { chat_id, title, created, messages, resolved, workspace, heft, active })
    }

    /// Belegt den Assistenten für einen Lauf und gibt ihm ein frisches Abbruch-Token. Nur unter dieser
    /// Sperre wird das Token getauscht, sonst träfe `cancel()` den falschen Lauf.
    fn begin(&self) -> Result<(MutexGuard<'_, ()>, CancelToken), AiFailure> {
        let busy = match self.busy.try_lock() {
            Ok(g) => g,
            Err(TryLockError::Poisoned(p)) => p.into_inner(),
            Err(TryLockError::WouldBlock) => return Err(AiFailure::Busy),
        };
        let cancel = CancelToken::default();
        *self.cancel.lock().unwrap_or_else(|e| e.into_inner()) = cancel.clone();
        Ok((busy, cancel))
    }

    /// Sprachmodell eines Laufs; `cancel` beendet auch hängende Verbindungen und Wartezeiten.
    fn provider(&self, config: ChatConfig, resolved: &Resolved, cancel: &CancelToken) -> HttpProvider<HttpHandle> {
        let http = HttpHandle { http: self.http.clone(), cancel: cancel.clone() };
        HttpProvider::new(http, config, resolved.request.clone()).with_sleep(abbruch::sleeper(cancel.clone()))
    }

    /// Lauf auf dem aufrufenden Thread.
    fn run_blocking(&self, req: AiRunRequest, listener: Option<Arc<dyn AiListener>>) -> Result<AiOutcome, AiFailure> {
        let (_busy, cancel) = self.begin()?;
        // Nur ein Anhang ohne Frage: Auftrag wie in `web/chat-fullscreen.js`. Einen leeren Text lehnen manche Anbieter ab.
        let text = match req.text.trim() {
            "" if req.pdf_file.is_some() => "Analysiere das angehängte PDF.",
            "" if req.text_file.is_some() => "Fasse die angehängte Datei zusammen.",
            "" if req.image.is_some() => "Beschreibe das angehängte Bild.",
            "" => return Err(AiFailure::Other { reason: "Leere Nachricht.".into() }),
            text => text,
        }
        .to_owned();
        let mut prep = self.prepare(&req, &text)?;
        let config = ChatConfig::resolve(&prep.resolved.settings);

        // Seitenbild des Hefts (Plattform) und automatische Notizsuche: ohne Sperre auf dem Kern.
        if let (Some((id, index)), Some(p)) = (&prep.heft, &self.platform)
            && let Workspace::Page { context: Some(PageContext::Heft { image_url, .. }), .. } = &mut prep.workspace
        {
            *image_url = p.heft_page_image(id.clone(), *index);
        }
        let rag_hits: Vec<RagHit> = match (&self.search, req.use_rag, rag_query(&text)) {
            (Some(s), true, Some(q)) => s
                .search(q.to_owned(), 4)
                .map(|hits| {
                    hits.into_iter()
                        .map(|h| RagHit {
                            page_id: h.page_id,
                            title: h.title,
                            score: Some(h.score),
                            snippet: h.snippet,
                            archived: h.archived,
                        })
                        .collect()
                })
                .unwrap_or_default(),
            _ => vec![],
        };

        let provider = self.provider(config, &prep.resolved, &cancel);
        let tools = tool_defs(self.platform.as_ref());
        let mut session =
            self.sessions.lock().unwrap_or_else(|e| e.into_inner()).get(&prep.chat_id).cloned().unwrap_or_default();
        let now = local_time(wall_ms(), req.utc_offset_minutes);
        let chat: Vec<ChatEntry> =
            prep.messages.iter().filter_map(|m| serde_json::from_value(m.clone()).ok()).collect();
        // Gespeicherte Nachrichten vor der neuen Nutzernachricht: nur was danach kommt, ist von diesem Lauf.
        let stored = prep.messages.len() - 1;
        let transcript = RefCell::new(std::mem::take(&mut prep.messages));

        let result = {
            let notify = |m: &Value| {
                if let Some(l) = &listener {
                    l.on_message(message_of(m));
                }
            };
            let mut env = Env {
                core: &self.core,
                search: self.search.as_deref(),
                platform: self.platform.as_ref(),
                active_page: req.active_page_id.clone(),
                heft_index: req.heft_page_index.unwrap_or(0),
                now,
                utc_offset: req.utc_offset_minutes,
                transcript: &transcript,
                notify: &notify,
                http: Some(HttpHandle { http: self.http.clone(), cancel: cancel.clone() }),
            };
            let agent_req = AgentRequest {
                chat: &chat,
                workspace: &prep.workspace,
                rag_hits: &rag_hits,
                active_page: prep.active.as_ref().map(|(id, title)| (id.as_str(), title.as_str())),
                tools: &tools,
                always_send_tools: prep.resolved.always_tools,
                custom_instructions: &prep.resolved.custom,
                embed_model: &prep.resolved.embed_model,
                now,
                max_steps: Some(impala_ai::MAX_STEPS),
            };
            let mut draft = String::new();
            let mut on_event = |ev: AgentEvent<'_>| match ev {
                AgentEvent::Draft(t) => {
                    t.clone_into(&mut draft);
                    listener.iter().for_each(|l| l.on_draft(t.to_owned()));
                }
                AgentEvent::Thinking(t) => listener.iter().for_each(|l| l.on_thinking(t.to_owned())),
                AgentEvent::ToolStarted(n) => listener.iter().for_each(|l| l.on_tool_started(n.to_owned())),
                AgentEvent::Item(item) => {
                    if matches!(item, AgentItem::Assistant { .. }) {
                        draft.clear();
                    }
                    let m = item_message(&item);
                    transcript.borrow_mut().push(m.clone());
                    notify(&m);
                }
            };
            let result = block_on(run_agent(&provider, &mut env, &agent_req, &mut session, &cancel, &mut on_event))
                .map_err(AiFailure::from);
            // Gestoppt: Die Teilantwort gehört wie in der PWA in den Verlauf, sonst ist sie mit der nächsten
            // Nachricht weg.
            if matches!(result, Err(AiFailure::Aborted)) {
                let m = aborted_message(&draft);
                transcript.borrow_mut().push(m.clone());
                notify(&m);
            }
            result
        };

        // Auch nach Fehler und Abbruch sichern, was bis dahin entstand (die Nutzernachricht zuerst).
        let saved = save_run(&self.core, &prep, stored, transcript.into_inner());
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).insert(prep.chat_id.clone(), session);
        let out = result?;
        saved.map_err(|e| AiFailure::Other { reason: e.to_string() })?;
        Ok(AiOutcome {
            chat_id: prep.chat_id,
            text: out.text,
            context_sent: out.page_context.map(|p| p.sent as u32),
            context_total: out.page_context.map(|p| p.total as u32),
        })
    }
}

#[uniffi::export]
impl AiAssistant {
    /// `platform`: Rückfragen, Heftbilder, Arbeitsblätter (ohne sie entfallen `ask_choice`,
    /// `view_heft_page` und `create_worksheet`, und löschende Änderungen gelten als abgelehnt).
    /// `search`: für die automatische Notizsuche und das Werkzeug „semantische Suche“.
    #[uniffi::constructor]
    pub fn new(
        core: Arc<ImpalaCore>,
        options: AiOptions,
        platform: Option<Arc<dyn AiPlatform>>,
        search: Option<Arc<SemanticSearch>>,
    ) -> Arc<Self> {
        AiAssistant::start(&core, abbruch::client(), options, platform, search)
    }

    /// Schickt eine Nutzernachricht, fährt die Agent-Schleife (Werkzeuge, Rückfragen) und speichert den
    /// Chat. Blockiert bis zum Ende: aus einem Hintergrund-Thread rufen. Ein Lauf zur Zeit
    /// (`Busy`). Auch bei Fehler und Abbruch wird der bisherige Verlauf gespeichert.
    pub fn run(&self, request: AiRunRequest, listener: Option<Arc<dyn AiListener>>) -> Result<AiOutcome, AiFailure> {
        self.run_blocking(request, listener)
    }

    /// Wie `run` auf einem eigenen Thread; das Ende meldet der Listener (`on_finished`/`on_failed`).
    pub fn run_async(self: Arc<Self>, request: AiRunRequest, listener: Arc<dyn AiListener>) {
        let (me, l) = (self.clone(), listener.clone());
        let spawned = thread::Builder::new().name("impala-ai".into()).spawn(move || {
            match me.run_blocking(request, Some(l.clone())) {
                Ok(outcome) => l.on_finished(outcome),
                Err(e) => l.on_failed(e.to_string(), e == AiFailure::Aborted),
            }
        });
        // Ohne Thread kein Lauf: die Oberfläche darf nicht auf ein Ende warten, das nie kommt.
        if let Err(e) = spawned {
            listener.on_failed(format!("KI-Lauf konnte nicht starten: {e}"), false);
        }
    }

    /// Bricht den laufenden Lauf ab (`Aborted`); eine offene Rückfrage beantwortet die Plattform mit `None`.
    pub fn cancel(&self) {
        self.cancel.lock().unwrap_or_else(|e| e.into_inner()).cancel();
    }

    /// Läuft gerade ein Lauf?
    pub fn is_running(&self) -> bool {
        matches!(self.busy.try_lock(), Err(TryLockError::WouldBlock))
    }

    /// Zusammenfassung und freigeschaltete Werkzeuge eines Chats vergessen (neuer Gesprächsstand).
    pub fn forget_chat_state(&self, chat_id: String) {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).remove(&chat_id);
    }

    /// Einfache Antwort ohne Werkzeuge und ohne Chat (`AI.complete` der PWA: Wissensgraph, Notebook,
    /// Karten aus Problemzonen). Blockiert (Netz): aus einem Hintergrund-Thread rufen.
    pub fn complete(&self, prompt: String, system: Option<String>) -> Result<String, AiFailure> {
        let resolved = resolve(&mut guard(&self.core), &self.options);
        let config = ChatConfig::resolve(&resolved.settings);
        let provider = self.provider(config, &resolved, &CancelToken::default());
        Ok(block_on(impala_ai::chat::complete(&provider, &prompt, system.as_deref()))?)
    }

    /// Antwort umformulieren („Anpassen“: länger/gleich/kürzer). `history_json`: `[{ role, content }]`
    /// bis einschließlich der Antwort; der neue Text kommt gestreamt über `on_draft`. Abbruch mit `cancel`;
    /// wie `run` einer zur Zeit (`Busy`).
    pub fn refine(
        &self,
        history_json: String,
        instruction: String,
        utc_offset_minutes: i32,
        listener: Option<Arc<dyn AiListener>>,
    ) -> Result<String, AiFailure> {
        let (_busy, cancel) = self.begin()?;
        let resolved = resolve(&mut guard(&self.core), &self.options);
        let config = ChatConfig::resolve(&resolved.settings);
        let provider = self.provider(config, &resolved, &cancel);
        let history: Vec<impala_ai::Message> = serde_json::from_str::<Vec<Value>>(&history_json)
            .unwrap_or_default()
            .iter()
            .filter_map(|m| {
                let role = match m["role"].as_str()? {
                    "user" => impala_ai::Role::User,
                    "assistant" => impala_ai::Role::Assistant,
                    _ => return None,
                };
                Some(impala_ai::Message::text(role, m["content"].as_str().unwrap_or_default()))
            })
            .collect();
        let mut on = |u: impala_ai::StreamUpdate<'_>| {
            match u {
                impala_ai::StreamUpdate::Content(t) => listener.iter().for_each(|l| l.on_draft(t.to_owned())),
                impala_ai::StreamUpdate::Reasoning(t) => listener.iter().for_each(|l| l.on_thinking(t.to_owned())),
            }
            !cancel.is_cancelled()
        };
        let now = local_time(wall_ms(), utc_offset_minutes);
        Ok(block_on(impala_ai::refine(&provider, &history, &instruction, &resolved.custom, now, &mut on))?)
    }
}

//! KI-Assistent: Lauf vorbereiten, Agent ausführen, Verlauf speichern.

use super::*;

// ---------------------------------------------------------------------------
// Hilfen

fn wall_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Chat-Eintrag zu einem Ereignis der Agent-Schleife (wie `onEvent` in `web/ai.js`).
fn item_message(item: &AgentItem) -> Value {
    let mid = uuid::Uuid::new_v4().to_string();
    match item {
        AgentItem::Thought(r) => json!({ "mid": mid, "role": "thought", "reasoning": r, "reasoningExpanded": false }),
        AgentItem::Assistant { content, model } => {
            let mut m = json!({ "mid": mid, "role": "assistant", "content": content, "reasoning": null, "reasoningExpanded": false });
            if !model.is_empty() {
                m["model"] = Value::from(model.as_str());
            }
            m
        }
        AgentItem::Tool { name, detail, error } => {
            json!({ "mid": mid, "role": "tool", "name": name, "detail": detail, "error": error })
        }
        AgentItem::Change { summary, undo } => {
            json!({ "mid": mid, "role": "edit", "summary": summary, "undo": undo, "undone": false })
        }
    }
}

fn user_message(req: &AiRunRequest, text: &str) -> Value {
    let mut m = json!({ "mid": uuid::Uuid::new_v4().to_string(), "role": "user", "content": text });
    if let Some(img) = &req.image {
        m["image"] = Value::from(img.as_str());
    }
    for (key, file) in [("textFile", &req.text_file), ("pdfFile", &req.pdf_file)] {
        if let Some(f) = file {
            m[key] = json!({ "name": f.name, "content": f.content });
        }
    }
    m
}

/// Werkzeuge, die dieser Lauf anbieten kann: Rückfragen und Heftbilder brauchen die Plattform.
fn tool_defs(platform: Option<&Arc<dyn AiPlatform>>) -> Vec<ToolDef> {
    let extra = platform.map(|p| p.supported_tools()).unwrap_or_default();
    flat_tools()
        .iter()
        .filter(|t| match t.name.as_str() {
            "ask_choice" | "view_heft_page" => platform.is_some(),
            "calculate" => extra.contains(&t.name),
            _ => true,
        })
        .cloned()
        .collect()
}

/// Was vor dem Lauf unter der Sperre eingesammelt wird.
struct Prepared {
    chat_id: String,
    title: String,
    created: String,
    messages: Vec<Value>,
    resolved: Resolved,
    workspace: Workspace,
    /// Heft, dessen Seitenbild nachgereicht wird (ID, Seite ab 0).
    heft: Option<(String, u32)>,
    active: Option<(String, String)>,
}

/// Arbeitsunterlagen, Heft für das Seitenbild (ID, Seite ab 0), geöffnete Seite (ID, Titel).
type WorkspaceParts = (Workspace, Option<(String, u32)>, Option<(String, String)>);

fn workspace_of(inner: &Inner, req: &AiRunRequest) -> WorkspaceParts {
    if let Some(a) = &req.anki {
        let card = a.card_front.as_ref().map(|f| AnkiCard { front: f.clone(), back: a.card_back.clone() });
        let view =
            AnkiView { tab: a.tab.clone(), deck: a.deck.clone(), new: a.new, learn: a.learn, review: a.review, card };
        return (Workspace::Anki(view), None, None);
    }
    let state = inner.model.state();
    let Some(pg) = req.active_page_id.as_deref().and_then(|id| state.pages.get(id)) else {
        return (Workspace::Empty, None, None);
    };
    let active = Some((pg.id().to_owned(), pg.title().to_owned()));
    if !req.send_page_context {
        return (Workspace::Page { title: pg.title().to_owned(), context: None }, None, active);
    }
    if pg.is_heft() {
        let doc = state.hefte.get(pg.id());
        let index = req.heft_page_index.unwrap_or(0).min(doc.map_or(0, |d| d.pages.len().saturating_sub(1)) as u32);
        let page = doc.and_then(|d| d.pages.get(index as usize));
        let context = PageContext::Heft {
            title: pg.title().to_owned(),
            page_index: index,
            texts: page
                .map(|p| p.texts.iter().filter_map(|t| t.text.clone()).filter(|t| !t.is_empty()).collect())
                .unwrap_or_default(),
            ocr_text: page.map(|p| p.ocr_text.clone()).unwrap_or_default(),
            image_url: None,
        };
        let workspace = Workspace::Page { title: pg.title().to_owned(), context: Some(context) };
        return (workspace, Some((pg.id().to_owned(), index)), active);
    }
    let context = PageContext::Text { content: pg.content().to_owned() };
    (Workspace::Page { title: pg.title().to_owned(), context: Some(context) }, None, active)
}

/// Chat nach einem Lauf sichern. Die Nachrichten des Laufs (`transcript[stored..]`) kommen an den
/// *jetzt* gespeicherten Chat; was sich während des Laufs dort änderte (Rückgängig-Markierung,
/// Sync von einem anderen Gerät), bleibt so erhalten. Nachrichten gleicher `mid` ersetzt der Lauf.
fn save_run(core: &Shared, prep: &Prepared, stored: usize, mut transcript: Vec<Value>) -> Result<(), CoreError> {
    let mut inner = guard(core);
    let Some((title, created, _, mut messages)) = inner.chat_raw(&prep.chat_id) else {
        // Neuer (oder inzwischen gelöschter) Chat: alles, was der Lauf kennt.
        return inner.save_chat_raw(&prep.chat_id, &prep.title, &prep.created, transcript);
    };
    for m in transcript.split_off(stored.min(transcript.len())) {
        let same = m.get("mid").and_then(Value::as_str).and_then(|mid| messages.iter().position(|o| o["mid"] == mid));
        match same {
            Some(i) => messages[i] = m,
            None => messages.push(m),
        }
    }
    inner.save_chat_raw(&prep.chat_id, &title, &created, messages)
}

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

    /// Lauf auf dem aufrufenden Thread.
    fn run_blocking(&self, req: AiRunRequest, listener: Option<Arc<dyn AiListener>>) -> Result<AiOutcome, AiFailure> {
        let (_busy, cancel) = self.begin()?;
        let text = req.text.trim().to_owned();
        if text.is_empty() && req.image.is_none() && req.text_file.is_none() && req.pdf_file.is_none() {
            return Err(AiFailure::Other { reason: "Leere Nachricht.".into() });
        }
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

        let provider = HttpProvider::new(HttpHandle(self.http.clone()), config, prep.resolved.request.clone());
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
                http: Some(HttpHandle(self.http.clone())),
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
            let mut on_event = |ev: AgentEvent<'_>| match ev {
                AgentEvent::Draft(t) => listener.iter().for_each(|l| l.on_draft(t.to_owned())),
                AgentEvent::Thinking(t) => listener.iter().for_each(|l| l.on_thinking(t.to_owned())),
                AgentEvent::ToolStarted(n) => listener.iter().for_each(|l| l.on_tool_started(n.to_owned())),
                AgentEvent::Item(item) => {
                    let m = item_message(&item);
                    transcript.borrow_mut().push(m.clone());
                    notify(&m);
                }
            };
            block_on(run_agent(&provider, &mut env, &agent_req, &mut session, &cancel, &mut on_event))
        };

        // Auch nach Fehler und Abbruch sichern, was bis dahin entstand (die Nutzernachricht zuerst).
        let saved = save_run(&self.core, &prep, stored, transcript.into_inner());
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).insert(prep.chat_id.clone(), session);
        let out = result.map_err(AiFailure::from)?;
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
    /// `platform`: Rückfragen, Heftbilder, Zusatzwerkzeuge (ohne sie entfallen `ask_choice`,
    /// `view_heft_page` und `calculate`, und löschende Änderungen gelten als abgelehnt).
    /// `search`: für die automatische Notizsuche und das Werkzeug „semantische Suche“.
    #[uniffi::constructor]
    pub fn new(
        core: Arc<ImpalaCore>,
        options: AiOptions,
        platform: Option<Arc<dyn AiPlatform>>,
        search: Option<Arc<SemanticSearch>>,
    ) -> Arc<Self> {
        AiAssistant::start(&core, UreqClient::default(), options, platform, search)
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
        let provider = HttpProvider::new(HttpHandle(self.http.clone()), config, resolved.request.clone());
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
        let provider = HttpProvider::new(HttpHandle(self.http.clone()), config, resolved.request.clone());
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

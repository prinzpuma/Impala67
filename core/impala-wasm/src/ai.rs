//! KI für die PWA (`impala-ai`): Anfragen, Wiederholungen, Stream-Parser, Prompt-Bau und die
//! Agent-Schleife in Rust. JS reicht Netz (`http.send`/`http.open`), Werkzeuge und Rückfragen
//! (`executor`) herein und zeigt die Ereignisse an (web/ai.js).

use std::rc::Rc;

use impala_ai::prompt::PageContext;
use impala_ai::{
    AgentEvent, AgentItem, AgentRequest, AgentSession, AiError, AiSettings, AnkiCard, AnkiView, CancelToken,
    ChatConfig, ChatEntry, ChatSummary, CloudflareAuth, HeftPage, HeftPageContent, HttpProvider, LocalTime, Message,
    Provider, RagHit, RequestOptions, Role, SleepFuture, Sources, StreamUpdate, ThinkingCapabilities, ToolDef,
    ToolExecutor, ToolOutput, Workspace,
};
use js_sys::{Function, Object, Promise};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, future_to_promise};

use crate::js::{JsHttp, call, from_js, set, to_js};

fn value(v: &JsValue) -> Value {
    from_js(v).unwrap_or(Value::Null)
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_owned()
}

fn providers_of(v: &Value) -> Vec<Provider> {
    serde_json::from_value(v.clone()).unwrap_or_default()
}

/// `{ providers, activeProviderId, model, thinkingEnabled }`
fn settings_of(v: &Value) -> AiSettings {
    AiSettings {
        providers: providers_of(&v["providers"]),
        active_provider_id: text(v, "activeProviderId"),
        model: text(v, "model"),
        thinking_enabled: v["thinkingEnabled"].as_bool().unwrap_or(true),
    }
}

/// `{ cloudflare: { userId, authToken, fallbackBase } | null, safetyId }`
fn options_of(v: &Value) -> RequestOptions {
    let cf = &v["cloudflare"];
    RequestOptions {
        cloudflare: cf.is_object().then(|| CloudflareAuth {
            user_id: text(cf, "userId"),
            auth_token: text(cf, "authToken"),
            fallback_base: text(cf, "fallbackBase"),
        }),
        safety_id: v["safetyId"].as_str().filter(|s| !s.is_empty()).map(str::to_owned),
    }
}

/// Warten über `setTimeout` (Wiederholungen bei Überlast).
fn js_sleep(ms: u64) -> SleepFuture {
    Box::pin(async move {
        let promise = Promise::new(&mut |resolve, _| {
            let set_timeout = js_sys::Reflect::get(&js_sys::global(), &"setTimeout".into())
                .ok()
                .and_then(|f| f.dyn_into::<Function>().ok());
            if let Some(f) = set_timeout {
                let _ = f.call2(&JsValue::NULL, &resolve, &(ms as f64).into());
            } else {
                let _ = resolve.call0(&JsValue::NULL);
            }
        });
        let _ = JsFuture::from(promise).await;
    })
}

fn provider_for(http: &JsValue, input: &Value) -> HttpProvider<JsHttp> {
    let config = ChatConfig::resolve(&settings_of(&input["settings"]));
    HttpProvider::new(JsHttp(http.clone()), config, options_of(&input["options"]))
        .with_sleep(Box::new(js_sleep))
        .with_clock(Box::new(|| js_sys::Date::now() as u64))
}

/// Fehler als JS-`Error`: `name` AbortError/AiTimeoutError, `status` und `retryAfterMs` bei HTTP.
fn ai_error(e: AiError) -> JsValue {
    let err = js_sys::Error::new(&e.to_string());
    match &e {
        AiError::Aborted => err.set_name("AbortError"),
        AiError::Timeout { .. } => err.set_name("AiTimeoutError"),
        _ => {}
    }
    let obj: &Object = err.unchecked_ref();
    if let Some(status) = e.status() {
        set(obj, "status", status);
    }
    if e.retry_after_ms() > 0 {
        set(obj, "retryAfterMs", e.retry_after_ms() as f64);
    }
    err.into()
}

fn local_time(v: &Value) -> LocalTime {
    let n = |k: &str| v[k].as_f64().unwrap_or(0.0);
    LocalTime {
        year: n("year") as i32,
        month: n("month") as u8,
        day: n("day") as u8,
        weekday: n("weekday") as u8,
        hour: n("hour") as u8,
        minute: n("minute") as u8,
    }
}

/// `{ kind: "empty" | "anki" | "page", … }` (siehe web/ai.js `workspaceOf`).
fn workspace_of(v: &Value) -> Workspace {
    let strings = |v: &Value| -> Vec<String> {
        v.as_array().map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_owned)).collect()).unwrap_or_default()
    };
    match v["kind"].as_str() {
        Some("anki") => {
            let a = &v["anki"];
            let n = |k: &str| a[k].as_f64().unwrap_or(0.0).max(0.0) as u32;
            Workspace::Anki(AnkiView {
                tab: text(a, "tab"),
                deck: text(a, "deck"),
                new: n("new"),
                learn: n("learn"),
                review: n("review"),
                card: a["card"].is_object().then(|| AnkiCard {
                    front: text(&a["card"], "front"),
                    back: a["card"]["back"].as_str().map(str::to_owned),
                }),
            })
        }
        Some("page") => {
            let c = &v["context"];
            let context = match c["kind"].as_str() {
                Some("text") => Some(PageContext::Text { content: text(c, "content") }),
                Some("heft") => Some(PageContext::Heft {
                    title: text(c, "title"),
                    page_index: c["pageIndex"].as_f64().unwrap_or(0.0).max(0.0) as u32,
                    texts: strings(&c["texts"]),
                    ocr_text: text(c, "ocrText"),
                    image_url: c["imageUrl"].as_str().map(str::to_owned),
                }),
                _ => None,
            };
            Workspace::Page { title: text(v, "title"), context }
        }
        _ => Workspace::Empty,
    }
}

fn rag_hits_of(v: &Value) -> Vec<RagHit> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|h| RagHit {
                    page_id: text(h, "pageId"),
                    title: text(h, "title"),
                    score: h["score"].as_f64(),
                    snippet: text(h, "snippet"),
                    archived: h["archived"].as_bool().unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn tool_defs_of(v: &Value) -> Vec<ToolDef> {
    v.as_array().map(|a| a.iter().filter_map(ToolDef::from_json).collect()).unwrap_or_default()
}

fn item_json(item: &AgentItem) -> Value {
    match item {
        AgentItem::Thought(r) => json!({ "kind": "thought", "reasoning": r }),
        AgentItem::Assistant { content, model } => json!({ "kind": "assistant", "content": content, "model": model }),
        AgentItem::Tool { name, detail, error } => {
            json!({ "kind": "tool", "name": name, "detail": detail, "error": error })
        }
        AgentItem::Change { summary, undo } => json!({ "kind": "change", "summary": summary, "undo": undo }),
    }
}

/// Werkzeuge und Rückfragen der App: `executor.run(name, args)` → `{ json, undo }`,
/// `executor.ask(question, options)` → Antwort oder `null`, `executor.heftPage(title, page)` →
/// `{ pageNo, texts, ocrText, imageUrl }` bzw. `{ pageNo, error }`.
struct JsExecutor(JsValue);

impl ToolExecutor for JsExecutor {
    async fn run(&mut self, name: &str, args: &Value) -> Result<ToolOutput, String> {
        let out = call(&self.0, "run", &[name.into(), to_js(args)]).await?;
        let json = js_sys::Reflect::get(&out, &"json".into()).ok().and_then(|v| v.as_string()).unwrap_or_default();
        let undo = js_sys::Reflect::get(&out, &"undo".into()).ok().filter(|v| !v.is_undefined() && !v.is_null());
        Ok(ToolOutput { json, undo: undo.map(|u| value(&u)) })
    }

    async fn ask(&mut self, question: &str, options: &[String]) -> Option<String> {
        let opts: js_sys::Array = options.iter().map(|o| JsValue::from_str(o)).collect();
        call(&self.0, "ask", &[question.into(), opts.into()]).await.ok()?.as_string()
    }

    async fn heft_page(&mut self, title: Option<&str>, page: Option<f64>) -> HeftPage {
        let args = [title.map_or(JsValue::UNDEFINED, JsValue::from), page.map_or(JsValue::UNDEFINED, JsValue::from)];
        let v = match call(&self.0, "heftPage", &args).await {
            Ok(v) => value(&v),
            Err(e) => json!({ "error": e }),
        };
        let page_no = v["pageNo"].as_f64().unwrap_or(0.0).max(0.0) as u32;
        let result = match v["error"].as_str() {
            Some(e) => Err(e.to_owned()),
            None => Ok(HeftPageContent {
                texts: v["texts"]
                    .as_array()
                    .map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_owned)).collect())
                    .unwrap_or_default(),
                ocr_text: text(&v, "ocrText"),
                image_url: text(&v, "imageUrl"),
            }),
        };
        HeftPage { page_no, result }
    }
}

/// Ein KI-Lauf (Agent, einfache Antwort oder Umformulieren) mit Abbruch (⏹).
#[wasm_bindgen]
pub struct AiRun {
    http: JsValue,
    cancel: CancelToken,
}

#[wasm_bindgen]
impl AiRun {
    /// `http`: `send(req)` → `{ status, headers, body }`, `open(req)` → `{ status, headers, read(), cancel() }`.
    #[wasm_bindgen(constructor)]
    pub fn new(http: JsValue) -> AiRun {
        AiRun { http, cancel: CancelToken::default() }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    /// Agent-Lauf. `input`: `{ settings, options, chat, workspace, ragHits, activePage, tools,
    /// alwaysSendTools, customInstructions, embedModel, now, session }`; `on_event(ev)` mit
    /// `{ type: "draft"|"thinking", text }`, `{ type: "tool", name }` oder `{ type: "item", item }`.
    /// Ergebnis: `{ text, pageContext, session }`.
    pub fn agent(&self, input: JsValue, executor: JsValue, on_event: Function) -> Promise {
        let input = value(&input);
        let provider = provider_for(&self.http, &input);
        let cancel = self.cancel.clone();
        future_to_promise(async move {
            let chat: Vec<ChatEntry> = serde_json::from_value(input["chat"].clone()).unwrap_or_default();
            let workspace = workspace_of(&input["workspace"]);
            let rag_hits = rag_hits_of(&input["ragHits"]);
            let active = &input["activePage"];
            let (active_id, active_title) = (text(active, "id"), text(active, "title"));
            let tools = tool_defs_of(&input["tools"]);
            let s = &input["session"];
            let mut session = AgentSession {
                summary: s["summary"].is_object().then(|| ChatSummary {
                    count: s["summary"]["count"].as_f64().unwrap_or(0.0) as usize,
                    text: text(&s["summary"], "text"),
                }),
                tools_unlocked: s["toolsUnlocked"].as_bool().unwrap_or(false),
            };
            let req = AgentRequest {
                chat: &chat,
                workspace: &workspace,
                rag_hits: &rag_hits,
                active_page: active.is_object().then_some((active_id.as_str(), active_title.as_str())),
                tools: &tools,
                always_send_tools: input["alwaysSendTools"].as_bool().unwrap_or(true),
                custom_instructions: input["customInstructions"].as_str().unwrap_or(""),
                embed_model: input["embedModel"].as_str().unwrap_or(""),
                now: local_time(&input["now"]),
                max_steps: (!input["unlimitedSteps"].as_bool().unwrap_or(false)).then_some(impala_ai::MAX_STEPS),
            };
            let emit = |ev: Value| {
                let _ = on_event.call1(&JsValue::NULL, &to_js(&ev));
            };
            let mut on = |ev: AgentEvent<'_>| match ev {
                AgentEvent::Draft(t) => emit(json!({ "type": "draft", "text": t })),
                AgentEvent::Thinking(t) => emit(json!({ "type": "thinking", "text": t })),
                AgentEvent::ToolStarted(n) => emit(json!({ "type": "tool", "name": n })),
                AgentEvent::Item(item) => emit(json!({ "type": "item", "item": item_json(&item) })),
            };
            let mut executor = JsExecutor(executor);
            let out = impala_ai::run_agent(&provider, &mut executor, &req, &mut session, &cancel, &mut on)
                .await
                .map_err(ai_error)?;
            Ok(to_js(&json!({
                "text": out.text,
                "pageContext": out.page_context.map(|p| json!({ "sent": p.sent, "total": p.total })),
                "session": {
                    "summary": session.summary.map(|s| json!({ "count": s.count, "text": s.text })),
                    "toolsUnlocked": session.tools_unlocked,
                },
            })))
        })
    }

    /// Einfache Antwort ohne Werkzeuge (`input`: `{ settings, options }`).
    pub fn complete(&self, input: JsValue, prompt: String, system: Option<String>) -> Promise {
        let provider = provider_for(&self.http, &value(&input));
        future_to_promise(async move {
            let text = impala_ai::chat::complete(&provider, &prompt, system.as_deref()).await.map_err(ai_error)?;
            Ok(text.into())
        })
    }

    /// Antwort umformulieren: `history` (Nachrichten im API-Format), gestreamt an
    /// `on_update({ type: "content"|"reasoning", text })`.
    pub fn refine(&self, input: JsValue, history: JsValue, instruction: String, on_update: Function) -> Promise {
        let input = value(&input);
        let provider = provider_for(&self.http, &input);
        let cancel = self.cancel.clone();
        future_to_promise(async move {
            // `[{ role, content }]` als Text (der Verlauf der Nachricht, die umformuliert wird).
            let history: Vec<Message> = value(&history)
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|m| {
                            let role = match m["role"].as_str()? {
                                "user" => Role::User,
                                "assistant" => Role::Assistant,
                                "system" => Role::System,
                                _ => return None,
                            };
                            Some(Message::text(role, text(m, "content")))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let mut on = |u: StreamUpdate<'_>| {
                let ev = match u {
                    StreamUpdate::Content(t) => json!({ "type": "content", "text": t }),
                    StreamUpdate::Reasoning(t) => json!({ "type": "reasoning", "text": t }),
                };
                let _ = on_update.call1(&JsValue::NULL, &to_js(&ev));
                !cancel.is_cancelled()
            };
            let text = impala_ai::refine(
                &provider,
                &history,
                &instruction,
                input["customInstructions"].as_str().unwrap_or(""),
                local_time(&input["now"]),
                &mut on,
            )
            .await
            .map_err(ai_error)?;
            Ok(text.into())
        })
    }
}

/// Eine Quelle aus den Einstellungen; fehlende oder falsch getippte Felder zählen als leer.
fn provider_of(v: &Value) -> Option<Provider> {
    v.is_object().then(|| Provider {
        id: text(v, "id"),
        name: text(v, "name"),
        base: text(v, "base"),
        key: text(v, "key"),
    })
}

/// Tagesartikel: Anfrage `{ prompt, system }` aus `notes_json` (`[{ title, text, archived }]`) und den
/// früheren Titeln (`earlier_json`, neueste zuerst).
#[wasm_bindgen(js_name = articleRequest)]
pub fn article_request(subject: &str, notes_json: &str, earlier_json: &str) -> Result<JsValue, JsError> {
    use impala_ai::article::{ARTICLE_SYSTEM, ArticleNote, article_prompt};
    let notes: Vec<ArticleNote> = serde_json::from_str(notes_json).map_err(|e| JsError::new(&e.to_string()))?;
    let earlier: Vec<String> = serde_json::from_str(earlier_json).map_err(|e| JsError::new(&e.to_string()))?;
    Ok(to_js(&serde_json::json!({ "prompt": article_prompt(subject, &notes, &earlier), "system": ARTICLE_SYSTEM })))
}

/// Tagesartikel: KI-Antwort als `{ title, body }`; `null`, wenn sie leer ist.
#[wasm_bindgen(js_name = articleText)]
pub fn article_text(raw: &str, fallback_title: &str) -> JsValue {
    match impala_ai::article::split_article(raw, fallback_title) {
        Some((title, body)) => to_js(&serde_json::json!({ "title": title, "body": body })),
        None => JsValue::NULL,
    }
}

/// Problemzone der Lernanalyse: Anfrage `{ prompt, system }` für eine Abruf-Karte aus der Notiz.
#[wasm_bindgen(js_name = weakSpotRequest)]
pub fn weak_spot_request(title: &str, content: &str) -> JsValue {
    use impala_ai::weak_card::{CARD_AUTHOR_SYSTEM, weak_spot_prompt};
    to_js(&serde_json::json!({ "prompt": weak_spot_prompt(title, content), "system": CARD_AUTHOR_SYSTEM }))
}

/// Problemzone: Karte `{ front, back, deck }` aus der KI-Antwort (sonst Erklär-Karte).
#[wasm_bindgen(js_name = weakSpotCard)]
pub fn weak_spot_card(title: &str, raw: &str) -> JsValue {
    use impala_ai::weak_card::{WEAK_SPOT_DECK, weak_spot_card};
    let (front, back) = weak_spot_card(title, raw);
    to_js(&serde_json::json!({ "front": front, "back": back, "deck": WEAK_SPOT_DECK }))
}

/// Wissensgraph: FNV-1a-Kennung wie früher `hash` in graph.js.
#[wasm_bindgen(js_name = graphHash)]
pub fn graph_hash(text: &str) -> String {
    impala_ai::graph::graph_hash(text)
}

fn deck_cards(cards_json: &str) -> Result<Vec<(String, String)>, JsError> {
    serde_json::from_str(cards_json).map_err(|e| JsError::new(&e.to_string()))
}

/// Wissensgraph: Anfrage `{ prompt, system }`, die Stapel einzuordnen; `cards_json`: `[[stapel, vorderseite]]`.
#[wasm_bindgen(js_name = graphTaxonomyRequest)]
pub fn graph_taxonomy_request(cards_json: &str) -> Result<JsValue, JsError> {
    use impala_ai::graph::{TAXONOMY_SYSTEM, taxonomy_prompt};
    let cards = deck_cards(cards_json)?;
    Ok(to_js(&serde_json::json!({ "prompt": taxonomy_prompt(&cards), "system": TAXONOMY_SYSTEM })))
}

/// Wissensgraph: `[{ deck, subject, topic }]` aus der KI-Antwort (leer = nur Ersatzregeln).
#[wasm_bindgen(js_name = graphTaxonomy)]
pub fn graph_taxonomy(raw: &str, cards_json: &str) -> Result<JsValue, JsError> {
    let list = impala_ai::graph::parse_taxonomy(raw, &deck_cards(cards_json)?);
    Ok(to_js(&serde_json::to_value(list).unwrap_or_default()))
}

/// Wissensgraph: Kurzform eines Themas normalisieren (gleich dem Fach = „Grundlagen“).
#[wasm_bindgen(js_name = graphNormalizeTopic)]
pub fn graph_normalize_topic(value: &str, subject: &str) -> String {
    impala_ai::graph::normalize_topic(value, subject)
}

/// Wissensgraph: Einordnung eines Stapels ohne KI `{ deck, subject, topic }`.
#[wasm_bindgen(js_name = graphFallbackTaxonomy)]
pub fn graph_fallback_taxonomy(deck: &str) -> JsValue {
    to_js(&serde_json::to_value(impala_ai::graph::fallback_taxonomy(deck)).unwrap_or_default())
}

/// Wissensgraph: Anfrage `{ prompt, system }` für die Synthese-Frage.
#[wasm_bindgen(js_name = graphSynthesisRequest)]
pub fn graph_synthesis_request(a: &str, b: &str) -> JsValue {
    use impala_ai::graph::{SYNTHESIS_SYSTEM, synthesis_prompt};
    to_js(&serde_json::json!({ "prompt": synthesis_prompt(a, b), "system": SYNTHESIS_SYSTEM }))
}

/// Wissensgraph: `{ frage, antwort }` aus der KI-Antwort, `null` ohne JSON.
#[wasm_bindgen(js_name = graphSynthesis)]
pub fn graph_synthesis(raw: &str) -> JsValue {
    match impala_ai::graph::parse_synthesis(raw) {
        Some((frage, antwort)) => to_js(&serde_json::json!({ "frage": frage, "antwort": antwort })),
        None => JsValue::NULL,
    }
}

/// Feynman-Prüfung: Anfrage `{ prompt, system }` an die KI.
#[wasm_bindgen(js_name = feynmanRequest)]
pub fn feynman_request(front: &str, back: &str, explanation: &str) -> JsValue {
    use impala_ai::feynman::{COACH_SYSTEM, feynman_prompt};
    to_js(&serde_json::json!({ "prompt": feynman_prompt(front, back, explanation), "system": COACH_SYSTEM }))
}

/// Feynman-Prüfung: KI-Antwort als `{ hit, missing, wrong, comment, note, suggestion }`.
#[wasm_bindgen(js_name = feynmanVerdict)]
pub fn feynman_verdict(raw: &str) -> JsValue {
    let v = impala_ai::feynman::parse_feynman(raw);
    to_js(&serde_json::json!({
        "hit": v.hit, "missing": v.missing, "wrong": v.wrong, "comment": v.comment, "note": v.note,
        "suggestion": v.suggestion(),
    }))
}

/// Zustand einer KI-Quelle für ihre Zeile: `{ tone, text, fix? }` (`impala_ai::status`).
#[wasm_bindgen(js_name = aiProviderState)]
pub fn ai_provider_state(provider: JsValue, sync_key: bool) -> JsValue {
    let p = provider_of(&value(&provider)).unwrap_or_default();
    to_js(&serde_json::to_value(impala_ai::status::provider_state(&p, sync_key)).unwrap_or(Value::Null))
}

/// „KI bereit?“: `{ provider, model, online, syncKey }` → `{ tone, title, detail, action? }`;
/// `action` ist `{ label, go: "sync", anchor }` oder `{ label, provider }`.
#[wasm_bindgen(js_name = aiStatusView)]
pub fn ai_status_view(input: JsValue) -> JsValue {
    use impala_ai::status::{StatusAction, ai_status};
    let v = value(&input);
    let provider = provider_of(&v["provider"]);
    let s = ai_status(
        provider.as_ref(),
        v["model"].as_str().unwrap_or(""),
        v["online"].as_bool(),
        v["syncKey"].as_bool() == Some(true),
    );
    let mut out = json!({ "tone": s.tone, "title": s.title, "detail": s.detail });
    if let Some((label, action)) = s.action {
        out["action"] = match action {
            StatusAction::SetupSync => json!({ "label": label, "go": "sync", "anchor": "cf-sync" }),
            StatusAction::EditProvider(id) => json!({ "label": label, "provider": id }),
        };
    }
    to_js(&out)
}

/// Wann die automatische Notizsuche läuft: Suchtext oder `undefined`.
#[wasm_bindgen(js_name = aiRagQuery)]
pub fn ai_rag_query(text: &str) -> Option<String> {
    impala_ai::rag_query(text).map(str::to_owned)
}

/// Eingebaute Werkzeug-Definitionen (`[{ type: "function", function }]`).
#[wasm_bindgen(js_name = aiToolDefs)]
pub fn ai_tool_defs() -> JsValue {
    let defs: Vec<Value> = impala_ai::builtin_tools().iter().map(|d| d.to_json(impala_ai::Family::Other)).collect();
    to_js(&Value::Array(defs))
}

/// Flache Werkzeug-Definitionen (`search`, `read_pages`, `edit_page` …), gleiche Form wie [`ai_tool_defs`].
#[wasm_bindgen(js_name = aiFlatToolDefs)]
pub fn ai_flat_tool_defs() -> JsValue {
    let defs: Vec<Value> = impala_ai::flat_tools().iter().map(|d| d.to_json(impala_ai::Family::Other)).collect();
    to_js(&Value::Array(defs))
}

/// Namen der Quellen-Werkzeuge mit Netzabruf (`wikipedia`, `wikidata`, `search_papers`).
#[wasm_bindgen(js_name = aiSourceToolNames)]
pub fn ai_source_tool_names() -> JsValue {
    to_js(&Value::from(impala_ai::quellen::NAMES.to_vec()))
}

/// Quellen-Werkzeug (`impala_ai::quellen`) ausführen → Ergebnis oder `{ error }`.
/// `http` wie bei [`AiRun`] (`send(req)`).
#[wasm_bindgen(js_name = aiSourceTool)]
pub fn ai_source_tool(name: String, http: JsValue, args: JsValue) -> Promise {
    let args = value(&args);
    future_to_promise(async move {
        let out = impala_ai::quellen::run(&name, &JsHttp(http), &args).await;
        Ok(to_js(&out.unwrap_or_else(|| json!({ "error": format!("Unbekanntes Werkzeug: {name}") }))))
    })
}

/// Dokumentierte Thinking-Stufen für Quelle und Modell (`settings` wie bei [`AiRun::agent`]).
#[wasm_bindgen(js_name = aiThinkingCapabilities)]
pub fn ai_thinking_capabilities(settings: JsValue) -> JsValue {
    let config = ChatConfig::resolve(&settings_of(&value(&settings)));
    let c = ThinkingCapabilities::declared(&config);
    to_js(&json!({
        "levels": c.levels, "includeThoughts": c.include_thoughts, "offEffort": c.off_effort,
        "offLabel": c.off_label, "source": c.source,
    }))
}

/// Aktive Quelle samt Modell und Familie (Anzeige, Profiler): `{ providerId, base, model, family }`.
#[wasm_bindgen(js_name = aiChatConfig)]
pub fn ai_chat_config(settings: JsValue) -> JsValue {
    let c = ChatConfig::resolve(&settings_of(&value(&settings)));
    to_js(&json!({ "providerId": c.provider_id, "base": c.base, "model": c.model, "family": c.family() }))
}

/// Modelle aller Quellen: `[{ id, providerId }]`.
#[wasm_bindgen(js_name = aiListModels)]
pub fn ai_list_models(http: JsValue, providers: JsValue, sync_url: String) -> Promise {
    let providers = providers_of(&value(&providers));
    future_to_promise(async move {
        let http = JsHttp(http);
        let found = impala_ai::list_models(&http, Sources { providers: &providers, sync_url: &sync_url })
            .await
            .map_err(ai_error)?;
        let found: Vec<Value> = found.iter().map(|m| json!({ "id": m.id, "providerId": m.provider_id })).collect();
        Ok(to_js(&Value::Array(found)))
    })
}

/// Verbindungstest einer Quelle: `{ ok, models, status, suggestedBase, error }`.
#[wasm_bindgen(js_name = aiPingProvider)]
pub fn ai_ping_provider(http: JsValue, provider: JsValue, providers: JsValue, sync_url: String) -> Promise {
    let provider: Provider = serde_json::from_value(value(&provider)).unwrap_or_default();
    let providers = Rc::new(providers_of(&value(&providers)));
    future_to_promise(async move {
        let http = JsHttp(http);
        let r =
            impala_ai::ping_provider(&http, &provider, Sources { providers: &providers, sync_url: &sync_url }).await;
        Ok(to_js(&json!({
            "ok": r.ok, "models": r.models, "status": r.status, "suggestedBase": r.suggested_base, "error": r.error,
        })))
    })
}

/// Vektoren über `POST /embeddings` einer Cloud-Quelle (`provider`: `{ id, base, key }`).
#[wasm_bindgen(js_name = aiEmbedRemote)]
pub fn ai_embed_remote(http: JsValue, provider: JsValue, model: String, texts: Vec<String>) -> Promise {
    let provider: Provider = serde_json::from_value(value(&provider)).unwrap_or_default();
    future_to_promise(async move {
        let http = JsHttp(http);
        let vectors = impala_ai::embed_remote(&http, &provider, &model, &texts).await.map_err(ai_error)?;
        let out: js_sys::Array =
            vectors.iter().map(|v| JsValue::from(js_sys::Float32Array::from(v.as_slice()))).collect();
        Ok(out.into())
    })
}

/// Modell-Vorschläge der Einstellungen: `[{ value, label, provider }]`.
#[wasm_bindgen(js_name = aiModelPresets)]
pub fn ai_model_presets() -> JsValue {
    let presets: Vec<Value> = impala_ai::MODEL_PRESETS
        .iter()
        .map(|p| json!({ "value": p.value, "label": p.label, "provider": p.provider }))
        .collect();
    to_js(&Value::Array(presets))
}

/// Fertige Anbieter zum Hinzufügen (`PROVIDER_PRESETS`): `[{ id, name, base }]`.
#[wasm_bindgen(js_name = aiProviderPresets)]
pub fn ai_provider_presets() -> JsValue {
    let list: Vec<Value> = impala_model::settings_view::provider_presets()
        .into_iter()
        .map(|p| json!({ "id": p.id, "name": p.name, "base": p.base }))
        .collect();
    to_js(&Value::Array(list))
}

/// `currentModelLabel`: Name der aktiven Quelle und Modell (`providers` = `settings.aiProviders`).
#[wasm_bindgen(js_name = aiModelLabel)]
pub fn ai_model_label(providers: JsValue, provider_id: &str, model: &str) -> String {
    use impala_model::settings_view::ProviderView;
    let list = from_js(&providers).unwrap_or(Value::Null);
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let providers: Vec<ProviderView> = list
        .as_array()
        .map(|a| {
            a.iter()
                .map(|v| ProviderView { id: text(v, "id"), name: text(v, "name"), base: text(v, "base"), key: String::new() })
                .collect()
        })
        .unwrap_or_default();
    impala_model::settings_view::model_label(&providers, provider_id, model)
}

/// Argumente von `ask_choice` säubern: `{ question, options }` oder `{ error }`.
#[wasm_bindgen(js_name = aiNormalizeAskChoice)]
pub fn ai_normalize_ask_choice(args: JsValue) -> JsValue {
    match impala_ai::tools::normalize_ask_choice(&value(&args)) {
        Ok(c) => to_js(&json!({ "question": c.question, "options": c.options })),
        Err(e) => to_js(&json!({ "error": e })),
    }
}

use std::sync::atomic::{AtomicUsize, Ordering};

use super::assistant::AiAssistant;
use super::*;
use crate::rag::{EmbedFailure, TextEmbedder};
use serde_json::json;

/// Falscher Anbieter: erster Aufruf ruft `create_pages` auf, danach kommt die Antwort.
#[derive(Clone, Default)]
struct Provider {
    bodies: Arc<Mutex<Vec<Value>>>,
    calls: Arc<AtomicUsize>,
}

fn sse(deltas: &[Value]) -> Response {
    let mut body = String::new();
    for d in deltas {
        body.push_str(&format!("data: {}\n\n", json!({ "choices": [{ "delta": d }] })));
    }
    body.push_str("data: [DONE]\n\n");
    Response {
        status: 200,
        headers: vec![("content-type".into(), "text/event-stream".into())],
        body: body.into_bytes(),
    }
}

impl HttpClient for Provider {
    async fn send(&self, req: &Request) -> Result<Response, NetError> {
        assert!(req.url.ends_with("/chat/completions"), "{}", req.url);
        self.bodies.lock().unwrap().push(serde_json::from_slice(&req.body).unwrap());
        Ok(match self.calls.fetch_add(1, Ordering::Relaxed) {
            0 => {
                let args = json!({ "pages": [{ "title": "Zusammenfassung", "content": "Integral = Fläche" }] });
                sse(&[
                    json!({ "reasoning": "Ich lege die Seite an." }),
                    json!({ "tool_calls": [{ "index": 0, "id": "call_1", "function": { "name": "create_pages", "arguments": args.to_string() } }] }),
                ])
            }
            _ => sse(&[json!({ "content": "Seite " }), json!({ "content": "angelegt." })]),
        })
    }
}

#[derive(Default)]
struct Events {
    log: Mutex<Vec<String>>,
}

impl AiListener for Events {
    fn on_draft(&self, text: String) {
        if !text.is_empty() {
            self.log.lock().unwrap().push(format!("draft:{text}"));
        }
    }
    fn on_thinking(&self, _: String) {}
    fn on_tool_started(&self, name: String) {
        self.log.lock().unwrap().push(format!("tool:{name}"));
    }
    fn on_message(&self, m: ChatMessage) {
        self.log.lock().unwrap().push(format!("msg:{}", m.role));
    }
    fn on_finished(&self, o: AiOutcome) {
        self.log.lock().unwrap().push(format!("done:{}", o.text));
    }
    fn on_failed(&self, message: String, _: bool) {
        self.log.lock().unwrap().push(format!("failed:{message}"));
    }
}

fn options() -> AiOptions {
    AiOptions {
        providers_json: Some(
            json!([{ "id": "fake", "name": "Fake", "base": "https://ai.test/v1", "key": "geheim" }]).to_string(),
        ),
        provider_id: Some("fake".into()),
        model: Some("fake-model".into()),
        ..Default::default()
    }
}

struct Words;

impl TextEmbedder for Words {
    fn model_key(&self) -> String {
        "words".into()
    }
    fn provider_id(&self) -> String {
        "test".into()
    }
    fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>, EmbedFailure> {
        Ok(texts
            .iter()
            .map(|t| {
                let t = t.to_lowercase();
                vec![t.matches("integral").count() as f32, t.matches("katze").count() as f32, 0.01]
            })
            .collect())
    }
}

#[test]
fn lauf_mit_werkzeug_legt_seite_an_und_rag_kontext() {
    let core = ImpalaCore::open_in_memory().unwrap();
    core.create_page("Analysis".into(), "Das Integral einer Funktion misst die Fläche.".into(), None, None).unwrap();
    core.create_page("Haustiere".into(), "Die Katze schläft.".into(), None, None).unwrap();
    let search = SemanticSearch::new(core.clone(), Arc::new(Words));
    search.update(0).unwrap();

    let net = Provider::default();
    let ai = AiAssistant::start(&core, net.clone(), options(), None, Some(search));
    let events = Arc::new(Events::default());
    let req = AiRunRequest {
        text: "Was steht in meinen Notizen über das Integral? Lege dazu eine Zusammenfassung an.".into(),
        use_rag: true,
        utc_offset_minutes: 60,
        ..Default::default()
    };
    let out = ai.run(req, Some(events.clone())).unwrap();
    assert_eq!(out.text, "Seite angelegt.");

    // Das Werkzeug lief im Kern: neue Seite mit Inhalt.
    let pages = core.children_of(None, None);
    let neu = pages.iter().find(|p| p.title == "Zusammenfassung").expect("Seite angelegt");
    assert_eq!(core.page(neu.id.clone()).unwrap().content, "Integral = Fläche");

    // Anfrage 1 enthält die Werkzeuge und den RAG-Treffer der richtigen Seite; Schlüssel nur im Header-Weg.
    let bodies = net.bodies.lock().unwrap();
    assert_eq!(bodies.len(), 2);
    let first = bodies[0].to_string();
    assert!(
        first.contains("\"name\":\"create_pages\"") && first.contains("[Analysis]") && !first.contains("[Haustiere]"),
        "{first}"
    );
    assert!(!first.contains("geheim"));
    // Anfrage 2 trägt das Werkzeug-Ergebnis.
    assert!(bodies[1].to_string().contains("changedObjects"));
    drop(bodies);

    // Chat gespeichert: Nutzer, Denktext, Chip, Änderungs-Karte (mit Rückgängig), Antwort.
    let chat = core.chat(out.chat_id.clone()).unwrap();
    let roles: Vec<&str> = chat.messages.iter().map(|m| m.role.as_str()).collect();
    assert_eq!(roles, ["user", "thought", "tool", "assistant", "edit"], "{roles:?}");
    let log = events.log.lock().unwrap().clone();
    assert!(log.contains(&"tool:create_pages".to_string()) && log.iter().any(|l| l == "msg:edit"), "{log:?}");

    // Rückgängig über die Karte.
    let edit = chat.messages.iter().find(|m| m.role == "edit").unwrap().clone();
    core.undo_ai_change(chat.id.clone(), edit.mid.clone().unwrap()).unwrap();
    assert!(core.children_of(None, None).iter().all(|p| p.title != "Zusammenfassung"));
    assert_eq!(core.chat(chat.id).unwrap().messages.iter().find(|m| m.role == "edit").unwrap().undone, Some(true));
}

/// Anbieter, der beim ersten Aufruf `hook` ausführt (Änderung „während des Laufs“) und dann antwortet.
struct During(Mutex<Option<Box<dyn FnOnce() + Send>>>);

impl HttpClient for During {
    async fn send(&self, _: &Request) -> Result<Response, NetError> {
        if let Some(hook) = self.0.lock().unwrap().take() {
            hook();
        }
        Ok(sse(&[json!({ "content": "Gut." })]))
    }
}

#[test]
fn lauf_behaelt_aenderungen_am_chat_waehrend_des_laufs() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let ai = AiAssistant::start(&core, Provider::default(), options(), None, None);
    let first = ai.run(AiRunRequest { text: "Lege eine Zusammenfassung an.".into(), ..Default::default() }, None);
    let chat_id = first.unwrap().chat_id;
    let edit_mid = core.chat(chat_id.clone()).unwrap().messages.iter().find(|m| m.role == "edit").unwrap().mid.clone();

    // Zweiter Lauf im selben Chat; währenddessen nimmt die Nutzerin die erste Änderung zurück.
    let (c, id) = (core.clone(), chat_id.clone());
    let hook: Box<dyn FnOnce() + Send> = Box::new(move || c.undo_ai_change(id, edit_mid.unwrap()).unwrap());
    let ai = AiAssistant::start(&core, During(Mutex::new(Some(hook))), options(), None, None);
    let req = AiRunRequest { chat_id: chat_id.clone(), text: "Danke!".into(), ..Default::default() };
    assert_eq!(ai.run(req, None).unwrap().text, "Gut.");

    let chat = core.chat(chat_id).unwrap();
    let roles: Vec<&str> = chat.messages.iter().map(|m| m.role.as_str()).collect();
    // „Gut.“ ist die Antwort und kein Gedankengang.
    assert_eq!(roles, ["user", "thought", "tool", "assistant", "edit", "user", "assistant"], "{roles:?}");
    assert_eq!(chat.messages.iter().find(|m| m.role == "edit").unwrap().undone, Some(true));
}

#[test]
fn anpassen_ersetzt_das_abbruch_token_nicht_waehrend_eines_laufs() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let ai = AiAssistant::start(&core, Provider::default(), options(), None, None);
    let running = ai.busy.lock().unwrap();
    let token = ai.cancel.lock().unwrap().clone();
    assert_eq!(ai.refine("[]".into(), "kürzer".into(), 0, None), Err(AiFailure::Busy));
    ai.cancel();
    assert!(token.is_cancelled(), "cancel() muss den laufenden Lauf treffen");
    drop(running);
}

/// Anbieter, der den Lauf stoppt, während seine Antwort ankommt.
struct Stopped(Arc<Mutex<Option<Arc<AiAssistant>>>>);

impl HttpClient for Stopped {
    async fn send(&self, _: &Request) -> Result<Response, NetError> {
        self.0.lock().unwrap().take().unwrap().cancel();
        Ok(sse(&[json!({ "content": "Das Integral misst die Fläche." })]))
    }
}

#[test]
fn fehler_abbruch_und_async() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let ai = AiAssistant::start(&core, Provider::default(), options(), None, None);
    assert_eq!(ai.run(AiRunRequest::default(), None), Err(AiFailure::Other { reason: "Leere Nachricht.".into() }));

    // Fehlende Einrichtung: Fehler, aber die Nutzernachricht ist gesichert.
    let bad = AiAssistant::start(
        &core,
        Provider::default(),
        AiOptions { providers_json: Some("[{\"id\":\"x\",\"base\":\"\"}]".into()), ..options() },
        None,
        None,
    );
    let err =
        bad.run(AiRunRequest { text: "Hallo zusammen, wie geht es?".into(), ..Default::default() }, None).unwrap_err();
    assert!(matches!(err, AiFailure::Other { .. }), "{err:?}");
    assert_eq!(core.chats().len(), 1);

    let events = Arc::new(Events::default());
    ai.clone()
        .run_async(AiRunRequest { text: "Hallo zusammen, wie geht es?".into(), ..Default::default() }, events.clone());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !events.log.lock().unwrap().iter().any(|l| l.starts_with("done:") || l.starts_with("failed:"))
        && std::time::Instant::now() < deadline
    {
        thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(events.log.lock().unwrap().iter().any(|l| l.starts_with("done:")), "{:?}", events.log.lock().unwrap());

    // Nur ein Anhang ohne Text: Der Kern ergänzt den Auftrag.
    let file = AiFile { name: "a.txt".into(), content: "Inhalt".into() };
    let req = AiRunRequest { chat_id: "anhang".into(), text_file: Some(file), ..Default::default() };
    ai.run(req, None).unwrap();
    let first = core.chat("anhang".into()).unwrap().messages.remove(0);
    assert_eq!(first.content.as_deref(), Some("Fasse die angehängte Datei zusammen."));

    // Stopp während der Antwort: Die Teilantwort bleibt im Verlauf stehen.
    let token: Arc<Mutex<Option<Arc<AiAssistant>>>> = Arc::default();
    let ai = AiAssistant::start(&core, Stopped(token.clone()), options(), None, None);
    *token.lock().unwrap() = Some(ai.clone());
    let req = AiRunRequest { chat_id: "stopp".into(), text: "Erkläre das bitte.".into(), ..Default::default() };
    assert_eq!(ai.run(req, None), Err(AiFailure::Aborted));
    let last = core.chat("stopp".into()).unwrap().messages.pop().unwrap();
    assert_eq!((last.role.as_str(), last.content.as_deref()), ("assistant", Some("Das Integral misst die Fläche.\n\n*(Abgebrochen.)*")));
}

/// Anbieter, dessen Verbindung hängt: Es kommt nie ein Byte.
struct Hanging;

impl HttpClient for Hanging {
    async fn send(&self, _: &Request) -> Result<Response, NetError> {
        thread::sleep(std::time::Duration::from_secs(20));
        Err(NetError::Timeout)
    }
}

#[test]
fn stopp_beendet_eine_haengende_verbindung() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let ai = AiAssistant::start(&core, Hanging, options(), None, None);
    let stopper = ai.clone();
    let start = std::time::Instant::now();
    let t = thread::spawn(move || {
        thread::sleep(std::time::Duration::from_millis(300));
        stopper.cancel();
    });
    let req = AiRunRequest { text: "Hallo".into(), ..Default::default() };
    assert_eq!(ai.run(req, None), Err(AiFailure::Aborted));
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    t.join().unwrap();
}

#[test]
fn ortszeit() {
    // 2026-10-28 13:05 UTC ist ein Mittwoch.
    let t = local_time(1_793_192_700_000, 60);
    assert_eq!((t.year, t.month, t.day, t.weekday, t.hour, t.minute), (2026, 10, 28, 3, 14, 5));
    let t = local_time(0, 0);
    assert_eq!((t.year, t.month, t.day, t.weekday), (1970, 1, 1, 4));
}

/// Antwortet der Analyse des Wissensgraphen: erst Fächer, dann Unterthemen.
struct GraphAnswers(AtomicUsize);

impl HttpClient for GraphAnswers {
    async fn send(&self, _: &Request) -> Result<Response, NetError> {
        let answer = match self.0.fetch_add(1, Ordering::Relaxed) {
            0 => json!({ "decks": [{ "index": 0, "subject": "Mathematik", "topic": "Analysis" }] }),
            _ => json!({ "skills": [
                { "title": "Grenzwerte", "cards": [0, 1] },
                { "title": "Ableitung", "cards": [2, 3], "prerequisites": [0] },
            ], "gaps": [{ "title": "Integral", "connectTo": [1] }] }),
        };
        let body = json!({ "choices": [{ "message": { "content": answer.to_string() } }] });
        Ok(Response { status: 200, headers: Vec::new(), body: body.to_string().into_bytes() })
    }
}

#[test]
fn wissensgraph_analysieren_und_bearbeiten() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let ai = AiAssistant::start(&core, GraphAnswers(AtomicUsize::new(0)), options(), None, None);
    assert!(ai.analyse_graph(None).is_err(), "ohne Karten");
    for i in 0..4 {
        core.create_card(format!("Frage {i}"), "Antwort".into(), Some("Mathe".into()), None).unwrap();
    }
    let done = ai.analyse_graph(None).unwrap();
    assert_eq!((done.cards, done.skills, done.gaps), (4, 2, 1));
    assert!(!core.graph_is_stale());

    let map = core.topic_map(0).unwrap();
    let id = |title: &str| map.nodes.iter().find(|n| n.title == title).unwrap().id.clone();
    assert!(core.graph_save_skill(id("Ableitung"), "Ableitungsregeln".into(), core.graph_topics()[0].id.clone()).unwrap());
    assert!(!core.graph_link(id("Ableitung"), id("Grenzwerte"), true).unwrap(), "Kreis");
    assert!(core.topic_map(0).unwrap().nodes.iter().any(|n| n.title == "Ableitungsregeln"));

    core.create_card("Neu".into(), String::new(), Some("Mathe".into()), None).unwrap();
    assert!(core.graph_is_stale());
}

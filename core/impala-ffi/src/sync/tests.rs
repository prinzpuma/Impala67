use std::collections::HashSet;
use std::sync::atomic::AtomicUsize;

use impala_net::{Method, NetError, Request, Response};
use serde_json::json;

use super::helpers::*;
use super::*;

/// Nachgebauter Worker (Pfade und Felder wie `server/worker.js`, ohne Dateien und Quota).
#[derive(Default)]
struct Worker {
    packets: Vec<Value>,
}

#[derive(Clone, Default)]
struct Net(Arc<Mutex<Worker>>);

fn reply(status: u16, body: Value) -> Response {
    Response { status, headers: vec![], body: body.to_string().into_bytes() }
}

fn query(url: &str, key: &str) -> Option<String> {
    url.split_once('?')?.1.split('&').find_map(|kv| kv.strip_prefix(&format!("{key}=")).map(str::to_owned))
}

impl HttpClient for Net {
    async fn send(&self, req: &Request) -> Result<Response, NetError> {
        let mut w = self.0.lock().unwrap();
        let path = req.url.split_once("://").unwrap().1;
        let route = path[path.find('/').unwrap()..].split('?').next().unwrap().to_owned();
        Ok(match (req.method, route.as_str()) {
            (Method::Get, "/api/sync") => {
                let since: usize = query(&req.url, "since").unwrap().parse().unwrap();
                let limit: usize = query(&req.url, "limit").unwrap().parse().unwrap();
                let page: Vec<Value> = w.packets.iter().skip(since).take(limit).cloned().collect();
                let more = page.len() == limit;
                reply(200, json!({"events": page, "maxSeq": w.packets.len(), "hasMore": more, "generation": 1}))
            }
            (Method::Post, "/api/events") => {
                let body: Value = serde_json::from_slice(&req.body).unwrap();
                let from = w.packets.len();
                let known: HashSet<String> = w.packets.iter().map(|p| p["id"].to_string()).collect();
                for p in body["events"].as_array().unwrap() {
                    if !known.contains(&p["id"].to_string()) {
                        let mut p = p.clone();
                        p["seq"] = json!(w.packets.len() + 1);
                        w.packets.push(p);
                    }
                }
                let (to, saved) = (w.packets.len(), w.packets.len() - from);
                reply(
                    200,
                    json!({"ok": true, "savedCount": saved, "ack": {"fromSeq": from, "toSeq": to, "savedCount": saved},
                    "generation": 1}),
                )
            }
            (Method::Get, "/api/blobs") => reply(200, json!({"keys": [], "cursor": ""})),
            _ => reply(404, json!({"error": "Endpunkt nicht gefunden."})),
        })
    }
}

#[derive(Default)]
struct Counter {
    needed: AtomicUsize,
}

impl SyncListener for Counter {
    fn on_progress(&self, _: String, _: u64, _: u64) {}
    fn on_sync_needed(&self) {
        self.needed.fetch_add(1, Ordering::Relaxed);
    }
}

fn device(net: &Net) -> (Arc<ImpalaCore>, Arc<CloudSync>, Arc<Counter>) {
    static CREDS: std::sync::OnceLock<SyncCredentials> = std::sync::OnceLock::new();
    let creds = CREDS
        .get_or_init(|| SyncKey::parse("impala-0123-4567-89ab-cdef-0011-2233-4455-6677").unwrap().derive())
        .clone();
    let core = ImpalaCore::open_in_memory().unwrap();
    let counter = Arc::new(Counter::default());
    let sync = CloudSync::start(&core, net.clone(), creds, "https://worker.test/", Some(counter.clone()));
    (core, sync, counter)
}

fn titles(core: &ImpalaCore) -> Vec<String> {
    let mut t: Vec<String> = core.children_of(None, None).into_iter().map(|p| p.title).collect();
    t.sort();
    t
}

#[test]
fn zwei_geraete_gleichen_sich_ab() {
    let net = Net::default();
    let (a, sa, ca) = device(&net);
    let (b, sb, _) = device(&net);
    let pa = a.create_page("Von A".into(), "Inhalt A".into(), None, None).unwrap();
    b.create_page("Von B".into(), "Inhalt B".into(), None, None).unwrap();

    let ra = sa.sync(false).unwrap();
    assert!(ra.sent > 0 && ra.confirmed);
    let rb = sb.sync(false).unwrap();
    assert!(rb.received > 0 && rb.sent > 0);
    sa.sync(false).unwrap();
    assert_eq!(titles(&a), ["Von A", "Von B"]);
    assert_eq!(titles(&b), titles(&a));
    assert_eq!(b.page(pa.clone()).unwrap().content, "Inhalt A");
    // Lokale Änderungen melden „Sync nötig“ (der Thread arbeitet asynchron).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while ca.needed.load(Ordering::Relaxed) == 0 && std::time::Instant::now() < deadline {
        thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(ca.needed.load(Ordering::Relaxed) > 0);
    assert!(sb.status().last_synced_seq > 0);

    // Gleichzeitige Änderung derselben Seite: Inhalte werden zusammengeführt oder als Konflikt gemeldet,
    // beide Geräte landen beim selben Stand.
    a.update_page(pa.clone(), Some("Titel A".into()), Some("Zeile 1\nA".into())).unwrap();
    // Gleiche Millisekunde auf zwei Geräten entschiede der Replay per lokaler `seq` (je Gerät anders).
    thread::sleep(std::time::Duration::from_millis(5));
    b.update_page(pa.clone(), Some("Titel B".into()), Some("Zeile 1\nB".into())).unwrap();
    sa.sync(false).unwrap();
    let rb = sb.sync(false).unwrap();
    sa.sync(false).unwrap();
    sb.sync(false).unwrap();
    assert_eq!(titles(&a), titles(&b));
    assert_eq!(a.page(pa.clone()).unwrap().content, b.page(pa.clone()).unwrap().content);
    assert!(rb.conflicts > 0 || titles(&a).len() > 2, "Konflikt nicht erkannt: {:?}", titles(&a));
}

#[test]
fn ungueltiger_schluessel() {
    let core = ImpalaCore::open_in_memory().unwrap();
    assert!(matches!(CloudSync::new(core, "falsch".into(), None, None), Err(SyncFailure::InvalidKey { .. })));
    assert!(generate_sync_key().unwrap().starts_with("impala-"));
}

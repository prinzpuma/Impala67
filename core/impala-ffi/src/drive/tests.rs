use super::worker::*;
use super::*;
use super::{schedule::*, status_ui::*};
use impala_crypto::gunzip;
use impala_drive::format::{BLOB_PREFIX, DELTA_PREFIX};
use impala_net::Method;
use serde_json::json;
use std::collections::HashMap;

// --- Nachgebaute Drive-API (wie impala-drive/tests/roundtrip.rs) ---

#[derive(Clone)]
struct File {
    id: String,
    name: String,
    modified: String,
    props: Value,
    bytes: Vec<u8>,
}

impl File {
    fn view(&self) -> Value {
        json!({"id": self.id, "name": self.name, "modifiedTime": self.modified,
            "size": self.bytes.len().to_string(), "appProperties": self.props})
    }
}

#[derive(Default)]
struct Drive {
    files: Vec<File>,
    changes: Vec<(String, Option<File>)>,
    next: u32,
    tokens: Vec<String>,
    page_size: usize,
    /// `Date`-Header der Antworten (fehlt: keine Uhr-Korrektur).
    date: Option<String>,
}

impl Drive {
    fn new() -> Self {
        Drive { tokens: vec!["tok".into()], page_size: 2, ..Default::default() }
    }

    fn put(&mut self, id: Option<&str>, meta: &Value, bytes: Vec<u8>) -> Value {
        self.next += 1;
        let modified = format!("2026-10-27T10:{:02}:{:02}.000Z", self.next / 60, self.next % 60);
        let file = match id.and_then(|id| self.files.iter_mut().find(|f| f.id == id)) {
            Some(f) => {
                f.name = meta["name"].as_str().unwrap().into();
                f.props = meta["appProperties"].clone();
                f.bytes = bytes;
                f.modified = modified;
                f.clone()
            }
            None => {
                let f = File {
                    id: format!("f{}", self.next),
                    name: meta["name"].as_str().unwrap().into(),
                    modified,
                    props: meta["appProperties"].clone(),
                    bytes,
                };
                self.files.push(f.clone());
                f
            }
        };
        self.changes.push((file.id.clone(), Some(file.clone())));
        json!({"id": file.id, "name": file.name, "modifiedTime": file.modified, "appProperties": file.props})
    }

    fn handle(&mut self, req: &Request) -> (u16, Vec<u8>) {
        let ok = |v: Value| (200, v.to_string().into_bytes());
        let auth = req.headers.iter().find(|(k, _)| k == "Authorization").map(|(_, v)| v.trim_start_matches("Bearer "));
        if !auth.is_some_and(|t| self.tokens.iter().any(|x| x == t)) {
            return (401, b"{}".to_vec());
        }
        let (path, query) = req.url.split_once('?').unwrap_or((&req.url, ""));
        let path = path.trim_start_matches("https://www.googleapis.com");
        let q: HashMap<&str, &str> = query.split('&').filter_map(|p| p.split_once('=')).collect();
        let page = |q: &HashMap<&str, &str>| q.get("pageToken").and_then(|t| t.parse::<usize>().ok()).unwrap_or(0);
        match (req.method, path) {
            (Method::Get, "/drive/v3/changes/startPageToken") => {
                ok(json!({"startPageToken": self.changes.len().to_string()}))
            }
            (Method::Get, "/drive/v3/changes") => {
                let at = page(&q);
                let end = (at + self.page_size).min(self.changes.len());
                let list: Vec<Value> = self.changes[at..end]
                    .iter()
                    .map(|(id, f)| match f {
                        Some(f) => json!({"fileId": id, "removed": false, "file": f.view()}),
                        None => json!({"fileId": id, "removed": true}),
                    })
                    .collect();
                if end < self.changes.len() {
                    ok(json!({"changes": list, "nextPageToken": end.to_string()}))
                } else {
                    ok(json!({"changes": list, "newStartPageToken": end.to_string()}))
                }
            }
            (Method::Get, "/drive/v3/about") => ok(json!({
                "storageQuota": {"usage": "100", "limit": "1000"},
                "user": {"emailAddress": "nutzer@example.org"},
            })),
            (Method::Get, "/drive/v3/files") => {
                let at = page(&q);
                let end = (at + self.page_size).min(self.files.len());
                let list: Vec<Value> = self.files[at..end].iter().map(File::view).collect();
                if end < self.files.len() {
                    ok(json!({"files": list, "nextPageToken": end.to_string()}))
                } else {
                    ok(json!({"files": list}))
                }
            }
            (Method::Get, p) if p.starts_with("/drive/v3/files/") => {
                let id = &p["/drive/v3/files/".len()..];
                match self.files.iter().find(|f| f.id == id) {
                    Some(f) => (200, f.bytes.clone()),
                    None => (404, b"{}".to_vec()),
                }
            }
            (Method::Delete, p) => {
                let id = p["/drive/v3/files/".len()..].to_owned();
                self.files.retain(|f| f.id != id);
                self.changes.push((id, None));
                (204, vec![])
            }
            (Method::Post | Method::Patch, p) if p.starts_with("/upload/drive/v3/files") => {
                let id = p.strip_prefix("/upload/drive/v3/files/").map(str::to_owned);
                let ct = &req.headers.iter().find(|(k, _)| k == "Content-Type").unwrap().1;
                let boundary = ct.split("boundary=").nth(1).unwrap();
                let sep = format!("\r\n--{boundary}\r\nContent-Type: application/octet-stream\r\n\r\n");
                let head = format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n").len();
                let mid = find(&req.body, sep.as_bytes()).unwrap();
                let meta: Value = serde_json::from_slice(&req.body[head..mid]).unwrap();
                let tail = format!("\r\n--{boundary}--").len();
                let bytes = req.body[mid + sep.len()..req.body.len() - tail].to_vec();
                ok(self.put(id.as_deref(), &meta, bytes))
            }
            _ => (400, b"{}".to_vec()),
        }
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

#[derive(Clone)]
struct Net(Arc<Mutex<Drive>>);

impl HttpClient for Net {
    async fn send(&self, req: &Request) -> Result<Response, NetError> {
        let mut d = self.0.lock().unwrap();
        let (status, body) = d.handle(req);
        let headers = d.date.iter().map(|v| ("Date".to_owned(), v.clone())).collect();
        Ok(Response { status, headers, body })
    }
}

// --- Anmeldung der App ---

struct Tok {
    token: &'static str,
    renewed: Option<&'static str>,
    calls: Mutex<Vec<&'static str>>,
}

impl Tok {
    fn ok() -> Arc<Tok> {
        Arc::new(Tok { token: "tok", renewed: None, calls: Mutex::default() })
    }
}

impl DriveTokens for Tok {
    fn access_token(&self) -> Option<String> {
        (!self.token.is_empty()).then(|| self.token.to_owned())
    }
    fn renew_token(&self, _rejected: String) -> Option<String> {
        self.calls.lock().unwrap().push("renew");
        self.renewed.map(str::to_owned)
    }
    fn token_expired(&self) {
        self.calls.lock().unwrap().push("expired");
    }
}

fn device_with(net: &Net, tokens: Arc<Tok>) -> (Arc<ImpalaCore>, Arc<DriveSync>) {
    let core = ImpalaCore::open_in_memory().unwrap();
    let sync = DriveSync::start(&core, net.clone(), tokens);
    (core, sync)
}

fn device(net: &Net) -> (Arc<ImpalaCore>, Arc<DriveSync>) {
    device_with(net, Tok::ok())
}

/// Gerät mit Drive als zweitem Sync-Weg (`driveMode: sync`; ein `settingsSet`-Event mehr im Log).
fn sync_device(net: &Net) -> (Arc<ImpalaCore>, Arc<DriveSync>) {
    let (core, drive) = device(net);
    core.update_settings(r#"{"driveMode":"sync"}"#.into()).unwrap();
    (core, drive)
}

fn net() -> Net {
    Net(Arc::new(Mutex::new(Drive::new())))
}

fn titles(core: &ImpalaCore) -> Vec<String> {
    let mut t: Vec<String> = core.children_of(None, None).into_iter().map(|p| p.title).collect();
    t.sort();
    t
}

// --- Tests ---

#[test]
fn zwei_geraete_ueber_dasselbe_drive() {
    let net = net();
    let (a, da) = sync_device(&net);
    let (b, db) = sync_device(&net);
    let pa = a.create_page("Von A".into(), "Inhalt A".into(), None, None).unwrap();
    b.create_page("Von B".into(), "Inhalt B".into(), None, None).unwrap();

    // Je Gerät die Seite und die Modus-Einstellung.
    let ra = da.sync(None).unwrap();
    assert_eq!((ra.uploaded, ra.imported, ra.label.as_str()), (2, 0, "Synchronisiert"));
    let rb = db.sync(None).unwrap();
    assert_eq!((rb.imported, rb.uploaded), (2, 2));
    da.sync(None).unwrap();
    assert_eq!(titles(&a), ["Von A", "Von B"]);
    assert_eq!(titles(&b), titles(&a));
    assert_eq!(b.page(pa.clone()).unwrap().content, "Inhalt A");

    // Nichts Neues: „Aktuell“. Das eigene Delta kommt nicht zurück.
    let again = da.sync(None).unwrap();
    assert_eq!((again.imported, again.uploaded, again.label.as_str()), (0, 0, "Aktuell"));

    // Importierte Events sind als Drive-Fremdevents markiert und gehen nicht wieder hinaus.
    let remote = b.export_json(false).unwrap();
    assert!(remote.contains("Inhalt A"));
    let status = da.status();
    assert!(status.last_ok.is_some() && status.uploaded_seq > 0 && !status.running);
    // Zustand liegt in den Meta-Einträgen mit Präfix, nicht unter den PWA-Schlüsseln.
    let inner = a.lock();
    assert!(inner.storage.meta("drive:impala67_drive_last_ok").unwrap().is_some());
    assert!(inner.storage.meta("impala67_drive_last_ok").unwrap().is_none());
}

#[test]
fn konflikt_beim_gleichzeitigen_aendern() {
    let net = net();
    let (a, da) = sync_device(&net);
    let (b, db) = sync_device(&net);
    let p = a.create_page("Seite".into(), "Basis".into(), None, None).unwrap();
    da.sync(None).unwrap();
    db.sync(None).unwrap();

    a.update_page(p.clone(), Some("Titel A".into()), Some("Zeile 1\nA".into())).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    b.update_page(p.clone(), Some("Titel B".into()), Some("Zeile 1\nB".into())).unwrap();
    da.sync(None).unwrap();
    let rb = db.sync(None).unwrap();
    da.sync(None).unwrap();
    db.sync(None).unwrap();

    assert!(rb.conflicts + rb.merged > 0, "Konflikt nicht erkannt: {rb:?}");
    assert_eq!(titles(&a), titles(&b));
    assert_eq!(a.page(p.clone()).unwrap().content, b.page(p).unwrap().content);
}

#[test]
fn backup_modus_holt_nur_beim_ersten_mal_und_beim_wiederherstellen() {
    let net = net();
    let (a, da) = device(&net);
    let (b, db) = device(&net);
    a.create_page("Erste".into(), "1".into(), None, None).unwrap();
    // Erster Durchgang von A: Wiederherstellung (leer) und Hochladen.
    assert!(da.sync(None).unwrap().pulled);
    // B ist neu: der erste Durchgang stellt wieder her.
    let first = db.sync(None).unwrap();
    assert!(first.pulled && first.imported == 1, "{first:?}");
    assert_eq!(db.mode().mode, "backup");

    a.create_page("Zweite".into(), "2".into(), None, None).unwrap();
    let backed = da.sync(None).unwrap();
    assert_eq!((backed.pulled, backed.uploaded, backed.label.as_str()), (false, 1, "Gesichert"));
    let later = db.sync(None).unwrap();
    assert!(!later.pulled && later.imported == 0, "{later:?}");
    assert_eq!(titles(&b), ["Erste"]);

    let restored = db.restore(None).unwrap();
    assert_eq!(restored.imported, 1);
    assert_eq!(titles(&b), ["Erste", "Zweite"]);

    // Mit Cloudflare-Schlüssel bleibt es beim Backup, auch wenn „sync“ eingestellt ist.
    b.update_settings(r#"{"driveMode":"sync","cfSyncKey":"impala-test"}"#.into()).unwrap();
    let info = db.mode();
    assert_eq!((info.mode.as_str(), info.selectable), ("backup", false));
}

#[test]
fn neues_geraet_holt_erst_den_cloudflare_schluessel() {
    let net = net();
    let (a, da) = device(&net);
    let (b, db) = device(&net);
    a.update_settings(r#"{"cfUrl":"https://cf.test","cfSyncKey":"impala-k"}"#.into()).unwrap();
    a.create_page("Erste".into(), "1".into(), None, None).unwrap();
    da.sync(None).unwrap();
    // B kennt keinen Schlüssel: Der erste Durchgang übernimmt nur den Zugang, importiert nichts.
    let first = db.sync(None).unwrap();
    assert!(!first.pulled && first.imported == 0 && first.uploaded == 0, "{first:?}");
    assert!(titles(&b).is_empty());
    let s = b.settings_json();
    assert!(s.contains("impala-k") && s.contains("https://cf.test"), "{s}");
    // Danach sichert B nur noch (Bestand kommt über Cloudflare).
    let later = db.sync(None).unwrap();
    assert!(!later.pulled && later.imported == 0, "{later:?}");
}

#[test]
fn bild_datei_wandert_mit() {
    let net = net();
    let (a, da) = device(&net);
    let (b, db) = device(&net);
    let bytes = vec![137, 80, 78, 71, 1, 2, 3, 4];
    let id = a.add_file(bytes.clone(), "image/png".into(), "bild.png".into()).unwrap();
    a.create_page("Mit Bild".into(), format!("![]({id})"), None, None).unwrap();
    let ra = da.sync(None).unwrap();
    assert_eq!((ra.uploaded, ra.files_uploaded), (1, 1));
    {
        let d = net.0.lock().unwrap();
        assert!(d.files.iter().any(|f| f.name.starts_with(BLOB_PREFIX)));
        assert!(d.files.iter().any(|f| f.name.starts_with(DELTA_PREFIX)));
    }
    let rb = db.sync(None).unwrap();
    assert_eq!((rb.imported, rb.files_downloaded), (1, 1));
    let file = b.file(id).unwrap().expect("Datei fehlt");
    assert_eq!((file.bytes, file.mime.as_str(), file.name.as_str()), (bytes, "image/png", "bild.png"));
}

#[test]
fn kurz_upload_speicher_und_konto() {
    let net = net();
    let (a, da) = device(&net);
    let (b, db) = device(&net);
    assert_eq!(da.flush_upload().unwrap(), 0);
    a.create_page("Schnell".into(), "x".into(), None, None).unwrap();
    assert_eq!(da.flush_upload().unwrap(), 1);
    {
        let d = net.0.lock().unwrap();
        let delta = d.files.iter().find(|f| f.name.starts_with(DELTA_PREFIX)).unwrap();
        let content: Value = serde_json::from_slice(&gunzip(&delta.bytes).unwrap()).unwrap();
        assert_eq!(content["events"].as_array().unwrap().len(), 1);
    }
    assert_eq!(da.flush_upload().unwrap(), 0, "nichts Neues");
    db.sync(None).unwrap();
    assert_eq!(titles(&b), ["Schnell"]);

    let info = da.storage_info().unwrap().unwrap();
    assert!(info.app_bytes > 0.0);
    assert_eq!((info.used_bytes, info.limit_bytes), (100.0, 1000.0));
    assert_eq!(da.account_email().unwrap().as_deref(), Some("nutzer@example.org"));
}

#[test]
fn token_erneuern_oder_pausieren() {
    let net = net();
    // Abgelehntes Token, Erneuerung liefert ein gültiges.
    let renewing = Arc::new(Tok { token: "alt", renewed: Some("tok"), calls: Mutex::default() });
    let (a, da) = device_with(&net, renewing.clone());
    a.create_page("X".into(), String::new(), None, None).unwrap();
    assert_eq!(da.sync(None).unwrap().uploaded, 1);
    assert_eq!(*renewing.calls.lock().unwrap(), ["renew"]);

    // Nicht erneuerbar: Sitzung abgelaufen, Token wird verworfen.
    let dead = Arc::new(Tok { token: "alt", renewed: None, calls: Mutex::default() });
    let (_, dd) = device_with(&net, dead.clone());
    assert!(matches!(dd.sync(None), Err(DriveFailure::SessionExpired)));
    assert_eq!(*dead.calls.lock().unwrap(), ["renew", "expired"]);

    // Gar kein Token: Sitzung abgelaufen, Kurz-Upload und Speicherinfo bleiben still.
    let none = Arc::new(Tok { token: "", renewed: None, calls: Mutex::default() });
    let (n, dn) = device_with(&net, none);
    assert!(matches!(dn.sync(None), Err(DriveFailure::SessionExpired)));
    n.create_page("Y".into(), String::new(), None, None).unwrap();
    assert_eq!(dn.flush_upload().unwrap(), 0);
    assert_eq!(dn.storage_info().unwrap(), None);
}

struct StopAtStart(Mutex<Option<Arc<DriveSync>>>, Mutex<Vec<String>>);

impl DriveProgress for StopAtStart {
    fn on_progress(&self, label: String, _fraction: Option<f64>) {
        self.1.lock().unwrap().push(label);
        if let Some(d) = &*self.0.lock().unwrap() {
            d.stop();
        }
    }
}

#[test]
fn abbrechen_und_fortschritt() {
    let net = net();
    let (a, da) = device(&net);
    a.create_page("X".into(), String::new(), None, None).unwrap();
    let listener = Arc::new(StopAtStart(Mutex::new(Some(da.clone())), Mutex::default()));
    assert!(matches!(da.sync(Some(listener.clone())), Err(DriveFailure::Stopped)));
    assert_eq!(listener.1.lock().unwrap()[0], "Synchronisiere…");
    assert!(net.0.lock().unwrap().files.is_empty(), "nach dem Abbruch nichts hochgeladen");
    assert!(!da.status().running);
    // Der nächste Durchgang läuft normal weiter und meldet die Etappen.
    *listener.0.lock().unwrap() = None;
    listener.1.lock().unwrap().clear();
    assert_eq!(da.sync(Some(listener.clone())).unwrap().uploaded, 1);
    assert!(listener.1.lock().unwrap().iter().any(|l| l.contains("Änderungen hochladen")));
}

#[test]
fn uhr_korrektur_geht_an_den_kern() {
    let net = net();
    // Drive-Uhr 4 Jahre voraus: Warnung, und neue Events werden danach so datiert.
    net.0.lock().unwrap().date = Some("Tue, 01 Jan 2030 12:00:00 GMT".into());
    let (a, da) = device(&net);
    a.create_page("Davor".into(), String::new(), None, None).unwrap();
    let r = da.sync(None).unwrap();
    assert!(r.clock_warning_minutes.is_some_and(|m| m > 1_000_000), "{:?}", r.clock_warning_minutes);
    let id = a.create_page("Danach".into(), String::new(), None, None).unwrap();
    assert!(a.page(id).unwrap().summary.updated.starts_with("2030-"));
}

#[test]
fn zustand_zuruecksetzen_und_sicherheitsanzeige() {
    let net = net();
    let (a, da) = device(&net);
    let view = |cf: Option<u64>| drive_backup_view(a.clone(), cf, false, 0.0);
    assert_eq!(view(None).level, DriveBackupLevel::Safe);
    a.create_page("X".into(), String::new(), None, None).unwrap();
    let since = view(None);
    assert!(since.unsafe_since.is_some() && since.level != DriveBackupLevel::Safe);
    // Weit nach dem Ereignis: kein Sync eingerichtet = nur lokal; mit Cloudflare = hängt hinterher.
    let late = |cf| drive_backup_view(a.clone(), cf, false, 4_000_000_000_000.0);
    assert_eq!((late(None).level, late(None).needs_hint), (DriveBackupLevel::Local, true));
    assert_eq!(late(Some(0)).level, DriveBackupLevel::Stale);
    assert_eq!(drive_backup_view(a.clone(), None, true, 4_000_000_000_000.0).level, DriveBackupLevel::Stale);

    da.sync(None).unwrap();
    assert_eq!(late(None).level, DriveBackupLevel::Safe);
    assert!(da.status().uploaded_seq > 0);
    da.reset_state().unwrap();
    let s = da.status();
    assert_eq!((s.uploaded_seq, s.last_ok), (0, None));
    assert_eq!(late(None).level, DriveBackupLevel::Local);
    // Danach übernimmt der nächste Durchgang alles neu (idempotent, nichts doppelt).
    da.sync(None).unwrap();
    assert_eq!(titles(&a), ["X"]);
}

#[test]
fn regeln_fuer_timer_und_anzeige() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let set = |patch: &str| core.update_settings(patch.into()).unwrap();
    assert_eq!(core.drive_sync_interval_ms(), 30 * 60_000);
    set(r#"{"driveAutoSyncMinutes":5}"#);
    assert_eq!(core.drive_sync_interval_ms(), 5 * 60_000);
    set(r#"{"driveAutoSyncMinutes":"60"}"#);
    assert_eq!(core.drive_sync_interval_ms(), 60 * 60_000);
    set(r#"{"driveAutoSyncMinutes":7}"#);
    assert_eq!(core.drive_sync_interval_ms(), 30 * 60_000);
    assert_eq!(drive_sync_interval_options().len(), 6);
    assert!(!core.drive_sync_after_change());
    set(r#"{"driveSyncAfterChange":"true"}"#);
    assert!(!core.drive_sync_after_change());
    set(r#"{"driveSyncAfterChange":true}"#);
    assert!(core.drive_sync_after_change());

    let t = DriveChangeTimer::new();
    assert_eq!(t.on_change(0.0, true, "uiTabsSet".into()), DriveChangeStep::Ignore);
    assert_eq!(t.on_change(0.0, true, "pageUpdate".into()), DriveChangeStep::Schedule { delay_ms: 3000 });
    assert_eq!(t.on_timer(3000.0, true), DriveTimerStep::Wait { delay_ms: 8000 });
    assert_eq!(t.on_timer(61_000.0, true), DriveTimerStep::Sync { force: true });
    assert_eq!(t.on_change(0.0, false, "x".into()), DriveChangeStep::Cancel);

    // Meldungen des Kerns: nur Eigenes mit Inhalt stellt den Timer; ohne Pause höchstens eine Minute.
    use crate::changes::Changes;
    let ui = Changes { ui: true, ..Changes::default() };
    let remote = Changes { remote: true, pages_all: true, ..Changes::default() };
    let own = Changes { ui: true, pages: vec!["p".into()], ..Changes::default() };
    assert_eq!(t.on_changes(0.0, true, ui), DriveChangeStep::Ignore);
    assert_eq!(t.on_changes(0.0, true, remote), DriveChangeStep::Ignore);
    assert_eq!(t.on_changes(0.0, true, own.clone()), DriveChangeStep::Schedule { delay_ms: 3000 });
    assert_eq!(t.on_changes(59_000.0, true, own.clone()), DriveChangeStep::Schedule { delay_ms: 1000 });
    assert_eq!(t.on_changes(70_000.0, true, own.clone()), DriveChangeStep::Schedule { delay_ms: 0 });
    assert_eq!(t.on_changes(70_000.0, false, own), DriveChangeStep::Cancel);

    use DriveAutoReason::{Background, Change};
    assert_eq!(drive_auto_sync_gate(Change, false, true, true, true, false), DriveGate::Defer);
    assert_eq!(drive_auto_sync_gate(Background, false, true, true, true, false), DriveGate::Run);
    assert_eq!(drive_auto_sync_gate(Change, true, true, false, false, false), DriveGate::Offline);
    assert_eq!(drive_auto_sync_gate(Change, false, true, true, false, true), DriveGate::Skip);

    assert_eq!(drive_auth_state(false, true), DriveAuth::RenewalRequired);
    let v =
        drive_status_view(DriveAuth::Connected, DriveUiState::Idle, String::new(), String::new(), true, "a@b.c".into());
    assert_eq!((v.label.as_str(), v.detail.as_str()), ("Verbunden", "Verbunden als a@b.c"));
    let v = drive_status_view(
        DriveAuth::RenewalRequired,
        DriveUiState::Ok,
        "Aktuell".into(),
        String::new(),
        true,
        String::new(),
    );
    assert_eq!(v.label, "Pausiert");
    assert_eq!(drive_synced_ui("Aktuell".into()).state, DriveUiState::Ok);
    assert_eq!(drive_failed_ui("x".into(), true, true), None);
    assert_eq!(drive_failed_ui("kaputt".into(), false, false).unwrap().state, DriveUiState::Waiting);
    assert_eq!(drive_failed_ui("kaputt".into(), false, true).unwrap().state, DriveUiState::Error);
    assert_eq!(drive_action_state(true, false, true).label, "Jetzt sichern");
    assert_eq!(drive_action_state(false, false, false).action, DriveButton::Setup);
    assert_eq!(drive_token_expiry_ms(0.0, None), 3_540_000.0);

    let now = impala_drive::status::parse_iso_ms("2026-12-26T12:00:00Z").unwrap();
    let v = backup_overview_view(
        DriveBackupLevel::Safe,
        None,
        true,
        true,
        Some("2026-12-25T12:00:00Z".into()),
        Some("25.12.26".into()),
        None,
        None,
        now,
    );
    assert_eq!(
        (v.tone, v.text.as_str(), v.action, v.label),
        (DriveTone::Ok, "Gesichert 25.12.26 (Google Drive) · Live-Sync aktiv", BackupOverviewAction::Manage, None)
    );
    let stale = backup_overview_view(
        DriveBackupLevel::Stale,
        Some("20.12.26".into()),
        false,
        false,
        None,
        None,
        None,
        None,
        now,
    );
    assert_eq!(
        (stale.tone, stale.text.as_str(), stale.action, stale.label.as_deref()),
        (DriveTone::Warn, "Ungesichert seit 20.12.26", BackupOverviewAction::Now, Some("Jetzt sichern"))
    );
}

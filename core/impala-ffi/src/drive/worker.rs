//! Drive-Thread: Befehle, Sicherungslauf und das exportierte DriveSync-Objekt.

use impala_app::{DriveAdapter, DriveClock};

use super::*;
use crate::changes::CoreHandle;

// ---------------------------------------------------------------------------
// Drive-Thread

type Reply<T> = Sender<Result<T, DriveError>>;

enum Cmd {
    /// `true`: Wiederherstellen ([`DriveSync::restore`]).
    Sync(bool, Option<Arc<dyn DriveProgress>>, Reply<impala_drive::SyncReport>),
    Flush(Reply<usize>),
    Storage(Reply<Option<StorageInfo>>),
    Email(Reply<Option<String>>),
}

/// Was der Thread veröffentlicht.
struct Published {
    running: AtomicBool,
    progress: Mutex<String>,
    loaded: Arc<AtomicU64>,
}

type Backup<H> = DriveBackup<Stoppable<H>, Tokens, DriveAdapter<CoreHandle>, DriveClock<CoreHandle>>;

/// Optionen aus den Einstellungen: Geheimnisse und Modus ([`impala_drive::policy::drive_mode`]).
fn options(inner: &Inner) -> DriveOptions {
    let (mode, has_cloudflare) = mode_of(inner.model.state());
    DriveOptions { allow_secrets: inner.allow_secrets(), mode, has_cloudflare }
}

/// Geltender Modus und ob ein Cloudflare-Schlüssel eingetragen ist.
fn mode_of(state: &State) -> (DriveMode, bool) {
    let settings = &state.settings;
    let key = settings.get("cfSyncKey");
    let mode = impala_drive::policy::drive_mode(key.as_ref(), settings.get("driveMode").as_ref());
    let has_cloudflare = key.as_ref().and_then(Value::as_str).is_some_and(|k| !k.trim().is_empty());
    (mode, has_cloudflare)
}

/// Zugang aus dem Backup übernehmen (erster Durchgang ohne Schlüssel): Der Bestand kommt dann
/// über Cloudflare statt als zweiter Voll-Import aus Drive. Scheitert das Speichern, scheitert wie in
/// der PWA der Durchgang (sonst käme beim nächsten Mal unbemerkt der Voll-Import).
fn adopt_cloudflare(shared: &Shared, login: &impala_drive::CloudflareLogin) -> Result<(), DriveError> {
    let login =
        impala_model::command::SettingsCommand::CloudflareLogin { key: login.key.clone(), url: login.url.clone() };
    crate::guard(shared)
        .run_command(login)
        .map_err(|e| DriveError::Store(format!("Cloudflare-Zugang nicht übernommen: {e}")))
}

fn run<H: HttpClient>(
    mut backup: Backup<H>,
    rx: Receiver<Cmd>,
    shared: Shared,
    stop: Arc<AtomicBool>,
    out: Arc<Published>,
) {
    let set_progress = |label: &str| *out.progress.lock().unwrap_or_else(|e| e.into_inner()) = label.to_owned();
    for cmd in rx {
        // Ein Durchgang zur Zeit; `stop()` gilt nur für den laufenden.
        stop.store(false, Ordering::Relaxed);
        out.loaded.store(0, Ordering::Relaxed);
        backup.set_options(options(&crate::guard(&shared)));
        match cmd {
            Cmd::Sync(restore, listener, reply) => {
                let mut on_phase = |p: Phase| {
                    let label = p.label();
                    set_progress(&label);
                    if let Some(l) = &listener {
                        l.on_progress(label, p.fraction());
                    }
                };
                let mut r = if restore {
                    block_on(backup.restore(&mut on_phase))
                } else {
                    block_on(backup.sync(&mut on_phase))
                };
                if let Some(Err(e)) =
                    r.as_ref().ok().and_then(|r| r.cloudflare.as_ref()).map(|l| adopt_cloudflare(&shared, l))
                {
                    r = Err(e);
                }
                // Verdichten erst mit dem Checkpoint im Hintergrund (siehe `sync.rs`).
                settle_remote(&shared);
                set_progress("");
                let _ = reply.send(r);
            }
            Cmd::Flush(reply) => {
                let r = block_on(backup.flush_upload());
                let _ = reply.send(r);
            }
            Cmd::Storage(reply) => {
                let r = block_on(backup.storage_info());
                let _ = reply.send(r);
            }
            Cmd::Email(reply) => {
                let r = block_on(backup.account_email());
                let _ = reply.send(r);
            }
        }
    }
}

/// Google-Drive-Backup dieser Datenbank. Alle Methoden blockieren bis zum Ergebnis (mehrere
/// Aufrufe laufen nacheinander): aus einem Hintergrund-Thread rufen.
#[derive(uniffi::Object)]
pub struct DriveSync {
    core: Shared,
    tx: Sender<Cmd>,
    out: Arc<Published>,
    stop: Arc<AtomicBool>,
}

impl DriveSync {
    pub(crate) fn start<H: HttpClient + Send + 'static>(
        core: &Arc<ImpalaCore>,
        http: H,
        tokens: Arc<dyn DriveTokens>,
    ) -> Arc<DriveSync> {
        let shared = core.shared();
        let stop = Arc::new(AtomicBool::new(false));
        let loaded = Arc::new(AtomicU64::new(0));
        let out = Arc::new(Published {
            running: AtomicBool::new(false),
            progress: Mutex::new(String::new()),
            loaded: loaded.clone(),
        });
        let (tx, rx) = mpsc::channel();
        let (thread_shared, thread_stop, thread_out) = (shared.clone(), stop.clone(), out.clone());
        // `DriveBackup` ist nicht `Send` (RefCell): Es entsteht im Thread und bleibt dort. Startet der
        // Thread nicht (Ressourcenmangel), scheitert jeder Aufruf mit „Drive-Thread beendet“ statt
        // eines Panics über die FFI-Grenze.
        let _ = thread::Builder::new().name("impala-drive".into()).spawn(move || {
            let backup = DriveBackup::new(
                Stoppable { http, stop: thread_stop.clone(), loaded },
                Tokens(tokens),
                DriveAdapter::new(CoreHandle(thread_shared.clone())),
                DriveClock::new(CoreHandle(thread_shared.clone())),
            );
            run(backup, rx, thread_shared, thread_stop, thread_out)
        });
        Arc::new(DriveSync { core: shared, tx, out, stop })
    }

    fn run_pass(&self, restore: bool, progress: Option<Arc<dyn DriveProgress>>) -> Result<DriveReport, DriveFailure> {
        // `running` meint nur Durchgänge – nicht Speicheranzeige oder Konto-Abfrage.
        self.out.running.store(true, Ordering::Release);
        let r = self.pass(|r| Cmd::Sync(restore, progress, r));
        self.out.running.store(false, Ordering::Release);
        Ok(report(&r?))
    }

    /// Schickt einen Auftrag und wartet auf die Antwort.
    fn pass<T>(&self, cmd: impl FnOnce(Reply<T>) -> Cmd) -> Result<T, DriveFailure> {
        let (reply, rx) = mpsc::channel();
        self.tx.send(cmd(reply)).map_err(|_| gone())?;
        rx.recv().map_err(|_| gone())?.map_err(DriveFailure::from)
    }
}

#[uniffi::export]
impl DriveSync {
    /// Verbindet `core` mit Google Drive. `tokens` liefert die Anmeldung der App.
    #[uniffi::constructor]
    pub fn new(core: Arc<ImpalaCore>, tokens: Arc<dyn DriveTokens>) -> Arc<Self> {
        // Große Snapshots dürfen dauern, aber nie endlos hängen (abgerissene Mobilverbindung).
        let http = UreqClient::with_body_timeout(Duration::from_secs(60), Duration::from_secs(10 * 60));
        DriveSync::start(&core, http, tokens)
    }

    /// Ein Durchgang. Im Backup-Modus (Standard, immer mit Cloudflare-Schlüssel) nur hochladen; im
    /// Sync-Modus auch fremde Änderungen übernehmen. Der erste Durchgang eines Geräts stellt immer
    /// wieder her (Notizen und Einstellungen samt Cloudflare-Schlüssel).
    pub fn sync(&self, progress: Option<Arc<dyn DriveProgress>>) -> Result<DriveReport, DriveFailure> {
        self.run_pass(false, progress)
    }

    /// „Aus Backup wiederherstellen“: holt alles, was diesem Gerät fehlt, und sichert danach.
    /// Löscht nichts.
    pub fn restore(&self, progress: Option<Arc<dyn DriveProgress>>) -> Result<DriveReport, DriveFailure> {
        self.run_pass(true, progress)
    }

    /// Modus, der gerade gilt (`backup` oder `sync`), und ob „Sync“ wählbar ist (nur ohne Cloudflare).
    pub fn mode(&self) -> DriveModeInfo {
        // Aus dem Schnappschuss: Die Einstellungen fragen das beim Zeichnen ab.
        let view = self.core.view();
        let cf = view.model.state().settings.get("cfSyncKey");
        DriveModeInfo {
            mode: mode_of(view.model.state()).0.as_str().to_owned(),
            selectable: impala_drive::policy::drive_mode_selectable(cf.as_ref()),
        }
    }

    /// Kurzweg beim Schließen/Hintergrund: nur das eigene Änderungspaket hochladen (kein Ziehen,
    /// keine Dateien). Ohne gültiges Token passiert nichts. Liefert die Zahl hochgeladener Events.
    pub fn flush_upload(&self) -> Result<u64, DriveFailure> {
        Ok(self.pass(Cmd::Flush)? as u64)
    }

    /// Speicheranzeige; ohne gültiges Token `None` (nie Grund für eine Anmeldung).
    pub fn storage_info(&self) -> Result<Option<DriveStorage>, DriveFailure> {
        Ok(self.pass(Cmd::Storage)?.map(DriveStorage::from))
    }

    /// E-Mail des Kontos (nur Anzeige) oder `None`; nur ein abgelehntes Token ist ein Fehler.
    pub fn account_email(&self) -> Result<Option<String>, DriveFailure> {
        self.pass(Cmd::Email)
    }

    /// Bricht den laufenden Durchgang vor der nächsten Anfrage ab (`DriveFailure::Stopped`).
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn status(&self) -> DriveStatus {
        let state = crate::changes::read(&self.core).drive_state().unwrap_or_default();
        DriveStatus {
            last_ok: state.last_ok,
            uploaded_seq: state.uploaded_seq.unwrap_or(0),
            synced_seq: state.synced_seq.unwrap_or(0),
            running: self.out.running.load(Ordering::Acquire),
            progress: self.out.progress.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            loaded_bytes: self.out.loaded.load(Ordering::Relaxed),
        }
    }

    /// Vergisst den lokalen Drive-Stand (Dateiindex, Wasserstände, Geräte-ID). Beim Wechsel des
    /// Google-Kontos aufrufen, sonst gälte alles als schon hochgeladen. Die Daten bleiben.
    pub fn reset_state(&self) -> Result<(), CoreError> {
        crate::guard(&self.core)
            .save_drive_state(&DriveState::default())
            .map_err(|e| CoreError::Storage { reason: e.0 })
    }
}

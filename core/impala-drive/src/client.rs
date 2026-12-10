//! Ein Drive-Backup-Durchgang (`syncRaw`, `flushUpload`, `storageInfo` aus `web/drive.js`
//! ohne Timer, Locks und UI): Ziehen (Snapshot + unbekannte Deltas, portionsweise importiert) → Blobs
//! abgleichen → eigenes Delta hochladen → ggf. verdichten → späte Deltas nachlesen.
//!
//! Netz über [`HttpClient`], Zugriffstoken über [`TokenSource`], lokale Daten über
//! [`DriveStore`], Zeit über [`Clock`]. Nie zwei Durchgänge parallel: `&mut self`; mehrere
//! Instanzen (Tabs, Prozesse) muss die Plattform gegeneinander sperren. Innerhalb eines Durchgangs
//! laufen Dateien gleichzeitig ([`join_all`]); Token und Uhren-Drift liegen dafür in `RefCell`s.

use std::cell::RefCell;
use std::collections::HashSet;

use impala_crypto::{OsRandom, Random, gzip, hex_encode};
use impala_net::{HttpClient, Request, Response, join_all};
use impala_sort::SortExt;
use impala_storage::checkpoint::is_checkpoint_key;
use impala_storage::event::{redact_secrets, strip_local_flags};
use impala_storage::js::iso_from_ms;
use impala_sync::files::{RemoteFile, decode_json, newest_file, unseen_remote_files};
use impala_sync::{LocalBlob, Transport, prune_for_upload, should_upload_to};
use serde_json::{Map, Value};

use crate::DriveError;
use crate::api::{self, Change, Outcome, Upload};
use crate::clock::{Clock, ClockSkew, retry_delay_ms};
use crate::cloudflare::{CloudflareLogin, Finder};
use crate::format::{
    BLOB_PREFIX, DriveFile, Encoding, FileKind, OLD_V1_NAMES, SNAPSHOT_NAME, SNAPSHOT_NAMES, blob_hash, blob_name, blob_payload,
    delta_name, delta_payload, delta_properties, import_payload, parse_blob_payload,
};
use crate::policy::DriveMode;
use crate::state::{DriveState, FileIndex, UploadHash};
use crate::store::DriveStore;
use crate::stream::{BATCH_BYTES, EventReader};

/// Ab so vielen Deltas wird zu einem Snapshot verdichtet.
pub const COMPACT_AFTER_DELTAS: usize = 50;
/// Wiederholungen bei 429/5xx.
const MAX_RETRIES: u32 = 3;
/// Gleichzeitige Downloads und Löschungen bzw. Uploads (wie früher in JS).
const PARALLEL_DOWNLOADS: usize = 6;
const PARALLEL_UPLOADS: usize = 3;
/// So viele `seq` liest `upload_delta` je Abschnitt.
const UPLOAD_SCAN_SEQS: u64 = 500;

/// Liefert das OAuth-Zugriffstoken. Die Anmeldung selbst (Popup, Kontowahl) ist Plattformsache;
/// ein Hintergrund-Sync öffnet nie ein Fenster.
#[allow(async_fn_in_trait)]
pub trait TokenSource {
    /// Gültiges Token oder `None` (dann: [`DriveError::SessionExpired`]).
    async fn access_token(&self) -> Option<String>;
    /// Drive hat `rejected` mit 401 abgelehnt. Ein neues Token (z. B. per Refresh-Token) oder
    /// `None`. Die Web-Anmeldung kennt keinen Refresh-Token und bleibt beim Standard.
    async fn renew(&self, _rejected: &str) -> Option<String> {
        None
    }
    /// Abgelehnt und nicht erneuerbar: Token verwerfen, Anzeige „Pausiert“.
    async fn expired(&self) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriveOptions {
    /// Einstellung „Tokens synchronisieren“ (`syncSecrets !== false`). Aus: Geheimnisse werden
    /// vor dem Upload entfernt, und ein gesetzter Scrub-Auftrag räumt alte Kopien weg.
    pub allow_secrets: bool,
    /// Sichern oder synchronisieren ([`crate::policy::drive_mode`]).
    pub mode: DriveMode,
    /// Das Gerät hat schon einen Cloudflare-Schlüssel. Ohne ihn sucht der erste Durchgang zuerst
    /// nur danach im Backup ([`SyncReport::cloudflare`]) und importiert dann nichts.
    pub has_cloudflare: bool,
}

impl Default for DriveOptions {
    fn default() -> Self {
        DriveOptions { allow_secrets: true, mode: DriveMode::Sync, has_cloudflare: false }
    }
}

/// Fortschritt eines Durchgangs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Start,
    Pull {
        snapshot: bool,
        deltas: usize,
    },
    UploadBlobs(usize),
    Scrub,
    UploadDelta,
    Compact,
    LateDeltas(usize),
    /// Fortschritt innerhalb einer Etappe (nur Anzeige, nicht in den Golden-Abläufen der PWA):
    /// Remote-Dateien geladen, Import läuft, fehlende Dateien (Blobs) geladen.
    Fetch {
        done: usize,
        total: usize,
    },
    Import,
    FetchBlobs {
        done: usize,
        total: usize,
    },
}

impl Phase {
    /// Beschriftung wie in der PWA.
    pub fn label(&self) -> String {
        match self {
            Phase::Start => "Synchronisiere…".into(),
            Phase::Pull { snapshot: true, .. } => "Remote-Stand übernehmen…".into(),
            Phase::Pull { deltas, .. } => format!("{deltas} Änderungspaket(e) laden…"),
            Phase::UploadBlobs(n) => format!("{n} Datei(en) hochladen…"),
            Phase::Scrub => "Token-Kopien aus Drive entfernen…".into(),
            Phase::UploadDelta => "Änderungen hochladen…".into(),
            Phase::Compact => "Sync-Stand optimieren…".into(),
            Phase::LateDeltas(n) => format!("{n} nachträgliche(s) Änderungspaket(e) einlesen…"),
            Phase::Fetch { done, total } => format!("Remote-Stand laden… {done}/{total}"),
            Phase::Import => "Remote-Stand einlesen…".into(),
            Phase::FetchBlobs { done, total } => format!("Dateien laden… {done}/{total}"),
        }
    }

    /// Anteil 0…1 für einen Fortschrittsbalken; `None`: Dauer unbekannt (unbestimmter Balken).
    pub fn fraction(&self) -> Option<f64> {
        match self {
            Phase::Fetch { done, total } | Phase::FetchBlobs { done, total } if *total > 0 => {
                Some(*done as f64 / *total as f64)
            }
            _ => None,
        }
    }

    /// Nur Fortschritt innerhalb einer Etappe (kein eigener Schritt des Ablaufs).
    pub fn is_tick(&self) -> bool {
        matches!(self, Phase::Fetch { .. } | Phase::Import | Phase::FetchBlobs { .. })
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SyncReport {
    /// Neu übernommene Events.
    pub imported: usize,
    /// Hochgeladene eigene Events.
    pub uploaded: usize,
    pub conflicts: Vec<Value>,
    pub merged: Vec<Value>,
    pub blobs_downloaded: usize,
    pub blobs_uploaded: usize,
    /// Blob-Dateien ohne ID oder mit kaputtem Inhalt (übergangen).
    pub skipped_blob_files: usize,
    pub compacted: bool,
    /// Backup-Modus: Verdichten ausgelassen, weil Drive Änderungen enthält, die diesem Gerät fehlen
    /// (ein Snapshot nur aus dem lokalen Stand würde sie löschen).
    pub compaction_deferred: bool,
    /// Fremde Änderungen wurden geholt (Sync-Modus, erste Verbindung oder Wiederherstellen).
    pub pulled: bool,
    pub scrubbed: bool,
    /// Versatz der Geräteuhr gegen Drive; die Plattform setzt [`DriveBackup::clock_offset_ms`].
    pub clock_skew_ms: f64,
    /// Gesetzt, wenn die Uhr so weit abweicht, dass der Nutzer gewarnt werden soll (Minuten).
    pub clock_warning_minutes: Option<u64>,
    /// Erster Durchgang ohne eigenen Schlüssel: Im Backup steht ein Cloudflare-Zugang. Nichts wurde
    /// importiert oder als gelesen markiert; die Plattform übernimmt den Zugang und lädt den Bestand
    /// über Cloudflare. Der nächste Drive-Durchgang sichert dann nur noch (Backup-Modus).
    pub cloudflare: Option<CloudflareLogin>,
}

impl SyncReport {
    /// Abschluss-Beschriftung.
    pub fn label(&self) -> &'static str {
        if self.imported > 0 || (self.uploaded > 0 && self.pulled) {
            "Synchronisiert"
        } else if self.uploaded > 0 {
            "Gesichert"
        } else {
            "Aktuell"
        }
    }
}

/// Speicheranzeige: Anteil des App-Ordners und Belegung des Google-Kontos (Bytes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StorageInfo {
    pub app_bytes: f64,
    pub used_bytes: f64,
    pub limit_bytes: f64,
}

pub struct DriveBackup<H, T, S, C> {
    http: H,
    tokens: T,
    store: S,
    clock: C,
    rng: Box<dyn Random>,
    options: DriveOptions,
    skew: RefCell<ClockSkew>,
    token: RefCell<String>,
}

impl<H: HttpClient, T: TokenSource, S: DriveStore, C: Clock> DriveBackup<H, T, S, C> {
    pub fn new(http: H, tokens: T, store: S, clock: C) -> Self {
        DriveBackup {
            http,
            tokens,
            store,
            clock,
            rng: Box::new(OsRandom),
            options: DriveOptions::default(),
            skew: RefCell::default(),
            token: RefCell::default(),
        }
    }

    /// Zufall für Geräte-ID, Multipart-Grenze und Backoff-Jitter (Tests: fest).
    pub fn with_rng(mut self, rng: Box<dyn Random>) -> Self {
        self.rng = rng;
        self
    }

    pub fn with_options(mut self, options: DriveOptions) -> Self {
        self.options = options;
        self
    }

    pub fn set_options(&mut self, options: DriveOptions) {
        self.options = options;
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    pub fn store_mut(&mut self) -> &mut S {
        &mut self.store
    }

    pub fn tokens(&self) -> &T {
        &self.tokens
    }

    /// Uhr-Korrektur für neue Event-Zeitstempel (`U.setClockOffset`): erst ab 15 s Versatz.
    pub fn clock_offset_ms(&self) -> f64 {
        self.skew.borrow().applied_offset_ms()
    }

    // ---- Durchgänge ----------------------------------------------------------------

    /// Voller Durchgang. Fehler lassen alle bis dahin gespeicherten Marken stehen; der nächste
    /// Durchgang setzt dort fort (alle Importe sind idempotent).
    ///
    /// Im Backup-Modus ([`DriveMode::Backup`]) wird nur hochgeladen; geholt wird nur beim ersten
    /// Durchgang dieses Geräts (Wiederherstellung, z. B. samt Cloudflare-Schlüssel) – danach
    /// ausdrücklich über [`Self::restore`].
    pub async fn sync(&mut self, on_phase: &mut dyn FnMut(Phase)) -> Result<SyncReport, DriveError> {
        self.pass(false, on_phase).await
    }

    /// Wiederherstellen: holt alles aus Drive, was diesem Gerät fehlt, und sichert dann wie gewohnt.
    /// Löscht nichts; schon Bekanntes überspringt der Import.
    pub async fn restore(&mut self, on_phase: &mut dyn FnMut(Phase)) -> Result<SyncReport, DriveError> {
        self.pass(true, on_phase).await
    }

    async fn pass(&mut self, restore: bool, on_phase: &mut dyn FnMut(Phase)) -> Result<SyncReport, DriveError> {
        on_phase(Phase::Start);
        self.take_token().await?;
        let mut st = self.store.load_state().await?;
        self.ensure_device_id(&mut st).await?;
        let files = self.list_sync_files(&mut st).await?;
        let mut report = SyncReport::default();
        // [F4] Wasserstand klemmen: über maxSeq (Kompaktierung/Restore) würde er die
        // Konflikterkennung abschalten.
        let uploaded_seq = st.uploaded_seq.unwrap_or(0).min(self.store.max_seq().await?);
        let backup = self.options.mode == DriveMode::Backup;
        // Erster Durchgang dieses Geräts mit Drive: nie etwas gesichert oder gelesen.
        let first = st.uploaded_seq.is_none() && st.snapshot_stamp.is_none() && st.known_deltas.is_empty();
        // Erster Durchgang ohne Cloudflare-Schlüssel: Wiederherstellung (samt Schlüssel). Mit
        // Schlüssel kommt der Bestand über Cloudflare – ein zweiter Voll-Import aus Drive daneben
        // verdoppelte Speicher und Arbeit.
        let probe = first && !restore && !self.options.has_cloudflare;
        let pull = !backup || restore || probe;
        if restore {
            // Alles neu lesen: auch Snapshot und Deltas, die als gelesen gelten.
            st.snapshot_stamp = None;
            st.known_deltas.clear();
            st.cf_probed.clear();
        } else if self.options.has_cloudflare && !st.cf_probed.is_empty() {
            st.cf_probed.clear();
        }

        if pull {
            if let Some(login) = self.pull(&mut st, &files, uploaded_seq, probe, &mut report, on_phase).await? {
                // Nichts als gelesen markiert: Der nächste Durchgang (mit Schlüssel) sichert nur.
                report.cloudflare = Some(login);
                return Ok(report);
            }
            report.pulled = true;
        } else if !self.options.has_cloudflare {
            // Bestehendes Gerät im Backup-Modus ohne Cloudflare-Schlüssel: neue Drive-Dateien
            // nach einem Schlüssel durchsuchen, ohne Notizen/Blobs zu importieren.
            if let Some(login) = self.probe_cloudflare(&mut st, &files, on_phase).await? {
                report.cloudflare = Some(login);
                return Ok(report);
            }
        }
        self.sync_blobs(&mut st, &files, pull, &mut report, on_phase).await?;

        let scrub = st.secret_scrub && !self.options.allow_secrets;
        if scrub {
            on_phase(Phase::Scrub);
            self.scrub(&mut st, &files).await?;
            report.scrubbed = true;
        }
        let local_max = self.store.max_seq().await?;
        if !scrub && local_max > uploaded_seq {
            on_phase(Phase::UploadDelta);
            report.uploaded = self.upload_delta(&mut st, uploaded_seq, local_max).await?;
        }
        let listed: Vec<&DriveFile> = files.iter().filter(|f| f.kind() == FileKind::Delta).collect();
        if !scrub && listed.len() >= COMPACT_AFTER_DELTAS {
            // Der neue Snapshot entsteht aus dem lokalen Stand und ersetzt alle Deltas. Im Backup-Modus
            // liest das Gerät fremde Deltas nicht ein – verdichtet wird dann nur, wenn es trotzdem
            // alles kennt (über Cloudflare), sonst gingen Änderungen im Backup verloren.
            let safe = !backup || self.knows_all(&files, on_phase).await?;
            if safe {
                on_phase(Phase::Compact);
                self.compact(&mut st, &files, &listed).await?;
                report.compacted = true;
            } else {
                report.compaction_deferred = true;
            }
        }

        // Späte Deltas: was andere Geräte WÄHREND dieses Durchgangs hochgeladen haben.
        // [A2] Wasserstand vorher nachziehen, sonst gälten eigene Merge-Events als ungesynct.
        if pull {
            let unsynced = st.uploaded_seq.unwrap_or(uploaded_seq).min(self.store.max_seq().await?);
            let files_after = self.list_sync_files(&mut st).await?;
            let late = unseen_deltas(&files_after, &st);
            if !late.is_empty() {
                on_phase(Phase::LateDeltas(late.len()));
                self.import_files(&late.iter().collect::<Vec<_>>(), unsynced, None, &mut report, &mut |_| {}).await?;
                late.iter().for_each(|f| st.add_known_delta(&f.id));
                self.store.save_state(&st).await?;
            }
        }
        st.synced_seq = Some(self.store.max_seq().await?);
        st.last_ok = iso_from_ms(self.clock.now_ms());
        self.store.save_state(&st).await?;
        report.clock_skew_ms = self.skew.borrow().skew_ms();
        report.clock_warning_minutes = self.skew.borrow().warning_minutes();
        Ok(report)
    }

    /// Kurzweg beim Schließen: nur das eigene Delta hochladen (kein Ziehen, keine Blobs).
    /// Ohne gültiges Token passiert nichts. Liefert die Zahl hochgeladener Events.
    pub async fn flush_upload(&mut self) -> Result<usize, DriveError> {
        if self.take_token().await.is_err() {
            return Ok(0);
        }
        let mut st = self.store.load_state().await?;
        self.ensure_device_id(&mut st).await?;
        let local_max = self.store.max_seq().await?;
        let uploaded = st.uploaded_seq.unwrap_or(0).min(local_max);
        if local_max <= uploaded {
            return Ok(0);
        }
        self.upload_delta(&mut st, uploaded, local_max).await
    }

    /// Speicheranzeige; ohne gültiges Token `None` (nie Grund für eine Anmeldung).
    pub async fn storage_info(&mut self) -> Result<Option<StorageInfo>, DriveError> {
        if self.take_token().await.is_err() {
            return Ok(None);
        }
        let quota = api::parse_about(&self.call(api::about).await?)?;
        let (mut app_bytes, mut page) = (0.0, None::<String>);
        loop {
            let res = self.call(|t| api::list_sizes(t, page.as_deref())).await?;
            let (sum, next) = api::parse_size_page(&res)?;
            app_bytes += sum;
            match next {
                Some(n) => page = Some(n),
                None => break,
            }
        }
        Ok(Some(StorageInfo { app_bytes, used_bytes: quota.used_bytes, limit_bytes: quota.limit_bytes }))
    }

    /// E-Mail des Kontos (nur Anzeige): Netz- und andere Fehler ergeben `None`, nur 401 ist ein Fehler.
    pub async fn account_email(&mut self) -> Result<Option<String>, DriveError> {
        self.take_token().await?;
        let req = api::user_info(&self.token.borrow());
        match self.http.send(&req).await {
            Ok(res) if res.status == 401 => {
                self.tokens.expired().await;
                Err(DriveError::SessionExpired)
            }
            Ok(res) if res.is_success() => Ok(api::parse_user_email(&res)),
            _ => Ok(None),
        }
    }

    // ---- Schritte ------------------------------------------------------------------

    /// Snapshot + alle unbekannten Deltas. Portionsweise Importe erzeugen keine Geister-Konflikte:
    /// übernommene Events tragen `_remote` und zählen nie als eigene ungesyncte Änderungen.
    /// Mit `probe` wird zuerst nach einem Cloudflare-Zugang gesucht; steht einer im Backup, kommt
    /// er zurück, und nichts gilt als gelesen.
    async fn pull(
        &mut self,
        st: &mut DriveState,
        files: &[DriveFile],
        uploaded_seq: u64,
        probe: bool,
        report: &mut SyncReport,
        on_phase: &mut dyn FnMut(Phase),
    ) -> Result<Option<CloudflareLogin>, DriveError> {
        let remote: Vec<RemoteFile> = files.iter().map(DriveFile::remote).collect();
        let snapshot = newest_file(&remote, &SNAPSHOT_NAMES)
            .and_then(|r| remote.iter().position(|x| std::ptr::eq(x, r)))
            .map(|i| &files[i]);
        let stamp = snapshot.map(DriveFile::stamp);
        let need_snapshot = snapshot.is_some() && st.snapshot_stamp != stamp;
        let deltas = unseen_deltas(files, st);
        if need_snapshot || !deltas.is_empty() {
            on_phase(Phase::Pull { snapshot: need_snapshot, deltas: deltas.len() });
        }
        let wanted: Vec<&DriveFile> = snapshot.filter(|_| need_snapshot).into_iter().chain(&deltas).collect();
        let mut finder = probe.then(Finder::default);
        if let Some(login) = self.import_files(&wanted, uploaded_seq, finder.as_mut(), report, on_phase).await? {
            return Ok(Some(login));
        }
        // „Gelesen“ erst nach erfolgreichem Import: sonst würde ein Paket still übersprungen.
        if need_snapshot {
            st.snapshot_stamp = stamp;
        }
        deltas.iter().for_each(|f| st.add_known_delta(&f.id));
        self.store.save_state(st).await?;
        Ok(None)
    }

    /// Durchsucht noch nicht geprüfte Drive-Dateien (neuerer Snapshot / ungesehene Deltas) nach
    /// einem Cloudflare-Zugang, ohne Events zu importieren oder `snapshot_stamp`/`known_deltas`
    /// zu verändern.
    async fn probe_cloudflare(
        &mut self,
        st: &mut DriveState,
        files: &[DriveFile],
        on_phase: &mut dyn FnMut(Phase),
    ) -> Result<Option<CloudflareLogin>, DriveError> {
        let remote: Vec<RemoteFile> = files.iter().map(DriveFile::remote).collect();
        let snapshot = newest_file(&remote, &SNAPSHOT_NAMES)
            .and_then(|r| remote.iter().position(|x| std::ptr::eq(x, r)))
            .map(|i| &files[i]);
        let stamp = snapshot.map(DriveFile::stamp);
        let need_snapshot = stamp.as_ref().is_some_and(|s| st.snapshot_stamp.as_ref() != Some(s) && !st.has_probed_cf(s));
        let deltas: Vec<DriveFile> = unseen_deltas(files, st).into_iter().filter(|f| !st.has_probed_cf(&f.id)).collect();
        let wanted: Vec<&DriveFile> = snapshot.filter(|_| need_snapshot).into_iter().chain(deltas.iter()).collect();
        if wanted.is_empty() {
            return Ok(None);
        }
        let mut finder = Finder::default();
        for (i, file) in wanted.iter().enumerate() {
            on_phase(Phase::Fetch { done: i, total: wanted.len() });
            let body = self.call(|t| api::download(t, &file.id)).await?.body;
            finder.scan(&body, file.encoding())?;
        }
        if let Some(login) = finder.login() {
            return Ok(Some(login));
        }
        if let Some(s) = stamp.filter(|_| need_snapshot) {
            st.add_cf_probed(&s);
        }
        deltas.iter().for_each(|f| st.add_cf_probed(&f.id));
        self.store.save_state(st).await?;
        Ok(None)
    }

    /// Unveränderliche Blobs (PDFs, Bilder): fehlende holen (nur mit `download`, sonst Backup-Modus),
    /// eigene ohne Drive-Kopie hochladen. Gleiche Inhalte liegen nur einmal in Drive (Dateiname = Hash
    /// des Inhalts).
    async fn sync_blobs(
        &mut self,
        st: &mut DriveState,
        files: &[DriveFile],
        download: bool,
        report: &mut SyncReport,
        on_phase: &mut dyn FnMut(Phase),
    ) -> Result<(), DriveError> {
        let mut remote_blobs: Vec<&DriveFile> =
            files.iter().filter(|f| matches!(f.kind(), FileKind::Blob { .. })).collect();
        remote_blobs.sort_small_by(|a, b| b.modified_time.cmp(&a.modified_time));
        let mut remote_hashes: HashSet<String> = remote_blobs.iter().filter_map(|f| blob_file_hash(f)).collect();
        let mut local_order = self.store.blob_ids().await?;
        let mut local: HashSet<String> = local_order.iter().cloned().collect();
        // Abweichung von JS: Alt-Dateien ohne `appProperties.blobId` lud JS bei JEDEM Sync erneut
        // herunter, nur um festzustellen, dass der Blob schon da ist. Der Hash-Cache kennt aber
        // den Dateinamen-Hash jedes lokalen Blobs – damit entfällt der Download.
        let cached_hashes: HashSet<String> =
            st.upload_hashes.iter().filter(|(id, _)| local.contains(*id)).map(|(_, h)| h.hash.clone()).collect();
        let wanted = |id: &str, local: &HashSet<String>| !is_local_only(id) && !local.contains(id);
        let missing: Vec<&DriveFile> = remote_blobs
            .into_iter()
            .filter(|_| download)
            .filter(|file| match file.app_property("blobId") {
                Some(id) => wanted(id, &local),
                None => !blob_file_hash(file).is_some_and(|h| cached_hashes.contains(&h)),
            })
            .collect();
        // Blobs können groß sein: nacheinander laden und sofort speichern, damit nie mehrere im Speicher liegen.
        for (i, file) in missing.iter().enumerate() {
            on_phase(Phase::FetchBlobs { done: i, total: missing.len() });
            let payload = self.download(file).await?;
            let Some(blob) = parse_blob_payload(&payload) else {
                report.skipped_blob_files += 1;
                continue;
            };
            // Erneut prüfen: zwei Dateien (Alt-Dateien ohne `blobId`) können denselben Blob tragen.
            if !wanted(&blob.id, &local) {
                continue;
            }
            self.store.put_blob(&blob.id, LocalBlob { meta: blob.meta, data: blob.data }).await?;
            local.insert(blob.id.clone());
            local_order.push(blob.id);
            report.blobs_downloaded += 1;
        }

        // Erst nur festlegen, WAS hochgeht (ID und Datei-Hash). Die Inhalte entstehen erst je
        // Portion: Sonst läge beim ersten Sichern jede Datei gleichzeitig als Base64 im Speicher.
        let mut uploads: Vec<(String, String)> = Vec::new();
        for id in &local_order {
            if is_local_only(id) {
                continue; // [H4] Heft-Verlauf und Start-Checkpoint bleiben auf dem Gerät
            }
            let cached = st.upload_hashes.get(id);
            if cached.is_some_and(|c| remote_hashes.contains(&c.hash)) {
                continue;
            }
            let Some(rec) = self.store.get_blob(id).await? else { continue };
            let content_hash = rec.meta.get("hash").and_then(Value::as_str).unwrap_or("").to_owned();
            let size = rec.data.len() as u64;
            let hash = match cached {
                Some(c) if c.content_hash == content_hash && c.size == size => c.hash.clone(),
                _ => {
                    let hash = blob_hash(&blob_payload(id, &rec.meta, &rec.data));
                    st.upload_hashes.insert(id.clone(), UploadHash { content_hash, size, hash: hash.clone() });
                    hash
                }
            };
            if remote_hashes.insert(hash.clone()) {
                uploads.push((id.clone(), hash));
            }
        }
        if !uploads.is_empty() {
            on_phase(Phase::UploadBlobs(uploads.len()));
        }
        for chunk in uploads.chunks(PARALLEL_UPLOADS) {
            let mut files = Vec::with_capacity(chunk.len());
            for (id, hash) in chunk {
                // Inzwischen gelöscht: beim nächsten Durchgang fehlt die Datei auch lokal.
                let Some(rec) = self.store.get_blob(id).await? else { continue };
                files.push((id, hash, blob_name(hash), gzip(blob_payload(id, &rec.meta, &rec.data).as_bytes())));
            }
            let ups: Vec<Upload<'_>> = files
                .iter()
                .map(|(id, hash, name, bytes)| Upload {
                    name,
                    file_id: None,
                    encoding: Encoding::Gzip,
                    properties: vec![("hash", (*hash).clone()), ("blobId", (*id).clone())],
                    bytes,
                })
                .collect();
            let results = join_all(ups.iter().map(|up| self.send_upload(up))).await;
            // Erst alle Erfolge in den Index, dann den ersten Fehler melden.
            let mut first_err = None;
            for res in results {
                match res {
                    Ok(file) => {
                        index_put(st, file);
                        report.blobs_uploaded += 1;
                    }
                    Err(e) => {
                        first_err.get_or_insert(e);
                    }
                }
            }
            if let Some(e) = first_err {
                return Err(e);
            }
        }
        self.store.save_state(st).await.map_err(DriveError::from)
    }

    /// Token-Kopien aus Drive entfernen: Snapshot ohne Geheimnisse ersetzt alles Bisherige.
    async fn scrub(&mut self, st: &mut DriveState, files: &[DriveFile]) -> Result<(), DriveError> {
        let text = self.store.export_snapshot(true, &self.now_iso()).await?;
        let created =
            self.upload_snapshot(st, files, &text, vec![("protocol", "2".into()), ("redacted", "1".into())]).await?;
        // Alte v1-Sicherungen werden nicht mehr gelesen, können aber Zugangsdaten enthalten: mit weg.
        let old: Vec<&DriveFile> = files
            .iter()
            .filter(|f| f.kind() == FileKind::Delta || OLD_V1_NAMES.contains(&f.name.as_str()))
            .collect();
        // Abweichung von JS: JS vergaß ALLE gelesenen Delta-IDs; hier nur die gelöschten –
        // ein Delta, dessen Löschen scheiterte, wird so nicht erneut geladen.
        self.delete_all(st, &old).await;
        st.uploaded_seq = Some(self.store.max_seq().await?);
        st.snapshot_stamp = Some(created.stamp());
        st.secret_scrub = false;
        self.store.save_state(st).await.map_err(DriveError::from)
    }

    /// Viele Deltas zu einem Snapshot verdichten. Gelöscht wird nur die zu Beginn gelistete (schon
    /// eingespielte) Menge – Deltas, die parallel hinzukamen, bleiben.
    async fn compact(
        &mut self,
        st: &mut DriveState,
        files: &[DriveFile],
        listed: &[&DriveFile],
    ) -> Result<(), DriveError> {
        let text = self.store.export_snapshot(!self.options.allow_secrets, &self.now_iso()).await?;
        let created = self.upload_snapshot(st, files, &text, vec![("protocol", "2".into())]).await?;
        self.delete_all(st, listed).await;
        // [A7] Den eigenen Snapshot nicht wieder herunterladen.
        st.snapshot_stamp = Some(created.stamp());
        self.store.save_state(st).await.map_err(DriveError::from)
    }

    async fn upload_snapshot(
        &mut self,
        st: &mut DriveState,
        files: &[DriveFile],
        text: &str,
        properties: Vec<(&'static str, String)>,
    ) -> Result<DriveFile, DriveError> {
        let old = files.iter().find(|f| f.name == SNAPSHOT_NAME).map(|f| f.id.clone());
        let bytes = gzip(text.as_bytes());
        let up = Upload {
            name: SNAPSHOT_NAME,
            file_id: old.as_deref(),
            encoding: Encoding::Gzip,
            properties,
            bytes: &bytes,
        };
        self.upload(st, &up).await
    }

    /// Eigene Events `from < seq <= to` als ein Paket. Rückt den Wasserstand auch dann vor, wenn
    /// nichts übrig blieb (nur Drive-Echos oder UI-Zustand).
    async fn upload_delta(&mut self, st: &mut DriveState, from: u64, to: u64) -> Result<usize, DriveError> {
        let allow = self.options.allow_secrets;
        // In `seq`-Abschnitten lesen: nach einer Wiederherstellung liegt fast das ganze Log über dem
        // Wasserstand, hoch geht davon aber nichts (Drive-Echos) – es soll nie auf einmal im Speicher liegen.
        let mut events: Vec<Value> = Vec::new();
        let mut lo = from;
        while lo < to {
            let hi = to.min(lo.saturating_add(UPLOAD_SCAN_SEQS));
            events.extend(
                prune_for_upload(self.store.events_between(lo, hi).await?)
                    .into_iter()
                    .filter(|ev| should_upload_to(ev, Transport::Drive))
                    .filter_map(|ev| match ev {
                        Value::Object(o) if allow => Some(o),
                        Value::Object(o) => redact_secrets(o),
                        _ => None,
                    })
                    // Abweichung von JS: JS lud die gerätelokalen Marken (`seq`, `_remote`,
                    // `_remoteSource`, `_derived`) mit hoch. Empfänger ersetzen sie ohnehin; hier
                    // fallen sie wie bei Cloudflare weg.
                    .map(|o| Value::Object(strip_local_flags(o))),
            );
            lo = hi;
        }
        let count = events.len();
        if count > 0 {
            let text = delta_payload(events, &self.now_iso());
            let bytes = gzip(text.as_bytes());
            let name = delta_name(&st.device_id, from + 1, to);
            let up = Upload {
                name: &name,
                file_id: None,
                encoding: Encoding::Gzip,
                properties: delta_properties(&st.device_id, from + 1, to),
                bytes: &bytes,
            };
            let created = self.upload(st, &up).await?;
            st.add_known_delta(&created.id); // [F5] sonst lädt der nächste Sync das eigene Paket
        }
        st.uploaded_seq = Some(to);
        self.store.save_state(st).await?;
        Ok(count)
    }

    async fn import(
        &mut self,
        events: Vec<Value>,
        blobs: Map<String, Value>,
        unsynced_after_seq: u64,
        report: &mut SyncReport,
    ) -> Result<(), DriveError> {
        let payload = import_payload(events, blobs, &self.now_iso());
        let out = self.store.import(payload, unsynced_after_seq, self.options.allow_secrets).await?;
        report.imported += out.added;
        report.conflicts.extend(out.conflicts);
        report.merged.extend(out.merged);
        Ok(())
    }

    /// Kennt dieses Gerät jedes Event aus Snapshot und Deltas in Drive? Lädt dafür alle Dateien
    /// (nur beim seltenen Verdichten im Backup-Modus) und vergleicht die Event-IDs mit dem lokalen Log.
    async fn knows_all(&mut self, files: &[DriveFile], on_phase: &mut dyn FnMut(Phase)) -> Result<bool, DriveError> {
        let remote: Vec<RemoteFile> = files.iter().map(DriveFile::remote).collect();
        let snapshot = newest_file(&remote, &SNAPSHOT_NAMES)
            .and_then(|r| remote.iter().position(|x| std::ptr::eq(x, r)))
            .map(|i| &files[i]);
        let wanted: Vec<&DriveFile> =
            snapshot.into_iter().chain(files.iter().filter(|f| f.kind() == FileKind::Delta)).collect();
        for (i, file) in wanted.iter().enumerate() {
            on_phase(Phase::Fetch { done: i, total: wanted.len() });
            let body = self.call(|t| api::download(t, &file.id)).await?.body;
            let mut reader = EventReader::new(&body, file.encoding());
            loop {
                let batch = reader.next_batch(BATCH_BYTES)?;
                let ids: Vec<String> = batch
                    .events
                    .iter()
                    .filter_map(|e| e.get("id").and_then(Value::as_str).map(str::to_owned))
                    .collect();
                if !ids.is_empty() && self.store.known_ids(&ids).await?.len() < ids.len() {
                    return Ok(false);
                }
                if batch.last {
                    break;
                }
            }
        }
        Ok(true)
    }

    /// Lädt `files` nacheinander und importiert ihre Events gesammelt – große Dateien in Portionen
    /// von etwa [`BATCH_BYTES`]. Im Speicher liegen nur die gepackten Bytes EINER Datei und eine Portion Events.
    /// Mit `finder` wird jede Datei vorher nach einem Cloudflare-Zugang durchsucht: Ab dem ersten
    /// Fund wird nichts mehr importiert, nur noch gelesen (ein späteres Delta kann den Schlüssel
    /// wieder leeren – dann werden die übersprungenen Dateien doch noch importiert).
    async fn import_files(
        &mut self,
        files: &[&DriveFile],
        unsynced_after_seq: u64,
        mut finder: Option<&mut Finder>,
        report: &mut SyncReport,
        on_phase: &mut dyn FnMut(Phase),
    ) -> Result<Option<CloudflareLogin>, DriveError> {
        let (mut events, mut blobs, mut size) = (Vec::new(), Map::new(), 0);
        let mut skipped: Vec<&DriveFile> = Vec::new();
        for (i, file) in files.iter().enumerate() {
            on_phase(Phase::Fetch { done: i, total: files.len() });
            let body = self.call(|t| api::download(t, &file.id)).await?.body;
            if let Some(f) = finder.as_deref_mut() {
                f.scan(&body, file.encoding())?;
                if f.login().is_some() {
                    skipped.push(file);
                    continue;
                }
            }
            let mut reader = EventReader::new(&body, file.encoding());
            loop {
                let batch = reader.next_batch(BATCH_BYTES.saturating_sub(size).max(1))?;
                size += batch.bytes;
                events.extend(batch.events);
                blobs.extend(batch.blobs);
                if size >= BATCH_BYTES {
                    on_phase(Phase::Import);
                    self.import(std::mem::take(&mut events), std::mem::take(&mut blobs), unsynced_after_seq, report)
                        .await?;
                    size = 0;
                }
                if batch.last {
                    break;
                }
            }
        }
        if !events.is_empty() || !blobs.is_empty() {
            on_phase(Phase::Import);
            self.import(events, blobs, unsynced_after_seq, report).await?;
        }
        if let Some(login) = finder.and_then(|f| f.login()) {
            return Ok(Some(login));
        }
        if !skipped.is_empty() {
            Box::pin(self.import_files(&skipped, unsynced_after_seq, None, report, on_phase)).await?;
        }
        Ok(None)
    }

    // ---- Dateiliste ------------------------------------------------------------------

    /// Dateien des App-Ordners: über den lokalen Index + Changes-API, beim ersten Mal (oder
    /// abgelaufenem Token) einmal voll gelistet.
    async fn list_sync_files(&mut self, st: &mut DriveState) -> Result<Vec<DriveFile>, DriveError> {
        if let Some(mut idx) = st.index.clone() {
            match self.apply_changes(&mut idx).await {
                Ok(()) => {
                    let files = idx.files.clone();
                    st.index = Some(idx);
                    self.store.save_state(st).await?;
                    return Ok(files);
                }
                Err(e) if e.is_stale_token() => {
                    st.index = None;
                    self.store.save_state(st).await?;
                }
                Err(e) => return Err(e),
            }
        }
        // Token VOR dem Listing: Änderungen in der Lücke kommen höchstens doppelt (harmlos).
        let token = api::parse_start_page_token(&self.call(api::start_page_token).await?)?;
        let mut files = Vec::new();
        let mut page: Option<String> = None;
        loop {
            let res = self.call(|t| api::list_files(t, page.as_deref())).await?;
            let p = api::parse_file_page(&res)?;
            files.extend(p.files);
            match p.next_page_token {
                Some(n) => page = Some(n),
                None => break,
            }
        }
        let mut idx = FileIndex { token, files: Vec::new() };
        files.iter().cloned().for_each(|f| idx.put(f));
        st.index = Some(idx);
        self.store.save_state(st).await?;
        Ok(files)
    }

    async fn apply_changes(&mut self, idx: &mut FileIndex) -> Result<(), DriveError> {
        let mut page = idx.token.clone();
        loop {
            let res = self.call(|t| api::list_changes(t, &page)).await?;
            let p = api::parse_change_page(&res)?;
            for ch in p.changes {
                match ch {
                    Change::Removed(id) => idx.remove(&id),
                    Change::Upsert(f) => idx.put(f),
                }
            }
            if let Some(next) = p.new_start_page_token {
                idx.token = next;
                return Ok(());
            }
            page = p.next_page_token.ok_or_else(|| {
                DriveError::BadResponse("changes.list lieferte weder nextPageToken noch newStartPageToken.".into())
            })?;
        }
    }

    // ---- Dateien ---------------------------------------------------------------------

    async fn download(&self, file: &DriveFile) -> Result<Value, DriveError> {
        let res = self.call(|t| api::download(t, &file.id)).await?;
        Ok(decode_json(&res.body, file.encoding())?)
    }

    /// Hochladen und den Index sofort aktuell halten.
    async fn upload(&mut self, st: &mut DriveState, up: &Upload<'_>) -> Result<DriveFile, DriveError> {
        let file = self.send_upload(up).await?;
        index_put(st, file.clone());
        Ok(file)
    }

    /// Großes per resumable Upload, sonst multipart.
    // Abweichung von JS: JS lud alles multipart hoch, auch Snapshots und PDFs über 5 MB.
    async fn send_upload(&self, up: &Upload<'_>) -> Result<DriveFile, DriveError> {
        let res = if up.is_large() {
            let session = api::parse_session_url(&self.call(|t| up.resumable_start(t)).await?)?;
            self.call(|t| up.resumable_put(t, &session)).await?
        } else {
            let boundary = self.boundary();
            self.call(|t| up.multipart(t, &boundary)).await?
        };
        api::parse_uploaded(&res)
    }

    /// Löscht `files` ([`PARALLEL_DOWNLOADS`] gleichzeitig). [A9] Nur tatsächlich Gelöschtes
    /// verschwindet aus Index und gelesenen Deltas; der Rest wird beim nächsten Mal erneut versucht.
    async fn delete_all(&self, st: &mut DriveState, files: &[&DriveFile]) {
        for chunk in files.chunks(PARALLEL_DOWNLOADS) {
            let results = join_all(chunk.iter().map(|f| self.call(|t| api::delete(t, &f.id)))).await;
            for (f, res) in chunk.iter().zip(results) {
                if res.is_ok() {
                    if let Some(idx) = st.index.as_mut() {
                        idx.remove(&f.id);
                    }
                    st.known_deltas.retain(|k| *k != f.id);
                }
            }
        }
    }

    // ---- Anfragen ----------------------------------------------------------------------

    async fn take_token(&mut self) -> Result<(), DriveError> {
        let token = self.tokens.access_token().await.filter(|t| !t.is_empty()).ok_or(DriveError::SessionExpired)?;
        *self.token.get_mut() = token;
        Ok(())
    }

    /// Eine Anfrage mit Token. 401: einmal erneuern lassen, sonst Sitzung abgelaufen.
    /// 429/5xx: bis zu dreimal mit exponentiellem Backoff und Jitter. Jede Antwort mit
    /// `Date`-Header verbessert die Uhren-Drift-Schätzung. Läuft auch gleichzeitig mit anderen
    /// Anfragen desselben Durchgangs (kein `RefCell`-Borrow über ein `await`).
    async fn call(&self, build: impl Fn(&str) -> Request) -> Result<Response, DriveError> {
        let (mut attempt, mut renewed) = (0, false);
        loop {
            let sent = self.token.borrow().clone();
            let req = build(&sent);
            let t0 = self.clock.now_ms();
            let res = self.http.send(&req).await?;
            let t1 = self.clock.now_ms();
            if let Some(server) = res.header("date").and_then(api::http_date_ms) {
                let offset = {
                    let mut skew = self.skew.borrow_mut();
                    skew.observe(t0, t1, server);
                    skew.applied_offset_ms()
                };
                self.clock.set_offset_ms(offset);
            }
            match api::outcome(&res) {
                Outcome::Ok => return Ok(res),
                Outcome::Unauthorized => {
                    if !renewed {
                        renewed = true;
                        // Eine gleichzeitige Anfrage hat das Token schon erneuert: damit wiederholen.
                        if *self.token.borrow() != sent {
                            continue;
                        }
                        if let Some(token) = self.tokens.renew(&sent).await.filter(|t| !t.is_empty()) {
                            *self.token.borrow_mut() = token;
                            continue;
                        }
                    }
                    self.tokens.expired().await;
                    return Err(DriveError::SessionExpired);
                }
                Outcome::Retry if attempt < MAX_RETRIES => {
                    self.clock.sleep_ms(retry_delay_ms(attempt, self.jitter())).await;
                    attempt += 1;
                }
                Outcome::Retry | Outcome::Failed => return Err(api::http_error(&res)),
            }
        }
    }

    fn jitter(&self) -> f64 {
        let mut b = [0u8; 1];
        self.rng.fill(&mut b).map_or(0.0, |()| f64::from(b[0]) / 256.0)
    }

    fn random_hex(&self, n: usize) -> String {
        let mut b = vec![0u8; n];
        let _ = self.rng.fill(&mut b);
        hex_encode(&b)
    }

    fn boundary(&self) -> String {
        format!("impala67{}{}", self.clock.now_ms() as u64, self.random_hex(8))
    }

    /// Zeitstempel für `exportedAt` (mit Uhr-Korrektur wie `U.now()`).
    fn now_iso(&self) -> String {
        iso_from_ms(self.clock.now_ms() - self.skew.borrow().applied_offset_ms()).unwrap_or_default()
    }

    async fn ensure_device_id(&mut self, st: &mut DriveState) -> Result<(), DriveError> {
        if st.device_id.is_empty() {
            let h = self.random_hex(16);
            // UUID v4 wie `crypto.randomUUID()`.
            let variant = ['8', '9', 'a', 'b'][usize::from(h.as_bytes()[16] % 4)];
            st.device_id =
                format!("{}-{}-4{}-{}{}-{}", &h[0..8], &h[8..12], &h[13..16], variant, &h[17..20], &h[20..32]);
            self.store.save_state(st).await?;
        }
        Ok(())
    }
}

fn index_put(st: &mut DriveState, file: DriveFile) {
    if let Some(idx) = st.index.as_mut() {
        idx.put(file);
    }
}

/// Heft-Verlauf und Start-Checkpoint sind gerätelokal und gehen nie nach Drive.
pub fn is_local_only(blob_id: &str) -> bool {
    blob_id.starts_with("heftver:") || is_checkpoint_key(blob_id)
}

fn blob_file_hash(f: &DriveFile) -> Option<String> {
    match f.kind() {
        FileKind::Blob { hash } => Some(hash.to_owned()),
        _ => None,
    }
    .filter(|_| f.name.starts_with(BLOB_PREFIX))
}

/// Delta-Dateien, die noch nicht eingespielt sind (Reihenfolge der Liste).
fn unseen_deltas(files: &[DriveFile], st: &DriveState) -> Vec<DriveFile> {
    let deltas: Vec<&DriveFile> = files.iter().filter(|f| f.kind() == FileKind::Delta).collect();
    let remote: Vec<RemoteFile> = deltas.iter().map(|f| f.remote()).collect();
    let known: HashSet<String> = st.known_deltas.iter().cloned().collect();
    let unseen: HashSet<&str> = unseen_remote_files(&remote, &known).into_iter().map(|r| r.id.as_str()).collect();
    deltas.into_iter().filter(|f| unseen.contains(f.id.as_str())).cloned().collect()
}

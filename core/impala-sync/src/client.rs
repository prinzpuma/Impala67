//! Ein Sync-Durchgang mit dem Cloudflare-Worker (`web/sync-cloudflare.js` ohne Timer/UI):
//! Abrufen → Dateien abgleichen → Senden → ggf. bestätigender Abruf. Netz über
//! [`HttpClient`], lokale Daten über [`SyncStore`] – beides asynchron und von der Plattform
//! ausgeführt (Browser: `fetch`/IndexedDB), der Kern selbst macht keine Ein-/Ausgabe. Wann ein Durchgang läuft (Timer, WebSocket,
//! online/offline), entscheidet die Plattform; [`SyncClient::handle_server_message`] sagt ihr,
//! was eine WebSocket-Nachricht verlangt.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{fmt, iter};

use impala_crypto::json::stringify;
use impala_crypto::{
    CipherKey, OsRandom, Random, StorageUsage, SyncCredentials, decrypt_blob, encrypt_blob, format_storage_usage,
};
use impala_net::{HttpClient, join_all};
use serde_json::Value;

use crate::SyncError;
use crate::api::{self, Endpoint, MAX_BLOB_BYTES, PAGE_LIMIT, PullResponse, ServerMessage};
use crate::blobs::{BlobAliveChecker, PageTexts, blob_opaque_key, blob_refs_in_event, is_sync_blob_id};
use crate::js::{compact_values, count_or, truthy};
use crate::packet::{ChunkLimits, WireEvent, build_packets, open_packets, upload_bodies};
use crate::wire::{Transport, is_ui_state, prepare_cloud_events, should_upload_to};

/// Gleichzeitige Datei-Übertragungen (hoch wie herunter), wie früher in JS.
const PARALLEL_TRANSFERS: usize = 3;
/// So viele `seq` liest ein Abschnitt beim Durchsuchen des lokalen Logs.
const SCAN_SEQS: u64 = 500;
/// Pakete je Übernahme beim Abruf (je Paket höchstens ≈1 MB JSON, siehe `ChunkLimits`).
const IMPORT_PACKETS: usize = 10;

/// Dauerhafter Sync-Zustand je Konto (JS: `localStorage`, Schlüssel mit User-ID).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncState {
    /// Höchste vom Server übernommene Paket-`seq`.
    pub last_synced_seq: u64,
    /// Höchste lokale Event-`seq`, die hochgeladen (bzw. als nicht nötig erkannt) ist.
    pub last_uploaded_seq: u64,
    /// Generation des Servers; ein Wechsel setzt beide Cursor zurück.
    pub generation: u64,
    /// Verworfene (verwaiste) Server-Blobs: Server-Schlüssel → Blob-ID. Überdauert Neustarts,
    /// damit sie nicht bei jedem Start neu geladen und entschlüsselt werden.
    pub ignored_blobs: BTreeMap<String, String>,
}

/// Lokaler Blob.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalBlob {
    pub meta: Value,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreError(pub String);

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<StoreError> for SyncError {
    fn from(e: StoreError) -> Self {
        SyncError::Store(e.0)
    }
}

/// Lokale Ablage, wie der Sync sie braucht (Web: IndexedDB, nativ: SQLite). Lese- und
/// Schreibzugriffe sind asynchron; die App-Regeln (`filter_for_upload`, `pages`) rechnen nur.
#[allow(async_fn_in_trait)]
pub trait SyncStore {
    async fn load_state(&self) -> SyncState;
    async fn save_state(&mut self, state: &SyncState) -> Result<(), StoreError>;
    /// Höchste lokale Event-`seq` (Wasserstand für den Upload-Cursor).
    async fn max_seq(&self) -> Result<u64, StoreError>;
    /// Lokale Events mit `after_seq < seq <= up_to_seq`, nach `seq` geordnet, samt `seq`.
    async fn events_after(&self, after_seq: u64, up_to_seq: u64) -> Result<Vec<Value>, StoreError>;
    /// App-Regeln vor dem Upload: Geheimnisse entfernen, lokale Seiten auslassen
    /// (`SETTINGS_SYNC.sanitizeEvents`, `DB.filterEventsForSync`). Darf Events weglassen, aber
    /// weder `type` noch `_remoteSource` ändern: UI-Zustand und das eigene Echo sortiert der
    /// Client schon vorher aus.
    fn filter_for_upload(&self, events: Vec<Value>) -> Vec<Value> {
        events
    }
    /// Fremdevents übernehmen (Merge mit unbestätigten lokalen Änderungen nach `unsynced_after_seq`).
    /// Jedes Event bekommt einen neuen lokalen Schlüssel; `_remote`/`_remoteSource` sind gesetzt.
    /// Liefert, wie viele Events der Import ins Log schrieb.
    async fn import_remote(&mut self, events: Vec<Value>, unsynced_after_seq: u64) -> Result<u64, StoreError>;
    /// Seiten-IDs und Textfelder aller Seiten für die Prüfung, welche Blobs noch verwendet werden.
    fn page_texts(&self) -> PageTexts;
    async fn blob_ids(&self) -> Result<Vec<String>, StoreError>;
    async fn get_blob(&self, id: &str) -> Result<Option<LocalBlob>, StoreError>;
    async fn put_blob(&mut self, id: &str, blob: LocalBlob) -> Result<(), StoreError>;
}

/// Fortschritt für die Anzeige.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub label: &'static str,
    pub current: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PushReport {
    pub uploaded: bool,
    /// Server-Bestätigung schloss lückenlos an; sonst folgt ein bestätigender Abruf.
    pub confirmed: bool,
    pub events: usize,
    pub packets: usize,
    /// Kompaktierung beim vollen Upload übersprungen (Event-Form nur in JS bekannt) – dann
    /// ging das ganze Log hoch.
    pub compaction_skipped: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlobReport {
    pub uploaded: usize,
    pub downloaded: usize,
    /// Verwaiste Server-Blobs, die nicht übernommen wurden.
    pub ignored: usize,
    /// Dateien über dem Server-Limit (Name bzw. ID): bleiben lokal, die Plattform meldet sie.
    pub oversized: Vec<String>,
}

impl BlobReport {
    pub fn changed(&self) -> bool {
        self.uploaded > 0 || self.downloaded > 0
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PassReport {
    pub received: usize,
    pub blobs: Option<BlobReport>,
    pub push: PushReport,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompactReport {
    pub before: f64,
    pub after: f64,
    pub reclaimed: f64,
    pub pass: PassReport,
}

/// Was die Plattform nach einer WebSocket-Nachricht tun soll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WsAction {
    Nothing,
    /// Durchgang anstoßen; `force_all` nach einem fremden Generationsschnitt.
    Sync {
        force_all: bool,
    },
    /// Abgewiesen: Fehler anzeigen, Verbindung schließen.
    Rejected(String),
}

/// Sync-Client für ein Konto. Neue Zugangsdaten = neuer Client.
pub struct SyncClient<H, S> {
    http: H,
    store: S,
    endpoint: Endpoint,
    key: CipherKey,
    rng: Box<dyn Random>,
    limits: ChunkLimits,
    state: SyncState,
    usage: StorageUsage,
    blobs_dirty: bool,
    /// Gerade hochgeladene Event-IDs (als JSON-Text): Ihr Echo im bestätigenden Abruf wird
    /// nicht erneut importiert.
    pending_uploaded: HashSet<String>,
    /// IDs aller in dieser Generation abgerufenen Events: Sie liegen schon auf dem Server.
    received_ids: HashSet<String>,
    /// Abgeglichene Blob-IDs; nur Verweise außerhalb machen einen neuen Abgleich nötig.
    synced_blob_ids: HashSet<String>,
    pending_blob_refs: HashSet<String>,
    oversized: HashSet<String>,
    /// Volle Quota hat schon eine Cloud-Kompaktierung ausgelöst, und seitdem gelang kein Durchgang:
    /// Noch einmal leeren und alles neu hochladen brächte wieder dasselbe Ergebnis.
    quota_compacted: bool,
    opaque_keys: HashMap<String, String>,
    stop: Arc<AtomicBool>,
    progress: Option<Box<dyn FnMut(Progress)>>,
}

impl<H: HttpClient, S: SyncStore> SyncClient<H, S> {
    pub async fn new(http: H, store: S, base_url: &str, creds: &SyncCredentials, client_id: &str) -> Self {
        let state = store.load_state().await;
        Self {
            http,
            endpoint: Endpoint::new(base_url, creds, client_id),
            key: creds.key.clone(),
            store,
            rng: Box::new(OsRandom),
            limits: ChunkLimits::default(),
            state,
            usage: format_storage_usage(0.0, None),
            blobs_dirty: true,
            pending_uploaded: HashSet::new(),
            received_ids: HashSet::new(),
            synced_blob_ids: HashSet::new(),
            pending_blob_refs: HashSet::new(),
            oversized: HashSet::new(),
            quota_compacted: false,
            opaque_keys: HashMap::new(),
            stop: Arc::new(AtomicBool::new(false)),
            progress: None,
        }
    }

    /// Andere Zufallsquelle (Tests).
    pub fn with_rng(mut self, rng: Box<dyn Random>) -> Self {
        self.rng = rng;
        self
    }

    pub fn with_chunk_limits(mut self, limits: ChunkLimits) -> Self {
        self.limits = limits;
        self
    }

    pub fn on_progress(&mut self, f: impl FnMut(Progress) + 'static) {
        self.progress = Some(Box::new(f));
    }

    /// Gesetzt: Der laufende Durchgang endet an der nächsten Etappe mit [`SyncError::Stopped`].
    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }

    pub fn state(&self) -> &SyncState {
        &self.state
    }

    pub fn usage(&self) -> &StorageUsage {
        &self.usage
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    pub fn store_mut(&mut self) -> &mut S {
        &mut self.store
    }

    fn check_stop(&self) -> Result<(), SyncError> {
        if self.stop.load(Ordering::Relaxed) { Err(SyncError::Stopped) } else { Ok(()) }
    }

    fn report(&mut self, label: &'static str, current: u64, total: u64) {
        if let Some(f) = self.progress.as_mut() {
            f(Progress { label, current: current.min(total), total });
        }
    }

    fn report_range(&mut self, label: &'static str, current: u64, start: u64, end: u64) {
        if end > start {
            self.report(label, current.saturating_sub(start), end.saturating_sub(start));
        }
    }

    fn set_usage(&mut self, usage: Option<StorageUsage>) {
        if let Some(usage) = usage {
            self.usage = usage;
        }
    }

    async fn save(&mut self) -> Result<(), SyncError> {
        self.store.save_state(&self.state).await.map_err(Into::into)
    }

    async fn clear_cursors(&mut self, generation: u64) -> Result<(), SyncError> {
        self.pending_uploaded.clear();
        self.received_ids.clear();
        self.state.last_synced_seq = 0;
        self.state.last_uploaded_seq = 0;
        self.state.generation = generation;
        // Der Schnitt löscht in der Cloud auch die Dateien: neu abgleichen, sonst fehlten Bilder und PDFs
        // den anderen Geräten bis zum nächsten Start.
        self.synced_blob_ids.clear();
        self.blobs_dirty = true;
        self.save().await
    }

    fn forget_blob_inventory(&mut self) {
        self.opaque_keys.clear();
        self.state.ignored_blobs.clear();
        self.synced_blob_ids.clear();
        self.pending_blob_refs.clear();
        self.blobs_dirty = true;
    }

    fn opaque_key(&mut self, id: &str) -> &str {
        if !self.opaque_keys.contains_key(id) {
            self.opaque_keys.insert(id.to_owned(), blob_opaque_key(id));
        }
        &self.opaque_keys[id]
    }

    /// Ginge dieses lokale Event zu Cloudflare? Reine UI-Events brauchen keinen Durchgang.
    pub fn is_uploadable(&self, ev: &Value) -> bool {
        is_uploadable(&self.store, ev)
    }

    /// Nach jedem lokalen Event: `true`, wenn ein Durchgang nötig ist. Bringt das Event einen
    /// noch nicht abgeglichenen Datei-Verweis mit, gleicht der nächste Durchgang Dateien ab.
    pub fn note_local_event(&mut self, ev: &Value) -> bool {
        if !self.is_uploadable(ev) {
            return false;
        }
        for id in blob_refs_in_event(ev) {
            if !self.synced_blob_ids.contains(&id) {
                self.pending_blob_refs.insert(id);
                self.blobs_dirty = true;
            }
        }
        true
    }

    /// Wertet eine WebSocket-Nachricht aus (Generationswechsel übernimmt der Client selbst).
    pub async fn handle_server_message(&mut self, text: &str) -> Result<WsAction, SyncError> {
        Ok(match api::parse_server_message(text, self.endpoint.client_id())? {
            ServerMessage::Authenticated { generation } => {
                if let Some(g) = generation.filter(|&g| g != self.state.generation) {
                    self.clear_cursors(g).await?;
                }
                WsAction::Sync { force_all: false }
            }
            ServerMessage::Changed { from_self: true, .. } => WsAction::Nothing,
            ServerMessage::Changed { max_seq, blob, .. } => {
                // Nichts Neues an Paketen → es waren Dateien.
                if blob || max_seq <= self.state.last_synced_seq as f64 {
                    self.blobs_dirty = true;
                }
                WsAction::Sync { force_all: false }
            }
            ServerMessage::Reset { generation } if generation != self.state.generation => {
                self.clear_cursors(generation).await?;
                WsAction::Sync { force_all: true }
            }
            ServerMessage::Reset { .. } | ServerMessage::Other => WsAction::Nothing,
            ServerMessage::Rejected(message) => WsAction::Rejected(message),
        })
    }

    /// Ein Durchgang wie `requestSync`; volle Quota löst einmal eine Cloud-Kompaktierung aus.
    pub async fn sync(&mut self, force_all: bool) -> Result<PassReport, SyncError> {
        let result = match self.run_pass(force_all).await {
            Err(e) if e.is_quota() && !self.quota_compacted => {
                self.quota_compacted = true;
                self.compact_cloud().await.map(|r| r.pass).map_err(|_| e)
            }
            other => other,
        };
        if result.is_ok() {
            self.quota_compacted = false;
        }
        result
    }

    /// Abrufen → (bei Bedarf) Dateien → Senden → bestätigender Abruf, falls die Bestätigung
    /// nicht lückenlos war. Beim Neuaufbau der Cloud gehen die Notizen vor den Dateien hoch: Füllen
    /// die Dateien den Speicher, fehlten sie sonst dort ganz.
    pub async fn run_pass(&mut self, force_all: bool) -> Result<PassReport, SyncError> {
        let received = self.pull().await?;
        self.check_stop()?;
        let notes_first = force_all || self.state.last_uploaded_seq == 0;
        if notes_first {
            let push = self.push_confirmed(force_all).await?;
            self.check_stop()?;
            let blobs = self.sync_blobs_if_due(received).await?;
            return Ok(PassReport { received, blobs, push });
        }
        let blobs = self.sync_blobs_if_due(received).await;
        // Eine Datei, die nicht durchgeht (großes PDF bei schlechtem Netz, beschädigt), darf die Notizen
        // nicht aufhalten: Sie gehen trotzdem hoch, der Fehler wird danach gemeldet.
        if let Err(e) = &blobs
            && (*e == SyncError::Stopped || (e.is_quota() && !self.quota_compacted))
        {
            return Err(e.clone());
        }
        self.check_stop()?;
        let push = self.push_confirmed(force_all).await?;
        Ok(PassReport { received, blobs: blobs?, push })
    }

    async fn push_confirmed(&mut self, force_all: bool) -> Result<PushReport, SyncError> {
        let push = self.push(force_all).await?;
        if push.uploaded {
            if !push.confirmed {
                self.pull().await?;
            }
            self.pending_uploaded.clear();
        }
        Ok(push)
    }

    async fn sync_blobs_if_due(&mut self, received: usize) -> Result<Option<BlobReport>, SyncError> {
        if !self.blobs_dirty && received == 0 {
            return Ok(None);
        }
        // Vorher zurücksetzen: Ein währenddessen eingefügtes Bild setzt es erneut.
        self.blobs_dirty = false;
        let result = self.sync_blobs().await;
        self.blobs_dirty |= result.is_err();
        result.map(Some)
    }

    /// Ein Durchgang, der alle Pakete dieser Generation noch einmal abruft: holt Events nach, die
    /// dem Gerät fehlen, obwohl der Abruf-Stand weiter ist. Nichts wird gelöscht; Bekanntes
    /// überspringt der Import (`received` zählt alle abgerufenen Events, auch bekannte).
    pub async fn refetch_all(&mut self) -> Result<PassReport, SyncError> {
        self.state.last_synced_seq = 0;
        self.save().await?;
        self.run_pass(false).await
    }

    /// Holt alle neuen Pakete. Liefert die Zahl übernommener Events.
    pub async fn pull(&mut self) -> Result<usize, SyncError> {
        let (mut received, mut progress_start) = (0, self.state.last_synced_seq);
        // Höchstens EINE automatische Reparatur je Abruf: Meldet der Server danach weiter 410,
        // würde die Cloud sonst endlos geleert.
        let mut repaired = false;
        loop {
            self.check_stop()?;
            let since = self.state.last_synced_seq;
            let res = self.http.send(&self.endpoint.pull(since, PAGE_LIMIT)).await?;
            let page = match api::parse_pull(&res)? {
                PullResponse::Page(page) => page,
                PullResponse::PacketMissing { .. } if repaired => {
                    return Err(api::response_error(&res, "Abruf vom Cloudflare-Server fehlgeschlagen"));
                }
                PullResponse::PacketMissing { generation } => {
                    // Ein anderes Gerät baut die Cloud gerade neu auf: dessen Generation übernehmen.
                    if let Some(g) = generation.filter(|&g| g != self.state.generation) {
                        self.clear_cursors(g).await?;
                    } else {
                        self.reset_cloud().await?;
                        repaired = true;
                    }
                    progress_start = 0;
                    continue;
                }
            };
            if page.generation != self.state.generation || page.max_seq < since as f64 {
                self.clear_cursors(page.generation).await?;
                progress_start = 0;
                continue;
            }
            let max_seq = page.max_seq.max(since as f64) as u64;
            self.report_range("Empfange Notizen…", since, progress_start, max_seq);
            // Eine Seite (bis 8 MB Pakete) in Gruppen öffnen und übernehmen: So liegt nie die ganze
            // entpackte Seite auf einmal im Speicher, und der Abruf-Stand steht nach jeder Gruppe
            // fest – ein Neuladen mitten im Erst-Sync setzt dort fort.
            for group in page.packets.chunks(IMPORT_PACKETS) {
                self.check_stop()?;
                let (events, last_seq) = open_packets(&self.key, group, self.state.last_synced_seq)?;
                received += events.len();
                self.import_remote(events).await?;
                self.state.last_synced_seq = last_seq;
                self.save().await?;
                self.report_range("Empfange Notizen…", last_seq, progress_start, max_seq);
            }
            self.set_usage(page.usage);
            if page.packets.is_empty() || !page.has_more {
                return Ok(received);
            }
        }
    }

    /// Übernimmt Fremdevents. Ein Server-Echo eigener, gerade hochgeladener Events wird
    /// übersprungen; bestätigte lokale Events setzen den Upload-Cursor vor – nur lückenlos ab
    /// dem bisherigen Stand, beim ersten unbestätigten hochladepflichtigen Event ist Schluss.
    async fn import_remote(&mut self, events: Vec<Value>) -> Result<(), SyncError> {
        let mut candidates = Vec::new();
        let mut server_ids = HashSet::new();
        for ev in events {
            let Some(key) = id_key(&ev) else {
                candidates.push(ev);
                continue;
            };
            if self.pending_uploaded.remove(&key) {
                self.received_ids.insert(key);
                continue;
            }
            if !self.received_ids.contains(&key) {
                self.received_ids.insert(key.clone());
            }
            server_ids.insert(key);
            candidates.push(ev);
        }
        if candidates.is_empty() {
            return Ok(());
        }

        let max_seq = self.store.max_seq().await?;
        let confirmed = self.confirmed_up_to(self.state.last_uploaded_seq, max_seq, &server_ids).await?;
        if confirmed > self.state.last_uploaded_seq {
            self.state.last_uploaded_seq = confirmed;
            self.save().await?;
        }
        let all_confirmed = confirmed == max_seq;
        let stored = self.store.import_remote(candidates, self.state.last_uploaded_seq).await?;
        if all_confirmed {
            // Ohne unbestätigte eigene Events entstehen keine abgeleiteten Events; die
            // importierten Fremd-Events liegen bis `max_seq` und müssen nicht erneut geprüft werden.
            // Kamen mehr Events ins Log als importiert, hat der Nutzer währenddessen etwas geändert:
            // Der Cursor bleibt davor stehen, sonst ginge diese Änderung nie hoch.
            let now = self.store.max_seq().await?;
            self.state.last_uploaded_seq = if now == max_seq + stored {
                now
            } else {
                self.confirmed_up_to(max_seq, now, &server_ids).await?
            };
        }
        Ok(())
    }

    /// Bis zu welcher `seq` ab `from` lückenlos nichts mehr hochzuladen ist (Fremd-Events, UI-Zustand,
    /// lokale Seiten oder schon auf dem Server). In `seq`-Abschnitten: Über dem Cursor kann fast das
    /// ganze Log liegen (z. B. nach einem Drive-Import), gebraucht wird meist nur der Anfang.
    async fn confirmed_up_to(&self, from: u64, to: u64, server_ids: &HashSet<String>) -> Result<u64, SyncError> {
        let mut confirmed = from;
        for (lo, hi) in seq_windows(from, to) {
            for ev in self.store.events_after(lo, hi).await? {
                let seq = count_or(ev.get("seq"), 0);
                if seq <= confirmed {
                    continue;
                }
                let ok = !ev.is_object()
                    || !goes_to_cloud(&ev, false)
                    || id_key(&ev).is_some_and(|k| server_ids.contains(&k))
                    || self.store.filter_for_upload(vec![ev]).is_empty();
                if !ok {
                    return Ok(confirmed);
                }
                confirmed = seq;
            }
        }
        Ok(confirmed)
    }

    async fn collect_push_events(
        &self,
        max_seq: u64,
        uploaded: u64,
        report: &mut PushReport,
    ) -> Result<Vec<Value>, SyncError> {
        if uploaded == 0 {
            let local = if max_seq == 0 { Vec::new() } else { self.store.events_after(0, max_seq).await? };
            let mut compacted = match compact_values(&local) {
                Ok(keep) => pick(local, &keep),
                Err(e) => {
                    report.compaction_skipped = Some(e.0);
                    local
                }
            };
            // Abweichung von JS: Dort ging beim vollen Upload auch alles gerade Abgerufene erneut
            // hoch (anders gebündelt, also nicht vom Server dedupliziert) – der erste Sync eines
            // neuen Geräts verdoppelte so die Cloud. Was in dieser Generation abgerufen wurde,
            // liegt schon dort.
            compacted.retain(|ev| {
                goes_to_cloud(ev, true)
                    && (self.received_ids.is_empty() || id_key(ev).is_none_or(|k| !self.received_ids.contains(&k)))
            });
            return Ok(compacted);
        }
        // In `seq`-Abschnitten: Fremd-Events darüber gehen nicht hoch und sollen nie alle auf einmal im Speicher liegen.
        let mut out = Vec::new();
        for (lo, hi) in seq_windows(uploaded, max_seq) {
            let page = self.store.events_after(lo, hi).await?;
            out.extend(page.into_iter().filter(|ev| goes_to_cloud(ev, false)));
        }
        Ok(out)
    }

    /// Lädt lokale Änderungen hoch. Nach einem Generationsschnitt (Cursor 0) oder mit
    /// `force_all` geht das ganze, kompaktierte Log hoch, in begrenzten Paketen.
    pub async fn push(&mut self, force_all: bool) -> Result<PushReport, SyncError> {
        let max_seq = self.store.max_seq().await?;
        let uploaded = if force_all || self.state.last_uploaded_seq > max_seq {
            0
        } else {
            self.state.last_uploaded_seq
        };
        let mut report = PushReport { confirmed: true, ..PushReport::default() };
        let full = uploaded == 0;
        let filtered = self.collect_push_events(max_seq, uploaded, &mut report).await?;
        // UI-Zustand weg, Ablage-Filter, ohne lokale Metadaten (und ohne Cloudflare-Echo, außer beim
        // Neuaufbau). Die Regeln des Kerns zuerst: Was ohnehin nicht hochgeht, muss nicht durch den
        // Ablage-Filter (in der PWA: als JSON nach JS und zurück).
        let wire: Vec<WireEvent> = if filtered.is_empty() {
            Vec::new()
        } else {
            prepare_cloud_events(self.store.filter_for_upload(filtered), full)
                .into_iter()
                .map(WireEvent::new)
                .collect()
        };
        if wire.is_empty() {
            self.state.last_uploaded_seq = max_seq;
            self.save().await?;
            return Ok(report);
        }

        self.report("Bereite Notizen vor…", 0, 1);
        let packets = build_packets(&wire, self.limits, &self.key, self.rng.as_ref())?;
        report.packets = packets.len();
        let bodies = upload_bodies(&packets);
        drop(packets);
        let event_count = wire.len();
        let uploaded_ids: Vec<String> = wire.into_iter().filter_map(|ev| id_key_of(ev.id.as_ref())).collect();

        let total: u64 = bodies.iter().map(|b| b.len() as u64).sum();
        let mut done = 0;
        self.report("Übertrage Notizen…", 0, total);
        for body in bodies {
            self.check_stop()?;
            let len = body.len() as u64;
            let res = self.http.send(&self.endpoint.post_events(body)).await?;
            let ack = api::parse_upload(&res, self.state.generation, self.state.last_synced_seq)?;
            match ack.acknowledged_seq {
                None => report.confirmed = false,
                Some(seq) if report.confirmed => {
                    self.state.last_synced_seq = seq;
                    self.save().await?;
                }
                Some(_) => {}
            }
            self.set_usage(ack.usage);
            done += len;
            self.report("Übertrage Notizen…", done, total);
        }
        self.pending_uploaded.extend(uploaded_ids);
        self.state.last_uploaded_seq = max_seq;
        self.save().await?;
        report.uploaded = true;
        report.events = event_count;
        Ok(report)
    }

    async fn list_remote_blobs(&self) -> Result<Vec<String>, SyncError> {
        let mut keys = Vec::new();
        let mut cursor = String::new();
        loop {
            let res = self.http.send(&self.endpoint.list_blobs(&cursor)).await?;
            let (page, next) = api::parse_blob_list(&res)?;
            keys.extend(page);
            if next.is_empty() {
                return Ok(keys);
            }
            cursor = next;
        }
    }

    async fn upload_blobs(&mut self, upload: &[(&str, &str)], report: &mut BlobReport) -> Result<(), SyncError> {
        // Wie in JS: höchstens PARALLEL_TRANSFERS Dateien gleichzeitig unterwegs.
        let total = upload.len() as u64;
        for (i, chunk) in upload.chunks(PARALLEL_TRANSFERS).enumerate() {
            self.check_stop()?;
            self.report("Übertrage Dateien…", (i * PARALLEL_TRANSFERS) as u64, total);
            let mut ready = Vec::with_capacity(chunk.len());
            for &(key, id) in chunk {
                let Some(blob) = self.store.get_blob(id).await? else { continue };
                let name = blob_display_name(&blob.meta, id);
                let enc = encrypt_blob(&self.key, id, Some(&blob.meta), &blob.data, self.rng.as_ref())?;
                if enc.bytes.len() > MAX_BLOB_BYTES {
                    self.oversized.insert(key.to_owned());
                    report.oversized.push(name);
                    continue;
                }
                ready.push((key, id, name, self.endpoint.put_blob(key, &enc.iv, enc.bytes)));
            }
            let http = &self.http;
            let responses = join_all(ready.iter().map(|(.., req)| http.send(req))).await;
            for ((key, id, name, _), res) in ready.into_iter().zip(responses) {
                let res = res?;
                if !res.is_success() {
                    let err = api::response_error(&res, &format!("Blob {id} konnte nicht hochgeladen werden"));
                    // 413 ohne „Quota“: Datei zu groß für den Server – bleibt lokal, blockiert nichts.
                    if err.status() != Some(413) || err.is_quota() {
                        return Err(err);
                    }
                    self.oversized.insert(key.to_owned());
                    report.oversized.push(name);
                    continue;
                }
                self.set_usage(api::usage_header(&res));
                report.uploaded += 1;
            }
        }
        Ok(())
    }

    async fn download_blobs(
        &mut self,
        download: &[&str],
        alive: &BlobAliveChecker,
        report: &mut BlobReport,
    ) -> Result<Vec<String>, SyncError> {
        let mut downloaded_ids = Vec::new();
        // Eine unlesbare Datei hält die übrigen nicht auf; gemeldet wird sie am Ende.
        let mut broken = None;
        let total = download.len() as u64;
        for (i, chunk) in download.chunks(PARALLEL_TRANSFERS).enumerate() {
            self.check_stop()?;
            self.report("Empfange Dateien…", (i * PARALLEL_TRANSFERS) as u64, total);
            let (http, endpoint) = (&self.http, &self.endpoint);
            let responses =
                join_all(chunk.iter().map(|&key| async move { http.send(&endpoint.get_blob(key)).await })).await;
            for (&key, res) in chunk.iter().zip(responses) {
                let res = res?;
                // Zwischen Liste und Abruf gelöscht (ein anderes Gerät hat die Cloud geleert).
                if res.status == 404 {
                    continue;
                }
                if !res.is_success() {
                    return Err(api::response_error(&res, "Blob konnte nicht geladen werden"));
                }
                let iv = res.header("X-Impala-IV").unwrap_or_default();
                let record = match decrypt_blob(&self.key, iv, &res.body) {
                    Ok(record) => record,
                    Err(e) => {
                        broken.get_or_insert(SyncError::from(e));
                        continue;
                    }
                };
                if self.opaque_key(&record.id) != key {
                    broken.get_or_insert(SyncError::Protocol(
                        "Blob-ID stimmt nach Entschlüsselung nicht mit dem Server-Schlüssel überein.".into(),
                    ));
                    continue;
                }
                if !is_sync_blob_id(&record.id) || !alive.is_alive(&record.id) {
                    self.state.ignored_blobs.insert(key.to_owned(), record.id);
                    report.ignored += 1;
                    continue;
                }
                self.store.put_blob(&record.id, LocalBlob { meta: record.meta, data: record.data }).await?;
                downloaded_ids.push(record.id);
                report.downloaded += 1;
            }
        }
        broken.map_or(Ok(downloaded_ids), Err)
    }

    /// Gleicht Dateien ab: fehlende herunter, lebende lokale hoch, verwaiste ignorieren.
    pub async fn sync_blobs(&mut self) -> Result<BlobReport, SyncError> {
        let checked_refs: Vec<String> = self.pending_blob_refs.drain().collect();
        let alive = BlobAliveChecker::new(self.store.page_texts());
        let mut local = Vec::new();
        for id in self.store.blob_ids().await? {
            if is_sync_blob_id(&id) && alive.is_alive(&id) {
                let key = self.opaque_key(&id).to_owned();
                local.push((key, id));
            }
        }
        let remote = self.list_remote_blobs().await?;
        let remote_set: HashSet<&str> = remote.iter().map(String::as_str).collect();
        let mut report = BlobReport::default();

        let upload: Vec<(&str, &str)> = local
            .iter()
            .filter(|(k, _)| !remote_set.contains(k.as_str()) && !self.oversized.contains(k))
            .map(|(k, id)| (k.as_str(), id.as_str()))
            .collect();
        let ignored_before = self.state.ignored_blobs.len();
        // Verworfene erst wieder laden, wenn inzwischen eine Seite auf sie verweist.
        self.state
            .ignored_blobs
            .retain(|k, id| remote_set.contains(k.as_str()) && !(is_sync_blob_id(id) && alive.is_alive(id)));

        let local_keys: HashSet<&str> = local.iter().map(|(k, _)| k.as_str()).collect();
        let download: Vec<&str> = remote
            .iter()
            .map(String::as_str)
            .filter(|&k| !local_keys.contains(k) && !self.state.ignored_blobs.contains_key(k))
            .collect();
        // Erst holen, dann senden: Volle Quota beim Hochladen löst einen Generationsschnitt aus, der
        // auch die Dateien löscht, die hier noch fehlen.
        let downloaded = self.download_blobs(&download, &alive, &mut report).await;

        if !download.is_empty() || self.state.ignored_blobs.len() != ignored_before {
            self.save().await?;
        }
        self.upload_blobs(&upload, &mut report).await?;
        let downloaded_ids = downloaded?;
        self.synced_blob_ids.extend(local.into_iter().map(|(_, id)| id).chain(downloaded_ids).chain(checked_refs));
        Ok(report)
    }

    /// Generationsschnitt (`purgeCloudData`): löscht alle Pakete und Blobs auf dem Server; der
    /// nächste Durchgang lädt den kompaktierten lokalen Stand und alle lebenden Blobs neu hoch.
    pub async fn reset_cloud(&mut self) -> Result<(), SyncError> {
        let res = self.http.send(&self.endpoint.reset()).await?;
        let generation = api::parse_reset(&res)?;
        self.forget_blob_inventory();
        self.clear_cursors(generation.unwrap_or(self.state.generation + 1)).await
    }

    /// Cloud-Kompaktierung (`compactCloudData`): erst vollständig abgleichen – danach ist der
    /// lokale Stand die sichere Quelle –, dann Generationsschnitt und Neuaufbau.
    /// Ob es Zeit dafür ist, sagt [`crate::should_compact_cloud`]. Nur volle Quota darf den Abgleich
    /// davor scheitern lassen: Kam er sonst nicht durch, fehlt hier womöglich etwas, das der Schnitt löscht.
    pub async fn compact_cloud(&mut self) -> Result<CompactReport, SyncError> {
        if let Err(e) = self.run_pass(false).await
            && !e.is_quota()
        {
            return Err(e);
        }
        let before = self.usage.bytes;
        self.reset_cloud().await?;
        let pass = self.run_pass(false).await?;
        let after = self.usage.bytes;
        Ok(CompactReport { before, after, reclaimed: (before - after).max(0.0), pass })
    }
}

/// Zerlegt `(lo, max_seq]` in Fenster der Größe `SCAN_SEQS`.
fn seq_windows(mut lo: u64, max_seq: u64) -> impl Iterator<Item = (u64, u64)> {
    iter::from_fn(move || {
        (lo < max_seq).then(|| {
            let hi = max_seq.min(lo.saturating_add(SCAN_SEQS));
            let win = (lo, hi);
            lo = hi;
            win
        })
    })
}

/// Kein UI-Zustand und (außer beim Neuaufbau) kein Cloudflare-Echo.
fn goes_to_cloud(ev: &Value, include_remote: bool) -> bool {
    !is_ui_state(ev) && (include_remote || should_upload_to(ev, Transport::Cloudflare))
}

/// [`SyncClient::is_uploadable`] ohne Client – für Plattformen, die während eines laufenden
/// Durchgangs fragen.
pub fn is_uploadable(store: &impl SyncStore, ev: &Value) -> bool {
    // Kopiert wird das Event nur, wenn der Ablage-Filter es wirklich sehen muss.
    ev.is_object() && goes_to_cloud(ev, false) && !store.filter_for_upload(vec![ev.clone()]).is_empty()
}

/// Event-ID als Mengenschlüssel; der JSON-Text hält `5` und `"5"` auseinander wie JS-`Set`.
fn id_key(ev: &Value) -> Option<String> {
    id_key_of(ev.get("id"))
}

fn id_key_of(id: Option<&Value>) -> Option<String> {
    id.filter(|id| truthy(Some(id))).map(stringify)
}

fn blob_display_name(meta: &Value, fallback: &str) -> String {
    meta.get("name").filter(|n| truthy(Some(n))).and_then(Value::as_str).unwrap_or(fallback).to_owned()
}

/// Behält die Einträge an `keep` (aufsteigend oder beliebig, ohne Doppelte) in dieser Reihenfolge.
fn pick(mut events: Vec<Value>, keep: &[usize]) -> Vec<Value> {
    if keep.is_sorted_by(|a, b| a < b) {
        let mut iter = keep.iter().copied().peekable();
        let mut idx = 0;
        events.retain(|_| {
            let hit = iter.next_if_eq(&idx).is_some();
            idx += 1;
            hit
        });
        return events;
    }
    let mut slots: Vec<Option<Value>> = events.into_iter().map(Some).collect();
    keep.iter().filter_map(|&i| slots.get_mut(i).and_then(Option::take)).collect()
}

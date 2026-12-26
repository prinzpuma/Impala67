//! Datenmodell (`impala-model`) für die PWA: Der Kern hält den ganzen Zustand, JS liest ihn über
//! gezielte Abfragen (Seitenliste, eine Seite, ein Heft …). Ein-/Ausgabe bleibt in JS: IndexedDB ist
//! asynchron, der Kern synchron. Darum liest JS vorab, was ein Ablauf braucht (Start, Checkpoint,
//! Heft-Bilder), der Kern rechnet damit und meldet die Schreibvorgänge zurück.
//!
//! Werte gehen als JSON-Text über die Grenze (ein Kopiervorgang je Richtung).

use std::collections::HashMap;

use impala_model::command::{self, Command, DeckCommand, Rule, clean_deck_name};
use impala_model::conflict::{self, Conflict, ConflictKind, ImportContext, PageInfo, Resolution, ResolveError, Row};
use impala_model::learning_totals::DayTotals;
use impala_model::query::{page_history, sort_key_of};
use impala_model::search::NoteSearch;
use impala_model::study::StudyOptions;
use impala_model::tree::deck_in_tree;
use impala_model::types::Page;
use impala_model::command::PageSave;
use impala_model::{CheckpointSave, LogEvent, Merge3, Model, merge3, touched};
use impala_sort::SortExt;
use impala_srs::Timestamp;
use impala_storage::{Blob, CheckpointSlot, Error, LogInfo, Object, PartKind, Storage, Write};
use js_sys::Function;
use serde::Serialize;
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

use crate::js::to_js;

/// Fehlertext, wenn ein Ablauf das ganze Log braucht, JS es aber noch nicht geliefert hat.
const NEED_ALL: &str = "need-all-events";

fn parse<T: serde::de::DeserializeOwned>(json: &str) -> Result<T, JsError> {
    serde_json::from_str(json).map_err(|e| JsError::new(&format!("JSON: {e}")))
}

/// Meldung für den Nutzer, warum ein Stapel-Befehl nicht geht.
fn deck_error(rule: Rule) -> JsError {
    match rule {
        Rule::Invalid(text) => JsError::new(&text),
        _ => JsError::new("Den Stapel gibt es nicht mehr."),
    }
}

fn text(v: &impl Serialize) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".into())
}

/// Kennzahlen und daneben ihre Texte.
#[derive(Serialize)]
struct WithTexts {
    #[serde(flatten)]
    stats: impala_model::stats::StatsData,
    texts: impala_model::stats_text::StatsTexts,
}

fn seq_of(v: Option<&Value>) -> u64 {
    impala_storage::js::seq_of(v)
}

fn log_info(v: Option<&Value>) -> LogInfo {
    let v = v.cloned().unwrap_or(Value::Null);
    LogInfo {
        count: seq_of(v.get("count")),
        max_seq: seq_of(v.get("maxSeq")),
        last_event_id: v.get("lastEventId").and_then(Value::as_str).unwrap_or("").to_owned(),
    }
}

fn objects(v: Value) -> Vec<Object> {
    match v {
        Value::Array(a) => {
            a.into_iter().filter_map(|e| if let Value::Object(o) = e { Some(o) } else { None }).collect()
        }
        _ => Vec::new(),
    }
}

fn strings(v: Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.into_iter().filter_map(|e| e.as_str().map(str::to_owned)).collect(),
        _ => Vec::new(),
    }
}

fn is_sorted_by_seq(events: &[Object]) -> bool {
    events.windows(2).all(|w| seq_of(w[0].get("seq")) <= seq_of(w[1].get("seq")))
}

/// Event-Liste, die sich merkt, ob sie aufsteigend nach `seq` geordnet ist (`partition_point`
/// statt O(N)-Scan ab Index 0).
struct EventVec {
    events: Vec<Object>,
    sorted: bool,
}

impl Default for EventVec {
    fn default() -> Self {
        Self { events: Vec::new(), sorted: true }
    }
}

impl EventVec {
    fn from_vec(events: Vec<Object>) -> Self {
        let sorted = is_sorted_by_seq(&events);
        Self { events, sorted }
    }

    fn extend(&mut self, incoming: Vec<Object>) {
        if self.sorted && !incoming.is_empty() {
            let boundary_ok =
                self.events.last().is_none_or(|prev| seq_of(prev.get("seq")) <= seq_of(incoming[0].get("seq")));
            self.sorted = boundary_ok && is_sorted_by_seq(&incoming);
        }
        self.events.extend(incoming);
    }

    fn events_after(&self, after: u64, up_to: Option<u64>, limit: Option<usize>) -> Vec<Object> {
        let limit = limit.unwrap_or(usize::MAX);
        if self.sorted {
            let start = self.events.partition_point(|e| seq_of(e.get("seq")) <= after);
            return self.events[start..]
                .iter()
                .take_while(|e| up_to.is_none_or(|u| seq_of(e.get("seq")) <= u))
                .take(limit)
                .cloned()
                .collect();
        }
        self.events
            .iter()
            .filter(|e| {
                let s = seq_of(e.get("seq"));
                s > after && up_to.is_none_or(|u| s <= u)
            })
            .take(limit)
            .cloned()
            .collect()
    }

    fn event_at(&self, seq: u64) -> Option<Object> {
        if self.sorted {
            let i = self.events.partition_point(|e| seq_of(e.get("seq")) < seq);
            return self.events.get(i).filter(|e| seq_of(e.get("seq")) == seq).cloned();
        }
        self.events.iter().find(|e| seq_of(e.get("seq")) == seq).cloned()
    }
}

/// Liest `maxSeq` aus dem Checkpoint-Kopf ohne das ganze JSON in `Value` zu parsen.
fn peek_max_seq(text: &str) -> Option<u64> {
    // CheckpointRecord schreibt Kopfdaten vor `"state"`: schneller Direkt-Scan für den Regelfall.
    let head_end = text.find("\"state\"").unwrap_or(text.len());
    if let Some(pos) = text[..head_end].find("\"maxSeq\"") {
        let rest = text[pos + 8..head_end].trim_start();
        if let Some(rest) = rest.strip_prefix(':') {
            let rest = rest.trim_start();
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() && rest[digits.len()..].starts_with([',', '}', ' ', '\t', '\r', '\n']) {
                return digits.parse::<u64>().ok();
            }
        }
    }
    #[derive(serde::Deserialize)]
    struct Head {
        #[serde(rename = "maxSeq", default)]
        max_seq: Option<Value>,
    }
    serde_json::from_str::<Head>(text).ok().map(|h| seq_of(h.max_seq.as_ref()))
}

/// Speicher aus vorab gelesenen Teilen. Was fehlt, ist ein Fehler ([`NEED_ALL`] für das Log);
/// Schreibvorgänge werden nur gesammelt.
#[derive(Default)]
struct Prefetched {
    info: LogInfo,
    /// Roh-JSON des Checkpoints: wird beim Start direkt typisiert gelesen (ohne `Value`-Baum).
    checkpoint_json: std::cell::RefCell<Option<String>>,
    boundary: Option<Object>,
    /// Events nach `tail_after` (in `seq`-Reihenfolge).
    tail_after: u64,
    tail: EventVec,
    /// Das ganze Log, falls geliefert.
    all: Option<EventVec>,
    parts: HashMap<(PartKind, String), String>,
    part_hashes: HashMap<PartKind, Vec<String>>,
    writes: Vec<Write>,
}

impl Storage for Prefetched {
    fn events_after(&self, after: u64, up_to: Option<u64>, limit: Option<usize>) -> Result<Vec<Object>, Error> {
        let source = match &self.all {
            Some(all) => all,
            // Auch spätere Startpunkte: `save_checkpoint` liest den Rest in Portionen. Vorher galt
            // nur `after == tail_after` – ab 2000 Events nach dem Checkpoint scheiterte jedes
            // Speichern („need-all-events“), der Rest wuchs und jeder Start spielte mehr nach.
            None if after >= self.tail_after => &self.tail,
            None => return Err(Error::Backend(NEED_ALL.into())),
        };
        Ok(source.events_after(after, up_to, limit))
    }

    /// Nur `loadFinish` liest das ganze Log, einmal: abgeben statt kopieren.
    fn take_all_events(&mut self) -> Result<Vec<Object>, Error> {
        match self.all.take() {
            Some(all) => Ok(all.events),
            None => self.events_after(0, None, None),
        }
    }

    fn event_at(&self, seq: u64) -> Result<Option<Object>, Error> {
        if let Some(all) = &self.all {
            return Ok(all.event_at(seq));
        }
        Ok(self.boundary.clone().filter(|b| seq_of(b.get("seq")) == seq))
    }

    fn log_info(&self) -> Result<LogInfo, Error> {
        Ok(self.info.clone())
    }

    fn blob(&self, _key: &str) -> Result<Option<Blob>, Error> {
        Ok(None)
    }

    fn blob_keys(&self) -> Result<Vec<String>, Error> {
        Ok(Vec::new())
    }

    fn vec(&self, _key: &str) -> Result<Option<Value>, Error> {
        Ok(None)
    }

    fn vecs(&self) -> Result<Vec<(String, Value)>, Error> {
        Ok(Vec::new())
    }

    fn checkpoint(&self, slot: CheckpointSlot) -> Result<Option<Object>, Error> {
        Ok(if slot == CheckpointSlot::Current {
            self.checkpoint_json.borrow_mut().take().and_then(|text| serde_json::from_str::<Object>(&text).ok())
        } else {
            None
        })
    }

    fn checkpoint_json(&self, slot: CheckpointSlot) -> Result<Option<String>, Error> {
        Ok(if slot == CheckpointSlot::Current { self.checkpoint_json.borrow_mut().take() } else { None })
    }

    fn part(&self, kind: PartKind, hash: &str) -> Result<Option<String>, Error> {
        Ok(self.parts.get(&(kind, hash.to_owned())).cloned())
    }

    fn part_hashes(&self, kind: PartKind) -> Result<Vec<String>, Error> {
        Ok(self.part_hashes.get(&kind).cloned().unwrap_or_default())
    }

    fn meta(&self, _key: &str) -> Result<Option<String>, Error> {
        Ok(None)
    }

    fn apply(&mut self, writes: Vec<Write>) -> Result<Vec<u64>, Error> {
        self.writes.extend(writes);
        Ok(Vec::new())
    }
}

/// Seiten ohne `content`: den holt JS einzeln, wenn es ihn liest.
fn record_without(mut o: Object, lazy: &str) -> Value {
    o.remove(lazy);
    Value::Object(o)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HeftMetaJs {
    rev: u64,
    pages: usize,
    ocr_text: String,
    updated: String,
    bytes: usize,
}

/// Der Zustand der App samt Log-Anbindung (eine Instanz je Tab).
#[wasm_bindgen]
pub struct ModelCore {
    pub(crate) m: Model,
    pub(crate) search: NoteSearch,
    pub(crate) day_totals: DayTotals,
    load: Option<Prefetched>,
}

impl Default for ModelCore {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl ModelCore {
    #[wasm_bindgen(constructor)]
    pub fn new() -> ModelCore {
        ModelCore { m: Model::new(), search: NoteSearch::new(), day_totals: DayTotals::default(), load: None }
    }

    // ---- Start ---------------------------------------------------------------------------

    /// Start vorbereiten: `{ info, boundary }` (wie aus IndexedDB gelesen) und der Checkpoint als
    /// JSON-Text. Er liegt als Text in IndexedDB: kein Objekt-Klonen beim Lesen, kein
    /// `JSON.stringify` vor der Übergabe. Unlesbarer Text gilt als fehlender Checkpoint.
    #[wasm_bindgen(js_name = loadBegin)]
    pub fn load_begin(&mut self, meta: &str, checkpoint: Option<String>) -> Result<(), JsError> {
        let meta: Value = parse(meta)?;
        // Ohne Checkpoint gibt es keinen Rest: der Start braucht das ganze Log.
        let (checkpoint_json, tail_after) = match checkpoint {
            Some(text) => match peek_max_seq(&text) {
                Some(seq) => (Some(text), seq),
                None => (None, u64::MAX),
            },
            None => (None, u64::MAX),
        };
        self.load = Some(Prefetched {
            info: log_info(meta.get("info")),
            boundary: meta.get("boundary").and_then(Value::as_object).cloned(),
            checkpoint_json: std::cell::RefCell::new(checkpoint_json),
            tail_after,
            ..Prefetched::default()
        });
        Ok(())
    }

    /// Events nachreichen (JSON-Liste, `seq`-Reihenfolge): `full` = Teil des ganzen Logs, sonst Rest nach dem Checkpoint.
    #[wasm_bindgen(js_name = loadEvents)]
    pub fn load_events(&mut self, json: &str, full: bool) -> Result<(), JsError> {
        let events = objects(parse(json)?);
        let load = self.load.as_mut().ok_or_else(|| JsError::new("loadBegin fehlt"))?;
        if full {
            load.all.get_or_insert_with(EventVec::default).extend(events);
        } else {
            load.tail.extend(events);
        }
        Ok(())
    }

    /// Ein Heft des Checkpoints (JSON-Text unter seinem Hash).
    #[wasm_bindgen(js_name = loadHeftDoc)]
    pub fn load_heft_doc(&mut self, hash: String, json: String) -> Result<(), JsError> {
        let load = self.load.as_mut().ok_or_else(|| JsError::new("loadBegin fehlt"))?;
        load.parts.insert((PartKind::HeftDoc, hash), json);
        Ok(())
    }

    /// Start ausführen. `{ needAll: true }`: das ganze Log nachreichen (`loadEvents(…, true)`) und
    /// erneut aufrufen. Sonst der Bericht samt `clearCheckpoint` (Checkpoint verwerfen, Bilder behalten).
    #[wasm_bindgen(js_name = loadFinish)]
    pub fn load_finish(&mut self, now: &str) -> Result<String, JsError> {
        let mut load = self.load.take().ok_or_else(|| JsError::new("loadBegin fehlt"))?;
        match Model::load(&mut load, now) {
            Ok((model, report)) => {
                self.m = model;
                self.search = NoteSearch::new();
                let clear = load.writes.iter().any(|w| matches!(w, Write::DeleteCheckpoint(_)));
                Ok(json!({
                    "maxSeq": report.max_seq,
                    "maxTime": report.max_time,
                    "count": report.count,
                    "replayed": report.replayed,
                    "checkpointUsed": report.checkpoint_used,
                    "rejectReason": report.reject_reason,
                    "clearCheckpoint": clear,
                })
                .to_string())
            }
            Err(Error::Backend(m)) if m == NEED_ALL && load.all.is_none() => {
                load.writes.clear();
                self.load = Some(load);
                Ok(json!({ "needAll": true }).to_string())
            }
            Err(e) => Err(JsError::new(&e.to_string())),
        }
    }

    // ---- Events ---------------------------------------------------------------------------

    /// Eine eigene Änderung als Log-Event (vor dem Speichern).
    #[wasm_bindgen(js_name = localEvent)]
    pub fn local_event(kind: &str, payload: &str, id: &str, now: &str) -> Result<String, JsError> {
        let payload: Value = if payload.is_empty() { Value::Null } else { parse(payload)? };
        Ok(Value::Object(Model::local_event(kind, payload, id, now).to_object()).to_string())
    }

    /// Text aus dem Editor speichern: `[[art, payload], …]` in Schreibreihenfolge. Fremde Änderungen
    /// seit `base` sind darin zusammengeführt bzw. als Konfliktkopie `copy_id` gesichert.
    #[wasm_bindgen(js_name = pageSave)]
    pub fn page_save(&self, id: String, content: String, base: String, copy_id: String) -> String {
        let save = PageSave { id, title: None, content: Some(content), base, copy_id };
        // Seite inzwischen gelöscht: nichts zu speichern.
        serde_json::json!(save.events(self.m.state()).unwrap_or_default()).to_string()
    }

    /// Eigene, gespeicherte Änderung anwenden. Liefert, was sie berührt hat.
    #[wasm_bindgen(js_name = applyLocal)]
    pub fn apply_local(&mut self, event: &str) -> Result<String, JsError> {
        let ev: Object = parse(event)?;
        let Some(ev) = LogEvent::from_object(&ev) else { return Ok("{}".into()) };
        let probe = ev.clone();
        self.m.apply_local(ev);
        Ok(text(&touched(&probe, self.m.state())))
    }

    /// Bereits gespeicherte Fremd-Events in Zeitreihenfolge anwenden. Liefert je angewandtem
    /// Event `{ i, touched }` (Index in der Eingabe), in Anwendungsreihenfolge.
    #[wasm_bindgen(js_name = applyRemote)]
    pub fn apply_remote(&mut self, events: &str) -> Result<String, JsError> {
        let mut list: Vec<(usize, LogEvent)> = objects(parse(events)?)
            .iter()
            .enumerate()
            .filter_map(|(i, o)| LogEvent::from_object(o).map(|e| (i, e)))
            .collect();
        list.sort_small_by(|a, b| impala_model::order::compare_events(&a.1, &b.1));
        let mut out = Vec::with_capacity(list.len());
        for (i, ev) in list {
            let probe = ev.clone();
            self.m.apply_remote_one(ev);
            out.push(json!({ "i": i, "touched": touched(&probe, self.m.state()) }));
        }
        Ok(Value::Array(out).to_string())
    }

    /// Gerade offener Chat: sein Tab bleibt, auch bevor die Sitzung gespeichert ist.
    #[wasm_bindgen(js_name = setCurrentChatId)]
    pub fn set_current_chat_id(&mut self, id: Option<String>) {
        self.m.current_chat_id = id;
    }

    /// `false`, sobald ein verspätetes Fremd-Event mit neueren Events kollidiert ist: Der laufende
    /// Zustand weicht dann vom sortierten Log ab, bis JS neu lädt.
    #[wasm_bindgen(js_name = replayOrdered)]
    pub fn replay_ordered(&self) -> bool {
        self.m.replay_ordered()
    }

    #[wasm_bindgen(js_name = loadedTime)]
    pub fn loaded_time(&self) -> String {
        self.m.loaded_time().to_owned()
    }

    #[wasm_bindgen(js_name = loadedSeq)]
    pub fn loaded_seq(&self) -> f64 {
        self.m.loaded_seq() as f64
    }

    #[wasm_bindgen(js_name = baseSeq)]
    pub fn base_seq(&self) -> f64 {
        self.m.base_seq() as f64
    }

    // ---- Checkpoint -----------------------------------------------------------------------

    fn save_checkpoint_with(&mut self, meta: &str) -> Result<(&'static str, CheckpointSave, Vec<Write>), JsError> {
        let mut meta: Value = parse(meta)?;
        let mut take = |k: &str| meta.as_object_mut().and_then(|o| o.remove(k));
        let after = take("after").unwrap_or(Value::Null);
        let blob_hashes = take("blobHashes").unwrap_or_default();
        let heft_hashes = take("heftHashes").unwrap_or_default();
        let mut store = Prefetched {
            info: log_info(meta.get("info")),
            tail_after: self.m.base_seq(),
            tail: EventVec::from_vec(objects(after)),
            ..Prefetched::default()
        };
        store.part_hashes.insert(PartKind::HeftBlob, strings(blob_hashes));
        store.part_hashes.insert(PartKind::HeftDoc, strings(heft_hashes));
        let status = self.m.save_checkpoint(&mut store).map_err(|e| JsError::new(&e.to_string()))?;
        let name = match status {
            CheckpointSave::Written => "written",
            CheckpointSave::Unchanged => "unchanged",
            CheckpointSave::OutOfOrder => "out-of-order",
            CheckpointSave::Stale => "stale",
        };
        Ok((name, status, store.writes))
    }

    /// Checkpoint berechnen: `{ info, after, blobHashes, heftHashes }` – `after` sind die Events
    /// nach `baseSeq()` bis `info.maxSeq`, die Hashes die schon gespeicherten Teile. Liefert
    /// `{ status, checkpoint?, blobs?, hefte? }`; bei `written` schreibt JS alles in einer Transaktion
    /// und meldet einen Fehlschlag mit `checkpointNotWritten(Object.keys(blobs))`.
    #[wasm_bindgen(js_name = checkpointSave)]
    pub fn checkpoint_save(&mut self, meta: &str) -> Result<String, JsError> {
        let (name, status, writes) = self.save_checkpoint_with(meta)?;
        let mut out = json!({ "status": name });
        if status == CheckpointSave::Written {
            let (mut blobs, mut hefte) = (Object::new(), Object::new());
            for w in writes {
                match w {
                    Write::PutCheckpoint(_, cp) => {
                        // Text zum Speichern plus die Felder, die JS selbst braucht (db.js, Start).
                        out["checkpointMeta"] = json!({
                            "maxSeq": cp.head.get("maxSeq"),
                            "heftBlobSizes": cp.head.get("heftBlobSizes"),
                            "heftDocHashes": cp.head.get("heftDocHashes"),
                        });
                        out["checkpoint"] = Value::String(cp.into_json());
                    }
                    Write::PutPart(PartKind::HeftBlob, h, d) => {
                        blobs.insert(h, Value::from(d));
                    }
                    Write::PutPart(PartKind::HeftDoc, h, d) => {
                        hefte.insert(h, Value::from(d));
                    }
                    _ => {}
                }
            }
            out["blobs"] = Value::Object(blobs);
            out["hefte"] = Value::Object(hefte);
        }
        Ok(out.to_string())
    }

    /// Wie [`checkpoint_save`](Self::checkpoint_save), liefert aber direkt ein JS-Objekt ohne
    /// zweites JSON-String-Escaping über den großen Checkpoint- und Teil-Texten.
    #[wasm_bindgen(js_name = checkpointSaveJs)]
    pub fn checkpoint_save_js(&mut self, meta: &str) -> Result<JsValue, JsError> {
        let (name, status, writes) = self.save_checkpoint_with(meta)?;
        let out = js_sys::Object::new();
        crate::js::set(&out, "status", name);
        if status == CheckpointSave::Written {
            let (blobs, hefte) = (js_sys::Object::new(), js_sys::Object::new());
            for w in writes {
                match w {
                    Write::PutCheckpoint(_, cp) => {
                        crate::js::set(
                            &out,
                            "checkpointMeta",
                            to_js(&json!({
                                "maxSeq": cp.head.get("maxSeq"),
                                "heftBlobSizes": cp.head.get("heftBlobSizes"),
                                "heftDocHashes": cp.head.get("heftDocHashes"),
                            })),
                        );
                        crate::js::set(&out, "checkpoint", JsValue::from_str(&cp.into_json()));
                    }
                    Write::PutPart(PartKind::HeftBlob, h, d) => {
                        crate::js::set(&blobs, &h, d.as_str());
                    }
                    Write::PutPart(PartKind::HeftDoc, h, d) => {
                        crate::js::set(&hefte, &h, d.as_str());
                    }
                    _ => {}
                }
            }
            crate::js::set(&out, "blobs", blobs);
            crate::js::set(&out, "hefte", hefte);
        }
        Ok(out.into())
    }

    #[wasm_bindgen(js_name = checkpointNotWritten)]
    pub fn checkpoint_not_written(&mut self, dirty: &str) -> Result<(), JsError> {
        self.m.checkpoint_not_written(&strings(parse(dirty)?));
        Ok(())
    }

    // ---- Heft-Bilder ------------------------------------------------------------------------

    #[wasm_bindgen(js_name = hasHeftBlob)]
    pub fn has_heft_blob(&self, hash: &str) -> bool {
        self.m.has_heft_blob(hash)
    }

    /// Bilddaten (dataURL), falls geladen.
    #[wasm_bindgen(js_name = heftBlob)]
    pub fn heft_blob(&self, hash: &str) -> Option<String> {
        self.m.state().hefte.blobs.get(hash).cloned()
    }

    #[wasm_bindgen(js_name = releaseHeftBlobs)]
    pub fn release_heft_blobs(&mut self, keep: &str) -> Result<u32, JsError> {
        Ok(self.m.release_heft_blobs(&strings(parse(keep)?)) as u32)
    }

    /// Von der Kompaktierung verworfene Bilder vergessen (JSON-Liste der Hashes).
    #[wasm_bindgen(js_name = forgetHeftBlobs)]
    pub fn forget_heft_blobs(&mut self, gone: &str) -> Result<u32, JsError> {
        Ok(self.m.forget_heft_blobs(&strings(parse(gone)?)) as u32)
    }

    /// Welche Bilder JS aus dem Checkpoint lesen soll (`targets`: JSON-Liste oder `null` = alle).
    #[wasm_bindgen(js_name = blobsToHydrate)]
    pub fn blobs_to_hydrate(&self, targets: &str) -> Result<String, JsError> {
        let targets: Option<Vec<String>> = parse(targets)?;
        Ok(text(&self.m.blobs_to_hydrate(targets.as_deref())))
    }

    /// Gelesene Bilder übernehmen: `found` aus dem Checkpoint, `recovered` aus dem Log (beide `{ hash: data }`).
    #[wasm_bindgen(js_name = hydrateHeftBlobs)]
    pub fn hydrate_heft_blobs(&mut self, targets: &str, found: &str, recovered: &str) -> Result<(), JsError> {
        let targets: Option<Vec<String>> = parse(targets)?;
        let found: HashMap<String, String> = parse(found)?;
        let recovered: HashMap<String, String> = parse(recovered)?;
        let store = Prefetched {
            parts: found.into_iter().map(|(h, d)| ((PartKind::HeftBlob, h), d)).collect(),
            all: Some(EventVec::from_vec(
                recovered
                    .into_iter()
                    .enumerate()
                    .map(|(i, (hash, data))| {
                        let mut o = Object::new();
                        o.insert("id".into(), Value::from(format!("blob-{i}")));
                        o.insert("seq".into(), Value::from(i + 1));
                        o.insert("type".into(), Value::from("heftBlob"));
                        o.insert("payload".into(), json!({ "hash": hash, "data": data }));
                        o
                    })
                    .collect(),
            )),
            ..Prefetched::default()
        };
        self.m.hydrate_heft_blobs(&store, targets.as_deref()).map_err(|e| JsError::new(&e.to_string()))?;
        Ok(())
    }

    // ---- Lese-Ansichten -------------------------------------------------------------------------

    /// Einträge einer Sammlung als `{ id: Eintrag }` (`ids`: JSON-Liste oder `null` = alle).
    /// Seiten ohne `content`.
    pub fn records(&self, kind: &str, ids: &str) -> Result<String, JsError> {
        let ids: Option<Vec<String>> = parse(ids)?;
        let s = self.m.state();
        fn pick<T>(
            map: &impala_model::JsMap<T>,
            ids: &Option<Vec<String>>,
            f: impl Fn(&T) -> Value,
        ) -> serde_json::Map<String, Value> {
            match ids {
                Some(ids) => ids.iter().filter_map(|id| map.get(id).map(|v| (id.clone(), f(v)))).collect(),
                None => map.iter().map(|(k, v)| (k.clone(), f(v))).collect(),
            }
        }
        let out = match kind {
            "pages" => pick(&s.pages, &ids, |p| record_without(p.to_object(), "content")),
            "cards" => pick(&s.cards, &ids, |c| Value::Object(c.to_object())),
            "grades" => pick(&s.grades, &ids, |c| Value::Object(c.to_object())),
            "learningSessions" => pick(&s.learning_sessions, &ids, |c| Value::Object(c.to_object())),
            "chatSessions" => pick(&s.chat_sessions, &ids, |c| Value::Object(c.to_object())),
            "homeArticles" => pick(&s.home_articles, &ids, |c| Value::Object(c.to_object())),
            "decks" => pick(&s.decks, &ids, |c| Value::Object(c.to_object())),
            "workspaces" => pick(&s.workspaces, &ids, |c| Value::Object(c.to_object())),
            "gnFolders" => pick(&s.gn_folders, &ids, |c| Value::Object(c.to_object())),
            "treeOpen" => pick(&s.tree_open, &ids, |b| Value::Bool(*b)),
            _ => return Err(JsError::new("unbekannte Sammlung")),
        };
        Ok(Value::Object(out).to_string())
    }

    /// Alle Textfelder aller Seiten für die Blob-Prüfung des Syncs (`impala_sync::PageTexts`),
    /// direkt aus dem Zustand statt über die Seiten-Ansichten und JSON.
    #[wasm_bindgen(js_name = pageTexts)]
    pub fn page_texts(&self) -> String {
        let mut texts = impala_sync::PageTexts::default();
        for page in self.m.state().pages.values() {
            page.for_each_text(|t| texts.add_text(t));
        }
        texts.into_text()
    }

    /// Ein Feld eines Eintrags, das [`ModelCore::records`] auslässt (`content`).
    #[wasm_bindgen(js_name = recordField)]
    pub fn record_field(&self, kind: &str, id: &str, key: &str) -> JsValue {
        let page = if kind == "pages" { self.m.state().pages.get(id) } else { None };
        // Der Seiteninhalt (häufigster Fall, oft groß) direkt, ohne Zwischenkopie als JSON-Wert.
        if let ("content", Some(text)) = (key, page.and_then(|p| p.content.as_deref())) {
            return JsValue::from_str(text);
        }
        let v = page.and_then(|p| p.get(key));
        match v {
            Some(Value::String(t)) => JsValue::from_str(&t),
            Some(v) => to_js(&v),
            None => JsValue::UNDEFINED,
        }
    }

    pub fn settings(&self) -> String {
        text(&self.m.state().settings)
    }

    pub fn reviews(&self) -> String {
        text(&self.m.state().reviews)
    }

    pub fn telemetry(&self) -> String {
        text(&self.m.state().telemetry)
    }

    /// `{ tabs, activeTabId }` wie gespeichert.
    pub fn tabs(&self) -> String {
        let s = self.m.state();
        json!({ "tabs": s.tabs, "activeTabId": s.active_tab_id }).to_string()
    }

    // ---- Hefte ------------------------------------------------------------------------------

    /// Seiten-IDs aller Hefte mit Inhalt.
    #[wasm_bindgen(js_name = heftIds)]
    pub fn heft_ids(&self) -> String {
        text(&self.m.state().hefte.ids().collect::<Vec<_>>())
    }

    /// Ein ganzes Heft (`{ v, rev, pages }`).
    #[wasm_bindgen(js_name = heftDoc)]
    pub fn heft_doc(&self, page_id: &str) -> Option<String> {
        self.m.state().hefte.get(page_id).map(|d| text(&impala_heft::doc::DocView(d)))
    }

    /// Wie [`Self::heft_doc`], aber ohne die Striche der Seiten (schnelles Öffnen; Seiten einzeln nachladen).
    #[wasm_bindgen(js_name = heftHeads)]
    pub fn heft_heads(&self, page_id: &str) -> Option<String> {
        self.m.state().hefte.get(page_id).map(|d| text(&impala_heft::doc::HeadsView(d)))
    }

    /// Operationen, die seitenfüllende Bilder älterer Importe zum Seitenhintergrund machen
    /// (`null`, wenn nichts zu tun ist).
    #[wasm_bindgen(js_name = heftAdoptBackgroundOps)]
    pub fn heft_adopt_background_ops(&self, page_id: &str) -> Option<String> {
        let ops = impala_heft::background::adopt_background_ops(self.m.state().hefte.get(page_id)?);
        (!ops.is_empty()).then(|| text(&ops))
    }

    /// Eine Heftseite nach Position.
    #[wasm_bindgen(js_name = heftPage)]
    pub fn heft_page(&self, page_id: &str, index: usize) -> Option<String> {
        self.m.state().hefte.get(page_id)?.pages.get(index).map(|p| text(&impala_heft::doc::PageView(p)))
    }

    /// Schatten des gespeicherten Hefts (Diff-Basis des Editors), direkt aus dem Kern.
    #[wasm_bindgen(js_name = heftShadow)]
    pub fn heft_shadow(&self, page_id: &str) -> Option<crate::heft::HeftShadow> {
        let doc = self.m.state().hefte.get(page_id)?;
        Some(crate::heft::HeftShadow(impala_heft::Shadow::of(doc)))
    }

    /// Eine Heftseite nach ihrer ID.
    #[wasm_bindgen(js_name = heftPageById)]
    pub fn heft_page_by_id(&self, page_id: &str, key: &str) -> Option<String> {
        self.m.state().hefte.get(page_id)?.page(key).map(|p| text(&impala_heft::doc::PageView(p)))
    }

    /// IDs der Heftseiten in Reihenfolge (`null` ohne Heft).
    #[wasm_bindgen(js_name = heftPageIds)]
    pub fn heft_page_ids(&self, page_id: &str) -> Option<String> {
        let doc = self.m.state().hefte.get(page_id)?;
        Some(text(&doc.pages.iter().map(|p| p.id.as_str()).collect::<Vec<_>>()))
    }

    /// Kennzahlen (`{ rev, pages, ocrText, updated, bytes }`).
    #[wasm_bindgen(js_name = heftMeta)]
    pub fn heft_meta(&self, page_id: &str) -> Option<String> {
        let m = self.m.heft_meta(page_id)?;
        Some(text(&HeftMetaJs { rev: m.rev, pages: m.pages, ocr_text: m.ocr_text, updated: m.updated, bytes: m.bytes }))
    }

    /// Bildreferenzen aller Hefte (sortiert, ohne Doppelte): was die Kompaktierung behalten muss.
    #[wasm_bindgen(js_name = heftLiveBlobs)]
    pub fn heft_live_blobs(&self) -> String {
        text(&self.m.state().hefte.referenced_blobs())
    }

    /// Bildreferenzen eines Hefts.
    #[wasm_bindgen(js_name = heftImageRefs)]
    pub fn heft_image_refs(&self, page_id: &str) -> String {
        let refs: Vec<&str> = self
            .m
            .state()
            .hefte
            .get(page_id)
            .into_iter()
            .flat_map(|d| d.pages.iter())
            .flat_map(|p| p.all_images())
            .filter_map(|i| i.r#ref.as_deref())
            .filter(|r| !r.is_empty())
            .collect();
        text(&refs)
    }

    /// Offene Scan-Aufgaben aller Hefte (Bilder ohne erkannten Text, [`impala_heft::ocr::open_scans`]):
    /// `[{ pageId, pageIdx, pageKey, imageId }]`.
    #[wasm_bindgen(js_name = heftOpenScans)]
    pub fn heft_open_scans(&self) -> String {
        let hefte = self.m.state().hefte.iter();
        let out: Vec<Value> = hefte
            .flat_map(|(id, doc)| doc.pages.iter().enumerate().map(move |(i, page)| (id, i, page)))
            .flat_map(|(id, i, page)| {
                impala_heft::ocr::open_scans(page)
                    .map(move |im| json!({ "pageId": id, "pageIdx": i, "pageKey": page.id, "imageId": im.id }))
            })
            .collect();
        Value::Array(out).to_string()
    }

    /// Heft mit noch nicht gespeicherten Operationen (ändert nichts).
    #[wasm_bindgen(js_name = heftPreview)]
    pub fn heft_preview(&self, page_id: &str, ops: &str) -> Result<Option<String>, JsError> {
        Ok(self.m.heft_preview(page_id, parse(ops)?).map(|d| text(&d)))
    }

    // ---- Abfragen (Ergebnis: IDs) -----------------------------------------------------------------

    #[wasm_bindgen(js_name = favoritePages)]
    pub fn favorite_pages(&self) -> String {
        ids_of(self.m.state().favorite_pages())
    }

    #[wasm_bindgen(js_name = activePages)]
    pub fn active_pages(&self) -> String {
        ids_of(self.m.state().active_pages())
    }

    #[wasm_bindgen(js_name = trashedPages)]
    pub fn trashed_pages(&self) -> String {
        ids_of(self.m.state().trashed_pages())
    }

    #[wasm_bindgen(js_name = archivedPages)]
    pub fn archived_pages(&self) -> String {
        ids_of(self.m.state().archived_pages())
    }

    #[wasm_bindgen(js_name = archivedPageRoots)]
    pub fn archived_page_roots(&self) -> String {
        ids_of(self.m.state().archived_page_roots())
    }

    #[wasm_bindgen(js_name = childPagesOf)]
    pub fn child_pages_of(&self, id: Option<String>) -> String {
        ids_of(self.m.state().child_pages_of(id.as_deref()))
    }

    /// Seite samt Unterseiten duplizieren (`impala_model::duplicate`): `{ id, payloads }` mit den
    /// `pageCreate`-Payloads (Eltern zuerst) oder `null`. `new_id` liefert neue Seiten-IDs (`U.uid`).
    #[wasm_bindgen(js_name = duplicatePagePlan)]
    pub fn duplicate_page_plan(
        &self,
        id: &str,
        new_parent: Option<String>,
        workspace: Option<String>,
        new_id: &Function,
    ) -> String {
        let mut next = || new_id.call0(&JsValue::NULL).ok().and_then(|v| v.as_string()).unwrap_or_default();
        let plan = impala_model::duplicate::duplicate_page(
            self.m.state(),
            id,
            new_parent.as_deref().filter(|p| !p.is_empty()),
            workspace.as_deref(),
            &mut next,
        );
        text(&plan.map(|(root, payloads)| json!({ "id": root, "payloads": payloads })))
    }

    /// Was [`ModelCore::markdown_export`] vorab braucht: `{ files, hefte }` (IDs der Dateien bzw. der Hefte,
    /// die als PDF hineinkommen).
    #[wasm_bindgen(js_name = markdownExportNeeds)]
    pub fn markdown_export_needs(&self, workspace: &str) -> String {
        use impala_model::markdown_export::{file_ids, heft_ids};
        let state = self.m.state();
        text(&json!({ "files": file_ids(state, workspace), "hefte": heft_ids(state, workspace) }))
    }

    /// Notizen eines Arbeitsbereichs als Dateien für ein ZIP: `[{ path, text | file | heft }]`. `files`:
    /// `{ id: { name, mime } }` der vorhandenen Dateien (JSON), `hefte`: IDs mit fertigem PDF.
    #[wasm_bindgen(js_name = markdownExport)]
    pub fn markdown_export(&self, workspace: &str, files: &str, hefte: Vec<String>) -> Result<String, JsError> {
        use impala_model::markdown_export::{FileInfo, Source, workspace_entries};
        let files: HashMap<String, Value> = parse(files)?;
        let info = |id: &str| {
            let field = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
            files.get(id).map(|v| FileInfo { name: field(v, "name"), mime: field(v, "mime") })
        };
        let entries = workspace_entries(self.m.state(), workspace, &info, &|id| hefte.iter().any(|h| h == id));
        let list = entries.into_iter().map(|e| match e.source {
            Source::Text(text) => json!({ "path": e.path, "text": text }),
            Source::File(id) => json!({ "path": e.path, "file": id }),
            Source::Heft(id) => json!({ "path": e.path, "heft": id }),
        });
        Ok(text(&list.collect::<Vec<_>>()))
    }

    #[wasm_bindgen(js_name = childrenOf)]
    pub fn children_of(&self, id: Option<String>, workspace: Option<String>, current: Option<String>) -> String {
        ids_of(self.m.state().children_of(id.as_deref(), workspace.as_deref(), current.as_deref()))
    }

    /// Kinderlisten aller Knoten auf einmal: `[[Eltern-ID ("" = Wurzel), Workspace, [IDs]], …]`.
    #[wasm_bindgen(js_name = childrenIndex)]
    pub fn children_index(&self) -> String {
        let index = self.m.state().sidebar_children();
        let list: Vec<(&str, &str, Vec<&str>)> = index
            .into_iter()
            .map(|((parent, ws), kids)| (parent, ws, kids.into_iter().map(Page::id).collect()))
            .collect();
        text(&list)
    }

    #[wasm_bindgen(js_name = childWorkspace)]
    pub fn child_workspace(&self, id: Option<String>, workspace: Option<String>, current: Option<String>) -> String {
        self.m.state().child_workspace(id.as_deref(), workspace.as_deref(), current.as_deref()).to_owned()
    }

    #[wasm_bindgen(js_name = ancestorsOf)]
    pub fn ancestors_of(&self, id: &str) -> String {
        ids_of(self.m.state().ancestors_of(id))
    }

    #[wasm_bindgen(js_name = pageSubtree)]
    pub fn page_subtree(&self, id: &str) -> String {
        text(&self.m.state().page_subtree(id))
    }

    #[wasm_bindgen(js_name = pageInTree)]
    pub fn page_in_tree(&self, page: Option<String>, root: &str) -> bool {
        self.m.state().page_in_tree(page.as_deref(), root)
    }

    #[wasm_bindgen(js_name = isPageArchived)]
    pub fn is_page_archived(&self, id: &str) -> bool {
        self.m.state().is_page_archived(id)
    }

    /// `[[titel, id], …]` – erste nicht gelöschte Seite je Titel.
    #[wasm_bindgen(js_name = pagesByTitle)]
    pub fn pages_by_title(&self) -> String {
        let pairs: Vec<(&str, &str)> = self.m.state().pages_by_title().into_iter().map(|(t, p)| (t, p.id())).collect();
        text(&pairs)
    }

    #[wasm_bindgen(js_name = findPage)]
    pub fn find_page(&self, title: &str, include_archived: bool) -> Option<String> {
        self.m.state().find_page(title, include_archived).map(|p| p.id().to_owned())
    }

    /// Anzeigename für die KI: Titel, bei mehrfach vorhandenem Titel als Pfad „Ordner/Titel“.
    #[wasm_bindgen(js_name = pageLabel)]
    pub fn page_label(&self, id: &str) -> String {
        let state = self.m.state();
        state.pages.get(id).map(|p| state.page_label(p)).unwrap_or_default()
    }

    #[wasm_bindgen(js_name = backlinksOf)]
    pub fn backlinks_of(&mut self, id: &str) -> String {
        text(&self.search.backlinks(&self.m, id))
    }

    #[wasm_bindgen(js_name = sortKeyOf)]
    pub fn sort_key(&self, id: &str) -> f64 {
        self.m.state().pages.get(id).map_or(0.0, sort_key_of)
    }

    #[wasm_bindgen(js_name = activeCards)]
    pub fn active_cards(&self) -> String {
        card_ids(self.m.state().active_cards())
    }

    #[wasm_bindgen(js_name = trashedCards)]
    pub fn trashed_cards(&self) -> String {
        card_ids(self.m.state().trashed_cards())
    }

    #[wasm_bindgen(js_name = orphanArchivedCards)]
    pub fn orphan_archived_cards(&self) -> String {
        card_ids(self.m.state().orphan_archived_cards())
    }

    #[wasm_bindgen(js_name = orphanTrashedCards)]
    pub fn orphan_trashed_cards(&self) -> String {
        card_ids(self.m.state().orphan_trashed_cards())
    }

    #[wasm_bindgen(js_name = archivedDeckRoots)]
    pub fn archived_deck_roots(&self) -> String {
        text(&self.m.state().archived_deck_roots())
    }

    #[wasm_bindgen(js_name = trashedDeckRoots)]
    pub fn trashed_deck_roots(&self) -> String {
        text(&self.m.state().trashed_deck_roots())
    }

    #[wasm_bindgen(js_name = isDeckArchived)]
    pub fn is_deck_archived(&self, name: &str) -> bool {
        self.m.state().is_deck_archived(name)
    }

    #[wasm_bindgen(js_name = activeDeckNames)]
    pub fn active_deck_names(&self, extra_name: Option<String>) -> String {
        text(&self.m.state().active_deck_names(extra_name.as_deref().filter(|s| !s.is_empty())))
    }

    /// Karteikarten-Übersicht `{ today, decks }`; Zeiten wie bei `studySnapshot`.
    /// `portion`: Ziel für heute („Noch 10“), sonst gilt die Einstellung.
    #[wasm_bindgen(js_name = cardsOverview)]
    pub fn cards_overview(
        &self,
        collapsed_json: &str,
        now: f64,
        day_start: f64,
        day_end: f64,
        overlearn_lock: bool,
        portion: Option<f64>,
    ) -> String {
        let collapsed = parse::<Vec<String>>(collapsed_json).unwrap_or_default().into_iter().collect();
        let o = StudyOptions {
            deck: None,
            now: Timestamp(now as i64),
            day_start: Timestamp(day_start as i64),
            day_end: Timestamp(day_end as i64),
            mix: false,
            overlearn_lock,
            portion: self.portion(portion),
        };
        text(&self.m.state().cards_overview(&o, &collapsed))
    }

    /// Wissensgraph als Landkarte (`impala_karte::Map`); `null` ohne Analyse bzw. ohne Seiten.
    #[wasm_bindgen(js_name = topicMap)]
    pub fn topic_map(&self, now: f64) -> String {
        text(&impala_karte::topic_map(self.m.state(), now as i64))
    }

    #[wasm_bindgen(js_name = pageMap)]
    pub fn page_map(&self) -> String {
        text(&impala_karte::page_map(self.m.state()))
    }

    /// IDs der heute (seit `day_start`) gelernten Karten eines Stapels samt Unterstapeln.
    #[wasm_bindgen(js_name = learnedToday)]
    pub fn learned_today(&self, deck: Option<String>, day_start: f64) -> String {
        let deck = deck.as_deref().filter(|d| !d.is_empty());
        card_ids(self.m.state().learned_today(deck, Timestamp(day_start as i64)))
    }

    #[wasm_bindgen(js_name = isCardArchived)]
    pub fn is_card_archived(&self, id: &str) -> bool {
        let s = self.m.state();
        s.cards.get(id).is_some_and(|c| s.is_card_archived(c))
    }

    /// Prüft den neuen Namen eines Stapels (Umbenennen, Verschieben) nach den Regeln der nativen Apps und
    /// liefert ihn bereinigt; Fehler mit Meldung für den Nutzer, etwa wenn der Name vergeben ist.
    #[wasm_bindgen(js_name = checkDeckRename)]
    pub fn check_deck_rename(&self, from: &str, to: &str) -> Result<String, JsError> {
        let to = clean_deck_name(to).map_err(deck_error)?;
        DeckCommand::Rename { from: from.to_owned(), to: to.clone() }.event(self.m.state()).map_err(deck_error)?;
        Ok(to)
    }

    /// Stapel anlegen: `{ name, events }` mit bereinigtem Namen. `for_card`: Ziel einer Karte; ein schon
    /// vorhandener Name gilt dann genau so, und aus dem Papierkorb kommt nur der Stapel selbst zurück.
    #[wasm_bindgen(js_name = createDeck)]
    pub fn create_deck(&self, raw: &str, for_card: bool) -> Result<String, JsError> {
        let state = self.m.state();
        let known = for_card && (state.decks.get(raw).is_some() || state.cards.values().any(|c| c.deck_name() == raw));
        let name = if known { raw.to_owned() } else { clean_deck_name(raw).map_err(deck_error)? };
        let command = match for_card {
            true => DeckCommand::Ensure { name: name.clone() },
            false => DeckCommand::Create { name: name.clone() },
        };
        let events: Vec<_> = command.event(state).map_err(deck_error)?.into_iter().collect();
        Ok(text(&json!({ "name": name, "events": events })))
    }

    /// Events zum endgültigen Löschen eines Stapels im Papierkorb: `[[Art, Payload], …]`.
    #[wasm_bindgen(js_name = purgeDeck)]
    pub fn purge_deck(&self, name: &str) -> Result<String, JsError> {
        Ok(text(&command::purge_deck(self.m.state(), name).map_err(deck_error)?))
    }

    /// Events zum Leeren des Karten-Papierkorbs (Stapel und einzelne Karten): `[[Art, Payload], …]`.
    #[wasm_bindgen(js_name = emptyCardTrash)]
    pub fn empty_card_trash(&self) -> String {
        text(&command::empty_card_trash(self.m.state()).events)
    }

    #[wasm_bindgen(js_name = deckConf)]
    pub fn deck_conf(&self, deck: &str) -> String {
        text(&self.m.state().deck_conf(deck).0)
    }

    /// Lernwarteschlange; Zeiten in ms seit 1970 (lokale Tagesgrenzen rechnet JS).
    #[wasm_bindgen(js_name = studySnapshot)]
    #[allow(clippy::too_many_arguments)] // Zahlen aus JS, einzeln übergeben
    pub fn study_snapshot(
        &self,
        deck: Option<String>,
        now: f64,
        day_start: f64,
        day_end: f64,
        mix: bool,
        overlearn_lock: bool,
        portion: Option<f64>,
    ) -> String {
        let o = StudyOptions {
            deck: deck.as_deref().filter(|d| !d.is_empty()),
            now: Timestamp(now as i64),
            day_start: Timestamp(day_start as i64),
            day_end: Timestamp(day_end as i64),
            mix,
            overlearn_lock,
            portion: self.portion(portion),
        };
        let s = self.m.state().study_snapshot(&o);
        json!({
            "dueNow": s.due_now,
            "learnDue": s.learn_due,
            "learnWaiting": s.learn_waiting,
            "learnLaterToday": s.learn_later_today,
            "reviewsDue": s.reviews_due,
            "newDue": s.new_due,
            "counts": {
                "learn": s.counts.learn,
                "learnNow": s.counts.learn_now,
                "learnWaiting": s.counts.learn_waiting,
                "review": s.counts.review,
                "neu": s.counts.new,
                "total": s.counts.total,
            },
            "nextLearnAt": s.next_learn_at,
            "lockedAhead": s.locked_ahead,
            "heldBack": s.held_back,
            "done": s.done,
            "finishedForNow": s.finished_for_now,
            "available": s.available,
        })
        .to_string()
    }

    /// Statistik-Kennzahlen samt Texten der Seite: `{ …, texts }` (`anki-stats.js`).
    #[wasm_bindgen(js_name = learningStats)]
    pub fn learning_stats(&self, deck: Option<String>, now: f64, think_ms: Option<f64>) -> String {
        let now_ts = Timestamp::from_millis(now as i64);
        let zone = crate::js::browser_zone();
        let options = impala_model::stats::StatsOptions {
            deck: deck.as_deref().filter(|d| !d.is_empty()),
            now: now_ts,
            zone: &zone,
            think_ms: think_ms.map(|ms| ms as i64),
        };
        let stats = self.m.state().learning_stats(&options);
        let texts = impala_model::stats_text::stats_texts(&stats, now_ts, &zone);
        text(&WithTexts { stats, texts })
    }

    /// Denkzeit-Median aus der Telemetrie (`telemetrie.js` `thinkMedian`).
    #[wasm_bindgen(js_name = thinkMedian)]
    pub fn think_median(&self) -> f64 {
        self.m.state().think_median() as f64
    }

    /// Seitensuche: `[{ id, score, terms, snippet }]`.
    #[wasm_bindgen(js_name = searchNotes)]
    pub fn search_notes(&mut self, query: &str, include_archived: bool) -> String {
        let hits = self.search.search(&self.m, query, include_archived);
        let out: Vec<Value> = hits
            .into_iter()
            .map(|h| json!({ "id": h.id, "score": h.score, "terms": h.terms, "snippet": h.snippet }))
            .collect();
        Value::Array(out).to_string()
    }

    /// Nur die Seitentexte des Index vorbereiten (reicht für `backlinksOf`), höchstens `limit` Seiten je
    /// Aufruf; `true`: fertig.
    #[wasm_bindgen(js_name = warmNotes)]
    pub fn warm_notes(&mut self, limit: usize) -> bool {
        self.search.refresh_some(&self.m, limit)
    }

    /// Suchindex vorbereiten, höchstens `limit` Seiten je Aufruf; `true`: fertig.
    #[wasm_bindgen(js_name = warmSearch)]
    pub fn warm_search(&mut self, limit: usize) -> bool {
        self.search.warm(&self.m, limit)
    }

    // ---- Migration --------------------------------------------------------------------------

    /// Fehlende Texte eines gespeicherten Konflikts aus dem Zustand ergänzen.
    #[wasm_bindgen(js_name = conflictWithTexts)]
    pub fn conflict_with_texts(&self, conflict: &str) -> Result<String, JsError> {
        let c = Conflict::from_object(parse(conflict)?);
        Ok(Value::Object(c.with_texts_from(self.m.state()).to_object()).to_string())
    }

    /// Events einer Entscheidung: `{ events: [[type, payload], …] }` oder `{ error }`
    /// (`copy-missing`, `loser-missing`; dann ist nichts zu tun).
    #[wasm_bindgen(js_name = conflictResolve)]
    pub fn conflict_resolve(&self, conflict: &str, action: &str) -> Result<String, JsError> {
        let c = Conflict::from_object(parse(conflict)?);
        let how = Resolution::parse(action).ok_or_else(|| JsError::new("unbekannte Entscheidung"))?;
        Ok(match c.resolve(self.m.state(), how) {
            Ok(events) => json!({ "events": events }),
            Err(ResolveError::CopyMissing) => json!({ "error": "copy-missing" }),
            Err(ResolveError::LoserMissing) => json!({ "error": "loser-missing" }),
        }
        .to_string())
    }

    /// Konflikt-Prüfung eines Imports. `fresh`: neue Fremd-Events; `local`: lokale Events nach
    /// `unsyncedAfterSeq` (mehr braucht die Prüfung nicht); `history`: das ganze Log oder `null`.
    /// `{ needHistory: true }`: mit dem ganzen Log erneut aufrufen. Sonst `{ added, conflicts, merged }`
    /// (`added`: abgeleitete Events, die an `fresh` angehängt werden).
    #[wasm_bindgen(js_name = importConflicts)]
    #[allow(clippy::too_many_arguments)]
    pub fn import_conflicts(
        &self,
        fresh: &str,
        local: &str,
        unsynced_after_seq: f64,
        history: Option<String>,
        known: &Function,
        now: &Function,
    ) -> Result<String, JsError> {
        let local = objects(parse(local)?);
        let after_u64 = unsynced_after_seq.max(0.0) as u64;
        if !local.iter().any(|e| conflict::is_local_only(e, after_u64)) {
            return Ok(r#"{"added":[],"conflicts":[],"merged":[]}"#.to_owned());
        }
        let mut fresh = objects(parse(fresh)?);
        let before = fresh.len();
        let mut history: Option<Vec<Object>> = match history {
            Some(h) => Some(objects(parse(&h)?)),
            None => None,
        };
        let mut missing = false;
        let mut get_history = || match history.take() {
            Some(h) => h,
            None => {
                missing = true;
                Vec::new()
            }
        };
        let known_fn = |id: &str| known.call1(&JsValue::NULL, &JsValue::from_str(id)).is_ok_and(|v| v.is_truthy());
        let state = self.m.state();
        let page_info = |id: &str| -> Option<PageInfo> { state.page_info(id) };
        let mut now_fn = || now.call0(&JsValue::NULL).ok().and_then(|v| v.as_string()).unwrap_or_default();
        let res = conflict::detect_import_conflicts(
            &mut fresh,
            ImportContext {
                local: &local,
                unsynced_after_seq: after_u64,
                known: &known_fn,
                history: &mut get_history,
                page_info: &page_info,
                now: &mut now_fn,
            },
        );
        if missing {
            return Ok(json!({ "needHistory": true }).to_string());
        }
        let added: Vec<Value> = fresh.into_iter().skip(before).map(Value::Object).collect();
        let conflicts: Vec<Value> = res.conflicts.iter().map(|c| Value::Object(c.to_object())).collect();
        Ok(json!({ "added": added, "conflicts": conflicts, "merged": res.merged }).to_string())
    }
}

fn ids_of(pages: Vec<&Page>) -> String {
    text(&pages.into_iter().map(Page::id).collect::<Vec<_>>())
}

fn card_ids(cards: Vec<&impala_model::Card>) -> String {
    text(&cards.into_iter().map(impala_model::Card::id).collect::<Vec<_>>())
}

/// Liegt der Stapel `deck` im Teilbaum `root` (`"Eltern::Kind"`)?
#[wasm_bindgen(js_name = deckInTree)]
pub fn deck_in_tree_js(deck: &str, root: &str) -> bool {
    deck_in_tree(deck, root)
}

/// Letzter Namensteil eines Stapels („Mathe::Analysis“ → „Analysis“).
#[wasm_bindgen(js_name = deckLabel)]
pub fn deck_label_js(name: &str) -> String {
    impala_model::tree::deck_label(name).to_owned()
}

/// Elternteil eines Stapels („Mathe::Analysis“ → "Mathe", "Mathe" → undefined/null).
#[wasm_bindgen(js_name = deckParent)]
pub fn deck_parent_js(name: &str) -> Option<String> {
    impala_model::tree::deck_parent(name).map(str::to_owned)
}

/// Seitenverlauf aus dem Log (`[{ t, title, content }]`).
#[wasm_bindgen(js_name = pageHistory)]
pub fn page_history_js(events: &str, id: &str) -> Result<String, JsError> {
    let events: Vec<LogEvent> = objects(parse(events)?).iter().filter_map(LogEvent::from_object).collect();
    let out: Vec<Value> = page_history(events, id)
        .into_iter()
        .map(|v| json!({ "t": v.t, "title": v.title, "content": v.content }))
        .collect();
    Ok(Value::Array(out).to_string())
}

/// Drei-Wege-Abgleich eines Textes: `{ ok: true, text }` oder `{ ok: false }`.
#[wasm_bindgen(js_name = merge3)]
pub fn merge3_js(base: &str, mine: &str, theirs: &str) -> String {
    match merge3(base, mine, theirs) {
        Merge3::Merged { text, .. } => json!({ "ok": true, "text": text }).to_string(),
        _ => json!({ "ok": false }).to_string(),
    }
}

/// Art, Titel, Zeit, Entscheidungen und Schlüssel eines Konflikts für den Dialog.
#[wasm_bindgen(js_name = conflictInfo)]
pub fn conflict_info(conflict: &str) -> Result<String, JsError> {
    let c = Conflict::from_object(parse(conflict)?);
    let kind = match c.kind() {
        ConflictKind::Both => "both",
        ConflictKind::Delete => "delete",
    };
    let choices: Vec<Value> = impala_model::conflict_text::labelled_choices(&c)
        .iter()
        .map(|ch| {
            let t = ch.text;
            json!({ "action": ch.resolution.as_str(), "recommended": ch.recommended, "title": t.title, "sub": t.sub, "badge": t.badge })
        })
        .collect();
    Ok(json!({
        "kind": kind,
        "kindLabel": impala_model::conflict_text::kind_label(&c),
        "explain": impala_model::conflict_text::explain(&c),
        "title": c.display_title(),
        "time": c.time(),
        "choices": choices,
        "recommended": c.recommended().map(Resolution::as_str),
        "key": c.key(),
    })
    .to_string())
}

/// Titel ohne Konflikt-Präfixe und Zeitstempel.
#[wasm_bindgen(js_name = conflictTitle)]
pub fn conflict_title_js(title: &str) -> String {
    conflict::conflict_title(title)
}

/// Zeilen-Diff `[{ type: "same"|"add"|"del", text }]` (Änderungsvorschau im Chat).
#[wasm_bindgen(js_name = diffLines)]
pub fn diff_lines_js(a: &str, b: &str) -> String {
    serde_json::to_string(&conflict::diff_lines(a, b)).unwrap_or_else(|_| "[]".into())
}

/// Zweispaltiger Vergleich zweier Fassungen: `[{ left, right, changed, start } | { gap }]`, `null`
/// bei zu großer abweichender Mitte.
#[wasm_bindgen(js_name = conflictDiffRows)]
pub fn conflict_diff_rows(left: &str, right: &str) -> String {
    let Some(diff) = conflict::conflict_diff(left, right) else { return "null".into() };
    let rows: Vec<Value> = conflict::align_diff_rows(&diff)
        .into_iter()
        .map(|r| match r {
            Row::Line { left, right, changed, start } => {
                json!({ "left": left, "right": right, "changed": changed, "start": start })
            }
            Row::Gap(n) => json!({ "gap": n }),
        })
        .collect();
    Value::Array(rows).to_string()
}

#[wasm_bindgen]
impl ModelCore {
    #[wasm_bindgen(js_name = libraryNotionTree)]
    pub fn library_notion_tree(&self, smart: Option<String>, tag: Option<String>, query: &str) -> String {
        text(&impala_model::library::notion_tree(self.m.state(), smart.as_deref(), tag.as_deref(), query))
    }

    #[wasm_bindgen(js_name = libraryArchiveTree)]
    pub fn library_archive_tree(&self, type_filter: &str, query: &str) -> String {
        text(&impala_model::library::archive_tree(self.m.state(), type_filter, query))
    }

    #[wasm_bindgen(js_name = libraryGnShelf)]
    pub fn library_gn_shelf(&self, folder_id: Option<String>, filter: &str, query: &str) -> String {
        text(&impala_model::library::gn_shelf(self.m.state(), folder_id.as_deref(), filter, query))
    }

    #[wasm_bindgen(js_name = gnFolderDirectCount)]
    pub fn gn_folder_direct_count_js(&self, folder_id: &str) -> u32 {
        impala_model::library::gn_folder_direct_count(self.m.state(), folder_id) as u32
    }
}

#[wasm_bindgen(js_name = defaultCover)]
pub fn default_cover_js(title: &str, id: &str) -> String {
    impala_model::library::default_cover(title, id).to_owned()
}

/// Cover eines Hefts im Regal: `{ hue, saturation, lightness, pattern, band }`.
#[wasm_bindgen(js_name = coverLook)]
pub fn cover_look_js(id: &str, title: &str, cover: &str) -> JsValue {
    let l = impala_model::library::cover_look(id, title, cover);
    to_js(&json!({
        "hue": l.hue, "saturation": l.saturation, "lightness": l.lightness, "pattern": l.pattern, "band": l.band,
    }))
}

#[wasm_bindgen(js_name = folderTone)]
pub fn folder_tone_js(key: &str) -> String {
    impala_model::library::folder_tone(key).to_owned()
}

#[wasm_bindgen]
impl ModelCore {
    #[wasm_bindgen(js_name = allGrades)]
    pub fn all_grades_js(&self) -> String {
        text(&impala_model::kleinteile::all_grades(self.m.state()))
    }

    #[wasm_bindgen(js_name = gradesBySubject)]
    pub fn grades_by_subject_js(&self) -> String {
        text(&impala_model::kleinteile::grades_by_subject(self.m.state()))
    }

    #[wasm_bindgen(js_name = exportGradesMarkdown)]
    pub fn export_grades_markdown_js(&self, today_label: &str) -> String {
        impala_model::kleinteile::export_grades_markdown(self.m.state(), today_label)
    }

    #[wasm_bindgen(js_name = mergedChatSessions)]
    pub fn merged_chat_sessions_js(&self, local_json: &str, now: &str) -> Result<String, JsError> {
        let local: Vec<Value> = parse(local_json)?;
        Ok(text(&impala_model::kleinteile::merged_chat_sessions(self.m.state(), &local, now)))
    }
}

#[wasm_bindgen(js_name = gradeTier)]
pub fn grade_tier_js(grade: f64) -> u8 {
    impala_model::kleinteile::grade_tier(grade)
}

#[wasm_bindgen(js_name = gradesWeightedAverage)]
pub fn grades_weighted_average_js(list_json: &str) -> Result<Option<f64>, JsError> {
    let list: Vec<impala_model::kleinteile::GradeInfo> = parse(list_json)?;
    Ok(impala_model::kleinteile::weighted_average(&list))
}

#[wasm_bindgen(js_name = pickArticleTopic)]
pub fn pick_article_topic_js(topics_raw: &str, history_first_topics_json: &str) -> Result<Option<String>, JsError> {
    let hist: Vec<String> = parse(history_first_topics_json)?;
    Ok(impala_model::kleinteile::pick_article_topic(topics_raw, &hist))
}

#[wasm_bindgen(js_name = chooseArticleNotes)]
pub fn choose_article_notes_js(
    pool_json: &str,
    recent_used_ids_json: &str,
    recent_focuses_json: &str,
    known_subjects_json: &str,
) -> Result<String, JsError> {
    let pool: Vec<impala_model::kleinteile::ArticlePoolItem> = parse(pool_json)?;
    let used: Vec<String> = parse(recent_used_ids_json)?;
    let focuses: Vec<String> = parse(recent_focuses_json)?;
    let known: Vec<String> = parse(known_subjects_json)?;
    Ok(text(&impala_model::kleinteile::choose_article_notes(&pool, &used, &focuses, &known)))
}

#[wasm_bindgen(js_name = buildArticlePrompt)]
pub fn build_article_prompt_js(
    topic: Option<String>,
    focus: Option<String>,
    default_subject: &str,
    earlier_titles_json: &str,
    notes_json: &str,
) -> Result<String, JsError> {
    let earlier: Vec<String> = parse(earlier_titles_json)?;
    let notes: Vec<impala_model::kleinteile::ArticlePromptNote> = parse(notes_json)?;
    Ok(text(&impala_model::kleinteile::build_article_prompt(
        topic.as_deref(),
        focus.as_deref(),
        default_subject,
        &earlier,
        &notes,
    )))
}

#[wasm_bindgen(js_name = parseArticleResponse)]
pub fn parse_article_response_js(raw: &str, fallback_title: &str) -> Option<String> {
    impala_model::kleinteile::parse_article_response(raw, fallback_title).map(|p| text(&p))
}

#[wasm_bindgen(js_name = normalizeChatSession)]
pub fn normalize_chat_session_js(raw_json: &str, now: &str) -> Result<Option<String>, JsError> {
    let raw: Value = parse(raw_json)?;
    Ok(impala_model::kleinteile::normalize_chat_value(&raw, now).map(|v| text(&v)))
}

#[wasm_bindgen(js_name = sortChatSessions)]
pub fn sort_chat_sessions_js(list_json: &str) -> Result<String, JsError> {
    let list: Vec<Value> = parse(list_json)?;
    Ok(text(&impala_model::kleinteile::sort_chat_values(list)))
}

impl ModelCore {
    /// Tagesportion: ausdrückliches Ziel oder die Einstellung.
    fn portion(&self, target: Option<f64>) -> Option<usize> {
        let set = self.m.state().daily_portion()?;
        Some(target.map_or(set, |n| (n as usize).max(set)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(seq: u64) -> Object {
        let mut o = Object::new();
        o.insert("seq".into(), Value::from(seq));
        o.insert("id".into(), Value::from(format!("e{seq}")));
        o
    }

    #[test]
    fn event_vec_sorted_und_unsorted() {
        // Sortiert + portionsweise angehängt
        let mut v = EventVec::default();
        v.extend((1..=5).map(ev).collect());
        v.extend(vec![ev(5), ev(6), ev(8), ev(10)]);
        assert!(v.sorted);
        let seqs = |list: Vec<Object>| list.into_iter().map(|o| seq_of(o.get("seq"))).collect::<Vec<_>>();
        assert_eq!(seqs(v.events_after(0, Some(5), None)), vec![1, 2, 3, 4, 5, 5]);
        assert_eq!(seqs(v.events_after(4, Some(8), Some(3))), vec![5, 5, 6]);
        assert_eq!(seqs(v.events_after(5, None, Some(2))), vec![6, 8]);
        assert_eq!(v.event_at(5).unwrap()["seq"], 5);
        assert!(v.event_at(7).is_none());

        // Erstes Stück sortiert, zweites verletzt die Grenze → fällt auf linearen Scan zurück
        let mut u = EventVec::default();
        u.extend(vec![ev(1), ev(5)]);
        u.extend(vec![ev(3), ev(7)]);
        assert!(!u.sorted);
        assert_eq!(seqs(u.events_after(2, Some(6), None)), vec![5, 3]);
        assert_eq!(u.event_at(3).unwrap()["seq"], 3);

        // Einzelner Baustein in sich unsortiert
        let single = EventVec::from_vec(vec![ev(1), ev(4), ev(2), ev(5)]);
        assert!(!single.sorted);
        assert_eq!(seqs(single.events_after(1, Some(4), None)), vec![4, 2]);
    }
}

"use strict";
import { U } from "./util.js";
import { SETTINGS_SYNC } from "./settings-sync.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { compactEvents, compactEventStore, EVENT_LOG_COUNT_KEY, EVENT_KNOWN_IDS_KEY } from "./compact-events.js";
import { yieldToMain } from "./cooperative.js";
import { scanEventStore } from "./log-scan.js";
// IndexedDB-Persistenz für Events, Blobs und lokale Suchdaten.
// Wichtige Regeln: Events sind unveränderlich und per ID zusammenführbar; der Replay ist
// zeitlich deterministisch; Heft-Striche und Bilder reisen vollständig im Event-Log.
// Historische Reparaturen stehen im Git-Verlauf, die aktuellen Schutzregeln direkt bei der Logik.
export const DB = (() => {
	let db = null, openPromise = null; // openPromise memoisiert open() gegen Doppel-Open-Races

	const ensureOpen = () => { if (!db) throw new Error("DB.open() muss zuerst aufgerufen werden."); };
	const validateEvent = (ev) => {
		if (!ev || typeof ev !== "object") throw new Error("Event muss ein Objekt sein.");
		if (!ev.id || !ev.t || typeof ev.type !== "string" || !ev.type) throw new Error("Event benötigt id, t und type als String.");
	};

	const done = (t) => new Promise((res, rej) => {
		t.oncomplete = () => res();
		t.onerror = t.onabort = () => {
			const err = t.error;
			if (err) PERF_PROFILER.error("db.transaction-error", err, { mode: t.mode });
			rej(err);
		};
	});
	const val = (r) => new Promise((res, rej) => {
		r.onsuccess = () => res(r.result);
		r.onerror = () => {
			const err = r.error;
			if (err) PERF_PROFILER.error("db.request-error", err);
			rej(err);
		};
	});
	// Generische Store-Zugriffe — ersetzen 8 fast identische Funktionsrümpfe.
	const rw = (name, fn) => { ensureOpen(); const t = db.transaction(name, "readwrite"); fn(t.objectStore(name)); return done(t); };
	const ro = (name, fn) => { ensureOpen(); return val(fn(db.transaction(name).objectStore(name))); };
	// Große Lesezugriffe als benannte Profiler-Operation: Das Auspacken der Werte (bei 67k Events
	// ~200 MB) und der Code direkt danach laufen im onsuccess-Rückruf. Ein Hänger dort hieß sonst
	// nur „db.js onsuccess“; so trägt er den Namen des Lesezugriffs.
	const named = (op, fn) => PERF_PROFILER.run(op, fn, {}, 50);
	const dump = (name) => named("db.dump-" + name, async () => { // Keys+Werte konsistent aus DERSELBEN readonly-Transaktion
		ensureOpen();
		const s = db.transaction(name).objectStore(name);
		const [keys, vals] = await Promise.all([val(s.getAllKeys()), val(s.getAll())]);
		return keys.map((k, i) => [k, vals[i]]);
	});

	function openRaw(name, version) {
		return new Promise((resolve, reject) => {
			const req = version ? indexedDB.open(name, version) : indexedDB.open(name);
			req.onupgradeneeded = () => {
				if (!version) { req.transaction.abort(); resolve(null); return; } // ohne Version: nur Existenz prüfen, nie anlegen
				const d = req.result;
				if (!d.objectStoreNames.contains("events")) d.createObjectStore("events", { keyPath: "seq", autoIncrement: true });
				for (const s of ["blobs", "vecs"]) if (!d.objectStoreNames.contains(s)) d.createObjectStore(s);
			};
			req.onsuccess = () => resolve(req.result);
			req.onerror = () => reject(req.error);
		});
	}

	// Einmalige Migration der Alt-DB "notion"; die Alt-DB bleibt als Sicherheitsnetz liegen.
	async function migrateLegacy() {
		// Nur „gibt es schon ein Event?“: count() liest in Chrome den ganzen Store (67k Events ≈ 300 ms warm).
		if (await ro("events", (s) => s.openKeyCursor())) return;
		let legacy = null;
		try { legacy = await openRaw("notion"); } catch { return; }
		if (!legacy || !legacy.objectStoreNames.contains("events")) { legacy?.close(); return; }
		// "events" bewusst ZULETZT: jeder Store kopiert atomar in EINER Transaktion, und
		// der Migrations-Check oben schaut, ob events leer ist. Bricht die Migration mitten-
		// drin ab (Tab zu, Crash), ist events noch leer und der nächste Start setzt die
		// Kopie einfach fort — vorher blockierte ein teilmigrierter Stand für immer.
		for (const store of ["blobs", "vecs", "events"]) {
			if (!legacy.objectStoreNames.contains(store)) continue;
			const src = legacy.transaction(store).objectStore(store);
			const [keys, vals] = await Promise.all([val(src.getAllKeys()), val(src.getAll())]);
			await rw(store, (dst) => vals.forEach((v, i) => (store === "events" ? dst.put(v) : dst.put(v, keys[i]))));
		}
		legacy.close();
	}

	// iPadOS/Safari: open() kann nach App-Kill ewig hängen (weder onsuccess noch onerror) → Timeout + Retry.
	async function openWithRetry(attempts = 4) {
		let lastErr = null;
		for (let i = 0; i < attempts; i++) {
			const opening = openRaw("impala67", 2);
			let timer = 0;
			try {
				return await Promise.race([
					opening,
					new Promise((_, rej) => { timer = setTimeout(() => rej(new Error("IndexedDB antwortet nicht (Versuch " + (i + 1) + ")")), 3000 + i * 2000); }),
				]);
			} catch (e) {
				// Der abgelaufene Versuch läuft im Hintergrund weiter. Kommt er später doch durch,
				// MUSS die Verbindung geschlossen werden: eine vergessene offene Verbindung
				// blockiert jeden Versionswechsel (onblocked) — genau der
				// Zustand, in dem die App „Datenbank ist noch in einem anderen Tab geöffnet“
				// meldet, obwohl gar kein zweiter Tab offen ist.
				opening.then((d) => { if (d && d !== db) d.close(); }).catch(() => {});
				lastErr = e;
				console.warn("DB-Open fehlgeschlagen, neuer Versuch:", e);
				await new Promise((r) => setTimeout(r, 250));
			} finally {
				clearTimeout(timer); // sonst hängt der Wecker bis zu 11 s nach dem Erfolg nach
			}
		}
		throw lastErr || new Error("IndexedDB ließ sich nicht öffnen.");
	}

	function open() {
		openPromise ??= (async () => {
			const finish = PERF_PROFILER.start("db.open", {}, 50);
			try {
				db = await openWithRetry();
				await migrateLegacy();
			} catch (e) {
				PERF_PROFILER.error("db.open-error", e);
				throw e;
			} finally {
				finish();
			}
		})().catch((e) => { openPromise = null; throw e; }); // Fehlschlag → nächster Aufruf versucht neu
		return openPromise;
	}

	// Alle lokal vorhandenen Event-ids (für die Dublettenprüfung in importAll, wenn der Aufrufer
	// nur ein Delta des Logs mitgibt). Inkrementell: nur Events oberhalb der zuletzt gelesenen seq
	// werden nachgeladen — das erfasst auch Events, die ein anderer Tab geschrieben hat.
	// PERF: Der erste Aufruf nach dem Start las früher den GANZEN Log samt Inhalt (67k Events, beim
	// Nutzer 2,2 s mit Hängern bis 530 ms), nur für die ids. Deshalb liegt die Liste als lokaler
	// Schnappschuss EVENT_KNOWN_IDS_KEY = { maxSeq, ids } im blobs-Store: gelesen werden nur die Events
	// darüber, in Häppchen mit Pause dazwischen. Wer Events löscht, entfernt ihn in derselben
	// Transaktion (wie den Zähler); ohne Schnappschuss wird einmal voll gelesen und neu gespeichert.
	const KNOWN_IDS_CHUNK = 1000, KNOWN_IDS_SAVE_AFTER = 2000;
	let _knownEventIds = null, _knownMaxSeq = 0, _knownScan = null;
	function ensureKnownEventIds() {
		return (_knownScan ??= scanKnownEventIds().finally(() => { _knownScan = null; }));
	}
	async function scanKnownEventIds() {
		let snapshot, unsaved = 0;
		for (;;) {
			if (!_knownEventIds) {
				snapshot = await ro("blobs", (s) => s.get(EVENT_KNOWN_IDS_KEY)).catch(() => undefined);
				const usable = snapshot && Array.isArray(snapshot.ids) && Number.isFinite(snapshot.maxSeq);
				if (!usable) snapshot = null;
				_knownEventIds = new Set(usable ? snapshot.ids : []);
				_knownMaxSeq = usable ? snapshot.maxSeq : 0;
				unsaved = usable ? 0 : Infinity;
			}
			const ids = _knownEventIds;
			const delta = await eventsAfterSeqAll(_knownMaxSeq, Infinity, KNOWN_IDS_CHUNK);
			if (ids !== _knownEventIds) continue; // währenddessen verworfen (Kompaktierung) → neu
			for (const ev of delta) {
				if (ev?.id) ids.add(ev.id);
				_knownMaxSeq = Math.max(_knownMaxSeq, Number(ev?.seq) || 0);
			}
			unsaved += delta.length;
			if (delta.length < KNOWN_IDS_CHUNK) {
				if (unsaved >= KNOWN_IDS_SAVE_AFTER) saveKnownIds(ids, _knownMaxSeq, snapshot).catch(() => {});
				return ids;
			}
			await yieldToMain();
		}
	}
	// Nur schreiben, wenn der gespeicherte Stand noch der gelesene ist: Hat inzwischen jemand Events
	// gelöscht (und den Schnappschuss entfernt), bleibt er weg und der nächste Start liest voll.
	function saveKnownIds(ids, maxSeq, readFrom) {
		ensureOpen();
		return new Promise((resolve) => {
			const tx = db.transaction("blobs", "readwrite"), s = tx.objectStore("blobs");
			const req = s.get(EVENT_KNOWN_IDS_KEY);
			req.onsuccess = () => {
				const cur = req.result;
				const same = readFrom ? cur?.maxSeq === readFrom.maxSeq : cur === undefined;
				if (same && ids === _knownEventIds) s.put({ maxSeq, ids: [...ids] }, EVENT_KNOWN_IDS_KEY);
			};
			tx.oncomplete = tx.onerror = tx.onabort = () => resolve();
		});
	}
	const forgetKnownEventIds = () => {
		_knownEventIds = null; _knownMaxSeq = 0;
		if (_importBatch) { _importBatch.unsyncedLocal = null; _importBatch.localJson = null; }
	};
	let _importBatch = null;
	function beginImportBatch() {
		_importBatch = { after: null, unsyncedLocal: null, localJson: null };
	}
	function endImportBatch() { _importBatch = null; }
	// Welche dieser Event-ids liegen schon im Log? (Drive-Backup prüft vor dem Verdichten.)
	async function knownIds(list) {
		const ids = await ensureKnownEventIds();
		return (list || []).filter((id) => ids.has(id));
	}

	// Viele Events in EINER Transaktion — beim Import/Sync um Größenordnungen schneller.
	async function addEvents(evs) {
		ensureOpen();
		const list = Array.isArray(evs) ? evs : [evs];
		if (!list.length) return;
		list.forEach(validateEvent);
		const result = await rw("events", (s) => list.forEach((ev) => s.add(ev)));
		if (_knownEventIds) list.forEach((ev) => { if (ev?.id) _knownEventIds.add(ev.id); });
		if (_importBatch && list.some((ev) => !ev?._remote && !ev?._derived)) {
			_importBatch.unsyncedLocal = null;
			_importBatch.localJson = null;
		}
		return result;
	}
	// Ein Event oder eine Liste (dann alle in einer Transaktion: ganz oder gar nicht).
	const addEvent = addEvents;
	const allEvents = () => named("db.all-events", () => ro("events", (s) => s.getAll()));
	const eventAtSeq = (seq) => ro("events", (s) => s.get(Number(seq) || 0));
	// Anzahl, höchste seq und letzte id des Logs (Gültigkeit des Start-Checkpoints).
	// PERF: count() liest in Chrome den ganzen Store (67k Events ≈ 300 ms) und hält so lange JEDE
	// andere IndexedDB-Anfrage auf. Deshalb nur die Events über dem Zähler EVENT_LOG_COUNT_KEY
	// zählen und ihn in derselben Transaktion fortschreiben; voll gezählt wird nur ohne Zähler.
	function eventLogInfo() {
		ensureOpen();
		return eventLogInfoCounted().catch(() => eventLogInfoFull());
	}
	function eventLogInfoFull() { // Rückfall ohne Schreiben (z. B. Speicher voll): voll zählen
		return new Promise((resolve, reject) => {
			const store = db.transaction("events").objectStore("events");
			const countReq = store.count(), lastReq = store.openCursor(null, "prev");
			let count, last, failed = false;
			const doneInfo = () => {
				if (failed || count === undefined || last === undefined) return;
				resolve({ count, maxSeq: last ? Number(last.key) || 0 : 0, lastEventId: String(last?.value?.id || "") });
			};
			const fail = (request) => { if (!failed) { failed = true; reject(request.error); } };
			countReq.onsuccess = () => { count = Number(countReq.result) || 0; doneInfo(); };
			lastReq.onsuccess = () => { last = lastReq.result || null; doneInfo(); };
			countReq.onerror = () => fail(countReq);
			lastReq.onerror = () => fail(lastReq);
		});
	}
	function eventLogInfoCounted() {
		return new Promise((resolve, reject) => {
			const tx = db.transaction(["events", "blobs"], "readwrite");
			const store = tx.objectStore("events"), blobs = tx.objectStore("blobs");
			let info = null;
			const markReq = blobs.get(EVENT_LOG_COUNT_KEY);
			markReq.onsuccess = () => {
				const lastReq = store.openCursor(null, "prev");
				lastReq.onsuccess = () => {
					const last = lastReq.result || null, maxSeq = last ? Number(last.key) || 0 : 0;
					const mark = markReq.result;
					const usable = mark && Number.isFinite(mark.count) && Number.isFinite(mark.maxSeq) && mark.maxSeq <= maxSeq;
					const countReq = usable ? store.count(IDBKeyRange.lowerBound(mark.maxSeq, true)) : store.count();
					countReq.onsuccess = () => {
						const count = (usable ? mark.count : 0) + (Number(countReq.result) || 0);
						info = { count, maxSeq, lastEventId: String(last?.value?.id || "") };
						if (!usable || mark.count !== count || mark.maxSeq !== maxSeq) {
							// Fortschreiben ist nur eine Abkürzung: scheitert es (Speicher voll), Ergebnis trotzdem liefern.
							blobs.put({ count, maxSeq }, EVENT_LOG_COUNT_KEY).onerror = (e) => e.preventDefault();
						}
					};
				};
			};
			tx.oncomplete = () => resolve(info);
			tx.onerror = tx.onabort = () => reject(tx.error || new Error("Event-Log-Info abgebrochen."));
		});
	}
	// Cursor/Batch liest nur das begrenzte Delta oberhalb des Sync-Wasserstands. Jeder
	// Transport unterdrückt ausschließlich sein eigenes Echo; Cloudflare-Events
	// dürfen deshalb weiterhin ins Drive-Backup und umgekehrt.
	function eventsAfterSeqAll(seq, upToSeq = Infinity, limit = 0) {
		const lower = Number(seq || 0), upper = Number(upToSeq);
		if (Number.isFinite(upper) && upper <= lower) return Promise.resolve([]);
		const range = Number.isFinite(upper)
			? IDBKeyRange.bound(lower, upper, true, false)
			: IDBKeyRange.lowerBound(lower, true);
		return named("db.events-after", () => ro("events", (s) => (limit ? s.getAll(range, limit) : s.getAll(range)))).then((all) => all || []);
	}

	const putBlob = (id, buf, meta) => rw("blobs", (s) => s.put({ buf, meta }, id));
	const getBlob = (id) => named("db.get-blob", () => ro("blobs", (s) => s.get(id)));
	const allBlobKeys = () => ro("blobs", (s) => s.getAllKeys());
	// Abgeleiteter Start-Checkpoint: lokal, versioniert und jederzeit aus dem Event-Log
	// neu erzeugbar. Der reservierte Blob-Schlüssel erfüllt bewusst kein Sync-ID-Muster.
	const LEGACY_STATE_CHECKPOINT_KEY = "__impala67_state_checkpoint_v1__";
	const STATE_CHECKPOINT_KEY = "__impala67_state_checkpoint_v2__";
	const STATE_CHECKPOINT_BLOB_PREFIX = "__impala67_state_checkpoint_v2_blob__:";
	// Heft-Striche je Heft als eigener, inhaltsadressierter Eintrag (JSON-Text, Schlüssel = Hash).
	const STATE_CHECKPOINT_HEFT_PREFIX = "__impala67_state_checkpoint_v3_heft__:";
	const isStateCheckpointKey = (key) => key === LEGACY_STATE_CHECKPOINT_KEY || key === STATE_CHECKPOINT_KEY || key === EVENT_LOG_COUNT_KEY || key === EVENT_KNOWN_IDS_KEY
		|| String(key).startsWith(STATE_CHECKPOINT_BLOB_PREFIX) || String(key).startsWith(STATE_CHECKPOINT_HEFT_PREFIX);
	async function getStateCheckpoint() {
		const current = await ro("blobs", (s) => s.get(STATE_CHECKPOINT_KEY));
		return current || ro("blobs", (s) => s.get(LEGACY_STATE_CHECKPOINT_KEY));
	}
	// Heft-Bilder des Checkpoints sind Verweise ({ seq }) auf ihr heftBlob-Event im Log: Die Bilddaten
	// liegen damit nur EINMAL in IndexedDB. Früher stand jedes Bild hier zusätzlich als Kopie ({ data }),
	// was den Bild-Speicher verdoppelte. Alte Kopien liest das weiterhin; dedupeCheckpointBlobs() stellt
	// sie auf Verweise um. Ein toter Verweis (Event wegkompaktiert) liefert null → Suche im Log.
	function getStateCheckpointPayload(hashes) {
		ensureOpen();
		const ids = [...new Set((hashes || []).filter(Boolean))];
		if (!ids.length) return Promise.resolve({});
		const tx = db.transaction(["blobs", "events"]);
		const store = tx.objectStore("blobs"), events = tx.objectStore("events");
		return Promise.all(ids.map(async (hash) => {
			const rec = await val(store.get(STATE_CHECKPOINT_BLOB_PREFIX + hash));
			if (rec && typeof rec.data === "string") return [hash, rec.data];
			if (!rec || !rec.seq) return [hash, null];
			const ev = await val(events.get(Number(rec.seq)));
			const p = ev?.type === "heftBlob" ? ev.payload : null;
			return [hash, p && p.hash === hash && typeof p.data === "string" ? p.data : null];
		})).then((entries) => Object.fromEntries(entries));
	}
	// Bild-Teile des Checkpoints auf ihr Event im Log zeigen lassen ({ hash: seq }), nur für schon
	// vorhandene Teile. Für die Selbstheilung nach einer Suche im Log (state.js) und die Umstellung.
	function pointCheckpointBlobs(seqByHash) {
		const entries = Object.entries(seqByHash || {}).filter(([hash, seq]) => hash && Number(seq) > 0);
		if (!entries.length) return Promise.resolve();
		return rw("blobs", (s) => entries.forEach(([hash, seq]) => {
			const key = STATE_CHECKPOINT_BLOB_PREFIX + hash;
			const req = s.getKey(key);
			req.onsuccess = () => { if (req.result !== undefined) s.put({ seq: Number(seq) }, key); };
		}));
	}
	// seq des heftBlob-Events je Hash (per Cursor, nicht das ganze Log auf einmal im Speicher).
	function heftBlobSeqs(hashes) {
		ensureOpen();
		const wanted = new Set(hashes || []);
		const seqByHash = {};
		if (!wanted.size) return Promise.resolve(seqByHash);
		return new Promise((resolve, reject) => {
			const req = db.transaction("events").objectStore("events").openCursor();
			req.onsuccess = () => {
				const cur = req.result;
				if (!cur) return resolve(seqByHash);
				const ev = cur.value;
				if (ev?.type === "heftBlob" && wanted.has(ev.payload?.hash) && typeof ev.payload?.data === "string") seqByHash[ev.payload.hash] = cur.key;
				cur.continue();
			};
			req.onerror = () => reject(req.error);
		});
	}
	// Einmalige Umstellung alter Bild-Kopien auf Verweise; eine Marke merkt sich, dass es erledigt ist.
	const CHECKPOINT_BLOB_DEDUPE_KEY = "impala67_checkpoint_blob_ptr_v1";
	async function dedupeCheckpointBlobs() {
		ensureOpen();
		try { if (localStorage.getItem(CHECKPOINT_BLOB_DEDUPE_KEY)) return 0; } catch { /* ohne Speicher: einfach prüfen */ }
		const present = (await ro("blobs", (s) => s.getAllKeys(stateCheckpointBlobRange()))).map((k) => String(k).slice(STATE_CHECKPOINT_BLOB_PREFIX.length));
		const seqByHash = await heftBlobSeqs(present);
		await pointCheckpointBlobs(seqByHash);
		try { localStorage.setItem(CHECKPOINT_BLOB_DEDUPE_KEY, U.now()); } catch { /* nächster Start versucht es erneut */ }
		return Object.keys(seqByHash).length;
	}

	// Kontrolle gegen doppelten Speicher (Speicherübersicht, MCP impala_storage_report). Im Normalfall
	// ist alles 0; sonst hat eine der Regeln oben versagt:
	// - checkpointCopies: Heft-Bilder, die der Checkpoint als Kopie statt als Verweis hält
	// - deadPointers: Verweise auf ein Event, das es nicht mehr gibt (heilt beim nächsten Laden)
	// - orphanImages: Bilder ohne Heftseite, älter als die Schonfrist (fällt bei der nächsten Kompaktierung)
	// - duplicateCache: dieselbe Datei in mehreren Caches (räumt der Service Worker beim Update auf)
	// Liest das Log per Cursor einmal ganz – nur auf Nachfrage aufrufen, nie beim Start.
	async function storageCheck() {
		ensureOpen();
		const mb = (chars) => Math.round(chars / 1e5) / 10;
		const blobSeqs = new Map();
		const check = { checkpointCopies: 0, checkpointCopiesMb: 0, deadPointers: 0, orphanImages: 0, orphanImagesMb: 0, duplicateCache: 0, duplicateCacheMb: 0 };
		const parts = await new Promise((resolve, reject) => {
			const out = [];
			const req = db.transaction("blobs").objectStore("blobs").openCursor(stateCheckpointBlobRange());
			req.onsuccess = () => {
				const cur = req.result;
				if (!cur) return resolve(out);
				const v = cur.value;
				if (typeof v?.data === "string") { check.checkpointCopies++; check.checkpointCopiesMb += v.data.length; }
				else if (v?.seq) out.push([String(cur.key).slice(STATE_CHECKPOINT_BLOB_PREFIX.length), Number(v.seq)]);
				cur.continue();
			};
			req.onerror = () => reject(req.error);
		});
		const keep = blobKeepNow();
		const live = keep ? new Set(keep.live) : null;
		await new Promise((resolve, reject) => {
			const req = db.transaction("events").objectStore("events").openCursor();
			req.onsuccess = () => {
				const cur = req.result;
				if (!cur) return resolve();
				const ev = cur.value;
				if (ev?.type === "heftBlob" && ev.payload?.hash) {
					blobSeqs.set(cur.key, ev.payload.hash);
					if (live && !live.has(ev.payload.hash) && String(ev.t) < keep.since) {
						check.orphanImages++;
						check.orphanImagesMb += String(ev.payload.data || "").length;
					}
				}
				cur.continue();
			};
			req.onerror = () => reject(req.error);
		});
		check.deadPointers = parts.filter(([hash, seq]) => blobSeqs.get(seq) !== hash).length;
		if (typeof caches !== "undefined") {
			const seen = new Map();
			// App-Versions-Caches überschneiden sich gewollt, solange ein Update wartet.
			for (const name of (await caches.keys()).filter((n) => !/^impala67-v\d/.test(n))) {
				const cache = await caches.open(name);
				for (const req of await cache.keys()) {
					if (!seen.has(req.url)) { seen.set(req.url, name); continue; }
					check.duplicateCache++;
					const res = await cache.match(req);
					check.duplicateCacheMb += res ? Number(res.headers.get("content-length")) || (await res.blob()).size : 0;
				}
			}
			check.duplicateCacheMb = Math.round(check.duplicateCacheMb / 1e5) / 10;
		}
		check.checkpointCopiesMb = mb(check.checkpointCopiesMb);
		check.orphanImagesMb = mb(check.orphanImagesMb);
		check.liveKnown = Boolean(live);
		check.ok = !check.checkpointCopies && !check.deadPointers && !check.orphanImages && !check.duplicateCache;
		return check;
	}
	// Kernzustand und neue, inhaltsadressierte Heft-Bilder werden gemeinsam committed.
	// Bereits gespeicherte Hashes sind unveränderlich und werden deshalb nicht erneut
	// geklont oder geschrieben. Das beseitigt den großen Checkpoint-Write im Normalfall.
	// Bilder, die der neue Checkpoint nicht mehr kennt, fliegen in derselben Transaktion —
	// sonst sammelten sich verwaiste Heft-Bilder unbegrenzt an.
	const stateCheckpointBlobRange = () => IDBKeyRange.bound(STATE_CHECKPOINT_BLOB_PREFIX, STATE_CHECKPOINT_BLOB_PREFIX + "￿");
	const stateCheckpointHeftRange = () => IDBKeyRange.bound(STATE_CHECKPOINT_HEFT_PREFIX, STATE_CHECKPOINT_HEFT_PREFIX + "￿");
	const getStateCheckpointHeft = (hash) => ro("blobs", (s) => s.get(STATE_CHECKPOINT_HEFT_PREFIX + hash))
		.then((rec) => (rec && typeof rec.data === "string" ? rec.data : null));
	// Schreibt nur Einträge, deren Hash noch fehlt (unveränderte Hefte kosten nichts), und
	// räumt in derselben Transaktion alles weg, was der neue Checkpoint nicht mehr kennt.
	// seqByHash: Bilder, deren heftBlob-Event bekannt ist, werden nur als Verweis gespeichert.
	function putPartitionedEntries(s, range, prefix, entries, known, seqByHash = null) {
		const checkReq = s.getAllKeys(range);
		checkReq.onsuccess = () => {
			const existingKeys = new Set(checkReq.result || []);
			entries.forEach(([hash, data]) => {
				const key = prefix + hash;
				const seq = Number(seqByHash?.[hash]) || 0;
				if (!existingKeys.has(key)) s.put(seq ? { seq } : { data }, key);
			});
			if (known) existingKeys.forEach((key) => {
				if (!known.has(String(key).slice(prefix.length))) s.delete(key);
			});
		};
	}
	function putStateCheckpoint(checkpoint, heftBlobs, heftDocs, blobSeqs = null) {
		const validEntries = (map) => Object.entries(map || {}).filter(([hash, data]) => hash && typeof data === "string");
		const knownBlobs = checkpoint?.heftBlobSizes && typeof checkpoint.heftBlobSizes === "object" ? new Set(Object.keys(checkpoint.heftBlobSizes)) : null;
		const knownHefte = checkpoint?.heftDocHashes && typeof checkpoint.heftDocHashes === "object" ? new Set(Object.values(checkpoint.heftDocHashes)) : null;
		return rw("blobs", (s) => {
			putPartitionedEntries(s, stateCheckpointBlobRange(), STATE_CHECKPOINT_BLOB_PREFIX, validEntries(heftBlobs), knownBlobs, blobSeqs);
			if (knownHefte) putPartitionedEntries(s, stateCheckpointHeftRange(), STATE_CHECKPOINT_HEFT_PREFIX, validEntries(heftDocs), knownHefte);
			s.put(checkpoint, STATE_CHECKPOINT_KEY);
			s.delete(LEGACY_STATE_CHECKPOINT_KEY);
		});
	}
	// Schon gespeicherte Checkpoint-Teile (Hashes), damit der Kern nur Neues schreiben lässt.
	function stateCheckpointPartHashes() {
		ensureOpen();
		const store = db.transaction("blobs").objectStore("blobs");
		const keys = (range, prefix) => val(store.getAllKeys(range)).then((list) => (list || []).map((k) => String(k).slice(prefix.length)));
		return Promise.all([keys(stateCheckpointBlobRange(), STATE_CHECKPOINT_BLOB_PREFIX), keys(stateCheckpointHeftRange(), STATE_CHECKPOINT_HEFT_PREFIX)])
			.then(([blobs, hefte]) => ({ blobs, hefte }));
	}
	// Ein Range-Delete statt eines Requests je Schlüssel: Safari brach die Einzel-Deletes
	// (276 Stück) mit „without an in-progress transaction“ ab.
	function clearStateCheckpoint({ keepHeftBlobs = false } = {}) {
		return rw("blobs", (s) => {
			s.delete(STATE_CHECKPOINT_KEY);
			s.delete(LEGACY_STATE_CHECKPOINT_KEY);
			if (!keepHeftBlobs) { s.delete(stateCheckpointBlobRange()); s.delete(stateCheckpointHeftRange()); }
		});
	}

	// ---- Object-URLs: EIN Cache für die ganze App ---------------------------
	// Vorher hatte fast jede Datei ihre eigene Lösung: render.js (COVER_URLS/IMG_URLS),
	// editor.js (BLOB_URLS) und pdfs.js (urlCache) pflegten drei getrennte Caches mit
	// derselben Logik, während settings.js bei JEDEM Aufruf einen neuen Object-URL fürs
	// Hintergrundbild erzeugte, der nie freigegeben wurde. Ein Object-URL hält den
	// kompletten Blob im Speicher — bei Fotos und PDFs sind das schnell Megabyte je Aufruf.
	// Der Cache gehört neben den Blob-Speicher: nur hier ist bekannt, wann ein Blob
	// verschwindet, und nur so kann die Freigabe überhaupt zuverlässig passieren.
	const OBJECT_URLS = new Map(); // Blob-id → Object-URL
	// Laufender Aufbau je Blob-id. Ohne diese Sperre erzeugten zwei gleichzeitige Aufrufe
	// (Editor und Vorschau hydrieren dasselbe Bild) ZWEI Object-URLs; die zweite überschrieb
	// die erste in der Map, und die erste hielt ihren Blob bis zum Neuladen im Speicher fest.
	const URL_PENDING = new Map();
	function blobUrl(id, fallbackType) {
		if (!id) return Promise.resolve(null);
		const hit = OBJECT_URLS.get(id);
		if (hit) return Promise.resolve(hit);
		const laufend = URL_PENDING.get(id);
		if (laufend) return laufend;
		const p = (async () => {
		try {
			const rec = await getBlob(id);
			// rec.data = Alt-Datensätze aus der früheren "notion"-DB.
			const buf = rec && (rec.buf || rec.data);
			if (!buf || !buf.byteLength) return null;
			const url = URL.createObjectURL(new Blob([buf], { type: (rec.meta && rec.meta.type) || fallbackType || "" }));
			OBJECT_URLS.set(id, url);
			return url;
		} catch (e) {
			console.warn("Blob konnte nicht geladen werden:", e);
			return null;
		}
		})().finally(() => URL_PENDING.delete(id));
		URL_PENDING.set(id, p);
		return p;
	}
	function revokeBlobUrl(id) {
		const url = OBJECT_URLS.get(id);
		if (!url) return false;
		URL.revokeObjectURL(url);
		OBJECT_URLS.delete(id);
		return true;
	}
	// Beim Löschen eines Blobs MUSS der Object-URL mitsterben: er zeigt sonst weiter auf
	// Daten, die es nicht mehr gibt, und hält sie zugleich im Speicher fest.
	const delBlob = (id) => { revokeBlobUrl(id); return rw("blobs", (s) => s.delete(id)); }; // Blob-GC lebt in boot.js
	// Nach pagehide sind alle Object-URLs tot — ohne Leeren löge der Cache nach einer
	// bfcache-Rückkehr mit widerrufenen URLs weiter (stand vorher nur in pdfs.js).
	if (typeof window !== "undefined" && window.addEventListener) {
		window.addEventListener("pagehide", () => { for (const id of [...OBJECT_URLS.keys()]) revokeBlobUrl(id); });
	}

	// Vecs (RAG-Embeddings): nicht Teil des Event-Logs, lokal neu berechenbar.
	const putVec = (pageId, rec) => rw("vecs", (s) => s.put(rec, pageId));
	const getVec = (pageId) => ro("vecs", (s) => s.get(pageId));
	const delVec = (pageId) => rw("vecs", (s) => s.delete(pageId));
	const allVecs = async () => Object.fromEntries(await dump("vecs"));

	// Kompaktierungs-Regeln: compact-events.js.
	// Kompaktierungs-Untergrenze: alles ÄLTERE dieser Typen wurde bewusst verdichtet.
	// Ohne die Marke schleust der (per Event-id idempotente) Merge wegkompaktierte Events
	// aus fremden Deltas wieder ein — die Kompaktierung erreichte ihr Ziel dann NIE, und
	// die 90-Tage-Telemetrie-Regel griff faktisch nicht.
	// Bewusst NUR diese drei Typen: ein lange offline gewesenes Gerät hat legitime alte
	// pageUpdate-Patches, die weiterhin ankommen müssen. Für pageUpdate ist Wieder-
	// auferstehung nur ein Platz-, kein Korrektheitsproblem (Replay ist LWW über t).
	const COMPACT_FLOOR_KEY = "impala67_compact_floor";
	const DROPPABLE_TYPES = new Set(["uiTabsSet", "uiTreeSet"]);
	const compactFloor = () => localStorage.getItem(COMPACT_FLOOR_KEY) || "";
	// Exportiert, damit test/test-sync.mjs genau diese Regel prüfen kann — der Fehler,
	// den sie verhindert, war nur über zwei aufeinanderfolgende importAll-Aufrufe sichtbar.
	// [A2] _derived = von einem Import SELBST erzeugtes Merge-/Konflikt-Event. Es liegt über dem
	// Wasserstand und ist nicht _remote, ist aber keine Bearbeitung DIESES Nutzers. Ohne die Ausnahme
	// meldet der zweite importAll-Aufruf (Drive-Kern, späte Deltas) Konflikte gegen den eigenen Merge.
	// Hochgeladen werden sie trotzdem — der Upload-Filter verwirft nur _remote.
	const isLocalOnly = (ev, unsyncedAfterSeq) => (ev.seq || 0) > unsyncedAfterSeq && !ev._remote && !ev._derived;

	// Bevorzugt im Worker (compact-worker.js): Lesen und Sortieren des ganzen Logs fror die
	// UI sonst über eine Sekunde ein. Scheitert der Worker (alte WebViews, Node-Tests),
	// läuft dieselbe Logik wie bisher hier — beides ist drop-only und damit wiederholbar.
	const COMPACT_WORKER_TIMEOUT_MS = 60000;
	// Heft-Bilder: Welche ein Heft gerade zeigt, weiß nur der geladene Zustand (state.js meldet sich
	// hier an). Ohne Angabe behält die Kompaktierung jedes je referenzierte Bild (alte Regel).
	// Schonfrist: neuere Bilder und Heft-Events zählen immer (Rückgängig, Heft-Versionen, Geräte,
	// deren Änderungen noch nicht angekommen sind).
	const HEFT_BLOB_GRACE_MS = 7 * 24 * 60 * 60 * 1000;
	// policy = { live: () => [Hashes] | null, dropped: (Hashes) => void }
	let heftBlobPolicy = null;
	const setHeftBlobPolicy = (policy) => { heftBlobPolicy = policy && typeof policy.live === "function" ? policy : null; };
	function blobKeepNow() {
		let live = null;
		try { live = heftBlobPolicy?.live(); } catch (e) { console.warn("Heft-Bilder nicht lesbar, Bilder bleiben:", e); }
		if (!Array.isArray(live)) return null;
		return { live, since: new Date(Date.now() - HEFT_BLOB_GRACE_MS).toISOString() };
	}
	// Ein Auftrag je Worker; null = Worker nicht verfügbar oder gescheitert (dann im Hauptthread).
	function runDbWorker(url, message, label) {
		if (typeof Worker === "undefined") return Promise.resolve(null);
		return new Promise((resolve) => {
			let worker;
			const finish = (result) => { clearTimeout(timer); worker?.terminate(); resolve(result); };
			// terminate() bricht eine offene Transaktion ab — nichts wird halb gelöscht.
			const timer = setTimeout(() => finish(null), COMPACT_WORKER_TIMEOUT_MS);
			try { worker = new Worker(url, { type: "module" }); }
			catch { finish(null); return; }
			worker.onmessage = ({ data }) => {
				if (data?.error) console.warn(label + " im Worker fehlgeschlagen:", data.error);
				finish(data && !data.error ? data : null);
			};
			worker.onerror = (e) => { e.preventDefault?.(); finish(null); };
			worker.postMessage({ name: db.name, version: db.version, ...message });
		});
	}
	const compactInWorker = (minDrop, blobKeep) =>
		runDbWorker(new URL("./compact-worker.js", import.meta.url), { minDrop, blobKeep }, "Kompaktierung");
	// Auszug aus dem ganzen Log (Regeln und Auftragsarten: log-scan.js) statt allEvents() im UI-Thread.
	function scanLog(job) {
		ensureOpen();
		return named("db.scan-log", async () => {
			const res = await runDbWorker(new URL("./log-scan-worker.js", import.meta.url), { job }, "Log-Auszug");
			return res ? res.result : scanEventStore(db, job);
		});
	}
	async function compactLocal(minDrop = 200) {
		ensureOpen();
		const blobKeep = blobKeepNow();
		const { dropped, droppedBlobs, floor } = (await compactInWorker(minDrop, blobKeep)) || (await compactEventStore(db, minDrop, blobKeep));
		if (!dropped) return 0;
		forgetKnownEventIds();
		localStorage.setItem(COMPACT_FLOOR_KEY, floor || U.now());
		// Weggefallene Bilder vergisst der geladene Zustand; der nächste Checkpoint listet sie nicht
		// mehr, und putStateCheckpoint räumt ihre Teile (Verweise) dabei auf.
		if (droppedBlobs?.length) {
			try { heftBlobPolicy?.dropped?.(droppedBlobs); } catch (e) { console.warn("Heft-Bilder nicht vergessen:", e); }
		}
		return dropped;
	}

	// Die Kompaktierung liest und sortiert den gesamten Log. Deshalb erst prüfen, wenn seit der
	// letzten Analyse mindestens so viele neue Events hinzukamen, wie compactLocal als Gewinn
	// verlangt. Gemeinsam für Drive und Cloudflare — vorher lief sie nur nach einem Drive-Sync.
	const COMPACT_CHECK_STEP = 200, COMPACT_CHECK_SEQ_KEY = "impala67_compact_checked_seq";
	async function compactLocalIfDue(force = false) {
		const top = await maxSeq();
		const checked = Math.min(Number(localStorage.getItem(COMPACT_CHECK_SEQ_KEY) || localStorage.getItem("impala67_drive_compact_checked_seq") || 0), top);
		if (!force && top - checked < COMPACT_CHECK_STEP) return 0;
		const dropped = await compactLocal(force ? 1 : COMPACT_CHECK_STEP);
		localStorage.setItem(COMPACT_CHECK_SEQ_KEY, String(top));
		return dropped;
	}

	// Einmalige v4-Migration: alten Heft-Transportzustand atomar durch je EIN
	// vollständiges heftOps-Baseline-Event ersetzen. Keine Zwischenphase ohne Heftdaten.
	// upToSeq schützt vor Race Conditions: neuere Events als upToSeq werden nicht gelöscht.
	async function replaceHeftHistory(baselines = [], upToSeq = 0) {
		ensureOpen();
		const list = Array.isArray(baselines) ? baselines : [];
		list.forEach(validateEvent);
		const cutoff = Number(upToSeq || 0);
		return new Promise((resolve, reject) => {
			const tx = db.transaction(["events", "blobs"], "readwrite"), store = tx.objectStore("events");
			const req = store.getAll();
			req.onsuccess = () => {
				forgetKnownEventIds();
				// löscht Events: Zähler und id-Schnappschuss neu aufbauen
				tx.objectStore("blobs").delete(EVENT_LOG_COUNT_KEY);
				tx.objectStore("blobs").delete(EVENT_KNOWN_IDS_KEY);
				for (const ev of req.result || []) {
					if ((ev.type === "heftOps" || ev.type === "heftSnap") && cutoff > 0 && ev.seq && ev.seq <= cutoff) {
						store.delete(ev.seq);
					}
				}
				for (const event of list) { const { seq, ...clean } = event; store.add(clean); }
			};
			req.onerror = () => { try { tx.abort(); } catch {} };
			tx.oncomplete = () => resolve(list.length);
			tx.onerror = tx.onabort = () => reject(tx.error || req.error);
		});
	}

	// Höchste lokale Sequenznummer — Basis des Sync-Wasserstands.
	function maxSeq() {
		ensureOpen();
		return new Promise((res, rej) => {
			const req = db.transaction("events").objectStore("events").openCursor(null, "prev");
			req.onsuccess = () => res(req.result ? Number(req.result.key) : 0);
			req.onerror = () => rej(req.error);
		});
	}

	// SECURITY: Exporte entfernen Klartext-Secrets standardmäßig. Der Drive-Transport
	// entscheidet zentral über SETTINGS_SYNC, ob Tokens bewusst mitreisen dürfen.
	function redactSecretsFromEvent(ev) {
		return SETTINGS_SYNC.sanitizeEvent(ev, false) || null;
	}

	function filterEventsForSync(events, includeSecrets = true) {
		return SETTINGS_SYNC.sanitizeEvents(events, includeSecrets);
	}

	// includeBlobs=false: PERF für den Drive-Snapshot (Blobs würden sofort wieder verworfen).
	// SECURITY (secure by default): Secrets werden standardmäßig entfernt — Exporte können
	// das eigene Konto verlassen (geteilte Backups, Bug-Reports). Der Drive-Sync setzt
	// redactSecrets nur dann auf false, wenn der Nutzer die Token-Synchronisierung erlaubt.
	// _remote ("kam per Drive herein") und _derived ("selbst erzeugter Merge") sind GERÄTE-lokale
	// Marken: sie steuern hier den Upload-Filter und die Konflikt-Erkennung. Mitexportiert gelten
	// die Events auf dem Zielgerät als „schon gesynct“ — ein per Backup eingespielter Stand würde
	// dort NIE hochgeladen (stiller Verlust Richtung aller anderen Geräte). seq fällt gleich mit:
	// die Nummer gilt nur lokal und wird beim Import ohnehin neu vergeben.
	const stripLocalFlags = ({ _remote, _remoteSource, _derived, seq, ...ev }) => ev;

	async function exportAll(opts = {}) {
		let events = compactEvents(await allEvents()).map(stripLocalFlags);
		if (opts.redactSecrets !== false) events = events.map(redactSecretsFromEvent).filter(Boolean);
		const blobs = {};
		if (opts.includeBlobs !== false) {
			for (const [k, rec] of await dump("blobs")) {
				if (isStateCheckpointKey(k)) continue;
				blobs[k] = { meta: rec.meta, b64: U.bufToB64(rec.buf || rec.data) };
			}
		}
		return JSON.stringify({ app: "impala67", version: 1, exportedAt: U.now(), events, blobs });
	}

	// Merge-Import: idempotent — doppelte Events (gleiche id) werden übersprungen.
	// opts (nur Drive-Sync): unsyncedAfterSeq = Seq des letzten Uploads (Basis der Konflikt-Erkennung),
	// conflictCheck = STATE.importConflicts (Konflikt-Prüfung im Kern), remote = echter Download.
	// Rückgabe: { added, conflicts, conflictDetails, importedEvents }.
	// Importe laufen nacheinander: Dublettenprüfung (seenIds) und Schreiben liegen mehrere awaits
	// auseinander. Holten Cloudflare und Drive denselben Rückstand gleichzeitig (Start, „online“),
	// landeten dieselben Events doppelt im Log – Wiederholungen und Telemetrie zählten doppelt.
	let _importChain = Promise.resolve();
	function importAll(json, opts) {
		const run = _importChain.then(() => importAllNow(json, opts));
		_importChain = run.catch(() => {});
		return run;
	}
	async function importAllNow(json, opts = {}) {
		ensureOpen();
		const finishProfile = PERF_PROFILER.start("db.import", { remote: !!opts.remote }, 20);
		const data = typeof json === "string" ? JSON.parse(json) : json;
		if (!data || typeof data !== "object") throw new Error("Keine Impala67-Exportdatei.");
		if (data.app !== "impala67" && data.app !== "notion") throw new Error("Keine Impala67-Exportdatei."); // Alt-Exporte bleiben importierbar
		const incoming = Array.isArray(data.events) ? data.events : []; // kaputte Exporte nicht crashen lassen
		// Sync-Transporte, die den Log fuer ihre Cursor-Pruefung ohnehin schon gelesen
		// haben, duerfen denselben konsistenten Snapshot weiterreichen. Das vermeidet
		// einen zweiten kompletten IndexedDB-Read pro Importseite.
		// localEvents ist beim Cloudflare-Sync nur das unbestätigte Delta (seq > Upload-Cursor).
		// Für die Konflikt-Erkennung "was habe ICH geändert" reicht das — für alles andere nicht:
		// Dublettenprüfung und gelöste Konflikte (conflict-/merge3-/lifeconflict-ids) brauchen
		// ALLE lokalen ids, die Drei-Wege-Basis die ganze Historie. Mit nur dem Delta wurden
		// längst vorhandene Events erneut importiert und gelöste Konflikte als neue Kopien angelegt.
		const partialLocal = Array.isArray(opts.localEvents);
		const useKnownIds = partialLocal || typeof opts.unsyncedAfterSeq === "number";
		const local = partialLocal ? opts.localEvents : (useKnownIds ? [] : await allEvents());
		// Bekannte ids nur nachschlagen, nicht kopieren (~80k je Pull-Seite). Neue ids landen in
		// einer eigenen Menge: Scheitert der Import, darf der Cache nichts Ungeschriebenes kennen.
		const knownEventIds = useKnownIds ? await ensureKnownEventIds() : null;
		const added = new Set();
		const seenIds = { has: (id) => added.has(id) || !!knownEventIds?.has(id), add: (id) => { added.add(id); } };
		local.forEach((e) => seenIds.add(e.id));
		// Die Konfliktprüfung braucht aus der Historie nur die Seiten dieses Pakets (der Kern wählt
		// in reconstruct_page per payload.id/pageId aus) – nur diese lesen, im Worker.
		let fullLog = useKnownIds ? null : local;
		const history = async () => (fullLog ??= await scanLog({
			kind: "pageEvents",
			ids: [...new Set(fresh.flatMap((ev) => [ev.payload?.id, ev.payload?.pageId]).filter((id) => typeof id === "string"))],
		}));
		const floor = compactFloor();
		// [A4] EIN kaputtes Event legte bisher den ganzen Sync still: der Filter prüfte nur id,
		// validateEvent verlangt aber auch t und type und WIRFT — damit flog die komplette
		// addEvents-Transaktion. Und weil knownDeltaIds (drive.js) korrekterweise erst NACH
		// erfolgreichem Import gesetzt wird, holte jeder folgende Sync exakt dasselbe Paket erneut.
		// Der Fehler heilte nie aus, auf keinem Gerät. Jetzt: normalisieren, Unbrauchbares aussortieren.
		// Nebenbei der t-Vertrag: drive.js akzeptiert Zahlen (evTime), hier wird überall localeCompare
		// gerufen. Zahlen werden deshalb hier EINMAL auf ISO-Strings gezogen statt verworfen.
		const normalized = incoming.map((ev) => {
			if (!ev || typeof ev !== "object") return null;
			let t = ev.t;
			if (typeof t === "number") {
				const date = new Date(t);
				if (!Number.isFinite(t) || Number.isNaN(date.getTime())) return null;
				t = date.toISOString();
			}
			if (!ev.id || typeof ev.type !== "string" || typeof t !== "string" || !t) return null;
			// Import-Metadaten (seq/_remoteSource) werden weiter unten angepasst. Immer
			// auf einer eigenen Hülle arbeiten, damit der entschlüsselte bzw. geladene
			// Transport-Payload unverändert und für Diagnose/Wiederholung nutzbar bleibt.
			return { ...ev, t };
		});
		const malformed = normalized.filter((ev) => !ev).length;
		if (malformed) console.warn("[importAll] " + malformed + " unbrauchbare Event(s) übersprungen (fehlende id/t/type).");
		const transportEvents = (opts.remote && opts.allowSecrets === false
			? SETTINGS_SYNC.sanitizeEvents(normalized, false)
			: normalized.filter(Boolean))
			// Modellauswahl bleibt je Gerät: von anderen Geräten nie übernehmen.
			.map((ev) => (opts.remote ? SETTINGS_SYNC.dropModelChoice(ev) : ev))
			.filter(Boolean);
		// Nur wirklich wegwerfbare gerätespezifische UI-Events unterhalb der
		// Kompaktierungsgrenze blockieren. Fachliche Heft-Operationen sind immer zulässig.
		const droppedByFloor = (ev) => !!floor && ev.t < floor && DROPPABLE_TYPES.has(ev.type);
		const fresh = transportEvents.filter((ev) => {
			if (seenIds.has(ev.id) || droppedByFloor(ev)) return false;
			seenIds.add(ev.id);
			return true;
		});
		// Nur echte Downloads als _remote markieren — ein manueller Backup-Import ist eine lokale
		// Nutzeraktion und muss normal hochgeladen werden. (Set VOR den Konfliktkopien bilden: die syncen normal.)
		const remoteIds = opts.remote ? new Set(fresh.map((ev) => ev.id)) : new Set();
		// Hybride logische Uhr (siehe util.js): die eigene Uhr auf jeden gesehenen fremden
		// Zeitstempel heben, BEVOR unten Merge-/Konflikt-Events mit U.now() entstehen. Sonst
		// könnte eine nachgehende Geräteuhr Events datieren, die im Replay VOR dem gerade
		// importierten Stand landen, den sie eigentlich ablösen sollen.
		U.observeTimes(fresh);
		const conflictDetails = [];
		const mergedDetails = [];
		if (typeof opts.unsyncedAfterSeq === "number" && fresh.length && typeof opts.conflictCheck === "function") {
			// Konflikt-Prüfung im Rust-Kern (impala-model conflict.rs): (1) dieselbe Seite lokal UND fremd
			// geändert → Drei-Wege-Abgleich, sonst LWW + Konfliktkopie; (2) endgültig gelöscht vs.
			// geändert → Löschen gewinnt, der andere Stand wird Kopie. _remote = echter Download: solche
			// Events sind nie eine Änderung DIESES Geräts, auch wenn ihre lokale seq über dem Wasserstand liegt.
			// Der Kern braucht nur die lokalen Events nach dem Wasserstand; das ganze Log nur bei einem
			// Kandidaten (dann meldet er needHistory).
			const after = opts.unsyncedAfterSeq;
			let unsyncedLocal, localJson;
			if (!partialLocal && _importBatch && _importBatch.after === after && _importBatch.localJson !== null) {
				unsyncedLocal = _importBatch.unsyncedLocal;
				localJson = _importBatch.localJson;
			} else {
				const delta = partialLocal ? opts.localEvents : await eventsAfterSeqAll(after);
				unsyncedLocal = delta.filter((ev) => !ev?._remote && !ev?._derived && (Number(ev?.seq) || 0) > after);
				localJson = unsyncedLocal.length ? JSON.stringify(unsyncedLocal) : "";
				if (!partialLocal && _importBatch) {
					_importBatch.after = after;
					_importBatch.unsyncedLocal = unsyncedLocal;
					_importBatch.localJson = localJson;
				}
			}
			if (unsyncedLocal.length) {
				const freshJson = JSON.stringify(fresh);
				const known = (id) => seenIds.has(id);
				const now = () => U.now();
				let res = JSON.parse(opts.conflictCheck(freshJson, localJson, after, undefined, known, now));
				if (res.needHistory) res = JSON.parse(opts.conflictCheck(freshJson, localJson, after, JSON.stringify(await history()), known, now));
				conflictDetails.push(...res.conflicts);
				mergedDetails.push(...res.merged);
				fresh.push(...res.added);
			}
		}
		fresh.forEach((ev) => {
			delete ev.seq;
			if (remoteIds.has(ev.id)) {
				ev._remote = true;
				ev._remoteSource = opts.remoteSource || "drive";
			}
		}); // neue lokale Seq
		if (fresh.length) await addEvents(fresh);
		const blobEntries = data.blobs && typeof data.blobs === "object" ? Object.entries(data.blobs) : [];
		// PERF: Sync-Pakete (Cloudflare) bringen nie Blobs mit — dann auch nicht bei jedem Paket alle
		// Blob-Schlüssel aus IndexedDB lesen. Fehlende Blobs in EINER Transaktion statt einer je Blob.
		if (blobEntries.length) {
			const have = new Set(await allBlobKeys());
			const missing = blobEntries.filter(([k]) => !isStateCheckpointKey(k) && !have.has(k));
			if (missing.length) await rw("blobs", (s) => missing.forEach(([k, v]) => s.put({ buf: U.b64ToBuf(v.b64), meta: v.meta }, k)));
		}
		// importedEvents = tiefe Kopien für Live-Replay ohne reload — UI darf den Import-Payload nicht mutieren.
		// structuredClone vermeidet den teuren JSON-Text-Roundtrip. Die tiefe Kopie
		// bleibt nötig: Live-Module dürfen den unveränderlichen Import nicht mitmutieren.
		const importedEvents = fresh.map((ev) => structuredClone(ev));
		finishProfile({ added: fresh.length, incoming: incoming.length });
		return { added: fresh.length, malformed, conflicts: conflictDetails.length, conflictDetails, merged: mergedDetails.length, mergedDetails, importedEvents };
	}

	// Seiten-Reset: Page-Events, Vecs und Blobs (außer Hintergrundbild) entsorgen — Settings überleben.
	// Löschungen synchron im onsuccess anstoßen: nach einem await wäre die Transaktion (Safari) ggf. schon zu.
	function clearPages() {
		ensureOpen();
		const t = db.transaction(["events", "vecs", "blobs"], "readwrite");
		// FIX (Umsetzungs-Runde 21. Juli): auch Heft-Metadaten, GoodNotes-Ordner und die
		// seitenbezogenen UI-Events entsorgen — sonst überlebten heftUpdated/gnFolder*/
		// uiTreeSet/uiTabsSet den Reset und referenzierten Seiten, die es nicht mehr gibt.
		// Hinweis bleibt: bereits gesyncte Events können per Drive-Merge zurückkehren —
		// der Seiten-Reset ist ein LOKALER Neuanfang, kein Drive-Reset.
		const pageTypes = new Set(["pageCreate", "pageUpdate", "pageMove", "pageDelete", "pageTrash", "pageRestore", "pageArchive", "pageUnarchive",
			"heftOps", "heftSnap", "heftBlob", "heftUpdated", "gnFolderCreate", "gnFolderMove", "gnFolderDelete", "gnItemMove", "uiTreeSet", "uiTabsSet"]);
		const evStore = t.objectStore("events");
		forgetKnownEventIds();
		const evReq = evStore.getAll();
		evReq.onsuccess = () => evReq.result.forEach((ev) => { if (pageTypes.has(ev.type)) evStore.delete(ev.seq); });
		t.objectStore("vecs").clear();
		const blobStore = t.objectStore("blobs");
		const keysReq = blobStore.getAllKeys();
		keysReq.onsuccess = () => keysReq.result.forEach((k) => { if (k !== "bgImage") blobStore.delete(k); });
		return done(t);
	}

	return { open, isOpen: () => Boolean(db), addEvent, allEvents, scanLog, knownIds, eventAtSeq, eventLogInfo, eventsAfterSeqAll, filterEventsForSync, compactEvents, compactLocalIfDue, setHeftBlobPolicy, isLocalOnly, replaceHeftHistory, stateCheckpointPartHashes, pointCheckpointBlobs, heftBlobSeqs, dedupeCheckpointBlobs, storageCheck, maxSeq, putBlob, getBlob, delBlob, allBlobKeys, getStateCheckpoint, getStateCheckpointPayload, getStateCheckpointHeft, putStateCheckpoint, clearStateCheckpoint, isStateCheckpointKey, blobUrl, putVec, getVec, delVec, allVecs, exportAll, importAll, beginImportBatch, endImportBatch, clearPages };
})();

"use strict";
import { U } from "./util.js";
import { SETTINGS_SYNC } from "./settings-sync.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { compactEvents, compactEventStore, EVENT_LOG_COUNT_KEY, EVENT_KNOWN_IDS_KEY, EVENT_HEFT_BLOBS_KEY } from "./compact-events.js";
import { yieldToMain } from "./cooperative.js";
import { scanEventStore } from "./log-scan.js";

// IndexedDB-Persistenz für Events, Blobs und lokale Suchdaten.
// Regeln: Events sind unveränderlich und per ID zusammenführbar; der Replay ist
// zeitlich deterministisch; Heft-Striche und Bilder reisen vollständig im Event-Log.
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
			if (t.error) PERF_PROFILER.error("db.transaction-error", t.error, { mode: t.mode });
			rej(t.error);
		};
	});
	const rawVal = (r) => new Promise((res, rej) => {
		r.onsuccess = () => res(r.result);
		r.onerror = () => rej(r.error);
	});
	const val = (r) => new Promise((res, rej) => {
		r.onsuccess = () => res(r.result);
		r.onerror = () => {
			if (r.error) PERF_PROFILER.error("db.request-error", r.error);
			rej(r.error);
		};
	});
	const walkCursor = (store, range, onCursor) => new Promise((resolve, reject) => {
		const req = range == null ? store.openCursor() : store.openCursor(range);
		req.onsuccess = () => {
			const cur = req.result;
			if (!cur) return resolve();
			onCursor(cur);
			cur.continue();
		};
		req.onerror = () => reject(req.error);
	});

	const rw = (name, fn) => { ensureOpen(); const t = db.transaction(name, "readwrite"); fn(t.objectStore(name)); return done(t); };
	const ro = (name, fn) => { ensureOpen(); return val(fn(db.transaction(name).objectStore(name))); };
	// PERF: Große Lesezugriffe im Profiler benennen — das Auspacken (bei 67k Events ~200 MB) und
	// der Folgecode laufen im onsuccess-Rückruf und hießen sonst nur „db.js onsuccess“.
	const named = (op, fn) => PERF_PROFILER.run(op, fn, {}, 50);
	const dump = (name) => named("db.dump-" + name, async () => { // Keys+Werte konsistent aus derselben readonly-Transaktion
		ensureOpen();
		const s = db.transaction(name).objectStore(name);
		const [keys, vals] = await Promise.all([val(s.getAllKeys()), val(s.getAll())]);
		return keys.map((k, i) => [k, vals[i]]);
	});

	function openRaw(name, version) {
		return new Promise((resolve, reject) => {
			const req = indexedDB.open(name, version);
			req.onupgradeneeded = () => {
				const d = req.result;
				if (!d.objectStoreNames.contains("events")) d.createObjectStore("events", { keyPath: "seq", autoIncrement: true });
				for (const s of ["blobs", "vecs"]) if (!d.objectStoreNames.contains(s)) d.createObjectStore(s);
			};
			req.onsuccess = () => resolve(req.result);
			req.onerror = () => reject(req.error);
		});
	}

	// Alt-DB "notion" nicht mehr übernehmen, nur noch im Hintergrund löschen, wenn die eigene DB
	// schon Daten hat. PERF: openKeyCursor() statt count() (liest in Chrome 67k Events ≈ 300 ms).
	async function dropLegacyDb() {
		try {
			if (!(await ro("events", (s) => s.openKeyCursor()))) return;
			const names = indexedDB.databases ? (await indexedDB.databases()).map((d) => d.name) : ["notion"];
			if (names.includes("notion")) indexedDB.deleteDatabase("notion");
		} catch {}
	}

	// iPadOS/Safari: open() kann nach App-Kill ewig hängen → Timeout + Retry.
	async function openWithRetry(attempts = 4) {
		let lastErr = null;
		for (let i = 0; i < attempts; i++) {
			const opening = openRaw("impala67", 2);
			let timer = 0;
			try {
				return await Promise.race([
					opening,
					new Promise((_, rej) => {
						timer = setTimeout(() => rej(new Error("IndexedDB antwortet nicht (Versuch " + (i + 1) + ")")), 3000 + i * 2000);
					}),
				]);
			} catch (e) {
				// FIX: Abgelaufenen Versuch bei spätem Erfolg schließen, sonst blockiert die offene
				// Verbindung jeden Versionswechsel (onblocked / „in einem anderen Tab geöffnet“).
				opening.then((d) => { if (d && d !== db) d.close(); }).catch(() => {});
				lastErr = e;
				console.warn("DB-Open fehlgeschlagen, neuer Versuch:", e);
				await new Promise((r) => setTimeout(r, 250));
			} finally {
				clearTimeout(timer); // Timer sonst bis zu 11 s nachhängend
			}
		}
		throw lastErr || new Error("IndexedDB ließ sich nicht öffnen.");
	}

	function open() {
		openPromise ??= (async () => {
			const finish = PERF_PROFILER.start("db.open", {}, 50);
			try {
				db = await openWithRetry();
				dropLegacyDb();
			} catch (e) {
				PERF_PROFILER.error("db.open-error", e);
				throw e;
			} finally {
				finish();
			}
		})().catch((e) => { openPromise = null; throw e; }); // Fehlschlag → nächster Aufruf versucht neu
		return openPromise;
	}

	// Alle lokal vorhandenen Event-IDs für die Dublettenprüfung in importAll (inkrementell ab
	// letzter seq, erfasst auch andere Tabs).
	// PERF: Liegt als lokaler Schnappschuss EVENT_KNOWN_IDS_KEY = { maxSeq, ids } im blobs-Store,
	// damit der erste Aufruf nicht 67k Events voll liest; Nachzügler werden in Häppchen mit
	// yieldToMain() nachgeladen. Event-Löschungen entfernen ihn in derselben Transaktion.
	const KNOWN_IDS_CHUNK = 1000, KNOWN_IDS_SAVE_AFTER = 2000;
	let _knownEventIds = null, _knownMaxSeq = 0, _knownScan = null;
	const ensureKnownEventIds = () => (_knownScan ??= scanKnownEventIds().finally(() => { _knownScan = null; }));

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
				const seq = Number(ev?.seq) || 0;
				if (seq > _knownMaxSeq) _knownMaxSeq = seq;
			}
			unsaved += delta.length;
			if (delta.length < KNOWN_IDS_CHUNK) {
				if (unsaved >= KNOWN_IDS_SAVE_AFTER) saveKnownIds(ids, _knownMaxSeq, snapshot).catch(() => {});
				return ids;
			}
			await yieldToMain();
		}
	}

	// Nur schreiben, wenn der Stand seit dem Lesen unverändert ist: wurde inzwischen gelöscht
	// (Schnappschuss entfernt), bleibt er weg und der nächste Start liest voll.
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

	let _importBatch = null;
	const beginImportBatch = () => { _importBatch = { after: null, unsyncedLocal: null, localJson: null }; };
	const endImportBatch = () => { _importBatch = null; };
	const forgetKnownEventIds = () => {
		_knownEventIds = null;
		_knownMaxSeq = 0;
		if (_importBatch) _importBatch.unsyncedLocal = _importBatch.localJson = null;
	};

	// Welche dieser Event-IDs liegen schon im Log? (Drive-Backup prüft vor dem Verdichten.)
	async function knownIds(list) {
		const ids = await ensureKnownEventIds();
		return (list || []).filter((id) => ids.has(id));
	}

	// Ein Event oder eine Liste atomar in einer Transaktion (beim Import/Sync deutlich schneller).
	async function addEvent(evs) {
		ensureOpen();
		const list = Array.isArray(evs) ? evs : [evs];
		if (!list.length) return;
		list.forEach(validateEvent);
		const result = await rw("events", (s) => { for (const ev of list) s.add(ev); });
		if (_knownEventIds) for (const ev of list) if (ev?.id) _knownEventIds.add(ev.id);
		if (_importBatch && list.some((ev) => !ev?._remote && !ev?._derived)) {
			_importBatch.unsyncedLocal = _importBatch.localJson = null;
		}
		return result;
	}

	const allEvents = () => named("db.all-events", () => ro("events", (s) => s.getAll()));
	const eventAtSeq = (seq) => ro("events", (s) => s.get(Number(seq) || 0));

	// Anzahl, höchste seq und letzte ID des Logs (Gültigkeit des Start-Checkpoints).
	// PERF: count() liest in Chrome den ganzen Store (67k Events ≈ 300 ms) und blockiert andere
	// IDB-Anfragen. Deshalb nur Events über EVENT_LOG_COUNT_KEY zählen und ihn fortschreiben.
	function eventLogInfo() {
		ensureOpen();
		return eventLogInfoCounted().catch(() => eventLogInfoFull());
	}

	async function eventLogInfoFull() { // Rückfall ohne Schreiben (z. B. Speicher voll): voll zählen
		const store = db.transaction("events").objectStore("events");
		const [count, last] = await Promise.all([rawVal(store.count()), rawVal(store.openCursor(null, "prev"))]);
		return { count: Number(count) || 0, maxSeq: last ? Number(last.key) || 0 : 0, lastEventId: String(last?.value?.id || "") };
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

	// Begrenztes Delta oberhalb des Sync-Wasserstands. Jeder Transport unterdrückt nur sein
	// eigenes Echo; Cloudflare-Events dürfen weiterhin ins Drive-Backup und umgekehrt.
	function eventsAfterSeqAll(seq, upToSeq = Infinity, limit = 0) {
		const lower = Number(seq || 0), upper = Number(upToSeq);
		if (Number.isFinite(upper) && upper <= lower) return Promise.resolve([]);
		const range = Number.isFinite(upper)
			? IDBKeyRange.bound(lower, upper, true, false)
			: IDBKeyRange.lowerBound(lower, true);
		return named("db.events-after", () => ro("events", (s) => (limit ? s.getAll(range, limit) : s.getAll(range))))
			.then((all) => all || []);
	}

	const putBlob = (id, buf, meta) => rw("blobs", (s) => s.put({ buf, meta }, id));
	const getBlob = (id) => named("db.get-blob", () => ro("blobs", (s) => s.get(id)));
	const allBlobKeys = () => ro("blobs", (s) => s.getAllKeys());

	// Abgeleiteter Start-Checkpoint: lokal, versioniert und jederzeit aus dem Log neu erzeugbar.
	// Reservierte Schlüssel erfüllen bewusst kein Sync-ID-Muster.
	const LEGACY_STATE_CHECKPOINT_KEY = "__impala67_state_checkpoint_v1__";
	const STATE_CHECKPOINT_KEY = "__impala67_state_checkpoint_v2__";
	const STATE_CHECKPOINT_BLOB_PREFIX = "__impala67_state_checkpoint_v2_blob__:";
	// Heft-Striche je Heft als eigener, inhaltsadressierter JSON-Text (Schlüssel = Hash).
	const STATE_CHECKPOINT_HEFT_PREFIX = "__impala67_state_checkpoint_v3_heft__:";
	const CHECKPOINT_EXACT_KEYS = new Set([
		LEGACY_STATE_CHECKPOINT_KEY,
		STATE_CHECKPOINT_KEY,
		EVENT_LOG_COUNT_KEY,
		EVENT_KNOWN_IDS_KEY,
		EVENT_HEFT_BLOBS_KEY,
	]);
	const prefixRange = (prefix) => IDBKeyRange.bound(prefix, prefix + "�");
	const isStateCheckpointKey = (key) => {
		if (CHECKPOINT_EXACT_KEYS.has(key)) return true;
		const str = String(key);
		return str.startsWith(STATE_CHECKPOINT_BLOB_PREFIX) || str.startsWith(STATE_CHECKPOINT_HEFT_PREFIX);
	};

	async function getStateCheckpoint() {
		return (await ro("blobs", (s) => s.get(STATE_CHECKPOINT_KEY)))
			|| ro("blobs", (s) => s.get(LEGACY_STATE_CHECKPOINT_KEY));
	}

	// Heft-Bilder im Checkpoint sind Verweise ({ seq }) auf ihr heftBlob-Event, damit Bilddaten
	// nur einmal in IndexedDB liegen. Alte Kopien ({ data }) bleiben lesbar; dedupeCheckpointBlobs()
	// stellt sie um. Ein toter Verweis (wegkompaktiert) liefert null → Suche im Log.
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
		})).then(Object.fromEntries);
	}

	// Vorhandene Checkpoint-Bildteile auf ihr Event im Log zeigen lassen ({ hash: seq });
	// für Selbstheilung nach Log-Suche (state.js) und Umstellung.
	function pointCheckpointBlobs(seqByHash) {
		const entries = Object.entries(seqByHash || {}).filter(([hash, seq]) => hash && Number(seq) > 0);
		if (!entries.length) return Promise.resolve();
		return rw("blobs", (s) => {
			for (const [hash, seq] of entries) {
				const key = STATE_CHECKPOINT_BLOB_PREFIX + hash;
				const req = s.getKey(key);
				req.onsuccess = () => { if (req.result !== undefined) s.put({ seq: Number(seq) }, key); };
			}
		});
	}

	// PERF: Lokaler Schnappschuss aller heftBlob-Events ({ maxSeq, entries: [[seq, hash, t, bytes], ...] })
	// im blobs-Store. Beim ersten Aufruf einmal im Worker (log-scan-worker.js), danach nur noch
	// inkrementell ab snap.maxSeq – so liest storageCheck() nicht jedes Mal alle 60k+ Events.
	let heftBlobIndexInFlight = null, heftBlobIndexGen = 0;
	async function heftBlobIndex() {
		ensureOpen();
		if (heftBlobIndexInFlight) return heftBlobIndexInFlight;
		const gen = heftBlobIndexGen;
		heftBlobIndexInFlight = (async () => {
			const [snap, top] = await Promise.all([
				ro("blobs", (s) => s.get(EVENT_HEFT_BLOBS_KEY)).catch(() => undefined),
				maxSeq(),
			]);
			if (snap && Number.isFinite(snap.maxSeq) && Array.isArray(snap.entries) && snap.maxSeq <= top) {
				if (snap.maxSeq === top) return snap.entries;
				const entries = snap.entries.slice();
				let nextMax = snap.maxSeq;
				if (top - snap.maxSeq <= 2000) {
					const added = await ro("events", (s) => s.getAll(IDBKeyRange.lowerBound(snap.maxSeq, true)));
					for (const ev of added || []) {
						const seq = Number(ev?.seq) || 0;
						if (seq > nextMax) nextMax = seq;
						if (ev?.type === "heftBlob" && ev.payload?.hash) {
							entries.push([seq, String(ev.payload.hash), String(ev.t || ""), typeof ev.payload.data === "string" ? ev.payload.data.length : -1]);
						}
					}
				} else {
					const part = await scanLog({ kind: "heftBlobs", afterSeq: snap.maxSeq });
					for (const row of part.entries) entries.push(row);
					nextMax = Math.max(nextMax, part.maxSeq || 0);
				}
				const maxSaved = Math.max(nextMax, top);
				if (gen === heftBlobIndexGen) await rw("blobs", (s) => s.put({ maxSeq: maxSaved, entries }, EVENT_HEFT_BLOBS_KEY)).catch(() => {});
				return entries;
			}
			const full = await scanLog({ kind: "heftBlobs" });
			const maxSaved = Math.max(full.maxSeq || 0, top);
			if (gen === heftBlobIndexGen) await rw("blobs", (s) => s.put({ maxSeq: maxSaved, entries: full.entries }, EVENT_HEFT_BLOBS_KEY)).catch(() => {});
			return full.entries;
		})();
		try { return await heftBlobIndexInFlight; }
		finally { heftBlobIndexInFlight = null; }
	}

	// seq des heftBlob-Events je Hash aus dem lokalen Index (statt komplettem Log-Scan).
	async function heftBlobSeqs(hashes) {
		ensureOpen();
		const wanted = new Set(hashes || []);
		const seqByHash = {};
		if (!wanted.size) return seqByHash;
		for (const [seq, hash, , bytes] of await heftBlobIndex()) {
			if (wanted.has(hash) && bytes >= 0) seqByHash[hash] = seq;
		}
		return seqByHash;
	}

	// Einmalige Umstellung alter Bild-Kopien auf Verweise; Marke in localStorage merkt sich den Abschluss.
	const CHECKPOINT_BLOB_DEDUPE_KEY = "impala67_checkpoint_blob_ptr_v1";
	async function dedupeCheckpointBlobs() {
		ensureOpen();
		try { if (localStorage.getItem(CHECKPOINT_BLOB_DEDUPE_KEY)) return 0; } catch {}
		const present = (await ro("blobs", (s) => s.getAllKeys(prefixRange(STATE_CHECKPOINT_BLOB_PREFIX))))
			.map((k) => String(k).slice(STATE_CHECKPOINT_BLOB_PREFIX.length));
		const seqByHash = await heftBlobSeqs(present);
		await pointCheckpointBlobs(seqByHash);
		try { localStorage.setItem(CHECKPOINT_BLOB_DEDUPE_KEY, U.now()); } catch {}
		return Object.keys(seqByHash).length;
	}

	// Kontrolle gegen doppelten Speicher (Speicherübersicht, MCP impala_storage_report).
	// Im Normalfall alles 0; liest das Log per Cursor komplett – nur auf Nachfrage, nie beim Start:
	// - checkpointCopies: Heft-Bilder als Kopie statt Verweis im Checkpoint
	// - deadPointers: Verweise auf nicht mehr vorhandene Events (heilen beim Laden)
	// - orphanImages: Bilder ohne Heftseite, älter als Schonfrist (fallen bei Kompaktierung)
	// - duplicateCache: dieselbe Datei in mehreren Caches (SW räumt beim Update auf)
	async function storageCheck() {
		ensureOpen();
		const mb = (n) => Math.round(n / 1e5) / 10;
		const blobSeqs = new Map();
		const parts = [];
		const check = {
			checkpointCopies: 0,
			checkpointCopiesMb: 0,
			deadPointers: 0,
			orphanImages: 0,
			orphanImagesMb: 0,
			duplicateCache: 0,
			duplicateCacheMb: 0,
		};
		await walkCursor(db.transaction("blobs").objectStore("blobs"), prefixRange(STATE_CHECKPOINT_BLOB_PREFIX), (cur) => {
			const v = cur.value;
			if (typeof v?.data === "string") { check.checkpointCopies++; check.checkpointCopiesMb += v.data.length; }
			else if (v?.seq) parts.push([String(cur.key).slice(STATE_CHECKPOINT_BLOB_PREFIX.length), Number(v.seq)]);
		});
		const keep = blobKeepNow();
		const live = keep ? new Set(keep.live) : null;
		for (const [seq, hash, t, bytes] of await heftBlobIndex()) {
			blobSeqs.set(seq, hash);
			if (live && !live.has(hash) && t < keep.since) {
				check.orphanImages++;
				check.orphanImagesMb += Math.max(0, bytes);
			}
		}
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
			check.duplicateCacheBytes = check.duplicateCacheMb;
			check.duplicateCacheMb = mb(check.duplicateCacheMb);
		}
		// Bytes für den Kern-Text (CORE.storageCheckText), MB für Diagnose und MCP.
		check.checkpointCopiesBytes = check.checkpointCopiesMb;
		check.orphanImagesBytes = check.orphanImagesMb;
		check.checkpointCopiesMb = mb(check.checkpointCopiesMb);
		check.orphanImagesMb = mb(check.orphanImagesMb);
		check.liveKnown = Boolean(live);
		check.ok = !check.checkpointCopies && !check.deadPointers && !check.orphanImages && !check.duplicateCache;
		return check;
	}

	const getStateCheckpointHeft = (hash) => ro("blobs", (s) => s.get(STATE_CHECKPOINT_HEFT_PREFIX + hash))
		.then((rec) => (rec && typeof rec.data === "string" ? rec.data : null));

	// Schreibt nur fehlende inhaltsadressierte Hashes (unveränderte Daten kosten nichts; bekannte
	// Bilder nur als Verweis) und löscht verwaiste Einträge in derselben Transaktion.
	function putPartitionedEntries(s, range, prefix, entries, known, seqByHash = null) {
		const checkReq = s.getAllKeys(range);
		checkReq.onsuccess = () => {
			const existing = new Set(checkReq.result || []);
			for (const [hash, data] of entries) {
				const key = prefix + hash;
				if (!existing.has(key)) {
					const seq = Number(seqByHash?.[hash]) || 0;
					s.put(seq ? { seq } : { data }, key);
				}
			}
			if (known) {
				for (const key of existing) {
					if (!known.has(String(key).slice(prefix.length))) s.delete(key);
				}
			}
		};
	}

	// Kernzustand und neue inhaltsadressierte Checkpoint-Teile gemeinsam committen.
	function putStateCheckpoint(checkpoint, heftBlobs, heftDocs, blobSeqs = null) {
		const validEntries = (map) => Object.entries(map || {}).filter(([hash, data]) => hash && typeof data === "string");
		const knownBlobs = checkpoint?.heftBlobSizes && typeof checkpoint.heftBlobSizes === "object"
			? new Set(Object.keys(checkpoint.heftBlobSizes)) : null;
		const knownHefte = checkpoint?.heftDocHashes && typeof checkpoint.heftDocHashes === "object"
			? new Set(Object.values(checkpoint.heftDocHashes)) : null;
		return rw("blobs", (s) => {
			putPartitionedEntries(s, prefixRange(STATE_CHECKPOINT_BLOB_PREFIX), STATE_CHECKPOINT_BLOB_PREFIX, validEntries(heftBlobs), knownBlobs, blobSeqs);
			if (knownHefte) putPartitionedEntries(s, prefixRange(STATE_CHECKPOINT_HEFT_PREFIX), STATE_CHECKPOINT_HEFT_PREFIX, validEntries(heftDocs), knownHefte);
			s.put(checkpoint, STATE_CHECKPOINT_KEY);
			s.delete(LEGACY_STATE_CHECKPOINT_KEY);
		});
	}

	// Bereits gespeicherte Checkpoint-Teile (Hashes), damit der Kern nur Neues schreiben lässt.
	function stateCheckpointPartHashes() {
		ensureOpen();
		const store = db.transaction("blobs").objectStore("blobs");
		const keys = (prefix) => val(store.getAllKeys(prefixRange(prefix)))
			.then((list) => (list || []).map((k) => String(k).slice(prefix.length)));
		return Promise.all([keys(STATE_CHECKPOINT_BLOB_PREFIX), keys(STATE_CHECKPOINT_HEFT_PREFIX)])
			.then(([blobs, hefte]) => ({ blobs, hefte }));
	}

	// FIX: Range-Delete statt Einzel-Deletes — Safari brach 276 Einzel-Deletes mit
	// „without an in-progress transaction“ ab.
	function clearStateCheckpoint({ keepHeftBlobs = false } = {}) {
		return rw("blobs", (s) => {
			s.delete(STATE_CHECKPOINT_KEY);
			s.delete(LEGACY_STATE_CHECKPOINT_KEY);
			if (!keepHeftBlobs) {
				s.delete(prefixRange(STATE_CHECKPOINT_BLOB_PREFIX));
				s.delete(prefixRange(STATE_CHECKPOINT_HEFT_PREFIX));
			}
		});
	}

	// Zentraler Object-URL-Cache (render.js, editor.js, pdfs.js, settings.js) direkt am Blob-Speicher,
	// damit Blobs beim Löschen und bei pagehide zuverlässig freigegeben werden.
	const OBJECT_URLS = new Map();
	// Verhindert doppelte Object-URLs (Memory-Leak) bei parallelen Aufrufen für dieselbe Blob-ID.
	const URL_PENDING = new Map();

	function blobUrl(id, fallbackType) {
		if (!id) return Promise.resolve(null);
		const hit = OBJECT_URLS.get(id);
		if (hit) return Promise.resolve(hit);
		const pending = URL_PENDING.get(id);
		if (pending) return pending;
		const p = (async () => {
			try {
				const rec = await getBlob(id);
				const buf = rec && (rec.buf || rec.data); // rec.data = Alt-Datensätze aus "notion"-DB
				if (!buf || !buf.byteLength) return null;
				const url = URL.createObjectURL(new Blob([buf], { type: rec.meta?.type || fallbackType || "" }));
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

	// Object-URL beim Löschen mit widerrufen, sonst hält er gelöschte Daten im Speicher. (Blob-GC: boot.js)
	const delBlob = (id) => { revokeBlobUrl(id); return rw("blobs", (s) => s.delete(id)); };

	// FIX: Nach pagehide sind alle Object-URLs tot; ohne Leeren liefert der Cache nach bfcache-Rückkehr widerrufene URLs.
	if (typeof window !== "undefined" && window.addEventListener) {
		window.addEventListener("pagehide", () => {
			for (const url of OBJECT_URLS.values()) URL.revokeObjectURL(url);
			OBJECT_URLS.clear();
		});
	}

	// Vecs (RAG-Embeddings): nicht Teil des Event-Logs, lokal neu berechenbar.
	// Jede Änderung geht an alle Suchindizes (rag-worker.js, auch in anderen Tabs): Sie lesen dann
	// nur diesen Eintrag neu, statt regelmäßig alle Vektoren einzulesen.
	let vecChannel = null;
	function vecChanged(key) {
		if (typeof BroadcastChannel === "undefined" || typeof window === "undefined") return;
		vecChannel ??= new BroadcastChannel("impala67-vecs");
		vecChannel.postMessage(key);
	}
	const putVec = (pageId, rec) => rw("vecs", (s) => s.put(rec, pageId)).then(() => vecChanged(pageId));
	const getVec = (pageId) => ro("vecs", (s) => s.get(pageId));
	const delVec = (pageId) => rw("vecs", (s) => s.delete(pageId)).then(() => vecChanged(pageId));
	const allVecs = async () => Object.fromEntries(await dump("vecs"));

	// Kompaktierungs-Regeln: compact-events.js. Untergrenze verhindert Wiedereinschleusen
	// wegkompaktierter Wegwerf-Events aus fremden Deltas. Bewusst nur diese UI-Typen:
	// alte pageUpdate-Patches von Offline-Geräten müssen weiter ankommen (Replay ist LWW über t).
	const COMPACT_FLOOR_KEY = "impala67_compact_floor";
	const DROPPABLE_TYPES = new Set(["uiTabsSet", "uiTreeSet"]);
	const compactFloor = () => localStorage.getItem(COMPACT_FLOOR_KEY) || "";

	// Exportiert für test/test-sync.mjs. _derived = vom Import selbst erzeugtes Merge-/Konflikt-Event:
	// zählt nicht als Nutzeränderung (verhindert falsche Konflikte bei Folge-Imports), wird aber
	// normal hochgeladen (Upload-Filter verwirft nur _remote).
	const isLocalOnly = (ev, unsyncedAfterSeq) => (ev.seq || 0) > unsyncedAfterSeq && !ev._remote && !ev._derived;

	const COMPACT_WORKER_TIMEOUT_MS = 60000;
	// Heft-Bilder: Live-Liste meldet state.js per setHeftBlobPolicy({ live, dropped }). Ohne
	// Policy bleiben alle je referenzierten Bilder; Schonfrist schützt Rückgängig, Versionen und späte Geräte.
	const HEFT_BLOB_GRACE_MS = 7 * 24 * 60 * 60 * 1000;
	let heftBlobPolicy = null;
	const setHeftBlobPolicy = (policy) => { heftBlobPolicy = policy && typeof policy.live === "function" ? policy : null; };

	function blobKeepNow() {
		let live = null;
		try { live = heftBlobPolicy?.live(); } catch (e) { console.warn("Heft-Bilder nicht lesbar, Bilder bleiben:", e); }
		if (!Array.isArray(live)) return null;
		return { live, since: new Date(Date.now() - HEFT_BLOB_GRACE_MS).toISOString() };
	}

	// Bevorzugt im Worker (vermeidet >1 s UI-Freeze); null = Fallback im Hauptthread.
	// terminate() bricht eine offene Transaktion ab — nichts wird halb gelöscht.
	function runDbWorker(url, message, label) {
		if (typeof Worker === "undefined") return Promise.resolve(null);
		return new Promise((resolve) => {
			let worker;
			const finish = (result) => { clearTimeout(timer); worker?.terminate(); resolve(result); };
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

	const DB_TASK_WORKER = new URL("./db-task-worker.js", import.meta.url);
	const compactInWorker = (minDrop, blobKeep) =>
		runDbWorker(new URL("./compact-worker.js", import.meta.url), { minDrop, blobKeep }, "Kompaktierung");

	// Auszug aus dem ganzen Log im Worker (Regeln/Auftragsarten: log-scan.js) statt allEvents() im UI-Thread.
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
		heftBlobIndexGen++;
		forgetKnownEventIds();
		localStorage.setItem(COMPACT_FLOOR_KEY, floor || U.now());
		// Weggefallene Bilder dem geladenen Zustand melden, damit der nächste Checkpoint ihre Verweise aufräumt.
		if (droppedBlobs?.length) {
			try { heftBlobPolicy?.dropped?.(droppedBlobs); } catch (e) { console.warn("Heft-Bilder nicht vergessen:", e); }
		}
		return dropped;
	}

	// PERF: Kompaktierung liest/sortiert das ganze Log — erst prüfen, wenn genug neue Events
	// hinzukamen (gemeinsam für Drive und Cloudflare).
	const COMPACT_CHECK_STEP = 200, COMPACT_CHECK_SEQ_KEY = "impala67_compact_checked_seq";
	async function compactLocalIfDue(force = false) {
		const top = await maxSeq();
		const checked = Math.min(Number(localStorage.getItem(COMPACT_CHECK_SEQ_KEY) || localStorage.getItem("impala67_drive_compact_checked_seq") || 0), top);
		if (!force && top - checked < COMPACT_CHECK_STEP) return 0;
		const dropped = await compactLocal(force ? 1 : COMPACT_CHECK_STEP);
		localStorage.setItem(COMPACT_CHECK_SEQ_KEY, String(top));
		return dropped;
	}

	// Einmalige v4-Migration: alten Heft-Transportzustand atomar durch heftOps-Baselines ersetzen.
	// upToSeq schützt vor Race Conditions (neuere Events bleiben erhalten).
	async function replaceHeftHistory(baselines = [], upToSeq = 0) {
		ensureOpen();
		const list = Array.isArray(baselines) ? baselines : [];
		list.forEach(validateEvent);
		const cutoff = Number(upToSeq || 0);
		return new Promise((resolve, reject) => {
			const tx = db.transaction(["events", "blobs"], "readwrite"), store = tx.objectStore("events");
			const write = () => {
				heftBlobIndexGen++;
				forgetKnownEventIds();
				// Löscht Events: Zähler und ID-Schnappschuss neu aufbauen.
				tx.objectStore("blobs").delete(EVENT_LOG_COUNT_KEY);
				tx.objectStore("blobs").delete(EVENT_KNOWN_IDS_KEY);
				tx.objectStore("blobs").delete(EVENT_HEFT_BLOBS_KEY);
				for (const event of list) { const { seq, ...clean } = event; store.add(clean); }
			};
			let req = null;
			if (cutoff > 0) {
				req = store.getAll(IDBKeyRange.upperBound(cutoff));
				req.onsuccess = () => {
					write();
					for (const ev of req.result || []) {
						if ((ev.type === "heftOps" || ev.type === "heftSnap") && ev.seq && ev.seq <= cutoff) store.delete(ev.seq);
					}
				};
				req.onerror = () => { try { tx.abort(); } catch {} };
			} else {
				write();
			}
			tx.oncomplete = () => resolve(list.length);
			tx.onerror = tx.onabort = () => reject(tx.error || req?.error);
		});
	}

	// Höchste lokale Sequenznummer — Basis des Sync-Wasserstands.
	// PERF: openKeyCursor vermeidet das Deserialisieren des letzten Events.
	async function maxSeq() {
		ensureOpen();
		const cur = await rawVal(db.transaction("events").objectStore("events").openKeyCursor(null, "prev"));
		return cur ? Number(cur.key) : 0;
	}

	// SECURITY: Exporte entfernen Klartext-Secrets standardmäßig; Drive-Transport steuert Ausnahme via SETTINGS_SYNC.
	const redactSecretsFromEvent = (ev) => SETTINGS_SYNC.sanitizeEvent(ev, false) || null;
	const filterEventsForSync = (events, includeSecrets = true) => SETTINGS_SYNC.sanitizeEvents(events, includeSecrets);
	// _remote/_remoteSource/_derived/seq sind gerätelokal; mitexportiert würden Backup-Events auf
	// Zielgeräten als „bereits gesynct“ nie hochgeladen.
	const stripLocalFlags = ({ _remote, _remoteSource, _derived, seq, ...ev }) => ev;

	// includeBlobs=false: PERF für den Drive-Snapshot; redactSecrets standardmäßig true (secure by default).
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

	// Drive-Snapshot im Worker: Das ganze Log zu lesen und zu verdichten hielt die Oberfläche an.
	async function exportSnapshot(redactSecrets) {
		ensureOpen();
		const res = await runDbWorker(DB_TASK_WORKER, { task: "snapshot", redactSecrets }, "Drive-Snapshot");
		return typeof res?.result === "string" ? res.result : exportAll({ includeBlobs: false, redactSecrets });
	}

	// Log im Worker sortiert abspielen und als Start-Checkpoint ablegen; false: nicht gelungen.
	async function sortedCheckpoint() {
		ensureOpen();
		return !!(await runDbWorker(DB_TASK_WORKER, { task: "sortedCheckpoint" }, "Sortiertes Neuladen"))?.result;
	}

	// FIX: Kaputte Events aussortieren statt ganze Transaktion zu werfen (sonst blockiert ein kaputtes
	// Paket den Sync dauerhaft). Numerische t-Werte (drive.js erlaubt Zahlen) zu ISO-Strings normalisieren.
	// Immer flache Kopie, damit der Transport-Payload unverändert bleibt.
	function normalizeEvent(ev) {
		if (!ev || typeof ev !== "object") return null;
		let { t } = ev;
		if (typeof t === "number") {
			if (!Number.isFinite(t)) return null;
			const date = new Date(t);
			if (Number.isNaN(date.getTime())) return null;
			t = date.toISOString();
		}
		if (!ev.id || typeof ev.type !== "string" || typeof t !== "string" || !t) return null;
		return { ...ev, t };
	}

	// Idempotenter Merge-Import. Seriell verkettet, damit parallele Syncs (Cloudflare + Drive)
	// zwischen Dublettenprüfung und Schreiben keine Events doppelt ablegen.
	// opts (Sync): unsyncedAfterSeq, conflictCheck (STATE.importConflicts), remote, remoteSource, allowSecrets, localEvents.
	let _importChain = Promise.resolve();
	function importAll(json, opts) {
		const run = _importChain.then(() => withImportLock(() => importAllNow(json, opts)));
		_importChain = run.catch(() => {});
		return run;
	}

	// Auch zwischen Tabs nacheinander: Eine Server-Nachricht erreicht alle zugleich, und jeder hielte
	// dieselben Events noch für neu – doppelt im Log, Konfliktkopien doppelt angelegt.
	// Hängt die Sperre an einem eingefrorenen Tab, geht es nach kurzer Zeit ohne sie weiter.
	const IMPORT_LOCK_WAIT_MS = 5000;
	async function withImportLock(fn) {
		if (typeof navigator === "undefined" || !navigator.locks?.request) return fn();
		const wait = new AbortController();
		const timer = setTimeout(() => wait.abort(), IMPORT_LOCK_WAIT_MS);
		let started = false;
		try {
			return await navigator.locks.request("impala67-import", { signal: wait.signal }, () => {
				started = true;
				clearTimeout(timer);
				return fn();
			});
		} catch (error) {
			if (started) throw error;
			return fn();
		} finally {
			clearTimeout(timer);
		}
	}

	async function importAllNow(json, opts = {}) {
		ensureOpen();
		const finishProfile = PERF_PROFILER.start("db.import", { remote: !!opts.remote }, 20);
		const data = typeof json === "string" ? JSON.parse(json) : json;
		// Alt-Exporte (app === "notion") bleiben importierbar.
		if (!data || typeof data !== "object" || (data.app !== "impala67" && data.app !== "notion")) {
			throw new Error("Keine Impala67-Exportdatei.");
		}
		const incoming = Array.isArray(data.events) ? data.events : [];
		// partialLocal (Cloudflare-Delta) reicht für Konflikt-Erkennung, aber nicht für Dubletten
		// und gelöste Konflikte → dafür immer alle bekannten lokalen IDs nachschlagen.
		const partialLocal = Array.isArray(opts.localEvents);
		const useKnownIds = partialLocal || typeof opts.unsyncedAfterSeq === "number";
		const local = partialLocal ? opts.localEvents : (useKnownIds ? [] : await allEvents());
		// Bekannte IDs nur nachschlagen (nicht ~80k kopieren); neue IDs getrennt halten, damit ein
		// fehlgeschlagener Import den Cache nicht verschmutzt.
		const knownEventIds = useKnownIds ? await ensureKnownEventIds() : null;
		const added = new Set();
		const seenIds = { has: (id) => added.has(id) || !!knownEventIds?.has(id), add: (id) => { added.add(id); } };
		for (const e of local) seenIds.add(e.id);

		const floor = compactFloor();
		const valid = [];
		let malformed = 0;
		for (const ev of incoming) {
			const norm = normalizeEvent(ev);
			if (norm) valid.push(norm);
			else malformed++;
		}
		if (malformed) console.warn("[importAll] " + malformed + " unbrauchbare Event(s) übersprungen (fehlende id/t/type).");
		const sanitized = opts.remote && opts.allowSecrets === false
			? SETTINGS_SYNC.sanitizeEvents(valid, false)
			: valid;
		const fresh = [];
		for (const raw of sanitized) {
			// Modellauswahl bleibt gerätelokal; nur wegwerfbare UI-Events unterhalb des Floors blockieren.
			const ev = opts.remote ? SETTINGS_SYNC.dropModelChoice(raw) : raw;
			if (!ev || seenIds.has(ev.id) || (floor && ev.t < floor && DROPPABLE_TYPES.has(ev.type))) continue;
			seenIds.add(ev.id);
			fresh.push(ev);
		}

		// Nur echte Downloads als _remote markieren (manueller Backup-Import muss normal hochladen);
		// Set vor Konfliktkopien bilden, damit diese normal syncen.
		const remoteIds = opts.remote ? new Set(fresh.map((ev) => ev.id)) : null;
		// Hybride logische Uhr (util.js) vor U.now() in Merge-/Konflikt-Events anheben, damit eine
		// nachgehende Geräteuhr keine Zeitstempel vor dem importierten Stand erzeugt.
		U.observeTimes(fresh);

		// Historie für Konfliktprüfung nur für die betroffenen Seiten im Worker lesen (impala-model
		// reconstruct_page nutzt payload.id / payload.pageId).
		let fullLog = useKnownIds ? null : local;
		const history = async () => (fullLog ??= await scanLog({
			kind: "pageEvents",
			ids: [...new Set(fresh.flatMap((ev) => [ev.payload?.id, ev.payload?.pageId]).filter((id) => typeof id === "string"))],
		}));

		const conflictDetails = [];
		const mergedDetails = [];
		if (typeof opts.unsyncedAfterSeq === "number" && fresh.length && typeof opts.conflictCheck === "function") {
			// Konflikt-Prüfung im Rust-Kern (impala-model conflict.rs): erst nur lokales Delta,
			// volle Historie nur bei needHistory. _remote/_derived sind keine lokalen Nutzeränderungen.
			const after = opts.unsyncedAfterSeq;
			let unsyncedLocal, localJson;
			if (!partialLocal && _importBatch && _importBatch.after === after && _importBatch.localJson !== null) {
				({ unsyncedLocal, localJson } = _importBatch);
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

		const remoteSource = opts.remoteSource || "drive";
		for (const ev of fresh) {
			delete ev.seq; // neue lokale Seq vergeben
			if (remoteIds?.has(ev.id)) {
				ev._remote = true;
				ev._remoteSource = remoteSource;
			}
		}
		if (fresh.length) await addEvent(fresh);

		const blobEntries = data.blobs && typeof data.blobs === "object" ? Object.entries(data.blobs) : [];
		// PERF: Sync-Pakete ohne Blobs überspringen allBlobKeys(); fehlende Blobs in einer Transaktion schreiben.
		if (blobEntries.length) {
			const have = new Set(await allBlobKeys());
			const missing = blobEntries.filter(([k]) => !isStateCheckpointKey(k) && !have.has(k));
			if (missing.length) await rw("blobs", (s) => {
				for (const [k, v] of missing) {
					// Eine beschädigte Datei überspringen (wie die nativen Apps), sonst fehlten auch alle übrigen.
					try { s.put({ buf: U.b64ToBuf(v.b64), meta: v.meta }, k); }
					catch (e) { console.warn("[importAll] Datei übersprungen:", k, e); }
				}
			});
		}

		// Tiefe Kopien für Live-Replay ohne Reload, damit UI-Module den Import-Payload nicht mutieren.
		const importedEvents = fresh.map((ev) => structuredClone(ev));
		finishProfile({ added: fresh.length, incoming: incoming.length });
		return { added: fresh.length, malformed, conflicts: conflictDetails.length, conflictDetails, merged: mergedDetails.length, mergedDetails, importedEvents };
	}

	const PAGE_RESET_TYPES = new Set([
		"pageCreate", "pageUpdate", "pageMove", "pageDelete", "pageTrash", "pageRestore", "pageArchive", "pageUnarchive",
		"heftOps", "heftSnap", "heftBlob", "heftUpdated",
		"gnFolderCreate", "gnFolderMove", "gnFolderDelete", "gnItemMove",
		"uiTreeSet", "uiTabsSet",
	]);

	// Lokaler Seiten-Reset: Page-, Heft-, GoodNotes- und seitenbezogene UI-Events, Vecs und Blobs
	// (außer bgImage) entsorgen; Settings überleben. Gesyncte Events können per Drive-Merge zurückkehren.
	// FIX: Löschungen synchron im onsuccess anstoßen (nach einem await schließt Safari die Transaktion).
	function clearPages() {
		ensureOpen();
		// KEY_LOG_RESET im Kern: Das Drive-Backup darf die Seiten beim Verdichten nicht verlieren.
		localStorage.setItem("impala67_drive_log_reset", "1");
		const t = db.transaction(["events", "vecs", "blobs"], "readwrite");
		const evStore = t.objectStore("events");
		heftBlobIndexGen++;
		forgetKnownEventIds();
		const evReq = evStore.getAll();
		evReq.onsuccess = () => { for (const ev of evReq.result) if (PAGE_RESET_TYPES.has(ev.type)) evStore.delete(ev.seq); };
		t.objectStore("vecs").clear();
		const blobStore = t.objectStore("blobs");
		const keysReq = blobStore.getAllKeys();
		keysReq.onsuccess = () => { for (const k of keysReq.result) if (k !== "bgImage") blobStore.delete(k); };
		return done(t).then(() => vecChanged(null));
	}

	return {
		open, isOpen: () => Boolean(db), addEvent, allEvents, scanLog, knownIds, eventAtSeq,
		eventLogInfo, eventsAfterSeqAll, filterEventsForSync, compactEvents, compactLocalIfDue,
		setHeftBlobPolicy, isLocalOnly, replaceHeftHistory, stateCheckpointPartHashes,
		pointCheckpointBlobs, heftBlobSeqs, dedupeCheckpointBlobs, storageCheck, maxSeq,
		putBlob, getBlob, delBlob, allBlobKeys, getStateCheckpoint, getStateCheckpointPayload,
		getStateCheckpointHeft, putStateCheckpoint, clearStateCheckpoint, isStateCheckpointKey,
		blobUrl, putVec, getVec, delVec, allVecs, exportAll, exportSnapshot, sortedCheckpoint, importAll, beginImportBatch,
		endImportBatch, clearPages,
	};
})();

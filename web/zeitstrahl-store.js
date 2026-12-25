"use strict";

import { CORE } from "./rust-core.js";
import { BUS } from "./event-bus.js";
import { U } from "./util.js";

// zeitstrahl-store.js — Getrennte Lehrer-Datenbank des KI-Zeitstrahls.
// Eigene IndexedDB („impala67-lehrer“), unabhängig vom Event-Log der Notizen: kein Sync,
// keine Seitenliste, keine Speichergrenzen der Bibliothek. Die Logik (Upsert, Layout, Quiz,
// Meistern) liegt im Rust-Kern (core/impala-lehrer); hier nur Ein-/Ausgabe und ein Zwischenspeicher.

const DB_NAME = "impala67-lehrer";
const STORE = "timelines";

let dbPromise = null;
let cache = null; // Map id → Zeitstrahl
let loading = null;

function openDb() {
	if (dbPromise) return dbPromise;
	dbPromise = new Promise((resolve, reject) => {
		if (typeof indexedDB === "undefined") return reject(new Error("IndexedDB nicht verfügbar"));
		const req = indexedDB.open(DB_NAME, 1);
		req.onupgradeneeded = () => {
			const db = req.result;
			if (!db.objectStoreNames.contains(STORE)) db.createObjectStore(STORE, { keyPath: "id" });
		};
		req.onsuccess = () => resolve(req.result);
		req.onerror = () => reject(req.error);
	}).catch((err) => { dbPromise = null; throw err; });
	return dbPromise;
}

function tx(mode, fn) {
	return openDb().then((db) => new Promise((resolve, reject) => {
		const t = db.transaction(STORE, mode);
		const out = fn(t.objectStore(STORE));
		t.oncomplete = () => resolve(out?.result ?? out);
		t.onerror = () => reject(t.error);
		t.onabort = () => reject(t.error);
	}));
}

// Ohne IndexedDB (Node-Tests) bleibt alles im Speicher.
async function load() {
	if (cache) return cache;
	if (!loading) {
		loading = (async () => {
			const map = new Map();
			try {
				const all = await tx("readonly", (st) => st.getAll());
				for (const tl of all || []) if (tl?.id) map.set(tl.id, tl);
			} catch { /* kein IndexedDB: leerer Speicher */ }
			cache = map;
			return map;
		})();
	}
	return loading;
}

// Schreibt in die Datenbank und meldet es den anderen Tabs; false = nicht gespeichert (Meldung steht schon da).
async function write(id, fn) {
	try { await tx("readwrite", fn); }
	catch (err) {
		if (typeof indexedDB === "undefined") return true; // Node-Tests: nur Speicher
		console.warn("Zeitstrahl nicht gespeichert:", err);
		U.toast("Zeitstrahl konnte nicht gespeichert werden: " + (err?.message || err), "error");
		return false;
	}
	channel?.postMessage(id);
	return true;
}

// Jeder Tab hält seinen eigenen Zwischenspeicher: Ohne Abgleich überschriebe ein zweiter Tab mit
// seinem alten Stand den ganzen Zeitstrahl samt Fortschritt.
const channel = typeof window !== "undefined" && typeof BroadcastChannel !== "undefined" ? new BroadcastChannel(DB_NAME) : null;
if (channel) {
	channel.unref?.(); // Node-Tests: nicht am Leben halten
	channel.onmessage = async (e) => {
		if (!cache) { await loading; if (!cache) return; }
		try {
			const tl = await tx("readonly", (st) => st.get(e.data));
			if (tl?.id) cache.set(tl.id, tl); else cache.delete(e.data);
			BUS.emit("zs:changed", e.data);
		} catch { /* Datenbank gerade nicht lesbar: Stand bleibt */ }
	};
}

const norm = (s) => String(s ?? "").trim().toLowerCase();

export const ZS_STORE = {
	/** Schon geladen? (Synchrones Zeichnen braucht den Zwischenspeicher.) */
	ready: () => !!cache,
	load,
	/** Synchron aus dem Zwischenspeicher (nach load()). */
	all() {
		return cache ? [...cache.values()].sort((a, b) => String(b.updated || "").localeCompare(String(a.updated || ""))) : [];
	},
	getSync(ref) {
		if (!cache || !ref) return null;
		if (cache.has(ref)) return cache.get(ref);
		const key = norm(ref);
		return [...cache.values()].find((tl) => norm(tl.title) === key || norm(tl.id) === key) || null;
	},
	async get(ref) {
		await load();
		return this.getSync(ref);
	},
	async put(tl) {
		await load();
		cache.set(tl.id, tl);
		const saved = await write(tl.id, (st) => st.put(tl));
		BUS.emit("zs:changed", tl.id);
		return saved;
	},
	async remove(id) {
		await load();
		cache.delete(id);
		await write(id, (st) => st.delete(id));
		BUS.emit("zs:changed", id);
	},
	/** Exportiert einen einzelnen oder alle Zeitstrahlen als JSON-Text. */
	exportJson(id) {
		const list = id ? [this.getSync(id)].filter(Boolean) : this.all();
		return JSON.stringify({ v: 1, exportedAt: now(), timelines: list }, null, 2);
	},
	/**
	 * Importiert eine JSON-Sicherung (einzelner Zeitstrahl oder { timelines: [...] }). Was hier neuer ist als in
	 * der Datei, bleibt stehen und kommt als `older` (Titel) zurück; `force` spielt auch diese Stände ein.
	 */
	async importJson(text, { force = false } = {}) {
		await load();
		let parsed;
		try { parsed = JSON.parse(String(text || "")); } catch { return { error: "Datei ist kein gültiges JSON." }; }
		const plan = safe(() => CORE.lehrerPlanImport([...cache.values()], parsed, force, now()));
		if (plan.error) return plan;
		for (const tl of plan.put) {
			cache.set(tl.id, tl);
			if (!await write(tl.id, (st) => st.put(tl))) return { error: `„${tl.title}“ konnte nicht gespeichert werden.` };
		}
		if (plan.put.length) BUS.emit("zs:changed", "import");
		return { ok: true, added: plan.added, updated: plan.updated, same: plan.same, older: plan.older };
	},
	/** Nur für Tests: Speicher leeren. */
	_reset() { cache = new Map(); loading = Promise.resolve(cache); },
};

// Dünne Hülle um den Kern: Zeit von außen, Fehler als { error }.
const now = () => new Date().toISOString();
const safe = (fn) => { try { return fn(); } catch (err) { return { error: String(err?.message || err) }; } };

export const ZS_CORE = {
	applyEdit: (tl, edit) => safe(() => {
		const out = CORE.lehrerApplyEdit(tl || null, edit, now());
		// Neuer Zeitstrahl: Die id eines inzwischen umbenannten darf er nicht übernehmen, sonst ersetzt er ihn.
		if (!tl && cache) {
			const base = out.timeline.id;
			for (let n = 2; cache.has(out.timeline.id); n++) out.timeline.id = `${base}-${n}`;
		}
		return out;
	}),
	view: (tl) => CORE.lehrerViewAt(tl, now()),
	recordQuiz: (tl, node, answers, confidences) => safe(() => CORE.lehrerRecordQuizFull(tl, node, answers, confidences || null, now())),
	recordPretest: (tl, node, answer) => safe(() => CORE.lehrerRecordPretest(tl, node, answer, now())),
	buildRefresh: (tl, max = 6) => safe(() => CORE.lehrerBuildRefresh(tl, now(), max)),
	recordRefresh: (tl, submissions) => safe(() => CORE.lehrerRecordRefresh(tl, submissions, now())),
	applyCheck: (tl, check) => safe(() => CORE.lehrerApplyCheck(tl, check, now())),
	describe: (tl, node) => safe(() => CORE.lehrerDescribe(tl, node || null)),
	listEntry: (tl) => CORE.lehrerListEntry(tl),
	toolDefs: () => { try { return CORE.lehrerToolDefs() || []; } catch { return []; } },
};

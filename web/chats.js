"use strict";

import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { CORE } from "./rust-core.js";

// chats.js — Chat-Sitzungen: localStorage ist Cache, das Event-Log ist die Wahrheit.
const KEY = "impala67.chats";
const CACHE_LIMIT = 200; // kürzt NUR den lokalen Cache — niemals das Event-Log

const atLeast = (a, b) => String(a || "") >= String(b || "");
const isTombstoneActive = (cur, updated) => Boolean(cur?.deleted && atLeast(cur.deletedAt, updated));
// Reihenfolge aus dem Kern; hin und her gehen nur die Sortierfelder, nicht die Nachrichten.
const sorted = (list) => {
	const byId = new Map(list.map((s) => [s.id, s]));
	const stubs = list.map(({ id, updated, created }) => ({ id, updated, created }));
	return JSON.parse(CORE.sortChatSessions(JSON.stringify(stubs))).map((s) => byId.get(s.id));
};

const sig = (s) => [s.updated, s.title, s.messages.length].join("|");

let _localParsed = null;
function readLocal() {
	if (_localParsed) return _localParsed;
	try {
		const parsed = JSON.parse(localStorage.getItem(KEY) || "[]");
		_localParsed = Array.isArray(parsed) ? parsed : [];
		return _localParsed;
	} catch { _localParsed = []; return _localParsed; }
}

// PERF: Die Liste gilt, bis der Kern eine Chat-Änderung meldet (STATE.chatRevision) oder hier
// geschrieben wird. Vorher baute sie jeder Render mit offenem Chat-Tab neu (200 Chats ≈ 80 ms).
let listCache = null, listRev = -1;
const keepCache = (list) => { listCache = list; listRev = STATE.chatRevision(); return list; };
const prints = new Map();
const textHash = (value) => {
	const text = String(value || "");
	let hash = 2166136261;
	for (let i = 0; i < text.length; i++) hash = Math.imul(hash ^ text.charCodeAt(i), 16777619);
	return (hash >>> 0).toString(36);
};
const printOf = (list) => (list || []).length + ":" + (list || [])
	.map((m) => [m.mid || "", m.role || "", textHash(m.content || m.reasoning), m.undone ? 1 : 0, m.answered ? 1 : 0, m.reasoning ? 1 : 0].join("~"))
	.join(",");

let writtenPrint = null;
const listPrint = (list) => list.map(sig).join(";");

function writeLocal(list) {
	const print = listPrint(list);
	if (print === writtenPrint) return;
	try {
		const slice = list.slice(0, CACHE_LIMIT);
		localStorage.setItem(KEY, JSON.stringify(slice));
		_localParsed = slice;
		writtenPrint = print;
	} catch (e) { console.warn("Chat-Verlauf konnte nicht lokal gespeichert werden:", e); }
}

function normalize(session) {
	if (!session?.id) return null;
	const json = CORE.normalizeChatSession(JSON.stringify(session), U.now());
	return json ? JSON.parse(json) : null;
}

function mergedSessions() {
	return STATE.mergedChatSessions(readLocal(), U.now());
}

const queueSync = (type, payload) =>
	STATE.dispatch(type, payload).catch((e) => {
		console.warn("Chat-Sync fehlgeschlagen:", e);
		U.toast?.("Chat konnte nicht gesichert werden: " + (e?.message || e), "error");
	});

export const CHATS = {
	load() {
		if (listCache && listRev === STATE.chatRevision()) return listCache;
		const list = mergedSessions();
		writeLocal(list);
		return keepCache(list);
	},

	get(id) {
		const key = String(id);
		return this.load().find((s) => s.id === key) || null;
	},

	// Nachrichten einer Sitzung als bearbeitbare Kopie für S.chat/S.sideChat. Kommt die Sitzung
	// aus dem Kern (S.chatSessions), sind Liste und Nachrichten eingefroren — der nächste push()
	// beim Senden warf dann, und die Antwort hing für immer auf „denkt nach“.
	// Läuft in diesem Chat gerade eine Antwort, gibt es dessen LEBENDE Liste zurück: Eine Kopie
	// bekäme die restliche Antwort nicht mehr mit, und die nächste Nachricht überschriebe sie.
	/** Zum Bearbeiten gekürzte Listen (chat-fullscreen.js): noch kein Stand zum Speichern oder Ersetzen. */
	editing: new WeakSet(),
	messages(id) {
		if (id && S.aiBusy && S.aiActiveChatId === id && S.aiActiveList) return S.aiActiveList;
		const s = id ? this.get(id) : null;
		if (!s) return [];
		prints.set(s.id, printOf(s.messages));
		return structuredClone(s.messages);
	},

	// Neuer Stand eines offenen Chats, wenn ihn ein anderes Gerät, ein zweiter Tab oder die andere Fläche
	// geändert hat; sonst null. Ungespeichertes in `messages` (z. B. zum Bearbeiten gekürzt) bleibt unangetastet.
	newer(id, messages) {
		const s = id ? this.get(id) : null;
		const print = printOf(messages);
		if (!s || prints.get(s.id) !== print || printOf(s.messages) === print) return null;
		return this.messages(id);
	},

	// Upsert EINER Sitzung. localOnly: nur im Gerät sichern (laufende KI-Antwort); migrateLocal
	// hebt einen danach abgebrochenen Stand beim Start ins Log.
	save(session, { localOnly = false } = {}) {
		const s = normalize(session);
		if (!s) return null;
		const list = sorted([s, ...this.load().filter((x) => x.id !== s.id)]);
		writeLocal(list);
		keepCache(list);
		if (localOnly) return s;
		const cur = S.chatSessions?.[s.id];
		if (!isTombstoneActive(cur, s.updated) && (!cur || cur.deleted || sig(normalize(cur)) !== sig(s))) queueSync("chatUpsert", s);
		return s;
	},

	rename(id, title) {
		const s = this.get(id);
		return s ? this.save({ ...s, title }) : null;
	},

	remove(id) {
		return this.removeMany([id]);
	},

	removeMany(ids) {
		const keys = new Set((Array.isArray(ids) ? ids : [ids]).filter(Boolean).map(String));
		if (!keys.size) return 0;
		const deletedAt = U.now();
		const list = this.load().filter((s) => !keys.has(s.id));
		writeLocal(list);
		keepCache(list);
		for (const key of keys) queueSync("chatDelete", { id: key, deletedAt });
		return keys.size;
	},

	async migrateLocal() {
		for (const raw of readLocal()) {
			const cur = S.chatSessions?.[raw?.id];
			// Regelfall ohne Umweg über den Kern: Der gespeicherte Stand ist mindestens so neu.
			if (cur && raw.updated && String(raw.updated) <= String(cur.updated || "")) continue;
			const s = normalize(raw);
			if (!s) continue;
			if (isTombstoneActive(cur, s.updated)) continue;
			if (!cur || String(s.updated) > String(cur.updated || "")) await STATE.dispatch("chatUpsert", s);
		}
	},

	persist(messages, idKey, fixedId, options) {
		if (!Array.isArray(messages) || !messages.length) return null;
		const wantedId = fixedId || S[idKey];
		const known = wantedId ? this.get(wantedId) : null;
		const s = known ? { ...known } : { id: wantedId || U.uid(), title: "", created: U.now(), updated: U.now(), messages: [] };
		if (!known && (!fixedId || !S[idKey])) S[idKey] = s.id;
		const print = printOf(messages);
		if ((prints.has(s.id) ? prints.get(s.id) : printOf(s.messages)) !== print) s.updated = U.now();
		// Hier nichts geändert, gespeichert ist aber anderes: Das ist der neuere Stand, nicht überschreiben.
		else if (known && printOf(known.messages) !== print) return known;
		prints.set(s.id, print);
		s.messages = messages;
		if (!s.title) {
			const first = messages.find((m) => m.role === "user");
			s.title = String(first?.content || "").slice(0, 60) || "Neuer Chat";
		}
		return this.save(s, options);
	},
};

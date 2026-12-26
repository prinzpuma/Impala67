"use strict";
import { U } from "./util.js";
import { BUS } from "./event-bus.js";
import { DB } from "./db.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { createCheckpointScheduler } from "./checkpoint-scheduler.js";
import { CORE } from "./rust-core.js";
import { installViews } from "./state-views.js";
import { yieldToMain } from "./cooperative.js";

// state.js — Zustand der App. Das Datenmodell (Zustand, Reducer, Laden aus Checkpoint und Log,
// Reihenfolge, Checkpoints, Abfragen) liegt im Rust-Kern (core/impala-model, hier ModelCore).
// Jede Änderung ist ein Event: dispatch() speichert es in IndexedDB und lässt es den Kern
// anwenden. Die Oberfläche liest über Abfragen und die Lese-Ansichten in S (state-views.js);
// Hefte und ihre Bilder nur über STATE.heftDoc/heftPage/heftBlob.
export { BUS } from "./event-bus.js";

// Der eine Zustand im Kern (je Tab).
const M = new CORE.ModelCore();

// Flüchtiger Zustand der Oberfläche (nicht im Log). Die gespeicherten Teile (pages, cards,
// decks, settings, …) hängt installViews() unten als nur lesbare Ansichten an.
export const S = {
	tabs: [], // offene Seiten- oder Chat-IDs (Präfix "chat:" für Chats); gespeichert per uiTabsSet
	activeTabId: null,
	chat: [],
	sideChat: [],
	sideChatId: null, // eigene gespeicherte Chat-Sitzung des Seitenpanels
	aiActiveChatType: "side", // "side" | "full"
	aiActiveChatId: null, // laufende Antwort bleibt an ihre Sitzung gebunden, auch nach Navigation
	highlightedPageId: null,
	highlightedDiff: null,
	currentPageId: null,
	currentWorkspaceId: "default",
	view: "home", // "home" | "page" | "library" | "chat" | "anki" | "noten" | "trash"
	pendingImage: null,
	pendingAttachmentTarget: null, // "side" | "full" — Chat, dem der ausgewählte Anhang gehört
	attachTarget: "side", // zuletzt geöffneter Datei-Dialog; Zuordnung erst nach Dateiauswahl
	settingsSection: "general",
	sidebarMode: "files", // "files" | "chats"
	navHistory: [],
	navIndex: -1,
	aiThinkingDraft: "",
	thinkingLiveExpanded: false,
	pdfOpen: true,
	aiBusy: false,
	aiActiveList: null, // Nachrichtenliste des laufenden Chats (Ziel der Antwort)
	aiStatus: "",
	aiDraft: "",
	aiOnline: null, // null = unbekannt, true/false = Ping-Ergebnis
	reviewShowBack: false,
	reviewCardId: null, // Karte bleibt von der Frage bis zur Bewertung fest angeheftet
	pendingTextFile: null, // { name, content, size } — langer geklebter Text als .txt-Anhang statt Fließtext
	pendingPdf: null, // { name, content, size, pages } — Chat-Anhang, wird nicht automatisch als Seite gespeichert
	availableModels: [], // vom Server abgefragte Modell-Liste (ephemer, nicht persistiert)
	modelMenuOpen: false,
	modelMenuAnchor: "panel", // "panel" | "full"
	modelMenuLoading: false,
	modelMenuSection: "root", // "root" | "models" | "thinking"
	refineOpenMid: null,
	libMode: "notion", // "notion" | "hefte"
	libFolder: null, // gnFolders-ID im Hefte-Regal, null = Wurzel
	libFilter: "",
	pageMenuOpenId: null,
	deckMenuOpenName: null,
	deckMenuLocation: null, // "sidebar" | "main"
	histVersions: null,
	histIndex: 0,
	histPageId: null,
	pendingNewPage: null, // { wsId, parentId } während der Vorlagen-Auswahl
	ankiTab: "decks", // "decks" | "browser" | "stats" | "archive" | "study"
	ankiDeck: null, // null = alle
	ankiCustomQueue: null, // Karten-IDs für Wiederholungssitzungen
	ankiCustomTitle: null, // "Heute gelernt" | "Alle Karten"
	ankiSort: "due", // "due" | "created" | "lapses" | "front"
	ankiFilter: "", // "" | "due" | "new" | "hard" | "off"
	ankiPick: null, // gewählte Karte in der Kartenliste
	ankiReturnDeck: null, // Stapel, von dem aus das Lernen begann
	ankiSearch: "",
	ankiBrowserLimit: 200,
};

// Offener Chat: Der Kern lässt seinen Tab gelten, auch bevor die Sitzung gespeichert ist.
let _currentChatId = null;
Object.defineProperty(S, "currentChatId", {
	get: () => _currentChatId,
	set: (id) => {
		_currentChatId = id ?? null;
		M.setCurrentChatId(_currentChatId == null ? undefined : String(_currentChatId));
	},
	enumerable: true,
});

// pages, cards, decks, settings, reviews … (nur lesbar, siehe state-views.js)
const VIEWS = installViews(S, M);

const parse = JSON.parse;
const parseOrNull = (json) => (json ? parse(json) : null);
const toDate = (now) => (now instanceof Date ? now : new Date(now));

function resolveFrom(list, map) {
	const out = [];
	for (let i = 0; i < list.length; i++) {
		const item = map[list[i]];
		if (item) out.push(item);
	}
	return out;
}

export const STATE = (() => {
	// Revisionen und Caches der Lese-Abfragen: Änderungen an Seiten/Karten leeren den jeweiligen Cache.
	let _pageRev = 0;
	let _cardRev = 0;
	let _learningRev = 0;
	let _chatRev = 0;
	let _stateRevision = 0;
	let _loading = false;
	let _queuedRemoteEvents = [];
	const _pageMemo = new Map();
	const _cardMemo = new Map();
	const _heftMeta = new Map();

	function cached(map, key, compute) {
		if (map.has(key)) return map.get(key);
		const value = compute();
		map.set(key, value);
		return value;
	}
	const pageMemo = (key, compute) => cached(_pageMemo, key, compute);
	const cardMemo = (key, compute) => cached(_cardMemo, key, compute);

	// FIX (Race Condition): serialisiert dispatch()-Aufrufe. Jeder Aufrufer erhält sein eigenes Promise;
	// ein Fehlschlag blockiert nachfolgende Aufrufe nicht.
	let _dispatchChain = Promise.resolve();
	function enqueue(fn) {
		const run = _dispatchChain.then(fn);
		_dispatchChain = run.then(() => undefined, () => undefined);
		return run;
	}

	// Offizielle Hooks: before läuft VOR dem Persistieren (z.B. Undo-Snapshot), after NACH dem Anwenden
	// + onChange (z.B. Broadcast an andere Tabs). Hook-Fehler werden geloggt, brechen dispatch aber nie ab.
	const _dispatchHooks = { before: [], after: [] };
	const _remoteHooks = [];
	const _importHooks = [];
	const onBeforeDispatch = (fn) => { _dispatchHooks.before.push(fn); };
	const onAfterDispatch = (fn) => { _dispatchHooks.after.push(fn); };
	// Live-Module (z.B. offenes Heft) hängen sich hier ein: fn(types: Set, events: Array).
	const onRemoteApplied = (fn) => { _remoteHooks.push(fn); };
	// Dieser Tab hat Events ins gemeinsame Log geholt (Sync, Drive, Backup): fn(events). Andere Tabs
	// holen sie nicht noch einmal – ihr eigener Import hält sie für bekannt – und müssen sie so erfahren.
	const onImported = (fn) => { _importHooks.push(fn); };
	const announceImported = (events) => { if (events?.length) runHooks(_importHooks, "Import-Hook:", events); };

	function runHooks(list, label, ...args) {
		for (const fn of list) {
			try { fn(...args); } catch (e) { console.warn(label, e); }
		}
	}
	function emitRemoteApplied(events) {
		const types = new Set();
		for (const ev of events) if (typeof ev?.type === "string") types.add(ev.type);
		runHooks(_remoteHooks, "remote-Hook:", types, events);
	}
	// boot.js setzt einmalig: STATE.onChange = () => RENDER.render();
	const notifyChange = (type, ev) => {
		if (typeof STATE.onChange === "function") STATE.onChange(type, ev);
	};

	// Meldung des Kerns verarbeiten: Ansichten/Abfragen invalidieren, geschlossene Seiten aus der UI
	// nehmen, gespeicherte Tabs übernehmen. meta ({ origin } oder { remote: true }) geht nur an die UI.
	function afterApply(ev, touched, meta) {
		_stateRevision++;
		VIEWS.touch(touched);
		// Workspace-Namen gehen in Seitenabfragen ein (Fach-Erkennung, Bibliothek).
		if (touched.pages || touched.heft || touched.workspaces) { _pageRev++; _pageMemo.clear(); }
		if (touched.cards || touched.decks || touched.reviews || touched.settings) { _cardRev++; _cardMemo.clear(); }
		if (touched.learningSessions) _learningRev++;
		if (touched.chatSessions) _chatRev++;
		if (touched.heft) _heftMeta.delete(touched.heft);
		if (touched.blob) _heftMeta.clear();
		if (touched.closedPages) closePageTabs(touched.closedPages);
		// Eigene Tab-Events sichern nur, was die Oberfläche schon zeigt (tabs.js).
		if (touched.tabs && meta?.remote) adoptTabs();
		if (!_loading) emitDomainEvents(ev, meta);
	}

	// Gespeicherte Tabs (uiTabsSet) in die Oberfläche übernehmen. Den aktiven Tab gibt nur der Start vor:
	// Danach bleibt offen, was hier gerade offen ist, auch wenn ein anderes Gerät den Tab wechselt oder
	// schließt. Sonst war ein anderer Tab markiert als angezeigt, und der nächste Klick ersetzte ihn.
	let _tabsLoaded = false;
	function adoptTabs() {
		const t = parse(M.tabs());
		const before = S.tabs || [];
		S.tabs = t.tabs;
		if (!_tabsLoaded) {
			_tabsLoaded = true;
			S.activeTabId = t.activeTabId;
			return;
		}
		const own = S.activeTabId;
		if (!own || S.tabs.includes(own)) return;
		if (String(own).startsWith("chat:") || (S.pages[own] && !S.pages[own].trashed)) {
			S.tabs.splice(Math.max(before.indexOf(own), 0), 0, own);
		} else {
			S.activeTabId = null;
		}
	}

	// Entfernte Seiten: Tabs und offene Ansicht schließen (gespeicherte Tabs schließt der Kern).
	function closePageTabs(list) {
		const gone = new Set(list || []);
		if (!gone.size) return;
		S.tabs = (S.tabs || []).filter((id) => !gone.has(id));
		if (gone.has(S.activeTabId)) S.activeTabId = null;
		if (gone.has(S.currentPageId)) {
			S.currentPageId = null;
			if (S.view === "page") S.view = "home";
		}
	}

	// Vektoren liegen bewusst außerhalb des Event-Logs; beim endgültigen Löschen müssen sie mit weg.
	function deletePageVector(pageId) {
		if (!pageId) return;
		try {
			DB.delVec(pageId)?.catch?.((err) => console.warn("Seitenvektor konnte nicht gelöscht werden:", err));
		} catch (err) {
			// Ohne geöffnete Datenbank (Tests) gibt es auch keinen Vektor.
			if (!String(err?.message || err).includes("DB.open")) console.warn("Seitenvektor konnte nicht gelöscht werden:", err);
		}
	}

	function emitDomainEvents(ev, meta) {
		const p = ev?.payload || {};
		switch (ev?.type) {
			case "pageDelete":
				deletePageVector(p.id);
				break;
			case "heftOps":
			case "heftSnap":
				BUS.emit("state:heft-changed", { pageId: p.pageId, event: ev, origin: meta?.origin, remote: !!meta?.remote });
				break;
			case "heftBlob":
				BUS.emit("state:heft-changed", { hash: p.hash, event: ev });
				break;
		}
	}

	// ---- Fremd-Events -----------------------------------------------------------------------
	// EIN Pfad für bereits persistierte Fremd-Events (Drive, Cloudflare, BroadcastChannel):
	// Uhr nachziehen, im Kern anwenden (sortiert nach Zeit), UI invalidieren, Live-Module informieren.
	const REMOTE = Object.freeze({ remote: true });
	function applyRemoteEvents(events) {
		const list = Array.isArray(events) ? events.filter((ev) => ev && typeof ev === "object") : [];
		if (!list.length) return [];
		if (_loading) {
			for (const ev of list) _queuedRemoteEvents.push(ev);
			return list;
		}
		return PERF_PROFILER.measure("state.remote-replay", () => {
			for (const ev of list) U.observeTime(ev.t);
			const applied = parse(M.applyRemote(JSON.stringify(list)));
			const ordered = applied.map(({ i, touched }) => {
				const ev = list[i];
				afterApply(ev, touched, REMOTE);
				return ev;
			});
			countForCheckpoint(ordered);
			notifyChange("syncImport", { payload: { count: ordered.length } });
			emitRemoteApplied(ordered);
			if (!M.replayOrdered()) {
				if (_remoteBatchDepth > 0) {
					_deferredReorder ??= [];
					for (const ev of ordered) _deferredReorder.push(ev);
				} else {
					reloadSorted(ordered);
				}
			}
			return ordered;
		}, { eventCount: list.length }, 16);
	}

	// Verspätete Fremd-Events können einen neueren lokalen Stand überschreiben; dann einmal sortiert
	// aus dem Log neu laden (in der dispatch-Kette, damit keine eigene Änderung dazwischen funkt).
	// PERF: Während eines Sync-Durchgangs (beginRemoteBatch/endRemoteBatch) erst am Ende neu laden.
	let _reorder = null, _remoteBatchDepth = 0, _deferredReorder = null;
	function beginRemoteBatch() { _remoteBatchDepth++; }
	async function endRemoteBatch() {
		if (_remoteBatchDepth > 0) _remoteBatchDepth--;
		if (_remoteBatchDepth === 0 && _deferredReorder) {
			const events = _deferredReorder;
			_deferredReorder = null;
			await reloadSorted(events);
		}
	}
	function reloadSorted(events) {
		if (_reorder) {
			for (const ev of events) _reorder.events.push(ev);
			return _reorder.promise;
		}
		const entry = { events: [...events], promise: null };
		_reorder = entry;
		// PERF: Das ganze Log spielt ein Worker ab; hier bleibt das Laden seines Checkpoints samt der Events, die
		// inzwischen dazukamen. Bis dahin geht die Bedienung weiter. Scheitert er, lädt load() das ganze Log selbst.
		const run = DB.sortedCheckpoint().catch(() => false).then(() => enqueue(async () => {
			const { events: changed } = _reorder;
			_reorder = null;
			await load();
			notifyChange("syncImport", { payload: { count: changed.length, reordered: true } });
			emitRemoteApplied(changed);
		}));
		entry.promise = run.catch((err) => { _reorder = null; console.warn("[state] Sortiertes Neuladen fehlgeschlagen:", err); });
		return entry.promise;
	}
	// Gerade importierte Events: hier anwenden und den anderen Tabs melden.
	const applyRemoteEventsCooperative = async (events) => {
		announceImported(events);
		return applyRemoteEvents(events);
	};

	// ---- Eigene Änderungen ------------------------------------------------------------------
	function finalizeLocal(ev, touched, meta, type = ev.type) {
		afterApply(ev, touched, meta);
		countForCheckpoint([ev]);
		notifyChange(type, ev);
		runHooks(_dispatchHooks.after, "dispatch-Hook (after):", ev);
	}

	async function dispatchOne(type, payload, meta) {
		if (typeof type !== "string" || !type) {
			console.error("[dispatch] Ungültiger Event-Typ:", type);
			throw new Error("dispatch erwartet einen Event-Typen als String, erhalten: " + typeof type);
		}
		// Append-only-Event darf keine Referenzen auf veränderliche Aufruferobjekte behalten.
		if (payload && typeof payload === "object") payload = structuredClone(payload);
		runHooks(_dispatchHooks.before, "dispatch-Hook (before):", type, payload);
		const json = CORE.ModelCore.localEvent(type, payload === undefined ? "" : JSON.stringify(payload), U.uid(), U.now());
		const ev = parse(json);
		// Erst persistieren, dann anwenden — sonst zeigt die UI bei Speicherfehlern (z.B. Quota voll) ungespeicherte Änderungen.
		try {
			await DB.addEvent(ev);
		} catch (e) {
			let quota = "";
			try {
				const est = await navigator.storage?.estimate?.();
				if (est?.quota) quota = " — Speicher: " + Math.round((est.usage || 0) / 1048576) + " von " + Math.round(est.quota / 1048576) + " MB belegt";
			} catch { /* Diagnose ist optional */ }
			U.toast("Speichern fehlgeschlagen" + quota + ": " + (e?.message || e), "error");
			throw e;
		}
		finalizeLocal(ev, parse(M.applyLocal(json)), meta, type);
		return ev;
	}
	// meta (optional, nicht gespeichert): { origin } — Erzeuger (z.B. Heft-Editor mit eigener Arbeitskopie).
	const dispatch = (type, payload, meta) => enqueue(() => dispatchOne(type, payload, meta));
	// Events, die vom Stand beim Schreiben abhängen: `build(M)` läuft erst, wenn alles davor angewandt ist,
	// und liefert [[type, payload], …].
	const dispatchBuilt = (build) => enqueue(async () => {
		for (const [type, payload] of build(M)) await dispatchOne(type, payload);
	});

	// Kern-Aufrufe, die selbst Events anwenden (KI-Werkzeuge, impala-tools): run(M, stamp) liefert JSON
	// mit events: [{ ev, touched }], damit spätere Operationen frühere sehen. Bei Speicherfehler lädt
	// der Zustand neu aus dem Log (ungespeicherte Events verschwinden wieder).
	const stamp = () => [U.uid(), U.now()];
	function commitEvents(getOut) {
		return enqueue(async () => {
			const out = getOut();
			const events = Array.isArray(out.events) ? out.events : [];
			try {
				// Eine Transaktion: Scheitert das Speichern, liegt kein halber Stand im Log.
				if (events.length) await DB.addEvent(events.map(({ ev }) => ev));
			} catch (e) {
				U.toast("Speichern fehlgeschlagen: " + (e?.message || e), "error");
				await load();
				throw e;
			}
			for (const { ev, touched } of events) finalizeLocal(ev, touched, undefined);
			return out;
		});
	}
	const commitCoreEvents = (run) => commitEvents(() => parse(run(M, stamp)));

	// Viele eigene Events auf einmal (Import): [[type, payload], …] in einer Transaktion.
	async function dispatchMany(list) {
		if (!list.length) return [];
		const out = await commitEvents(() => ({
			events: list.map(([type, raw]) => {
				const payload = raw && typeof raw === "object" ? structuredClone(raw) : raw;
				runHooks(_dispatchHooks.before, "dispatch-Hook (before):", type, payload);
				const json = CORE.ModelCore.localEvent(type, payload === undefined ? "" : JSON.stringify(payload), ...stamp());
				return { ev: parse(json), touched: parse(M.applyLocal(json)) };
			}),
		}));
		return out.events.map(({ ev }) => ev);
	}

	// ---- Start ------------------------------------------------------------------------------
	const LOAD_CHUNK = 2000;
	function feedEvents(events, full) {
		for (let i = 0; i < events.length; i += LOAD_CHUNK) {
			const chunk = i === 0 && events.length <= LOAD_CHUNK ? events : events.slice(i, i + LOAD_CHUNK);
			M.loadEvents(JSON.stringify(chunk), full);
		}
	}

	// Checkpoint + Rest des Logs, sonst das ganze Log. IndexedDB liest JS, rechnen tut der Kern.
	async function load() {
		const finishProfile = PERF_PROFILER.start("state.load", {}, 20);
		_loading = true;
		_queuedRemoteEvents = [];
		try {
			const [info, checkpoint] = await Promise.all([
				PERF_PROFILER.run("state.event-info", () => DB.eventLogInfo(), {}, 5),
				PERF_PROFILER.run("state.checkpoint-read", () => DB.getStateCheckpoint().catch(() => null), {}, 5),
			]);
			let boundary = null, tail = [], all = null;
			if (checkpoint) {
				const maxSeq = Number(checkpoint.maxSeq) || 0;
				[boundary, tail] = await PERF_PROFILER.run("state.checkpoint-tail", () => Promise.all([
					maxSeq ? DB.eventAtSeq(maxSeq) : Promise.resolve(null),
					DB.eventsAfterSeqAll(maxSeq, info.maxSeq),
				]), { fromSeq: maxSeq, toSeq: info.maxSeq }, 5);
			} else {
				all = await PERF_PROFILER.run("state.full-event-read", () => DB.allEvents(), {}, 5);
			}
			// Format: { maxSeq, heftDocHashes, heftBlobSizes, json } (JSON ungeparst an den Kern);
			// Kompatibilität: ältere Checkpoints liegen als ganzes Objekt vor.
			const checkpointJson = !checkpoint ? undefined : typeof checkpoint.json === "string" ? checkpoint.json : JSON.stringify(checkpoint);
			M.loadBegin(JSON.stringify({ info, boundary }), checkpointJson);
			feedEvents(tail, false);
			if (all) feedEvents(all, true);
			// Hefte des Checkpoints liegen als eigene Teile; fehlt eines, verwirft der Kern den Checkpoint.
			const heftHashes = [...new Set(Object.values(checkpoint?.heftDocHashes || {}))];
			if (heftHashes.length) {
				const docs = await Promise.all(heftHashes.map((hash) => DB.getStateCheckpointHeft(hash)));
				for (let i = 0; i < heftHashes.length; i++) {
					if (typeof docs[i] === "string") M.loadHeftDoc(heftHashes[i], docs[i]);
				}
			}
			let report = PERF_PROFILER.measure("state.core-load", () => parse(M.loadFinish(U.now())), { tail: tail.length }, 5);
			if (report.needAll) {
				all = await PERF_PROFILER.run("state.full-event-read", () => DB.allEvents(), {}, 5);
				feedEvents(all, true);
				report = PERF_PROFILER.measure("state.core-load", () => parse(M.loadFinish(U.now())), { full: all.length }, 5);
			}
			// Nur den ungültigen Kernzustand verwerfen: Heft-Bilder sind inhaltsadressiert und bleiben gültig.
			if (report.clearCheckpoint) DB.clearStateCheckpoint({ keepHeftBlobs: true }).catch(() => {});
			if (report.maxTime) U.observeTime(report.maxTime);
			// Der neue Kernzustand kennt den offenen Chat nicht (sortiertes Neuladen im laufenden Betrieb).
			M.setCurrentChatId(_currentChatId == null ? undefined : String(_currentChatId));
			VIEWS.reset();
			_pageRev++; _cardRev++; _learningRev++; _chatRev++; _stateRevision++;
			_pageMemo.clear(); _cardMemo.clear(); _heftMeta.clear();
			adoptTabs();
			_loading = false;
			registerHeftBlobPolicy();
			const queued = _queuedRemoteEvents;
			_queuedRemoteEvents = [];
			// Was der Start schon enthielt, erkennt der Kern nicht wieder: doppelte IDs aussortieren.
			if (queued.length) {
				const loadedIds = new Set();
				for (const ev of tail) if (ev?.id) loadedIds.add(ev.id);
				if (all) for (const ev of all) if (ev?.id) loadedIds.add(ev.id);
				const fresh = queued.filter((ev) => !ev?.id || !loadedIds.has(ev.id));
				if (fresh.length) applyRemoteEvents(fresh);
			}
			const { maxSeq, maxTime, count, replayed, checkpointUsed, rejectReason } = report;
			finishProfile({ count, replayed, checkpointUsed, ...(rejectReason ? { rejectReason } : {}) });
			return { maxSeq, maxTime, count, replayed, checkpointUsed };
		} catch (error) {
			finishProfile({ failed: true, errorName: error?.name || "Error", errorMessage: error?.message || String(error) });
			throw error;
		} finally {
			_loading = false;
		}
	}

	// ---- Heft-Bilder ------------------------------------------------------------------------
	// Die Kompaktierung (db.js) darf unreferenzierte Bilder verwerfen; während eines (Neu-)Ladens
	// gibt live() null zurück, damit alle Bilder erhalten bleiben. Einmalig im Leerlauf werden
	// alte Bild-Kopien im Checkpoint auf Event-Verweise umgestellt.
	let _blobDedupeQueued = false;
	function registerHeftBlobPolicy() {
		DB.setHeftBlobPolicy({
			live: () => (_loading ? null : parse(M.heftLiveBlobs())),
			dropped: (hashes) => {
				if (M.forgetHeftBlobs(JSON.stringify(hashes))) { _heftMeta.clear(); scheduleCheckpoint(); }
			},
		});
		if (_blobDedupeQueued) return;
		_blobDedupeQueued = true;
		setTimeout(() => {
			DB.dedupeCheckpointBlobs()
				.then((n) => { if (n) console.info("[state] " + n + " Heft-Bilder im Checkpoint auf Verweise umgestellt."); })
				.catch((e) => console.warn("[state] Checkpoint-Bilder nicht umgestellt:", e));
		}, 20000);
	}

	// Bilder aus dem Checkpoint werden nur bedarfsgerecht geladen; fehlt ein Teil, folgt Fallback über das Log.
	const hasHeftBlob = (hash) => M.hasHeftBlob(String(hash));
	const heftBlob = (hash) => (hash ? M.heftBlob(String(hash)) : undefined);
	const releaseHeftBlobs = (keep) => M.releaseHeftBlobs(JSON.stringify([...(keep || [])]));
	async function hydrateHeftBlobs(targetHashes = null) {
		const targets = JSON.stringify(targetHashes ? [...targetHashes] : null);
		const needed = parse(M.blobsToHydrate(targets));
		const found = {}, recovered = {}, repointed = {};
		const BATCH_SIZE = 4;
		for (let i = 0; i < needed.length; i += BATCH_SIZE) {
			const batch = needed.slice(i, i + BATCH_SIZE);
			try {
				const chunk = await PERF_PROFILER.run("state.checkpoint-heft-read", () => DB.getStateCheckpointPayload(batch), { count: batch.length }, 5);
				for (const [hash, data] of Object.entries(chunk || {})) if (typeof data === "string") found[hash] = data;
			} catch (error) {
				console.warn("[state] Fehler beim Lesen der Heft-Checkpoint-Blobs:", error);
			}
		}
		const missing = new Set();
		for (const hash of needed) if (typeof found[hash] !== "string") missing.add(hash);
		let recoveredCount = 0;
		if (missing.size) {
			console.warn("[state] Heft-Checkpoint-Payload unvollständig (" + missing.size + " fehlend), prüfe Event-Log:", [...missing]);
			const recover = (event) => {
				const p = event?.payload || {};
				if (event?.type !== "heftBlob" || !missing.has(p.hash) || typeof p.data !== "string") return;
				recovered[p.hash] = p.data;
				repointed[p.hash] = event.seq;
				recoveredCount++;
				missing.delete(p.hash);
			};
			// PERF: gezielt über den Bild-Index; das ganze Log (bis zu 200 MB) nur, wenn der Index nicht stimmt.
			const seqs = await DB.heftBlobSeqs(missing).catch(() => null);
			if (seqs) for (const seq of Object.values(seqs)) recover(await DB.eventAtSeq(seq));
			if (!seqs || Object.keys(seqs).some((hash) => missing.has(hash))) (await DB.allEvents()).forEach(recover);
		}
		M.hydrateHeftBlobs(targets, JSON.stringify(found), JSON.stringify(recovered));
		if (recoveredCount) _heftMeta.clear();
		// Selbstheilung: Checkpoint-Teil zeigt künftig auf das gefundene Event (keine zweite Log-Suche).
		DB.pointCheckpointBlobs(repointed).catch(() => {});
		return true;
	}

	// ---- Hefte (nur gezielte Abfragen, keine Kopie aller Hefte) --------------------------------
	const heftDoc = (pageId) => parseOrNull(pageId ? M.heftDoc(String(pageId)) : undefined);
	const heftText = (pageId) => M.heftDoc(String(pageId)) || "{}";
	// Wie heftDoc, aber ohne die Striche: Die holt heft-lazy-pages.js seitenweise.
	const heftHeads = (pageId) => parseOrNull(M.heftHeads(String(pageId)));
	const heftPage = (pageId, index) => parseOrNull(M.heftPage(String(pageId), Math.max(0, index | 0)));
	const heftPageById = (pageId, key) => parseOrNull(M.heftPageById(String(pageId), String(key)));
	const heftPageIds = (pageId) => parseOrNull(M.heftPageIds(String(pageId)));
	// Schatten des gespeicherten Hefts (CORE.HeftShadow) für den Heft-Editor, ohne Umweg über JS.
	const heftShadow = (pageId) => M.heftShadow(String(pageId)) || null;
	const heftIds = () => parse(M.heftIds());
	const heftImageRefs = (pageId) => parse(M.heftImageRefs(String(pageId)));
	// Heftbilder, deren Text noch zu lesen ist: [{ pageId, pageIdx, pageKey, imageId }].
	const heftOpenScans = () => parse(M.heftOpenScans());
	// Altbestand: seitenfüllende Bilder (PDF-Seiten, Scans) als Seitenhintergrund — Operationen oder null.
	const heftAdoptBackgroundOps = (pageId) => parseOrNull(M.heftAdoptBackgroundOps(String(pageId)));
	// { rev, pages, ocrText, updated, bytes } — gemerkt bis zum nächsten Event dieses Hefts.
	function heftMeta(pageId) {
		if (!pageId) return null;
		return cached(_heftMeta, pageId, () => {
			const json = M.heftMeta(String(pageId));
			return json ? Object.freeze(parse(json)) : null;
		});
	}
	// Heft samt ungespeicherter Operationen, ohne Zustandsänderung (Heft-Editor bei Fremdänderungen).
	const heftPreview = (pageId, ops) => parseOrNull(M.heftPreview(String(pageId), JSON.stringify(ops || [])));

	// ---- Checkpoint -------------------------------------------------------------------------
	async function persistCheckpoint() {
		const finishProfile = PERF_PROFILER.start("state.checkpoint-save", {}, 20);
		try {
			const revision = _stateRevision;
			const current = await PERF_PROFILER.run("state.checkpoint-save-info", () => DB.eventLogInfo(), {}, 5);
			const base = M.baseSeq();
			const [after, parts] = await Promise.all([
				current.maxSeq > base
					? PERF_PROFILER.run("state.checkpoint-save-tail", () => DB.eventsAfterSeqAll(base, current.maxSeq), { fromSeq: base, toSeq: current.maxSeq }, 5)
					: [],
				DB.stateCheckpointPartHashes(),
			]);
			// Der Checkpoint muss exakt zu current.maxSeq passen: kam inzwischen ein Event dazu, später erneut.
			if (revision !== _stateRevision) { finishProfile({ stale: true }); return false; }
			const metaJson = JSON.stringify({
				info: current,
				after: after.map((ev) => ({ id: ev?.id, seq: ev?.seq })),
				blobHashes: parts.blobs,
				heftHashes: parts.hefte,
			});
			const res = PERF_PROFILER.measure("state.checkpoint-build", () => (
				typeof M.checkpointSaveJs === "function" ? M.checkpointSaveJs(metaJson) : parse(M.checkpointSave(metaJson))
			), { eventCount: current.count }, 5);
			if (res.status === "written") {
				const blobKeys = Object.keys(res.blobs);
				// Neue Bilder als Verweis auf ihr heftBlob-Event speichern statt als zweite Kopie.
				const blobSeqs = {};
				for (const ev of after) {
					const h = ev?.type === "heftBlob" && ev.payload?.hash;
					if (h && res.blobs[h]) blobSeqs[h] = ev.seq;
				}
				// Nach einem vollen Neueinlesen liegen die Bilder vor dem Wasserstand: im Log nachschlagen.
				const unknown = blobKeys.filter((h) => !blobSeqs[h]);
				if (unknown.length) Object.assign(blobSeqs, await DB.heftBlobSeqs(unknown).catch(() => ({})));
				// PERF: Aufbau (Kern) und Schreiben (IndexedDB kopiert mehrere MB Text) in zwei Tasks trennen,
				// damit dazwischen Benutzereingaben durchkommen.
				await yieldToMain();
				try {
					await PERF_PROFILER.run("state.checkpoint-write", () => DB.putStateCheckpoint({ ...res.checkpointMeta, json: res.checkpoint }, res.blobs, res.hefte, blobSeqs), {
						eventCount: current.count, newHeftBlobs: blobKeys.length, newHefte: Object.keys(res.hefte).length,
					}, 5);
				} catch (error) {
					M.checkpointNotWritten(JSON.stringify(blobKeys));
					throw error;
				}
			}
			finishProfile({ eventCount: current.count, status: res.status });
			// Bei "out-of-order" alten Checkpoint behalten und erst nach sortiertem Neustart erneut versuchen.
			return res.status !== "stale";
		} catch (error) {
			finishProfile({ failed: true, errorName: error?.name || "Error", errorMessage: error?.message || String(error) });
			console.warn("[state] Start-Checkpoint konnte nicht gespeichert werden:", error);
			return false;
		}
	}
	const checkpointScheduler = createCheckpointScheduler(() => persistCheckpoint(), {
		// PERF (Tippen-First): Erst nach 10 s Ruhe plus Idle speichern; das Event-Log ist die Wahrheit.
		quietMs: 10000,
		onError: (error) => console.warn("[state] Start-Checkpoint fehlgeschlagen:", error),
	});
	const scheduleCheckpoint = () => checkpointScheduler.schedule();
	// In langen Sitzungen periodisch neu planen, damit der nächste Start nicht hunderte Events nachspielt.
	const CHECKPOINT_EVERY = 300;
	let _sinceCheckpoint = 0;
	// Ein Heft-Bild reicht schon (Import): Der Start liest jedes Bild seit dem letzten Checkpoint ganz
	// ein – 96 Scans waren 26 MB und rund 0,7 s bei jedem Start, bis 300 Events zusammenkamen.
	function countForCheckpoint(events) {
		_sinceCheckpoint += events.length;
		if (_sinceCheckpoint < CHECKPOINT_EVERY && !events.some((ev) => ev?.type === "heftBlob")) return;
		_sinceCheckpoint = 0;
		scheduleCheckpoint();
	}

	// ---- Abfragen ---------------------------------------------------------------------------
	const pagesOf = (list) => resolveFrom(list, S.pages);
	const cardsOf = (list) => resolveFrom(list, S.cards);
	const childPagesOf = (id) => pagesOf(pageMemo("childPages|" + (id || ""), () => parse(M.childPagesOf(id || undefined))));
	// PERF: Alle Kinderlisten aus EINEM Kern-Durchlauf je Seitenstand für Baumansichten (Sidebar, Bibliothek).
	const sidebarChildren = () => pageMemo("sidebarChildren", () => {
		const map = new Map();
		for (const [parent, ws, list] of parse(M.childrenIndex())) map.set(parent + "\u0000" + ws, list);
		return map;
	});
	const childrenOf = (id, wsId) => {
		const ws = M.childWorkspace(id || undefined, wsId || undefined, S.currentWorkspaceId || undefined);
		return pagesOf(sidebarChildren().get((id || "") + "\u0000" + ws) || []);
	};
	const pageSubtreeIds = (id) => new Set(parse(M.pageSubtree(String(id))));
	// Seite samt Unterseiten duplizieren (Kern): { id, payloads } der `pageCreate`-Events oder null.
	const duplicatePagePlan = (id, parentId, wsId, newId) =>
		parse(M.duplicatePagePlan(String(id), parentId ?? undefined, wsId || undefined, newId));
	// Markdown-Export eines Arbeitsbereichs (Kern): vorab nötige IDs { files, hefte }, dann [{ path, text | file | heft }].
	const markdownExportNeeds = (wsId) => parse(M.markdownExportNeeds(String(wsId)));
	const markdownExport = (wsId, files, hefte) => parse(M.markdownExport(String(wsId), JSON.stringify(files), hefte));
	const pageInTree = (pageId, rootId) => M.pageInTree(pageId || undefined, String(rootId));
	const deckInTree = (deck, root) => !!root && CORE.deckInTree(String(deck || ""), String(root));
	const isDeckArchived = (name) => M.isDeckArchived(String(name || ""));
	const isCardArchived = (c) => !!c && M.isCardArchived(String(c.id));
	const isPageArchived = (pgOrId) => {
		const id = typeof pgOrId === "object" ? pgOrId?.id : pgOrId;
		return !!id && M.isPageArchived(String(id));
	};
	const sortKeyOf = (pg) => (pg?.id ? M.sortKeyOf(String(pg.id)) : 0);
	const trashedPages = () => pagesOf(pageMemo("trashed", () => parse(M.trashedPages())));
	const activePages = () => pagesOf(pageMemo("active", () => parse(M.activePages())));
	// Zuletzt bearbeitet: [{ page, updated }]; bei Heften zählen auch die Striche.
	const recentPages = (limit) => pageMemo("recent|" + limit, () => M.recentPages(limit)).map(({ id, updated }) => ({ page: S.pages[id], updated })).filter((x) => x.page);
	const favoritePages = () => pagesOf(pageMemo("favorites", () => parse(M.favoritePages())));
	const archivedPages = () => pagesOf(pageMemo("archived", () => parse(M.archivedPages())));
	const archivedPageRoots = () => pagesOf(pageMemo("archivedRoots", () => parse(M.archivedPageRoots())));
	const activeCards = () => cardsOf(cardMemo("active", () => parse(M.activeCards())));
	const archivedDeckRoots = () => cardMemo("archivedDeckRoots", () => parse(M.archivedDeckRoots())).slice();
	const trashedDeckRoots = () => cardMemo("trashedDeckRoots", () => parse(M.trashedDeckRoots())).slice();
	const orphanArchivedCards = () => cardsOf(cardMemo("orphanArchived", () => parse(M.orphanArchivedCards())));
	const orphanTrashedCards = () => cardsOf(cardMemo("orphanTrashed", () => parse(M.orphanTrashedCards())));
	const activeDeckNames = (extraName = null) => cardMemo("activeDeckNames|" + (extraName || ""), () => Object.freeze(parse(M.activeDeckNames(extraName ? String(extraName) : null))));
	const deckLabel = (name) => CORE.deckLabel(String(name || ""));
	const deckParent = (name) => CORE.deckParent(String(name || ""));
	// Die Overlearning-Sperre des Kerns ist aus: Frisch bewertete Karten dürfen gleich wiederkommen.
	const OVERLEARN_LOCK = false;

	function studyDayWindow(now = new Date()) {
		const t = toDate(now);
		// Lerntag beginnt um 4 Uhr Ortszeit (wie Anki, `DAY_CUTOFF_HOURS` im Kern).
		const day = t.getDate() - (t.getHours() < 4 ? 1 : 0);
		return {
			t,
			dayStart: new Date(t.getFullYear(), t.getMonth(), day, 4),
			eod: new Date(t.getFullYear(), t.getMonth(), day + 1, 4),
		};
	}
	// „Noch 10“: erhöht das heutige Ziel über die Tagesportion hinaus, je Stapel und nur auf diesem Gerät.
	// Die Portion selbst (Einstellung cardsPortion, Standard 10) kennt der Kern.
	const TARGET_KEY = "impala67StudyTarget";
	const MORE_CARDS = 10;
	function studyTargets(dayStart) {
		try {
			const t = JSON.parse(localStorage.getItem(TARGET_KEY));
			if (t?.day === dayStart.getTime()) return t.decks;
		} catch { /* leer oder unlesbar: neues Ziel */ }
		return {};
	}
	const studyTarget = (deck, dayStart) => studyTargets(dayStart)[deck || ""];
	function studyMore(deck) {
		const { dayStart } = studyDayWindow();
		const decks = { ...studyTargets(dayStart), [deck || ""]: learnedToday(deck).length + MORE_CARDS };
		try { localStorage.setItem(TARGET_KEY, JSON.stringify({ day: dayStart.getTime(), decks })); } catch { /* Speicher gesperrt */ }
		_snapCache.map.clear();
	}
	// Karteikarten-Übersicht aus dem Kern (impala-model overview.rs): { today, decks }.
	// Immer der ganze Baum: Die Rechnung läuft über alle Karten, Einklappen (anki-overview.js) blendet nur aus.
	function cardsOverview() {
		return snapCached("overview", () => PERF_PROFILER.measure("anki.overview", () => {
			const { t, dayStart, eod } = studyDayWindow();
			return Object.freeze(parse(M.cardsOverview("[]", t.getTime(), dayStart.getTime(), eod.getTime(), OVERLEARN_LOCK, studyTarget(null, dayStart))));
		}, {}, 15));
	}
	// Heute gelernte Karten eines Stapels samt Unterstapeln (ohne ausgesetzte).
	const learnedToday = (deck) => cardsOf(parse(M.learnedToday(deck || undefined, studyDayWindow().dayStart.getTime())));
	// Stapel samt Unterstapeln umbenennen oder verschieben. Wirft mit Meldung, wenn der Name vergeben oder ungültig
	// ist: Sonst verschmölzen zwei Stapel unwiderruflich. Die offene Ansicht (S.ankiDeck) zieht mit.
	async function renameDeck(from, raw) {
		const to = M.checkDeckRename(from, raw);
		if (to === from) return;
		await dispatch("deckRename", { from, to });
		if (S.ankiDeck && deckInTree(S.ankiDeck, from)) S.ankiDeck = to + S.ankiDeck.slice(from.length);
	}
	// Stapel anlegen, liefert den bereinigten Namen; wirft mit Meldung bei ungültigem Namen. forCard: als Ziel einer Karte.
	async function createDeck(raw, forCard = false) {
		const { name, events } = parse(M.createDeck(String(raw), forCard));
		await dispatchMany(events);
		return name;
	}
	// Endgültig löschen; was inzwischen wieder aktiv in einem gelöschten Stapel liegt, bleibt (Kern: command/purge.rs).
	const purgeDeck = (name) => dispatchMany(parse(M.purgeDeck(String(name))));
	const emptyCardTrash = () => dispatchMany(parse(M.emptyCardTrash()));
	const deckConfOf = (deck) => cardMemo("deckConf|" + (deck || ""), () => Object.freeze(parse(M.deckConf(String(deck || "")))));
	const pageTitles = () => activePages().map((pg) => pg.title);
	// Titel → erste nicht gelöschte Seite (Archiv inklusive): [[Wiki-Links]] im Editor.
	const pagesByTitle = () => pageMemo("byTitle", () => {
		const pages = S.pages;
		const map = new Map();
		for (const [title, id] of parse(M.pagesByTitle())) {
			const pg = pages[id];
			if (pg) map.set(title, pg);
		}
		return map;
	});
	function findPage(title, options = {}) {
		if (!title) return null;
		const id = M.findPage(String(title), options.includeArchived !== false);
		return (id && S.pages[id]) || null;
	}
	// Seitenname für die KI: Titel, bei Duplikaten Pfad „Ordner/Titel“ (findPage löst ihn wieder auf).
	const pageLabel = (pg) => (pg ? M.pageLabel(String(pg.id)) || pg.title || "" : "");
	const backlinksOf = (pageId) => pagesOf(pageMemo("backlinks|" + pageId, () => parse(M.backlinksOf(String(pageId)))));

	// Seitensuche (impala-search im Kern): exakte Treffer (Titel +10, Fundstelle +1), Tippfehler-Treffer
	// aufgefüllt, archivierte unter den aktiven.
	function searchNotes(query, options = {}) {
		const q = String(query);
		return PERF_PROFILER.measure("search.notes", () => {
			if (!q) return [];
			const pages = S.pages;
			const out = [];
			for (const h of parse(M.searchNotes(q, !!options.includeArchived))) {
				const pg = pages[h.id];
				if (pg) out.push({ page: pg, score: h.score, terms: h.terms ?? undefined, snippet: h.snippet });
			}
			return out;
		}, { query: q.slice(0, 40) }, 15);
	}

	// Suchindex ein kurzes Stück weiter aufbauen; true = fertig. Die Befehlspalette ruft das nach dem
	// Öffnen wiederholt auf, sonst hält die erste Suche die Oberfläche bei Tausenden Seiten lange an.
	function warmSearch() {
		const end = performance.now() + 8;
		let done;
		do done = M.warmSearch(40); while (!done && performance.now() < end);
		return done;
	}

	// Dasselbe nach dem Start, ohne dass jemand sucht, aber nur Seitentexte und Rückverweise: Das Öffnen der
	// ersten Notiz wartet sonst darauf. true = fertig.
	const warmNotes = () => M.warmNotes(300);

	// Lernwarteschlange (impala-model study.rs). Tagesgrenzen in Ortszeit rechnet JS (Kern kennt keine
	// Zeitzone). Gemerkt bis zum nächsten Karten-Event, max. 2 s (zeitabhängige Fälligkeiten);
	// ausdrückliches `now` umgeht den Cache.
	const LEARN_AHEAD_MS = 20 * 60e3;
	const SNAP_LIST_KEYS = ["dueNow", "learnDue", "learnWaiting", "learnLaterToday", "reviewsDue", "newDue"];
	const _snapCache = { rev: -1, t: 0, map: new Map() };
	function snapCached(key, compute) {
		const t = Date.now();
		if (_snapCache.rev !== _cardRev || t - _snapCache.t > 2000) {
			_snapCache.map.clear();
			_snapCache.rev = _cardRev;
			_snapCache.t = t;
		}
		return cached(_snapCache.map, key, compute);
	}
	function computeStudySnapshot(deck, now = new Date()) {
		const { t, dayStart, eod } = studyDayWindow(now);
		const s = parse(M.studySnapshot(deck || undefined, t.getTime(), dayStart.getTime(), eod.getTime(), false, OVERLEARN_LOCK, studyTarget(deck, dayStart)));
		const snap = {
			counts: s.counts,
			nextLearnAt: s.nextLearnAt ? new Date(s.nextLearnAt) : null,
			lockedAhead: s.lockedAhead,
			heldBack: s.heldBack,
			done: s.done,
			finishedForNow: s.finishedForNow,
			available: s.available,
			now: t,
			endOfDay: eod,
			learnAheadMs: LEARN_AHEAD_MS,
		};
		for (const k of SNAP_LIST_KEYS) {
			let list = null;
			Object.defineProperty(snap, k, {
				get: () => (list ??= cardsOf(s[k])),
				enumerable: true,
			});
		}
		return snap;
	}
	function studySnapshot(deck, now) {
		if (now !== undefined) return computeStudySnapshot(deck, now);
		const key = "snap|" + (deck || "");
		return snapCached(key, () => PERF_PROFILER.measure("anki.study-snapshot", () => computeStudySnapshot(deck), { deck: String(deck || "all") }, 15));
	}
	// .slice(): Aufrufer dürfen das Ergebnis verändern, ohne den Zwischenspeicher zu beschädigen.
	const dueCards = () => studySnapshot(null).dueNow.slice();

	function learningStats(deck, now = new Date(), thinkMs = null) {
		return parse(M.learningStats(
			deck ? String(deck) : undefined,
			toDate(now).getTime(),
			thinkMs != null ? Number(thinkMs) : undefined,
		));
	}
	const thinkMedian = () => (typeof M?.thinkMedian === "function" ? M.thinkMedian() : 0);
	// Bewertung als cardReview-Payload und ihre Messwerte (vor dem Dispatch lesen).
	const rateCard = (id, grade, reviewId) => M.rateCard(id, grade, reviewId, Date.now(), Math.random());
	// Texte der vier Antwort-Knöpfe ("10 Min", "3 Tage", "2 Mon."): Nochmal, Schwer, Gut, Einfach.
	const reviewPreview = (id) => M.reviewPreview(id, Date.now());
	// Lernplan (FSRS-7) an die eigenen Antworten anpassen, sobald genug neue da sind. Die Gewichte
	// gehen als Einstellung an alle Geräte.
	async function adaptPlan() {
		const patch = M.adaptPlan();
		if (patch) await dispatch("settingsSet", patch);
	}
	const reviewLog = (id, grade, reviewId, measure) => M.reviewLog(id, grade, reviewId, measure, Date.now());


	// Seitenverlauf aus dem Log (append-only, also vollständig). Nur Events dieser Seite gehen in den Kern.
	async function pageHistory(pageId) {
		const events = (await DB.scanLog({ kind: "pageEvents", ids: [pageId] })).filter((ev) => ev?.payload?.id === pageId);
		return parse(CORE.pageHistory(JSON.stringify(events), String(pageId)));
	}

	// Konflikt-Prüfung eines Imports (db.js importAll) und Auflösung im Konflikt-Dialog.
	const importConflicts = (...args) => M.importConflicts(...args);
	const conflictWithTexts = (c) => parse(M.conflictWithTexts(JSON.stringify(c)));
	const conflictResolve = (c, action) => parse(M.conflictResolve(JSON.stringify(c), String(action)));

	// Lernanalyse (Wochenziel, Fächer, Tageszeit, Prognose) und Lernmuster aus dem Kern.
	function homeAnalysis(goalMin, days, pace, now) {
		const daysJson = JSON.stringify(days || []);
		const compute = (ts) => M.homeAnalysis(ts, goalMin, daysJson, pace);
		if (now !== undefined) {
			const ts = now ?? Date.now();
			return compute(typeof ts === "number" ? ts : new Date(ts).getTime());
		}
		const key = "home|" + _learningRev + "|" + goalMin + "|" + pace + "|" + daysJson;
		return snapCached(key, () => compute(Date.now()));
	}
	const computeGoal = (goalMin, days, today, pace) => M.computeGoal(goalMin, JSON.stringify(days || []), today, pace);
	const patternData = () => M.patternData();
	// Lernzeit je Tag und Lernphasen: der Kern hält die Summen und rechnet nur geänderte Tage neu.
	// live: laufende, noch nicht gespeicherte Sitzung (lernzeit.js) oder null.
	const learningTotals = (live) => M.learningTotals(live, Date.now());
	const studyDays = (live, count) => M.studyDays(live, Date.now(), count);
	// „Weißt du's noch?“: Karte des Tages { id, question, answer } oder null.
	const homeRecall = () => cardMemo("recall|" + U.dayKey(), () => M.homeRecall(Date.now()));

	return {
		onChange: null, dispatch, dispatchBuilt, dispatchMany, commitCoreEvents, applyRemoteEvents, applyRemoteEventsCooperative, beginRemoteBatch, endRemoteBatch, onBeforeDispatch, onAfterDispatch, onRemoteApplied, onImported, announceImported,
		load, hydrateHeftBlobs, hasHeftBlob, heftBlob, releaseHeftBlobs, heftDoc, heftText, heftHeads, heftShadow, heftPage, heftPageById, heftPageIds, heftIds, heftImageRefs, heftOpenScans, heftAdoptBackgroundOps, heftMeta, heftPreview,
		scheduleCheckpoint, checkpointNow: persistCheckpoint, loadedSeq: () => M.loadedSeq(), loadedTime: () => M.loadedTime(), cardRevision: () => _cardRev, pageRevision: () => _pageRev, chatRevision: () => _chatRev,
		importConflicts, conflictWithTexts, conflictResolve, childPagesOf, childrenOf, pageSubtreeIds, duplicatePagePlan, markdownExportNeeds, markdownExport, pageInTree, deckInTree,
		isDeckArchived, isCardArchived, isPageArchived, sortKeyOf, trashedPages, activePages, recentPages, favoritePages, archivedPages, archivedPageRoots, activeCards,
		archivedDeckRoots, orphanArchivedCards, trashedDeckRoots, orphanTrashedCards, pageTitles, pagesByTitle, findPage, pageLabel, warmSearch, warmNotes, searchNotes,
		pageTexts: () => M.pageTexts(),
		dueCards, studySnapshot, studyMore, MORE_CARDS, learningStats, thinkMedian, rateCard, reviewPreview, adaptPlan, reviewLog, deckConfOf, renameDeck, createDeck, purgeDeck, emptyCardTrash, backlinksOf, pageHistory,
		homeAnalysis, computeGoal, patternData, learningTotals, studyDays, homeRecall, activeDeckNames, cardsOverview, learnedToday, deckLabel, deckParent,
		topicMap: () => parse(M.topicMap(Date.now())),
		pageMap: () => parse(M.pageMap()),
		libraryNotionTree: (smart = null, tag = null, query = "") => parse(M.libraryNotionTree(smart || undefined, tag || undefined, String(query || ""))),
		libraryArchiveTree: (typeFilter = "all", query = "") => parse(M.libraryArchiveTree(String(typeFilter || "all"), String(query || ""))),
		libraryGnShelf: (folderId = null, filter = "all", query = "") => parse(M.libraryGnShelf(folderId || undefined, String(filter || "all"), String(query || ""))),
		gnFolderDirectCount: (folderId) => M.gnFolderDirectCount(String(folderId || "")),
		allGrades: () => parse(M.allGrades()),
		gradesBySubject: () => parse(M.gradesBySubject()),
		exportGradesMarkdown: (todayLabel = "") => M.exportGradesMarkdown(String(todayLabel)),
		mergedChatSessions: (localRaw = [], now = "") => parse(M.mergedChatSessions(JSON.stringify(localRaw), String(now))),
		// PERF: Je Seitenstand gemerkt; Lernzeit fragt bei jedem Render + alle 5 s (liest Unterseiten-Texte).
		pageSubject: (id, ignoreManual = false) => pageMemo("subject|" + id + "|" + !!ignoreManual, () => M.pageSubject(String(id || ""), !!ignoreManual)),
		cardSubject: (deck = "", pageId = null) => M.cardSubject(String(deck || ""), pageId ? String(pageId) : undefined),
	};
})();

// Breadcrumb-Elternkette (Workspace › Eltern › aktuelle Seite)
export function ancestorsOf(pg) {
	return pg?.id ? resolveFrom(parse(M.ancestorsOf(String(pg.id))), S.pages) : [];
}

// ★ Modell-Favoriten: "providerId::modelId", bewusst lokal (Quellen-IDs sind gerätespezifisch).
const MODEL_FAV_KEY = "impala67FavModels";
export function favModels() {
	return new Set(U.storage.getJson(MODEL_FAV_KEY, []));
}
export function toggleFavModel(key) {
	const s = favModels();
	s.has(key) ? s.delete(key) : s.add(key);
	U.storage.setJson(MODEL_FAV_KEY, [...s]);
}
export function removeProviderFavorites(providerId) {
	if (!providerId) return;
	const prefix = providerId + "::";
	const remaining = [...favModels()].filter((k) => !k.startsWith(prefix));
	U.storage.setJson(MODEL_FAV_KEY, remaining);
}

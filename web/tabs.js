"use strict";

import { S, STATE } from "./state.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { CHATS } from "./chats.js";
import { BUS } from "./event-bus.js";
import { POPOVERS } from "./popovers.js";
import { U } from "./util.js";
import {
	HOME, viewEntry, viewNameOf, navState, navSeqOf,
	activeHistory, getActiveSlot, syncState, ensureTabHistory,
	setActiveSlot, moveTabHistory, deleteTabHistory,
	resetHomeHistory, resetAllHistories, pushToHistory,
	createInheritedTabHistory, displayedEntry,
	prevValidIndex, nextValidIndex, canGoBack, canGoForward
} from "./nav-history.js";

const render = (...args) => BUS.emit("ui:render", args[0]);
const renderTabs = () => BUS.emit("ui:render-tabs");

// Der Tab-Arbeitsbereich wird als kleiner Snapshot gespeichert: Reihenfolge
// und aktiver Tab gehören zusammen. Chats sind jetzt Event-Log-/Drive-synchronisiert
// und dürfen deshalb genauso wie Seiten als Tab gespeichert und wiederhergestellt werden.
const syncableTabs = () => S.tabs.filter((id) => {
	if (typeof id !== "string") return false;
	// Der offene, noch leere „Neuer Chat“ zählt mit (Sitzung entsteht erst mit der ersten Nachricht)
	if (id.startsWith("chat:")) return Boolean(CHATS.get(id.slice(5))) || id === "chat:" + S.currentChatId;
	// Karteikarten sind eine Ansicht ohne Tab; ein „anki:main“ älterer Versionen fällt hier heraus.
	return Boolean(S.pages[id] && !S.pages[id].trashed);
}).slice(-12);

// Zuletzt im Event-Log stehender Tab-Stand. Unverändertes wird nicht erneut geschrieben:
// Jeder App-Wechsel (visibilitychange/pagehide/freeze) erzeugte sonst ein neues
// uiTabsSet-Event und stieß damit jedes Mal einen Sync-Lauf an.
let savedKey = null;
const sessionKey = () => JSON.stringify([syncableTabs(), S.activeTabId]);
const markSessionSaved = () => { savedKey = sessionKey(); };
STATE.onRemoteApplied((types) => { if (new Set(types).has("uiTabsSet")) markSessionSaved(); });

let saveTimer = 0;
function saveSessionSoon() {
	clearTimeout(saveTimer);
	saveTimer = setTimeout(() => {
		saveSessionNow().catch((e) => console.warn("Tabs konnten nicht gespeichert werden:", e));
	}, 350);
}
function saveSessionNow() {
	clearTimeout(saveTimer);
	saveTimer = 0;
	const key = sessionKey();
	if (key === savedKey) return Promise.resolve();
	savedKey = key;
	// Gespeichert ist genau `key`: Ein Tabwechsel während des Schreibens gälte sonst als gespeichert und ginge verloren.
	return STATE.dispatch("uiTabsSet", { tabs: syncableTabs(), activeTabId: S.activeTabId })
		.catch((e) => { savedKey = null; throw e; });
}

function dropEvictedTab() {
	while (S.tabs.length > 12) {
		const evicted = S.tabs.shift();
		deleteTabHistory(evicted);
	}
}

// Gibt zurück, wie der Tab aktiviert wurde: "existing" | "new" | "replaced" (+ oldId).
function activateTab(pageId, { newTab = false } = {}) {
	const existingIdx = S.tabs.indexOf(pageId);
	const activeIdx = S.activeTabId != null ? S.tabs.indexOf(S.activeTabId) : -1;

	if (existingIdx !== -1 && !newTab) {
		S.activeTabId = pageId;
		return { mode: "existing" };
	}
	if (newTab || activeIdx === -1 || !S.tabs.length) {
		if (existingIdx === -1) {
			S.tabs.push(pageId);
			dropEvictedTab();
		}
		S.activeTabId = pageId;
		return { mode: existingIdx === -1 ? "new" : "existing" };
	}
	const oldId = S.tabs[activeIdx];
	S.tabs[activeIdx] = pageId;
	S.tabs = S.tabs.filter((id, i) => id !== pageId || i === activeIdx);
	S.activeTabId = pageId;
	return { mode: "replaced", oldId };
}

// ---------- Browser-Verlauf: Browser-Zurück/Vor steuert den aktiven Tab ----------
const hasHistory = () => typeof window !== "undefined" && Boolean(window.history);
let browserSeq = 0;

function pushBrowserEntry() {
	if (!hasHistory()) return;
	browserSeq++;
	try { window.history.pushState(navState(browserSeq), ""); } catch { /* ignore */ }
}

function resetBrowserEntry() {
	if (!hasHistory()) return;
	browserSeq = 0;
	try { window.history.replaceState(navState(0), ""); } catch { /* ignore */ }
}

function onPopState(e) {
	const seq = navSeqOf(e.state);
	if (seq != null) {
		const dir = seq - browserSeq;
		browserSeq = seq;
		if (dir < 0) {
			if (canGoBack()) stepHistory(prevValidIndex());
		} else if (dir > 0) {
			if (canGoForward()) stepHistory(nextValidIndex());
		}
		return;
	}
	// Fremder Eintrag vor unserer Sitzung: solange der aktive Tab noch Zurück-Verlauf hat,
	// innerhalb der App zurückgehen statt die PWA zu verlassen.
	if (canGoBack()) {
		stepHistory(prevValidIndex());
		pushBrowserEntry();
	}
}

if (typeof window !== "undefined") window.addEventListener("popstate", onPopState);

// ---------- Ansichts-Wechsel für Verlaufsschritte (ohne Verlauf zu verändern) ----------
function applyPageState(pageId) {
	if (S.highlightedPageId && S.highlightedPageId !== pageId) {
		S.highlightedPageId = null;
		S.highlightedDiff = null;
	}
	if (String(pageId).startsWith("chat:")) {
		const chatId = pageId.slice(5);
		S.currentChatId = chatId;
		S.chat = CHATS.messages(chatId);
		S.view = "chat";
		S.sidebarMode = "chats";
		if (S.sideChatId === chatId) { S.sideChat = []; S.sideChatId = null; }
		return true;
	}
	const pg = S.pages[pageId];
	if (!pg) return false;
	S.currentPageId = pageId;
	S.sideContextOff = null;
	S.currentWorkspaceId = pg.workspaceId || "default";
	S.view = "page";
	S.sidebarMode = "files";
	return true;
}

function stepHistory(targetIdx) {
	const h = activeHistory();
	if (targetIdx < 0 || targetIdx >= h.entries.length) return;
	h.index = targetIdx;
	syncState();
	const id = h.entries[targetIdx];

	if (id === HOME) {
		// Tab bleibt offen in S.tabs; activeSlot bleibt erhalten, damit „Vor“ zurückführt.
		showHome();
		return;
	}
	const vn = viewNameOf(id);
	if (vn) {
		S.view = vn;
		S.sidebarMode = "files";
		S.activeTabId = null;
		POPOVERS.blurActive();
		render();
		return;
	}
	if (!applyPageState(id)) return;
	// Im aktiven Tab-Slot den Tab-Chip auf die Zielseite zurückstellen (falls nicht schon woanders offen).
	const slot = getActiveSlot();
	if (slot && slot !== id) {
		const slotIdx = S.tabs.indexOf(slot);
		if (slotIdx !== -1 && !S.tabs.includes(id)) {
			S.tabs[slotIdx] = id;
			moveTabHistory(slot, id);
		}
	}
	if (!S.tabs.includes(id)) {
		S.tabs.push(id);
		dropEvictedTab();
	}
	S.activeTabId = id;
	saveSessionSoon();
	POPOVERS.blurActive();
	render();
}

// ---------- Zentrale Navigation: tabspezifischer Verlauf, Home immer am Ende ----------
export function openPage(pageId, opts) {
	opts = opts || {};
	const fromEntry = displayedEntry();
	const fromNonTab = viewNameOf(fromEntry) !== null;
	const sourceHist = fromNonTab ? activeHistory() : null;

	if (!applyPageState(pageId)) return;

	if (opts.switchTab) {
		if (!S.tabs.includes(pageId)) {
			S.tabs.push(pageId);
			dropEvictedTab();
		}
		S.activeTabId = pageId;
		const h = ensureTabHistory(pageId);
		// Falls der Tab zuletzt per „Zurück“ auf Home/Bibliothek stand, stellt ein Klick auf
		// den Tab-Chip wieder die Seite dieses Tabs als aktiven Punkt im Verlauf ein.
		if (h.entries[h.index] !== pageId) {
			const idx = h.entries.lastIndexOf(pageId);
			if (idx !== -1) h.index = idx;
			else pushToHistory(h, pageId);
		}
		setActiveSlot(pageId);
		if (!opts.restoreSession) saveSessionSoon();
		POPOVERS.blurActive();
		render();
		return;
	}

	const res = activateTab(pageId, opts);

	if (opts.restoreSession) {
		ensureTabHistory(pageId);
		setActiveSlot(pageId);
	} else if (!opts.skipHistory) {
		let pushed = false;
		if (res.mode === "replaced") {
			moveTabHistory(res.oldId, pageId);
			pushed = pushToHistory(ensureTabHistory(pageId), pageId);
			setActiveSlot(pageId);
		} else if (res.mode === "new") {
			if (fromNonTab && sourceHist && !opts.newTab) {
				createInheritedTabHistory(pageId, sourceHist);
			} else {
				ensureTabHistory(pageId);
				setActiveSlot(pageId);
			}
			pushed = true;
		} else {
			// Bereits in einem Tab offen: zu diesem Tab wechseln.
			const h = ensureTabHistory(pageId);
			if (fromNonTab) {
				// Aus Bibliothek/Papierkorb/… auf einen bereits offenen Tab geklickt:
				// Herkunft direkt vor die Zielseite setzen (ohne die Zielseite zu doppeln).
				if (h.entries[h.index] === pageId && h.entries[h.index - 1] !== fromEntry) {
					h.entries = h.entries.slice(0, h.index);
					h.index = Math.max(h.entries.length - 1, 0);
					pushToHistory(h, fromEntry);
					pushed = pushToHistory(h, pageId) || true;
				} else if (h.entries[h.index] !== pageId) {
					if (h.entries[h.index] !== fromEntry) pushToHistory(h, fromEntry);
					pushed = pushToHistory(h, pageId) || true;
				}
			} else if (h.entries[h.index] !== pageId) {
				const idx = h.entries.lastIndexOf(pageId);
				if (idx !== -1) h.index = idx;
				else pushed = pushToHistory(h, pageId);
			}
			setActiveSlot(pageId);
		}
		if (pushed) pushBrowserEntry();
	}

	if (!opts.restoreSession) saveSessionSoon();
	POPOVERS.blurActive();
	render();
}

// Ansichten ohne Tab-Chip (Bibliothek, Papierkorb, Zeitstrahl, Noten, Karteikarten) als reguläre Verlaufsziele.
export function openView(viewName, opts) {
	opts = opts || {};
	const entry = viewEntry(viewName);
	S.view = viewName;
	S.sidebarMode = "files";
	S.activeTabId = null;
	if (viewName === "library") {
		if (opts.libMode) S.libMode = opts.libMode;
		if (opts.resetFolder !== false) S.libFolder = null;
	}
	if (!opts.skipHistory) {
		let pushed = false;
		if (getActiveSlot() != null) {
			// Aus einem offenen Tab in Bibliothek/Papierkorb/… gewechselt: Tab bleibt unberührt,
			// neuer Pfad beginnt sauber bei [HOME, view].
			resetHomeHistory(entry);
			pushed = true;
		} else {
			pushed = pushToHistory(activeHistory(), entry);
		}
		if (pushed) pushBrowserEntry();
	}
	POPOVERS.blurActive();
	render();
}

// Plus in der Tab-Leiste: neuen Tab mit der aktuellen Seite (oder Home-Seite) öffnen.
export function openNewTab(pageId) {
	const id = pageId || S.currentPageId || S.activeTabId;
	if (!id || String(id).startsWith("chat:")) {
		openHomeOverview();
		return;
	}
	openPage(id, { newTab: true });
}

export async function closeTab(pageId) {
	const idx = S.tabs.indexOf(pageId);
	if (idx === -1) return;
	if (pageId.startsWith("chat:")) {
		const chatId = pageId.slice(5);
		const isActiveChat = S.currentChatId === chatId;
		const messages = isActiveChat ? S.chat : (CHATS.get(chatId)?.messages || []);
		const busy = S.aiBusy && S.aiActiveChatId === chatId;
		const lastIsUser = messages.length && messages[messages.length - 1].role === "user";
		if (busy || lastIsUser) {
			const msg = busy
				? "Die KI antwortet gerade noch — Chat trotzdem schließen?"
				: "Diese Frage wurde noch nicht beantwortet — Chat trotzdem schließen?";
			if (!(await U.confirm(msg, { title: "Chat schließen", ok: "Schließen", danger: true }))) return;
		}
	}
	const i = S.tabs.indexOf(pageId);
	if (i === -1) return;
	const wasActive = S.activeTabId === pageId || getActiveSlot() === pageId;
	S.tabs.splice(i, 1);
	deleteTabHistory(pageId);
	saveSessionSoon();
	if (wasActive && S.activeTabId === pageId) {
		const next = S.tabs[i] || S.tabs[i - 1] || null;
		if (next) {
			openPage(next, { switchTab: true });
		} else {
			resetHomeHistory();
			showHome();
		}
	} else {
		renderTabs();
	}
}

// Die Home-Übersicht ist immer das feste Ende von „Zurück“ (Index 0).
function showHome() {
	S.view = "home";
	S.sidebarMode = "files";
	S.currentPageId = null;
	S.activeTabId = null;
	POPOVERS.blurActive();
	render();
}

export function openHomeOverview() {
	resetHomeHistory();
	showHome();
}

export function navBack() {
	const prev = prevValidIndex();
	if (prev === -1) return;
	stepHistory(prev);
}

export function navForward() {
	const next = nextValidIndex();
	if (next === -1) return;
	stepHistory(next);
}

// Wird nach STATE.load() aufgerufen. Ungültige/gelöschte Seiten und Chats werden
// ignoriert; die letzte gültige aktive Ansicht ist anschließend direkt geöffnet.
export async function restoreSession() {
	markSessionSaved();
	const tabs = syncableTabs();
	const active = tabs.includes(S.activeTabId) ? S.activeTabId : (tabs[tabs.length - 1] || null);
	if (tabs.length !== S.tabs.length || active !== S.activeTabId) {
		S.tabs = tabs;
		S.activeTabId = active;
		await saveSessionNow();
	}
	resetBrowserEntry();
	// Geräte-Einstellung „In der Heft-Bibliothek starten“: Tabs bleiben offen, angezeigt wird das Regal.
	let startLibrary = false;
	try { startLibrary = localStorage.getItem("impala67StartLibrary") === "on"; } catch { /* ignore */ }
	if (startLibrary) {
		resetAllHistories(S.tabs, viewEntry("library"));
		S.view = "library";
		S.libMode = "hefte";
		S.libFolder = null;
		S.activeTabId = null;
		pushBrowserEntry();
		return;
	}
	resetAllHistories(S.tabs);
	if (active) {
		openPage(active, { restoreSession: true });
		pushBrowserEntry();
	}
}

// Beim Hintergrundwechsel/Minimieren/Schließen sofort synchron speichern (Best Practice für PWA)
if (typeof document !== "undefined") {
	document.addEventListener("visibilitychange", () => {
		if (document.hidden) saveSessionNow().catch((e) => PERF_PROFILER.error("tabs-session-save-error", e));
	});
}
if (typeof window !== "undefined") {
	window.addEventListener("pagehide", () => { saveSessionNow().catch((e) => PERF_PROFILER.error("tabs-session-save-error", e)); });
	window.addEventListener("freeze", () => { saveSessionNow().catch((e) => PERF_PROFILER.error("tabs-session-save-error", e)); });
}

export const TABS = {
	openPage,
	openView,
	openNewTab,
	closeTab,
	navBack,
	navForward,
	canGoBack,
	canGoForward,
	openHomeOverview,
	restoreSession
};

BUS.on("tabs:nav-back", () => navBack());
BUS.on("tabs:nav-forward", () => navForward());
BUS.on("tabs:open-view", (opts) => {
	if (typeof opts === "string") openView(opts);
	else if (opts?.view) openView(opts.view, opts);
});

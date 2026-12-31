"use strict";

import { S, STATE } from "./state.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { CHATS } from "./chats.js";
import { BUS } from "./event-bus.js";
import { POPOVERS } from "./popovers.js";
import { U } from "./util.js";

// tabs.js — Tabs und Zurück/Vor in der Oberfläche. Welcher Tab offen ist und was in seinem Verlauf steht, regelt
// der Kern (STATE.tabNav). Ziele: "home", Seiten-ID, "chat:<id>" oder "view:<name>" für Ansichten ohne Tab
// (Bibliothek, Papierkorb, Zeitstrahl, Noten, Karteikarten).
const VIEW_PREFIX = "view:";

const render = (...args) => BUS.emit("ui:render", args[0]);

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

// ---------- Browser-Verlauf: Browser-Zurück/Vor steuert den aktiven Tab ----------
const hasHistory = () => typeof window !== "undefined" && Boolean(window.history);
let browserSeq = 0;
// Kennung dieses Seitenaufrufs: Verlaufseinträge eines früheren Ladens (Reload) gelten als fremd.
const SID = Math.random().toString(36).slice(2);
const navState = (seq) => ({ impalaNav: true, sid: SID, seq });
const navSeqOf = (state) => (state && state.sid === SID && Number.isInteger(state.seq) ? state.seq : null);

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
		if (dir < 0) navBack();
		else if (dir > 0) navForward();
		return;
	}
	// Fremder Eintrag vor unserer Sitzung: solange der aktive Tab noch Zurück-Verlauf hat,
	// innerhalb der App zurückgehen statt die PWA zu verlassen.
	if (S.canGoBack) {
		navBack();
		pushBrowserEntry();
	}
}

if (typeof window !== "undefined") window.addEventListener("popstate", onPopState);

// ---------- Angezeigtes Ziel in S übernehmen (ohne zu zeichnen) ----------
function showEntry(entry) {
	if (entry === "home") {
		S.view = "home";
		S.sidebarMode = "files";
		S.currentPageId = null;
	} else if (entry.startsWith(VIEW_PREFIX)) {
		S.view = entry.slice(VIEW_PREFIX.length);
		S.sidebarMode = "files";
	} else {
		showPage(entry);
	}
}
BUS.on("tabs:show", showEntry);

function showPage(pageId) {
	if (S.highlightedPageId && S.highlightedPageId !== pageId) {
		S.highlightedPageId = null;
		S.highlightedDiff = null;
	}
	if (String(pageId).startsWith("chat:")) {
		const chatId = pageId.slice(5);
		// Nach dem Leeren des Eingabefelds ist auch das Bearbeiten vorbei: Der Klick auf den Chat zeigt alles.
		const inp = U.el("mainChatInput");
		const emptied = inp && !inp.value.trim() && S.pendingAttachmentTarget !== "full";
		if (S.currentChatId !== chatId || emptied) BUS.emit("chat:leave", false);
		// Beim Bearbeiten bleibt die gekürzte Liste, sonst hinge „Senden“ die Nachricht unten an.
		if (S.currentChatId !== chatId || !CHATS.editing.has(S.chat)) {
			S.chat = (S.aiBusy && S.aiActiveChatId === chatId && S.aiActiveList) || CHATS.messages(chatId);
		}
		S.currentChatId = chatId;
		S.view = "chat";
		S.sidebarMode = "chats";
		if (S.sideChatId === chatId) { BUS.emit("chat:leave", true); S.sideChat = []; S.sideChatId = null; }
		return;
	}
	const pg = S.pages[pageId];
	if (!pg) return;
	S.currentPageId = pageId;
	S.sideContextOff = null;
	S.currentWorkspaceId = pg.workspaceId || "default";
	S.view = "page";
	S.sidebarMode = "files";
}

// Eine Aktion ausführen, zeigen und speichern.
function go(action, target) {
	const { step, current } = STATE.tabNav(action, target);
	// Auch ohne Wechsel: Wer die offene Seite nochmals öffnet, will ihren Arbeitsbereich und die Seitenliste sehen.
	showEntry(current);
	if (step) pushBrowserEntry();
	saveSessionSoon();
	POPOVERS.blurActive();
	render();
}

// ---------- Zentrale Navigation ----------
/** `newTab`: in neuem Tab öffnen; `switchTab`: auf einen Tab der Leiste geklickt. */
export function openPage(pageId, { newTab = false, switchTab = false } = {}) {
	if (!String(pageId).startsWith("chat:") && !S.pages[pageId]) return;
	go(switchTab ? "openTab" : newTab ? "openNew" : "open", pageId);
}

// Ansichten ohne Tab-Chip (Bibliothek, Papierkorb, Zeitstrahl, Noten, Karteikarten) als reguläre Verlaufsziele.
export function openView(viewName, { libMode, resetFolder = true } = {}) {
	if (viewName === "library") {
		if (libMode) S.libMode = libMode;
		if (resetFolder) S.libFolder = null;
	}
	go("open", VIEW_PREFIX + viewName);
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
	if (!S.tabs.includes(pageId)) return;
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
		if (isActiveChat) BUS.emit("chat:leave", false);
	}
	const shown = S.activeTabId === pageId;
	STATE.tabNav("close", pageId); // den Nachbarn zeigt „tabs:show“
	saveSessionSoon();
	if (!shown) { BUS.emit("ui:render-tabs"); return; }
	POPOVERS.blurActive();
	render();
}

export const openHomeOverview = () => go("home");
export const navBack = () => { if (S.canGoBack) go("back"); };
export const navForward = () => { if (S.canGoForward) go("forward"); };

// Wird nach STATE.load() aufgerufen. Ungültige/gelöschte Seiten und Chats werden
// ignoriert; die letzte gültige aktive Ansicht ist anschließend direkt geöffnet.
export function restoreSession() {
	// Geräte-Einstellung „In der Heft-Bibliothek starten“: Tabs bleiben offen, angezeigt wird das Regal.
	let startLibrary = false;
	try { startLibrary = localStorage.getItem("impala67StartLibrary") === "on"; } catch { /* ignore */ }
	if (startLibrary) {
		S.libMode = "hefte";
		S.libFolder = null;
	}
	const { current } = STATE.tabNav("restore", startLibrary ? VIEW_PREFIX + "library" : "");
	markSessionSaved();
	resetBrowserEntry();
	showEntry(current);
	if (current !== "home") pushBrowserEntry();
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
	openHomeOverview,
	restoreSession
};

BUS.on("tabs:nav-back", () => navBack());
BUS.on("tabs:nav-forward", () => navForward());
BUS.on("tabs:open-view", (opts) => {
	if (typeof opts === "string") openView(opts);
	else if (opts?.view) openView(opts.view, opts);
});

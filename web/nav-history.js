"use strict";

import { S } from "./state.js";
import { CHATS } from "./chats.js";

// nav-history.js — tabspezifischer Zustand der Zurück/Vor-Navigation (ohne Rendern).
// Jeder Tab hat seinen eigenen Verlauf { entries: [HOME, …], index }, genau wie ein
// Browser-Tab. HOME ist immer Index 0 — das Ende von „Zurück“ ist daher immer die
// Startseite. Ansichten ohne Tab-Chip (Bibliothek, Papierkorb, Zeitstrahl, Noten)
// sind reguläre Verlaufsziele ("view:<name>").

// Kennung dieses Seitenaufrufs: Verlaufseinträge eines früheren Ladens (Reload) gelten als fremd.
export const SID = Math.random().toString(36).slice(2);

export const HOME = "home";
export const VIEW_PREFIX = "view:";
const SPECIAL_VIEWS = new Set(["library", "trash", "zeitstrahl", "noten"]);

export const viewEntry = (view) => VIEW_PREFIX + view;
export const viewNameOf = (id) =>
	typeof id === "string" && id.startsWith(VIEW_PREFIX) ? id.slice(VIEW_PREFIX.length) : null;

const MAX_HISTORY = 40;

const makeHistory = (first) => (first && first !== HOME ? { entries: [HOME, first], index: 1 } : { entries: [HOME], index: 0 });

// Je offenem Tab (Schlüssel = aktuelle Tab-ID in S.tabs) ein eigener Verlauf.
const tabHistories = new Map();
// Verlauf für tab-unabhängige Ansichten (Home, Bibliothek, Papierkorb, Zeitstrahl, Noten).
let homeHistory = makeHistory();
// Aktiver Verlaufs-Slot: Tab-ID in tabHistories oder null (= homeHistory).
let activeSlot = null;

export const navState = (seq, extra) => ({ impalaNav: true, sid: SID, seq, ...extra });

export const navSeqOf = (state) =>
	state && state.sid === SID && Number.isInteger(state.seq) ? state.seq : null;

export function activeHistory() {
	if (activeSlot != null && tabHistories.has(activeSlot)) return tabHistories.get(activeSlot);
	return homeHistory;
}

export function getActiveSlot() {
	return activeSlot;
}

export function syncState() {
	const h = activeHistory();
	S.navHistory = h.entries;
	S.navIndex = h.index;
}

export function ensureTabHistory(tabId) {
	let h = tabHistories.get(tabId);
	if (!h) {
		h = makeHistory(tabId);
		tabHistories.set(tabId, h);
	}
	return h;
}

export function setActiveSlot(slot) {
	activeSlot = slot && tabHistories.has(slot) ? slot : null;
	syncState();
}

export function moveTabHistory(oldId, newId) {
	if (!oldId || !newId || oldId === newId) return;
	const h = tabHistories.get(oldId);
	if (h) {
		tabHistories.delete(oldId);
		tabHistories.set(newId, h);
	}
	if (activeSlot === oldId) activeSlot = newId;
	syncState();
}

export function deleteTabHistory(tabId) {
	tabHistories.delete(tabId);
	if (activeSlot === tabId) activeSlot = null;
	syncState();
}

export function resetHomeHistory(first) {
	homeHistory = makeHistory(first);
	activeSlot = null;
	syncState();
	return homeHistory;
}

export function resetAllHistories(tabs, initialHomeEntry) {
	tabHistories.clear();
	for (const id of tabs || []) tabHistories.set(id, makeHistory(id));
	homeHistory = makeHistory(initialHomeEntry);
	activeSlot = null;
	syncState();
}

export function pushToHistory(h, id) {
	if (!id) return false;
	if (h.entries[h.index] === id) { syncState(); return false; }
	h.entries = h.entries.slice(0, h.index + 1);
	h.entries.push(id);
	if (h.entries.length > MAX_HISTORY) {
		// HOME an Index 0 bleibt immer das feste Ende von „Zurück“.
		h.entries.splice(1, 1);
	}
	h.index = h.entries.length - 1;
	syncState();
	return true;
}

// Neuer Tab, der aus einer Nicht-Tab-Ansicht (z. B. Bibliothek) geöffnet wird, erbt deren
// bisherigen Pfad ([HOME, "view:library", heftId]), damit „Zurück“ dorthin zurückführt.
export function createInheritedTabHistory(tabId, sourceHistory) {
	const base = sourceHistory ? sourceHistory.entries.slice(0, sourceHistory.index + 1) : [HOME];
	if (base[0] !== HOME) base.unshift(HOME);
	const h = { entries: base, index: base.length - 1 };
	pushToHistory(h, tabId);
	tabHistories.set(tabId, h);
	activeSlot = tabId;
	syncState();
	return h;
}

export const entryAt = (i) => {
	const h = activeHistory();
	return i <= 0 ? HOME : h.entries[i];
};

export const currentEntry = () => {
	const h = activeHistory();
	return h.entries[h.index] ?? HOME;
};

// Das, was gerade angezeigt wird, als Verlaufs-ID.
export function displayedEntry() {
	switch (S.view) {
		case "home": return HOME;
		case "page": return S.currentPageId || HOME;
		case "chat": return S.currentChatId ? "chat:" + S.currentChatId : HOME;
		case "anki": return "anki:main";
		case "library":
		case "trash":
		case "zeitstrahl":
		case "noten":
			return viewEntry(S.view);
		default: return HOME;
	}
}

// Gelöschte Seiten, Seiten im Papierkorb und gelöschte Chats werden übersprungen.
export function isValidEntry(id) {
	if (!id) return false;
	if (id === HOME || id === "anki:main") return true;
	const vn = viewNameOf(id);
	if (vn) return SPECIAL_VIEWS.has(vn);
	if (id.startsWith("chat:")) return Boolean(CHATS.get(id.slice(5)));
	const pg = S.pages[id];
	return Boolean(pg && !pg.trashed);
}

export function prevValidIndex() {
	const h = activeHistory();
	let i = h.index - 1;
	while (i > 0 && !isValidEntry(h.entries[i])) i--;
	return h.index > 0 ? Math.max(i, 0) : -1;
}

export function nextValidIndex() {
	const h = activeHistory();
	for (let i = h.index + 1; i < h.entries.length; i++) {
		if (isValidEntry(h.entries[i])) return i;
	}
	return -1;
}

export const canGoBack = () => prevValidIndex() !== -1;
export const canGoForward = () => nextValidIndex() !== -1;

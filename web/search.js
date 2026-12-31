"use strict";

// search.js — Befehls-Menü (Strg+K) im Notion-Stil. Ersetzt die alte Sidebar-Suche:
// EIN Overlay für alles — Seiten (Titel + Volltext mit Fundstellen-Vorschau),
// Chats und Schnell-Aktionen. Bedienung per Tastatur (↑/↓, Enter, Esc) oder Maus.
// Die Aktionen lösen bewusst die vorhandenen Buttons/Flows der App aus — keine Doppel-Logik.

import { CORE } from "./rust-core.js";
import { S, STATE } from "./state.js";
import { yieldToMain } from "./cooperative.js";
import { U } from "./util.js";
import { CHATS } from "./chats.js";
import { TABS } from "./tabs.js";
import { RENDER } from "./render.js";
import { SETTINGS } from "./settings.js";
import { newPageFlow, openAnki, startNewChat, createPageInNewTab } from "./app-dialogs.js";
import { icon, pageIcon } from "./icons.js";
import { PLATFORM } from "./platform.js";
import { BUS } from "./event-bus.js";
import { searchSettings } from "./settings-schema.js";

let items = []; // aktuell angezeigte, auswählbare Einträge (für ↑/↓ und Enter)
let selIdx = 0;
let paletteMode = "command"; // "command" = Strg+K | "newTab" = Plus in der Tab-Leiste (Notion-Stil)
let lastFocus = null; // Fokus vor dem Oeffnen -> nach Esc/Hintergrund-Klick zurueckgeben
let renderTimer = 0; // Debounce-Handle fuer die Eingabe (siehe wirePalette)
// PERF: CHATS.load() parst localStorage-JSON komplett — das lief pro Tastendruck (und pro
// ↑/↓) erneut. Einmal je Palette-Sitzung reicht; beim Oeffnen/Schliessen verworfen.
let chatCache = null;
const loadChats = () => (chatCache || (chatCache = CHATS.load()));
let chatDocs = {}; // Suchtexte als JSON, je Palette-Sitzung einmal (mit/ohne Nachrichten)

function host() {
	let el = U.el("palette");
	if (!el) {
		el = document.createElement("div");
		el.id = "palette";
		el.hidden = true;
		document.body.appendChild(el);
		wirePalette(el);
	}
	return el;
}

export function isPaletteOpen() {
	const el = U.el("palette");
	return !!el && !el.hidden;
}

// Suchindex in kurzen Stücken aufbauen, solange die Palette offen ist; Tippen bleibt dabei flüssig.
let warming = null;
function warmIndex() {
	return warming ??= (async () => {
		try {
			while (isPaletteOpen() && !STATE.warmSearch()) await yieldToMain();
		} finally { warming = null; }
	})();
}

function openPaletteUi(mode, placeholder, opts = {}) {
	// WARUM: Fokus vor dem Oeffnen merken. Ohne das haengt der Fokus nach Esc am body
	// und Weitertippen im Editor ist weg.
	if (!isPaletteOpen()) lastFocus = document.activeElement;
	paletteMode = mode || "command";
	const el = host();
	chatCache = null; chatDocs = {}; // frische Sitzung -> Chat-Liste neu einlesen
	el.hidden = false;
	el.dataset.mode = paletteMode;
	el.innerHTML = '<div class="palette-box' + (paletteMode === "newTab" ? " palette-newtab" : "") + '">' +
		'<div class="palette-input-wrap">' +
			'<input id="paletteInput" placeholder="' + U.esc(placeholder || "Suchen oder Befehl eingeben…") + '" autocomplete="off">' +
			'<button type="button" class="icon-btn" data-palclose="1" aria-label="Schließen">' + icon("x") + '</button>' +
		'</div>' +
		'<div id="paletteList" class="palette-list"></div>' +
		(paletteMode === "newTab"
			? '<div class="palette-foot"><span><kbd>↵</kbd> Öffnen</span><span><kbd>Esc</kbd> Schließen</span></div>'
			: '<div class="palette-foot"><span><kbd>↵</kbd> Öffnen</span><span><kbd>⇧↵</kbd> Neuer Tab</span><span><kbd>Esc</kbd> Schließen</span></div>') +
		"</div>";
	selIdx = 0;
	renderList("");
	if (paletteMode === "command") warmIndex();
	const isTouch = PLATFORM.isTouch();
	const shouldFocus = opts.focus !== undefined ? !!opts.focus : !isTouch;
	const inp = U.el("paletteInput");
	if (shouldFocus && inp) inp.focus();
}

export function openPalette(opts) {
	openPaletteUi("command", "Suchen oder Befehl eingeben…", opts);
}

// Notion-artiges Menü beim „+“ in der Tab-Leiste: suchen & in neuem Tab öffnen
export function openNewTabMenu(opts) {
	openPaletteUi("newTab", "In neuem Tab öffnen…", opts);
}

export function closePalette() {
	// Virtuelle Tastatur schließen und Viewport vor dem DOM-Entfernen sauber entspannen
	if (document.activeElement && typeof document.activeElement.blur === "function") {
		document.activeElement.blur();
	}
	const el = U.el("palette");
	if (el) { el.hidden = true; el.innerHTML = ""; delete el.dataset.mode; }
	paletteMode = "command";
	// WARUM: laufender Debounce wuerde nach dem Schliessen noch suchen/rendern -> abbrechen.
	if (renderTimer) { clearTimeout(renderTimer); renderTimer = 0; }
	chatCache = null; chatDocs = {};
	const back = lastFocus;
	lastFocus = null;
	// Auf Touchgeräten Fokus nicht ungefragt zurückgeben, da sonst die Tastatur erneut aufpoppt
	const isTouch = PLATFORM.isTouch();
	if (!isTouch && back && back.isConnected && typeof back.focus === "function") back.focus();
}

// Der 🔍-Button in der Sidebar-Topbar öffnet/schließt ebenfalls das Befehls-Menü.
export function handleSearchToggle(opts) {
	if (isPaletteOpen()) closePalette();
	else openPalette(opts);
}

function actionItems() {
	const due = STATE.dueCards().length;
	// Sichtbarer Modus (auch bei „System folgen“), nicht der zuletzt gespeicherte
	const light = document.body.classList.contains("light");
	const click = (id) => () => { const b = U.el(id); if (b) b.click(); };
	return [
		{ id: "new-page", type: "action", icon: "plus", label: "Neue Seite", run: () => newPageFlow(S.currentWorkspaceId || Object.keys(S.workspaces)[0] || "default", null) },
		{ id: "review-cards", type: "action", icon: "cards", label: "Karten wiederholen" + (due ? " — " + due + " fällig" : ""), run: () => openAnki("study", null) },
		// FIX: #btnCards gibt es in index.html nicht mehr (UI-Entrümpelung) —
		// stummer No-Op. Direkt den Anki-Browser öffnen (wie case "btnCards" in app.js).
		{ id: "manage-cards", type: "action", icon: "cards", label: "Karten verwalten", run: () => openAnki("browser") },
		{ id: "toggle-theme", type: "action", icon: light ? "moon" : "sun", label: light ? "Dunkles Design" : "Helles Design", run: () => SETTINGS.setTheme(light ? "dark" : "light") },
		{ id: "open-archive", type: "action", icon: "archive", label: "Archiv in Bibliothek öffnen", run: () => {
			BUS.emit("tabs:open-view", { view: "library", libMode: "archive" });
		} },
		{ id: "open-trash", type: "action", icon: "trash", label: "Papierkorb öffnen", run: click("btnTrash") },
		{ id: "open-settings", type: "action", icon: "sliders", label: "Einstellungen öffnen", run: click("btnSettings") }
	];
}

// Treffer aus dem Einstellungs-Suchindex: Enter öffnet die Einstellungen direkt an dieser Stelle.
function settingItems(ql) {
	return searchSettings(ql, 4).map((it) => ({
		id: "setting:" + it.id, type: "action", icon: "sliders", label: it.label, kind: it.sectionLabel,
		run: () => BUS.emit("ui:open-settings", { section: it.section, focusKey: it.id }),
	}));
}

// Aktionen nur für das „+ Tab“-Menü (wie in Notion oben: Neuer Chat / Neue Seite)
function newTabActions() {
	const wsId = S.currentWorkspaceId || Object.keys(S.workspaces)[0] || "default";
	return [
		{ id: "new-chat", type: "action", icon: "sparkles", label: "Neuen Chat starten", kind: "Schnellaktion", run: () => {
			if (typeof startNewChat === "function") startNewChat({ newTab: true });
			else {
				// Fallback: Chat-Tab-Button / neue Session über Sidebar-Flow
				const b = U.el("btnChatTab");
				if (b) b.click();
			}
		} },
		{ id: "new-page", type: "action", icon: "file", label: "Neue Seite", kind: "Schnellaktion", run: async () => {
			// Immer in neuem Tab anlegen (wie Notion + → Neue Seite)
			if (typeof createPageInNewTab === "function") await createPageInNewTab(wsId, null);
			else await newPageFlow(wsId, null);
		} },
	];
}

function recentPages(limit) {
	return STATE.activePages().sort(U.byNewest).slice(0, limit);
}

// Breadcrumb-Pfad einer Seite für die New-Tab-Liste (Workspace › Eltern › …) via Rust-Kern.
const pathCache = new Map();
function pagePathLabel(pg) {
	if (!pg) return "";
	const memo = pathCache.get(pg.id);
	if (memo !== undefined) return memo;
	const parts = RENDER.ancestorsOf(pg).map((p) => p.title || "");
	const ws = S.workspaces[pg.workspaceId] || S.workspaces.default;
	const out = CORE.searchFormatPagePath(ws && ws.name ? ws.name : undefined, parts);
	pathCache.set(pg.id, out);
	return out;
}

function filterActionsByQuery(allActions, q) {
	const pairs = allActions.map((a) => [a.id, a.label]);
	const ids = new Set(JSON.parse(CORE.searchFilterActions(JSON.stringify(pairs), q)));
	return allActions.filter((a) => ids.has(a.id));
}

function filterChatsByQuery(allChats, q, includeMessages, limit) {
	const docs = chatDocs[includeMessages] ??= JSON.stringify(allChats.map((s) => ({
		id: String(s.id || ""),
		title: String(s.title || ""),
		messages: includeMessages ? (s.messages || []).map((m) => String(m.content || "")) : [],
	})));
	const ids = new Set(JSON.parse(CORE.searchChats(docs, q, includeMessages, limit)));
	return allChats.filter((s) => ids.has(String(s.id || "")));
}

function quickCreateItem(rawQ) {
	const title = rawQ.trim();
	if (title.length < 2) return null;
	const lower = title.toLowerCase();
	const exists = STATE.activePages().some((p) => String(p.title || "").trim().toLowerCase() === lower);
	if (exists) return null;
	return {
		id: "quick-create",
		type: "action",
		icon: "plus",
		label: "„" + title + "“ als neue Seite anlegen",
		kind: "Schnell-Notiz",
		run: async (opts) => {
			const wsId = S.currentWorkspaceId || Object.keys(S.workspaces)[0] || "default";
			const id = U.uid();
			await STATE.dispatch("pageCreate", {
				id, title, parentId: null, content: "", icon: null, tags: [], workspaceId: wsId,
			});
			TABS.openPage(id, opts && opts.newTab ? { newTab: true } : undefined);
		},
	};
}

function gather(q) {
	const ql = q.trim().toLowerCase();
	const rows = [];
	const quick = quickCreateItem(q);

	// Plus-Tab-Menü: Schnellaktionen oben, dann Seiten/Chats (Titel-Suche, mehr Treffer)
	if (paletteMode === "newTab") {
		const acts = filterActionsByQuery(newTabActions(), ql);
		if (acts.length) rows.push(...acts);
		const pages = (ql
			? STATE.activePages().filter((p) => (p.title || "").toLowerCase().includes(ql)
				|| pagePathLabel(p).toLowerCase().includes(ql))
			: recentPages(14)
		).sort(U.byNewest).slice(0, 50) // Ein Buchstabe trifft fast alles: Hunderte Zeilen je Tastendruck ruckeln.
			.map((p) => ({ type: "page", page: p, path: pagePathLabel(p) }));
		const chats = filterChatsByQuery(loadChats(), ql, false, ql ? 8 : 4);
		if (pages.length) rows.push({ head: ql ? "Seiten" : "Zuletzt" }, ...pages);
		if (chats.length) rows.push({ head: "Chats" }, ...chats.map((s) => ({ type: "chat", chat: s })));
		if (quick) rows.push({ head: "Neu anlegen" }, quick);
		return rows;
	}

	const pages = ql
		? STATE.searchNotes(ql, { includeArchived: true }).map((r) => ({ type: "page", page: r.page, snippet: r.snippet, terms: r.terms }))
		: recentPages(6).map((p) => ({ type: "page", page: p }));
	const chats = filterChatsByQuery(loadChats(), ql, true, ql ? 5 : 3);
	const acts = filterActionsByQuery(actionItems(), ql);
	const prefs = ql.length >= 2 ? settingItems(ql) : [];
	if (pages.length) rows.push({ head: ql ? "Seiten" : "Zuletzt bearbeitet" }, ...pages);
	if (chats.length) rows.push({ head: "Chats" }, ...chats.map((s) => ({ type: "chat", chat: s })));
	if (prefs.length) rows.push({ head: "Einstellungen" }, ...prefs);
	if (acts.length) rows.push({ head: "Aktionen" }, ...acts);
	if (quick) rows.push({ head: "Neu anlegen" }, quick);
	return rows;
}

// Auf dem Klartext mit den Bereichen aus dem Rust-Kern (`searchHighlightRanges`) markieren und stückweise escapen.
function mark(text, ql, terms) {
	const raw = String(text || "");
	if (!ql && (!terms || !terms.length)) return U.esc(raw);
	const ranges = CORE.searchHighlightRanges(raw, ql || "", terms || []);
	if (!ranges.length) return U.esc(raw);
	let out = "", last = 0;
	for (let i = 0; i < ranges.length; i += 2) {
		const start = ranges[i], end = ranges[i + 1];
		out += U.esc(raw.slice(last, start)) + "<mark>" + U.esc(raw.slice(start, end)) + "</mark>";
		last = end;
	}
	return out + U.esc(raw.slice(last));
}

function renderList(q) {
	const list = U.el("paletteList");
	if (!list) return;
	const ql = q.trim().toLowerCase();
	pathCache.clear(); // Titel/Eltern koennen sich zwischen Renders geaendert haben
	const rows = gather(q);
	items = rows.filter((r) => !r.head);
	if (selIdx >= items.length) selIdx = Math.max(0, items.length - 1);
	let i = 0;
	list.innerHTML = rows.map((r) => {
		if (r.head) return '<div class="palette-head">' + r.head + "</div>";
		const idx = i++;
		const sel = idx === selIdx ? " selected" : "";
		if (r.type === "page") {
			const pg = r.page;
			const snip = r.snippet ? CORE.searchPreview(pg.title || "", r.snippet) : "";
			const path = r.path || "";
			const terms = r.terms || [];
			return '<button class="palette-item' + sel + '" data-palidx="' + idx + '">' +
				'<span class="palette-icon">' + pageIcon(pg) + "</span>" +
				'<span class="palette-main"><span class="palette-title">' + mark(pg.title, ql, terms) + "</span>" +
				(path ? '<span class="palette-snip">' + mark(path, ql, terms) + "</span>"
					: (snip ? '<span class="palette-snip">' + mark(snip, ql, terms) + "</span>" : "")) +
				"</span>" +
				'<span class="palette-kind">' + (paletteMode === "newTab" && path ? U.esc(path.split(" › ").slice(-1)[0] || "") : (pg.archived ? "Archiv · " : "") + U.fmtDate(pg.updated)) + "</span></button>";
		}
		if (r.type === "chat") {
			return '<button class="palette-item' + sel + '" data-palidx="' + idx + '">' +
				'<span class="palette-icon">✦</span>' +
				'<span class="palette-main"><span class="palette-title">' + mark(r.chat.title || "Chat", ql) + "</span></span>" +
				'<span class="palette-kind">' + U.fmtDate(r.chat.updated || r.chat.created) + "</span></button>";
		}
		return '<button class="palette-item' + sel + '" data-palidx="' + idx + '">' +
			'<span class="palette-icon">' + icon(r.icon) + "</span>" +
			'<span class="palette-main"><span class="palette-title">' + mark(r.label, ql) + "</span></span>" +
			'<span class="palette-kind">' + U.esc(r.kind || "Aktion") + "</span></button>";
	}).join("") || '<div class="empty">Nichts gefunden</div>';
	const selEl = list.querySelector(".palette-item.selected");
	if (selEl) selEl.scrollIntoView({ block: "nearest" });
}

// PERF: ↑/↓ rief bisher renderList() — also komplette Volltextsuche plus Neuaufbau der
// ganzen Liste, nur um die Markierung zu verschieben. Auswahl ist reine Optik: Klasse
// umhaengen. Damit ruckelt Halten der Pfeiltaste auch bei vielen Seiten nicht mehr.
function moveSel(delta) {
	const list = U.el("paletteList");
	if (!items.length || !list) return;
	selIdx = Math.max(0, Math.min(items.length - 1, selIdx + delta));
	const nodes = list.querySelectorAll(".palette-item");
	let selEl = null;
	nodes.forEach((n) => {
		const isSel = Number(n.dataset.palidx) === selIdx;
		n.classList.toggle("selected", isSel);
		if (isSel) selEl = n;
	});
	if (selEl) selEl.scrollIntoView({ block: "nearest", inline: "nearest" });
}

function runItem(it, opts) {
	const asNewTab = paletteMode === "newTab" || !!(opts && opts.newTab);
	// WARUM: bei Treffer/Aktion keinen alten Fokus zurueckgeben - das Ziel setzt ihn selbst.
	if (it) lastFocus = null;
	closePalette();
	if (!it) return;
	if (it.type === "page") TABS.openPage(it.page.id, asNewTab ? { newTab: true } : undefined);
	else if (it.type === "chat") TABS.openPage("chat:" + it.chat.id, asNewTab ? { newTab: true } : undefined);
	else if (it.run) it.run({ newTab: asNewTab });
}

function wirePalette(el) {
	el.addEventListener("click", (e) => {
		if (e.target.closest("[data-palclose]")) { closePalette(); return; }
		const btn = e.target.closest("[data-palidx]");
		if (btn) { runItem(items[Number(btn.dataset.palidx)], { newTab: e.shiftKey || e.ctrlKey || e.metaKey }); return; }
		// Klick/Tap auf Hintergrund, leeren Listenbereich oder Box schließt das Menü
		if (e.target === el || e.target.id === "paletteList" || e.target.classList.contains("palette-box") || e.target.classList.contains("empty")) {
			closePalette();
		}
	});
	// WARUM: jeder Tastendruck lief sofort durch Volltextsuche + kompletten Listenaufbau
	// -> Tippen ruckelte bei vielen Seiten. 120ms sammeln und per rAF rendern.
	el.addEventListener("input", (e) => {
		if (e.target.id !== "paletteInput") return;
		selIdx = 0;
		const val = e.target.value;
		if (renderTimer) clearTimeout(renderTimer);
		const timer = renderTimer = setTimeout(async () => {
			if (paletteMode === "command") await warmIndex().catch(() => { /* dann baut die Suche selbst fertig */ });
			requestAnimationFrame(() => {
				if (renderTimer !== timer) return; // inzwischen weitergetippt, Enter gedrückt oder geschlossen
				renderTimer = 0;
				renderList(val);
			});
		}, 120);
	});
	el.addEventListener("keydown", (e) => {
		if (!el.contains(e.target)) return;
		if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
			e.preventDefault();
			e.stopPropagation();
			closePalette();
			return;
		}
		const inputVal = (U.el("paletteInput") || {}).value || "";
		// WARUM: Debounce kann noch offen sein -> vor Navigation/Enter erst aktuell rendern,
		// sonst oeffnet Enter einen Treffer zur alten Eingabe.
		if (renderTimer && (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Enter")) {
			clearTimeout(renderTimer); renderTimer = 0; renderList(inputVal);
		}
		if (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Enter" || e.key === "Escape") e.stopPropagation();
		if (e.key === "ArrowDown") { e.preventDefault(); moveSel(1); }
		else if (e.key === "ArrowUp") { e.preventDefault(); moveSel(-1); }
		else if (e.key === "Enter") { e.preventDefault(); runItem(items[selIdx], { newTab: e.shiftKey || e.ctrlKey || e.metaKey }); }
		else if (e.key === "Escape") { e.preventDefault(); closePalette(); }
	});
}

export const SEARCH = {
	openPalette,
	openNewTabMenu,
	closePalette,
	isPaletteOpen,
	handleSearchToggle
};

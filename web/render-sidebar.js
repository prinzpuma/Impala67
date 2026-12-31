"use strict";
// render-sidebar.js — Sidebar (Seitenbaum, Chats, Stapel, Zeitstrahl), Topbar-Pille,
// Seitenmenüs und Tab-Leiste. Aus render.js ausgelagert.
import { CHATS } from "./chats.js";
import { CORE } from "./rust-core.js";
import { COLLAPSE } from "./collapse.js";
import { RENDER_ANKI } from "./render-anki.js";
import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { POPOVERS } from "./popovers.js";
import { FACH } from "./fach.js";
import { icon, pageIcon, pageTitle, resolvePageIcon } from "./icons.js";
import { UI } from "./ui.js";
import { ZS } from "./zeitstrahl.js";

const esc = (s) => U.esc(s);
const $ = (id) => U.el(id);
const pageIconHtml = (pg, fb = "note") => pageIcon(pg, fb, "i-lead");
const tabsInSidebar = () => document.body.classList.contains("tabs-in-sidebar");
const cssEsc = (s) => (typeof CSS !== "undefined" && typeof CSS.escape === "function"
	? CSS.escape(s)
	: String(s).replace(/["\\]/g, "\\$&"));

const SIDEBAR_EVENT_PREFIXES = ["page", "workspace", "deck", "card", "chat"];

// Die Navigations-Schnellpfade dürfen nur bei einem reinen Ansichtswechsel laufen. Genügte
// „aktive Zeile/Tab stimmt“, blieben umbenannte Seiten, eingeklappte Zweige oder Kartenzähler
// im alten DOM stehen. Revisionszähler halten den O(1)-Pfad schnell, machen ihn aber bei
// echten Datenänderungen ungültig.
let _sidebarRevision = 1;
let _tabsRevision = 1;

export function invalidateNavigation(type) {
	if (type === "syncImport") {
		_sidebarRevision++;
		_tabsRevision++;
		return;
	}
	if (type === "uiTreeSet" || SIDEBAR_EVENT_PREFIXES.some((prefix) => type.startsWith(prefix))) {
		_sidebarRevision++;
	}
	if (type === "uiTabsSet" || type.startsWith("page") || type.startsWith("chat")) {
		_tabsRevision++;
	}
}

// PERF: identisches Markup nicht erneut parsen — der Stringvergleich ist um Größenordnungen
// billiger. Bei Unterschieden gleicht U.morph nur geänderte Knoten an; Fokus, Scroll, offene
// Menüs und Umbenennungen überleben. Zeilen tragen dafür data-key (rowHtml/renderTabs).
export function setHtmlIfChanged(el, html, key = "_lastHtml") {
	if (el[key] === html) return false;
	U.morph(el, html);
	el[key] = html;
	return true;
}

function sidebarModeOf() {
	if (S.sidebarMode === "chats") return "chats";
	if (S.view === "anki") return "anki";
	if (S.view === "zeitstrahl") return "zeitstrahl";
	return "files";
}

function syncTopbarPill() {
	const tabs = document.querySelector("#sidebar .topbar-tabs");
	const pill = tabs?.querySelector(".topbar-pill");
	if (!tabs || !pill) return;
	if (!tabs._pillObserver && typeof ResizeObserver !== "undefined") {
		tabs._pillObserver = new ResizeObserver(() => syncTopbarPill());
		tabs._pillObserver.observe(tabs);
	}
	const active = tabs.querySelector(".tab.active:not([hidden])");
	if (active && active.offsetWidth > 0) {
		pill.style.width = active.offsetWidth + "px";
		pill.style.transform = `translateX(${active.offsetLeft}px)`;
		pill.style.opacity = "1";
	} else {
		pill.style.opacity = "0";
	}
}

function renderTopbar() {
	const mode = sidebarModeOf();
	const set = (id, on) => { const b = $(id); if (b) b.classList.toggle("active", on); };
	set("btnHome", mode === "files");
	set("btnChatTab", mode === "chats");
	set("btnAnki", mode === "anki");
	const zs = $("btnZeitstrahl");
	// KI-Zeitstrahl ist Opt-in: Pille nur bei eingeschaltetem Modus (oder solange er offen ist).
	if (zs) {
		zs.classList.toggle("active", mode === "zeitstrahl");
		zs.hidden = !ZS.enabled() && S.view !== "zeitstrahl";
	}
	set("btnLibrary", S.view === "library");
	syncTopbarPill();
}

export function wsHeadHtml(ws) {
	const key = "ws:" + ws.id;
	return `<div class="ws-head"><button class="row-chevron ws-chevron${COLLAPSE.isCollapsed(key) ? "" : " open"}" data-collapse="${key}" title="Ein-/Ausklappen">${icon("chevron-right")}</button><span class="ws-name">${esc(ws.name)}</span><button class="ws-add" data-newpage="${ws.id}" title="Neue Seite in ${esc(ws.name)}">${icon("plus")}</button></div>`;
}

// Schnelle O(1)-Abstimmung der aktiven Zeile beim reinen Ansichtswechsel. false = Zeile nicht
// gefunden (neu/eingeklappt) → Aufrufer rendert voll.
export function syncActiveSidebarRow(tree) {
	if (!tree?.firstElementChild) return false;
	const mode = sidebarModeOf();
	if ((tree.dataset.sbmode || "") !== mode || (mode !== "chats" && mode !== "files")) return false;
	const isChats = mode === "chats";
	const targetId = isChats ? S.currentChatId : (S.view === "page" ? S.currentPageId : null);
	// Vertikale Tab-Zeilen sind auch .row mit eigener Markierung (tabsKey) — ohne :not() nahm
	// querySelector der ersten Tab-Zeile die Markierung weg.
	// Alle Treffer: Eine Seite unter „Favoriten“ steht ein zweites Mal im Baum.
	const curActive = tree.querySelectorAll(isChats ? ".row.active" : ".row.active:not(.sidebar-tab-row)");
	const targetRows = targetId ? tree.querySelectorAll(`.row[data-${isChats ? "chat" : "page"}="${cssEsc(targetId)}"]`) : [];
	if (targetId && !targetRows.length) return false;
	for (const row of curActive) if (row.dataset[isChats ? "chat" : "page"] !== targetId) row.classList.remove("active");
	for (const row of targetRows) row.classList.add("active");
	return true;
}

// EINE Regel für „dieser Tab ist markiert“ (Leiste oben UND vertikale Tabs):
// aktiver Tab UND die Ansicht passt zu seiner Art.
export function isActiveTab(id) {
	if (!id || id !== S.activeTabId) return false;
	if (id.startsWith("chat:")) return S.view === "chat";
	return S.view === "page";
}

export function syncActiveTabChip(bar) {
	if (!bar?.firstElementChild) return false;
	const chips = bar.querySelectorAll(".tabchip[data-tabopen]");
	if (chips.length !== S.tabs.length) return false;
	for (let i = 0; i < chips.length; i++) {
		if (chips[i].dataset.tabopen !== S.tabs[i]) return false;
	}
	for (const chip of chips) chip.classList.toggle("active", isActiveTab(chip.dataset.tabopen));

	const canBack = S.canGoBack;
	const canFwd = S.canGoForward;
	for (const id of ["btnNavBack", "btnPageNavBack"]) { const b = $(id); if (b) b.disabled = !canBack; }
	for (const id of ["btnNavForward", "btnPageNavForward"]) { const b = $(id); if (b) b.disabled = !canFwd; }
	return true;
}

export function repositionSidebarPageMenu(tree) {
	if (!S.pageMenuOpenId) return;
	const menu = tree.querySelector(".page-menu");
	const anchor = menu?.closest(".row")?.querySelector("[data-pagemenu]");
	if (anchor && menu) POPOVERS.position(anchor, menu, { align: "end", gap: 2 });
}

// PERF: Chat-Verlauf nur parsen, wenn überhaupt Chat-Tabs offen sind — sonst las jeder
// Render den kompletten Verlauf aus localStorage.
export function chatTitlesMap(tabs) {
	const map = new Map();
	if (tabs.some((id) => id.startsWith("chat:"))) {
		try { for (const s of CHATS.load()) map.set(s.id, s); } catch { /* ignore */ }
	}
	return map;
}

export function sidebarTabsHtml() {
	if (!tabsInSidebar() || !Array.isArray(S.tabs) || !S.tabs.length) return "";
	const chatById = chatTitlesMap(S.tabs);
	const rows = S.tabs.map((id) => {
		let tabIcon, title;
		if (id.startsWith("chat:")) {
			tabIcon = "✦ ";
			title = chatById.get(id.slice(5))?.title || "Chat";
		} else {
			const pg = S.pages[id];
			if (!pg) return "";
			const ic = resolvePageIcon(pg, false);
			const colCls = ic.color ? " ic-col-" + ic.color : "";
			title = pageTitle(pg, "Unbenannt");
			return `<div class="row sidebar-tab-row${isActiveTab(id) ? " active" : ""}" data-tabopen="${id}" data-key="sbtab:${id}" title="${esc(title)}">` +
				`<span class="row-lead${colCls}"><span class="row-dot" aria-hidden="true"></span></span>` +
				`<span class="row-title"><span class="row-label">${esc(title)}</span></span>` +
				`<button type="button" class="row-add sidebar-tab-x" data-tabclose="${id}" title="Tab schließen">${icon("x", "", 12)}</button>` +
				"</div>";
		}
		return `<div class="row sidebar-tab-row${isActiveTab(id) ? " active" : ""}" data-tabopen="${id}" data-key="sbtab:${id}" title="${esc(title)}">` +
			`<span class="row-lead">${tabIcon}</span>` +
			`<span class="row-title"><span class="row-label">${esc(title)}</span></span>` +
			`<button type="button" class="row-add sidebar-tab-x" data-tabclose="${id}" title="Tab schließen">${icon("x", "", 12)}</button>` +
			"</div>";
	}).join("");

	return '<div class="sidebar-tabs-box"><div class="ws-head ws-tabs-head">' +
		'<span class="ws-name">Offene Tabs</span>' +
		`<button type="button" class="sidebar-tab-head-add" data-tabnew="1" title="Neuen Tab öffnen" aria-label="Neuen Tab öffnen">${icon("plus", "", 14)}</button>` +
		`</div><div class="sidebar-tabs">${rows}</div></div>`;
}

export function renderSidebar() {
	renderTopbar();
	const tree = $("tree");
	if (!tree) return;
	// FIX: Ein Hintergrund-Render darf laufendes Umbenennen (Fokus + Text) nicht zerstören;
	// Commit/Abbrechen leert die Flags VOR render().
	if (S.renamingPageId || S.renamingDeck) {
		const ae = document.activeElement;
		if (tree.querySelector("[data-renamename], [data-deckrenamename]") || ae?.dataset?.renamename || ae?.dataset?.deckrenamename) return;
	}

	const selectionKey = S.chatSelection instanceof Set ? [...S.chatSelection].sort().join(",") : "";
	const inSidebarTabs = tabsInSidebar();
	const tabsKey = inSidebarTabs ? `tabs:${S.tabs.join(",")}:${S.activeTabId}` : "";
	const sidebarDeckMenu = S.deckMenuLocation === "sidebar" ? (S.deckMenuOpenName || "") : "";
	const sidebarKey = [_sidebarRevision, S.pageMenuOpenId || "", S.pageRowKey || "", sidebarDeckMenu, S.renamingPageId || "", S.renamingDeck || "", S.renamingDeckIn || "", selectionKey, tabsKey].join("|");
	if (tree.dataset.renderKey === sidebarKey && syncActiveSidebarRow(tree)) {
		repositionSidebarPageMenu(tree);
		return;
	}

	const mode = sidebarModeOf();
	let html;
	if (mode === "zeitstrahl") {
		html = ZS.treeHtml();
	} else if (mode === "chats") {
		html = chatListHtml();
	} else if (mode === "anki") {
		html = RENDER_ANKI.deckTreeHtml();
	} else {
		const openTabs = inSidebarTabs ? new Set(S.tabs) : null;
		const favs = STATE.favoritePages();
		html = sidebarTabsHtml() + (favs.length
			? `<div class="ws-head"><span class="ws-name">${icon("star", "ws-icon")}Favoriten</span></div>` + favs.map((p) => rowHtml(p, 0, p.workspaceId, openTabs, "fav:")).join("")
			: "");
		for (const ws of Object.values(S.workspaces)) {
			html += wsHeadHtml(ws);
			if (!COLLAPSE.isCollapsed("ws:" + ws.id)) {
				html += branchHtml(null, 0, ws.id, openTabs) || '<div class="empty small">Keine Seiten</div>';
			}
		}
	}

	setHtmlIfChanged(tree, html);
	tree.dataset.sbmode = mode;
	tree.dataset.renderKey = sidebarKey;

	// Offenes ⋯-Menü nach JEDEM Rebuild fixed neu positionieren, sonst clippt #tree.
	if (mode === "anki" && S.deckMenuOpenName && S.deckMenuLocation === "sidebar") {
		const name = cssEsc(S.deckMenuOpenName);
		const anchor = tree.querySelector(`[data-deckmenu="${name}"]`);
		const menu = tree.querySelector(`[data-deckmenu-panel="${name}"]`);
		if (anchor && menu) POPOVERS.position(anchor, menu, { align: "end", gap: 2 });
	} else if (mode === "files") {
		repositionSidebarPageMenu(tree);
	}
}

// Chat-Verlauf in der Sidebar. Mehrfachauswahl liegt zur Laufzeit in S.chatSelection
// (chat-fullscreen.js); die Kopfzeile löscht alles Ausgewählte in EINEM Schritt.
export function chatListHtml() {
	const list = CHATS.load();
	const sel = S.chatSelection instanceof Set ? S.chatSelection : (S.chatSelection = new Set());
	// Gelöschte Chats (Sync, anderes Gerät) dürfen nicht als Leiche in der Auswahl hängen.
	if (sel.size) {
		const alive = new Set();
		for (const s of list) alive.add(s.id);
		for (const id of sel) if (!alive.has(id)) sel.delete(id);
	}
	const head = sel.size
		? `<div class="row chat-selbar"><span class="row-title">${sel.size} ausgewählt</span>` +
			'<button class="row-add" data-chatselall="1" title="Alle Chats auswählen">Alle</button>' +
			'<button class="row-add" data-chatselnone="1" title="Auswahl aufheben">✕</button>' +
			`<button class="row-add danger" data-chatdelsel="1" title="Ausgewählte Chats löschen">${icon("trash")}</button></div>`
		: `<div class="row row-new" data-newchat="1">${icon("plus")}<span class="row-title">Neuer Chat</span></div>`;
	// Nach Zeit gruppiert („Heute“, „Gestern“ …, Kern: relative_time::day_group) statt Datum je Zeile
	const now = Date.now();
	let last = "";
	return head + list.map((s) => {
		const on = sel.has(s.id);
		const group = CORE.dayGroup(String(s.updated || s.created || ""), now);
		const groupHead = group && group !== last ? `<div class="chat-group" data-key="chatgroup:${group}">${group}</div>` : "";
		if (group) last = group;
		return groupHead + `<div class="row chat-row${s.id === S.currentChatId ? " active" : ""}${on ? " selected" : ""}" data-key="chat:${s.id}" data-chat="${s.id}">` +
			(sel.size ? `<button class="row-add chat-sel${on ? " on" : ""}" data-chatsel="${s.id}" aria-pressed="${on ? "true" : "false"}" title="${on ? "Abwählen" : "Auswählen"}">${icon(on ? "check-square" : "square")}</button>` : "") +
			`<span class="row-title">${esc(s.title || "Chat")}</span>` +
			'<div class="chat-row-actions">' +
			`<button class="row-add" data-chatrename="${s.id}" title="Chat umbenennen">${icon("pen")}</button>` +
			`<button class="row-add danger" data-chatdel="${s.id}" title="Chat löschen">${icon("trash")}</button>` +
			"</div></div>";
	}).join("");
}

export function branchHtml(parentId, depth, wsId, openTabs) {
	return depth > 8 ? "" : STATE.childrenOf(parentId, wsId).map((pg) => rowHtml(pg, depth, wsId, openTabs)).join("");
}

// keyPrefix: Favoriten zeigen Seiten, die im Baum noch einmal stehen — ohne eigenen Schlüssel
// baute U.morph die zweite Zeile bei jedem Rendern neu.
export function rowHtml(pg, depth, wsId, openTabs, keyPrefix = "pg:") {
	// Favoriten stehen zweimal da: Menü und Namensfeld gehören in die Zeile, in der sie geöffnet wurden.
	const mine = (S.pageRowKey || "pg:" + pg.id) === keyPrefix + pg.id;
	const active = pg.id === S.currentPageId && S.view === "page" ? " active" : "";
	const ws = wsId || pg.workspaceId;
	const kids = STATE.childrenOf(pg.id, ws);
	const hasKids = kids.length > 0;
	const collapsed = COLLAPSE.isCollapsed(pg.id);
	const tabOpen = openTabs !== null && openTabs.has(pg.id);
	const ic = resolvePageIcon(pg, hasKids);
	const colCls = ic.color ? " ic-col-" + ic.color : "";
	// Bewusst kein draggable: iPad startet HTML5-DnD nur per Long-Press. Verschieben läuft über
	// Pointer-Events in app.js (ein Pfad für Maus und Touch). data-key = stabile Identität der
	// Zeile für U.morph, auch wenn sie im Baum die Position wechselt.
	return `<div class="row${active}${tabOpen ? " tab-open" : ""}${hasKids ? " has-kids" : ""}" data-key="${keyPrefix}${pg.id}" data-page="${pg.id}" style="--row-depth:${depth}">` +
		`<span class="row-lead${colCls}"><span class="row-dot" aria-hidden="true"></span>${hasKids ? `<button class="row-chevron${collapsed ? "" : " open"}" data-collapse="${pg.id}" title="Ein-/Ausklappen">${icon("chevron-right")}</button>` : ""}</span>` +
		(S.renamingPageId === pg.id && mine
			? `<input class="row-rename-input" data-renamename="${esc(pg.id)}" value="${esc(pg.title)}" autocomplete="off">`
			: `<span class="row-title"><span class="row-label">${esc(pageTitle(pg))}</span></span>`) +
		(tabOpen ? '<span class="row-tabdot" aria-hidden="true"></span>' : "") +
		`<button class="row-add" data-pagemenu="${pg.id}" title="Weitere Optionen">${icon("dots")}</button>` +
		`<button class="row-add" data-addchild="${pg.id}" title="Unterseite anlegen">${icon("plus")}</button>` +
		(tabOpen ? `<button class="row-add" data-tabclose="${pg.id}" title="Tab schließen">${icon("x")}</button>` : "") +
		(S.pageMenuOpenId === pg.id && mine ? pageMenuHtml(pg) : "") +
		"</div>" + (hasKids && !collapsed && depth < 8 ? kids.map((k) => rowHtml(k, depth + 1, ws, openTabs, keyPrefix === "pg:" ? keyPrefix : keyPrefix + pg.id + "/")).join("") : "");
}

// Geteilte Menüpunkte für Seiten-⋯ (Sidebar) und Topbar-⋯ — Daten für UI.menu (ui.js).
// Handler: app-click-pages.js.
export const pageMenuGroups = (pg) => [
	"-",
	{ label: "Duplizieren", icon: "copy", attrs: { "data-pageduplicate": pg.id } },
	{ label: pg.isTemplate ? "Vorlage entfernen" : "Als Vorlage", icon: "template", attrs: { "data-pagetemplate": pg.id } },
	pg.kind === "heft" ? null : { label: pg.db ? "Übersicht aufheben" : "Als Vorlesungsübersicht", icon: "grid", attrs: { "data-pagedb": pg.id } },
	"-",
	{ label: "Fach", hint: FACH.page(pg).name, icon: "graduation", submenu: "subject" },
	{ label: "Verschieben nach…", icon: "folder-move", attrs: { "data-pagemove": pg.id } },
	"-",
	pg.archived
		? { label: "Aus Archiv holen", icon: "undo", attrs: { "data-pageunarchive": pg.id } }
		: { label: "Archivieren", icon: "archive", attrs: { "data-pagearchive": pg.id } },
	{ label: "Löschen", icon: "trash", danger: true, attrs: { "data-pagetrash": pg.id } },
];

export function subjectPanel(pg) {
	const current = pg.subject ? FACH.clean(pg.subject) : "";
	const pick = (value, label) => ({ label, active: value === current, attrs: { "data-pagesubjectset": pg.id, "data-subject": value } });
	return [
		{ back: "Fach" },
		{ note: "Gilt auch für alle Unterseiten." },
		pick("", "Automatisch (" + FACH.page({ ...pg, subject: null }).name + ")"),
		"-",
		...FACH.KNOWN_SUBJECTS.map((name) => pick(name, name)),
		pick(FACH.OVERVIEW_SUBJECT, FACH.OVERVIEW_SUBJECT + " (Sammelseite)"),
		pick(FACH.DEFAULT_SUBJECT, FACH.DEFAULT_SUBJECT),
	];
}

export function pageMenuHtml(pg) {
	return UI.menu({
		root: [
			{ label: "In neuem Tab öffnen", icon: "external", attrs: { "data-pageopennew": pg.id } },
			{ label: "Umbenennen", icon: "pen", attrs: { "data-pagerename": pg.id } },
			{ label: pg.favorite ? "Favorit entfernen" : "Zu Favoriten", icon: "star", attrs: { "data-pagefav": pg.id } },
			...pageMenuGroups(pg),
		],
		subject: subjectPanel(pg),
	}, { cls: "page-menu" });
}

// Heft-Ecken werden nur beim Aufbau des Hefts gezeichnet — bei jedem Tab-Render mitziehen.
export function syncHeftNavButtons() {
	const back = !S.canGoBack;
	const fwd = !S.canGoForward;
	for (const b of document.querySelectorAll("[data-henavback]")) b.disabled = back;
	for (const b of document.querySelectorAll("[data-henavforward]")) b.disabled = fwd;
}

export function renderTabs() {
	syncHeftNavButtons();
	const bar = $("tabbar");
	if (!bar) return;
	const rev = String(_tabsRevision);
	if (bar.dataset.renderRevision === rev && syncActiveTabChip(bar)) return;

	const chatById = chatTitlesMap(S.tabs);
	const canBack = S.canGoBack;
	const canFwd = S.canGoForward;
	const chips = S.tabs.map((id) => {
		let title;
		if (id.startsWith("chat:")) {
			title = "✦ " + esc(chatById.get(id.slice(5))?.title || "Chat");
		} else {
			const pg = S.pages[id];
			if (!pg) return "";
			title = pageIconHtml(pg) + esc(pageTitle(pg, "Unbenannt"));
		}
		return `<div class="tabchip${isActiveTab(id) ? " active" : ""}" data-key="tab:${id}" data-tabopen="${id}"><span class="tabchip-title">${title}</span><button class="tabchip-x" data-tabclose="${id}" title="Schließen">✕</button></div>`;
	}).join("");

	const html = `<button class="navbtn" id="btnSidebarToggle" title="Linke Spalte ein-/ausklappen">${icon("sidebar", "", 16)}</button>` +
		`<button class="navbtn" id="btnNavBack" ${canBack ? "" : "disabled"} title="Zurück">${icon("chevron-left", "", 16)}</button>` +
		`<button class="navbtn" id="btnNavForward" ${canFwd ? "" : "disabled"} title="Vor">${icon("chevron-right", "", 16)}</button>` +
		`<div class="tabstrip">${chips}<button class="tabchip tabchip-new" id="btnTabNew" data-tabnew="1" title="Neuen Tab öffnen">+</button></div>`;
	setHtmlIfChanged(bar, html);
	bar.dataset.renderRevision = rev;
}

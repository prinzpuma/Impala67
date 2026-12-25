"use strict";
// render.js — UI-Aufbau im Notion-Stil: Sidebar, Tabs, Seitenkopf, Chat.
// Grundregel: Es wird per U.morph ANGEGLICHEN statt per innerHTML neu gebaut. U.morph fasst
// fokussierte Eingabefelder und data-owned-Bereiche nicht an, deshalb darf jederzeit
// gerendert werden — auch mitten im Tippen (Sync-Importe werden sofort sichtbar).
import { CHATS } from "./chats.js";
import { CORE } from "./rust-core.js";
import { COLLAPSE } from "./collapse.js";
import { DB } from "./db.js";
import { EDITOR } from "./editor.js";
import { hideOutline } from "./editor-outline.js";
import { hideSelBar } from "./editor-selbar.js";
import { SPLIT } from "./split-view.js";
import { AI } from "./ai.js";
import { PDFS } from "./pdfs.js";
import { RENDER_ANKI } from "./render-anki.js";
import { S, STATE, ancestorsOf, favModels, toggleFavModel, removeProviderFavorites } from "./state.js";
import { BUS } from "./event-bus.js";
import "./tabs.js";
import { U } from "./util.js";
import { SETTINGS } from "./settings.js";
import { LIBRARY } from "./library.js";
import { POPOVERS } from "./popovers.js";
import { HEFT } from "./heft.js";
import { LERNZEIT } from "./lernzeit.js";
import { SCHULNOTEN } from "./schulnoten.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { HOME_SHEETS, homeViewHtml, hydrateHome } from "./home-view.js";
import { HOME_ARTICLE } from "./home-article.js";
import { FACH, KNOWN_SUBJECTS } from "./fach.js";
import { canGoBack, canGoForward } from "./nav-history.js";
import { BACKUP } from "./backup-status.js";
import { isConflictPage, loadPendingConflicts, openConflictResolver, resolveConflict } from "./conflict-flow.js";
import { lernanalyseParts } from "./lernanalyse.js";
import { icon, lead, pageIcon, pageTitle, resolvePageIcon, formatPageIcon, pickerIcons, iconColors } from "./icons.js";
import { UI } from "./ui.js";
import { renderChat, parkFullChat, renderFullChat, renderMainChatLog, openChangePreview, renderPendingChip } from "./render-chat.js";
import { relatedSlotHtml, hydrateRelated } from "./related-pages.js";
import { dbViewHtml } from "./db-view.js";
import { ZS } from "./zeitstrahl.js";
import { coverSearchHtml, bindCoverSearch } from "./cover-search.js";

const esc = (s) => U.esc(s);
const $ = (id) => U.el(id);
const pageIconHtml = (pg, fb = "note") => pageIcon(pg, fb, "i-lead");
const localDayKey = (x) => U.dayKey(x);
const tabsInSidebar = () => document.body.classList.contains("tabs-in-sidebar");
const cssEsc = (s) => (typeof CSS !== "undefined" && typeof CSS.escape === "function"
	? CSS.escape(s)
	: String(s).replace(/["\\]/g, "\\$&"));

const DATETIME_OPTS = { day: "2-digit", month: "2-digit", year: "2-digit", hour: "2-digit", minute: "2-digit" };
const SIDEBAR_EVENT_PREFIXES = ["page", "workspace", "deck", "card", "chat"];
const MODEL_SETTING_KEYS = new Set(["aiModel", "aiProviderId", "thinkingLevel"]);
const MODEL_MENUS = [
	["modelMenu", "panel", "btnModelMenu"],
	["modelMenuFull", "full", "btnModelChipFull"],
];
const AI_STATUS = {
	online: { cls: "online", dot: "is-ok", title: "KI verbunden", label: "KI online" },
	offline: { cls: "offline", dot: "is-bad", title: "KI nicht erreichbar (Einstellungen → KI prüfen)", label: "KI offline" },
	checking: { cls: "checking", dot: "is-busy", title: "KI-Status wird geprüft…", label: "KI …" },
};
const PDF_EMBED_HTML = '<div class="pdf-embed-wrap" data-key="pdfwrap"><div id="pdfViewer" class="pdf-viewer embedded" data-key="pdfviewer" data-owned="1"></div></div>';
const EXTRA_COVERS = ["aurora", "karo", "linien", "punkte"];
const HOME_FOLD_KEY = "impala67HomeFolds";

const MAIN_VIEWS = {
	library: (m) => LIBRARY.renderLibrary(m),
	anki: (m) => RENDER_ANKI.renderAnki(m),
	zeitstrahl: (m) => ZS.render(m),
	noten: (m) => SCHULNOTEN.render(m),
	trash: renderTrash,
	chat: renderFullChat,
};

// PERF: mehrere dispatches pro Frame → EIN Render (rAF-gebündelt)
let _renderRaf = 0;
// Die Navigations-Schnellpfade dürfen nur bei einem reinen Ansichtswechsel laufen. Genügte
// „aktive Zeile/Tab stimmt“, blieben umbenannte Seiten, eingeklappte Zweige oder Kartenzähler
// im alten DOM stehen. Revisionszähler halten den O(1)-Pfad schnell, machen ihn aber bei
// echten Datenänderungen ungültig.
let _sidebarRevision = 1;
let _tabsRevision = 1;

function openOverlay(html) {
	const o = U.takeOverlay();
	if (!o) return null;
	if (o.hidden) {
		o.hidden = false;
		o.innerHTML = html;
	} else {
		U.morph(o, html);
	}
	return o;
}

// PERF: identisches Markup nicht erneut parsen — der Stringvergleich ist um Größenordnungen
// billiger. Bei Unterschieden gleicht U.morph nur geänderte Knoten an; Fokus, Scroll, offene
// Menüs und Umbenennungen überleben. Zeilen tragen dafür data-key (rowHtml/renderTabs).
function setHtmlIfChanged(el, html, key = "_lastHtml") {
	if (el[key] === html) return false;
	U.morph(el, html);
	el[key] = html;
	return true;
}

function render() {
	const finishProfile = PERF_PROFILER.start("ui.render", { view: S.view }, 20);
	// Expliziter render() storniert einen ausstehenden rAF-Render (sonst Doppel-Aufbau).
	if (_renderRaf) {
		cancelAnimationFrame(_renderRaf);
		_renderRaf = 0;
	}
	renderSidebar();
	renderMain();
	renderTabs();
	renderChat();
	renderPendingChip("side");
	renderPendingChip("full");
	renderStatusDot();
	renderModelBar();
	finishProfile();
}

function invalidateNavigation(type) {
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

function scheduleRender() {
	if (_renderRaf) return;
	_renderRaf = requestAnimationFrame(() => {
		_renderRaf = 0;
		render();
	});
}

// Popover-Zustand (S.pageMenuOpenId, S.topMenu, S.deckMenuOpenName) setzt popovers.js direkt,
// nicht per dispatch. Ohne diesen Anstoß blieb ein geschlossenes Menü als Geist im DOM stehen.
document.addEventListener("popovers:changed", scheduleRender);

function onStateChange(type, ev) {
	const p = ev?.payload || {};
	invalidateNavigation(type);
	// Reiner Content-Patch: Der Editor besitzt die Live-Ansicht. viaEditor = eigener Autosave,
	// der Editor-DOM ist schon aktuell. Externe Änderungen (Sync) dürfen auch beim Tippen
	// sichtbar werden, weil U.morph den Cursor nicht zerstört.
	if (type === "pageUpdate" && p.patch && Object.keys(p.patch).length === 1 && "content" in p.patch) {
		if (!p.viaEditor && p.id === S.currentPageId && S.view === "page") renderMain();
		return;
	}
	// Reine Ansichts-Events sichern nur einen Stand, den die Oberfläche schon zeigt (tabs.js
	// speichert 350 ms nach der Navigation, den Klappzustand zeichnet der Klick-Handler).
	// Vorher folgte jedem Seitenwechsel ein zweiter Komplett-Render samt Editor-Neuaufbau.
	if (type === "uiTabsSet") { renderTabs(); return; }
	if (type === "uiTreeSet") return;
	// Heft: Der Canvas ist die Live-Ansicht — nur die Bibliothek auffrischen, falls offen.
	if (type.startsWith("heft")) {
		if (S.view === "library") renderMain();
		return;
	}
	if (type === "settingsSet") {
		const keys = Object.keys(p);
		if (keys.length && keys.every((k) => MODEL_SETTING_KEYS.has(k))) {
			renderModelBar();
			return;
		}
	}
	scheduleRender();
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

function fillAiStatusChip(chip, meta) {
	if (!chip) return;
	chip.hidden = false;
	// PERF: Den Chip bei jedem Frame neu zu schreiben setzte die Blink-Animation zurück —
	// „KI wird geprüft“ wirkte eingefroren. Label und Titel hängen eindeutig an cls.
	if (chip._statusKey === meta.cls) return;
	chip._statusKey = meta.cls;
	chip.className = "chip ai-status-chip " + meta.cls;
	chip.title = meta.title + " — Klick: erneut prüfen";
	chip.innerHTML = `<span class="status-dot ${meta.dot}"></span><span class="ai-status-label">${esc(meta.label)}</span>`;
}

function renderStatusDot() {
	const meta = AI_STATUS[S.aiOnline === true ? "online" : S.aiOnline === false ? "offline" : "checking"];
	// FIX: Side-Chip IMMER befüllen (auch bei eingeklapptem Panel), sonst ist die Pille
	// beim Aufklappen leer.
	fillAiStatusChip($("aiStatusChip"), meta);
	const fullChip = $("aiStatusChipFull");
	if (fullChip) {
		if (S.view === "chat") fillAiStatusChip(fullChip, meta);
		else fullChip.hidden = true;
	}
	SETTINGS.refreshAiStatusUi?.();
}

const currentProvider = () => (S.settings.aiProviders || []).find((p) => p.id === S.settings.aiProviderId);

function currentModelLabel() {
	const cur = S.settings.aiModel || "";
	const pr = currentProvider();
	if (!cur) return "Kein Modell";
	if (cur === "impala-ai") return pr?.name || "Impala AI";
	return (pr ? pr.name + " · " : "") + cur;
}

function renderModelBar() {
	const title = "Modell: " + currentModelLabel();
	let modelIcon;
	for (const id of ["btnModelChipFull", "btnModelMenu"]) {
		const b = $(id);
		if (!b) continue;
		if (!b._iconSet) {
			modelIcon ??= icon("model");
			b.innerHTML = modelIcon;
			b._iconSet = true;
		}
		b.title = title;
	}
	renderModelMenu();
}

function currentThinkingCapability() {
	const pr = currentProvider();
	const base = String(pr?.base || "").replace(/\/+$/, "");
	const key = `${String(S.settings.aiProviderId || "")}::${base}::${String(S.settings.aiModel || "")}`;
	return (S.thinkingCapabilities || {})[key] || null;
}

// Capture: Der Stern darf nicht gleichzeitig das Modell umschalten.
document.addEventListener("click", (e) => {
	const b = e.target?.closest?.("[data-modelfav]");
	if (!b) return;
	e.preventDefault();
	e.stopPropagation();
	toggleFavModel(b.dataset.modelfav);
	renderModelMenu();
	if (typeof SETTINGS.paintSettingsModels === "function") SETTINGS.paintSettingsModels();
}, true);

// Modell-Menü (kleines Panel + großer Chat): Startebene mit den Untermenüs „Modell“ und
// „Denkaufwand“. Die Ebene steht in S.modelMenuSection (data-modelsubmenu/-back), weil das
// Menü bei jedem Modell-Update neu gezeichnet wird. Favoriten stehen quellenübergreifend oben.
function modelMenuInnerHtml() {
	const providers = S.settings.aiProviders || [];
	const curPr = S.settings.aiProviderId || "";
	const curModel = S.settings.aiModel || "";
	const live = S.availableModels || [];
	const section = S.modelMenuSection || "root";
	const back = (title) => UI.menuItem({ back: title, attrs: { "data-modelmenuback": "1" } });
	const enabled = S.settings.thinkingEnabled !== false;
	const cap = currentThinkingCapability();
	const thinkingLabel = cap?.error ? "Nicht steuerbar" : enabled ? "Automatisch" : (cap?.offLabel || "Reduziert");

	if (section === "root") {
		return UI.menuItems([
			{ label: "Modell", icon: "model", hint: currentModelLabel(), arrow: true, attrs: { "data-modelsubmenu": "models" } },
			{ label: "Denkaufwand", icon: "brain", hint: thinkingLabel, arrow: true, attrs: { "data-modelsubmenu": "thinking" } },
		]);
	}
	if (section === "thinking") {
		if (!cap || cap.state === "loading") return back("Denkaufwand") + UI.menuItem({ note: "API-Fähigkeiten werden geprüft…" });
		if (cap.error) return back("Denkaufwand") + UI.menuItem({ note: cap.error });
		return back("Denkaufwand") + UI.menuItems([
			{ note: "Das Modell wählt automatisch eine passende Tiefe; für schnellere Antworten lässt sie sich auf das dokumentierte Minimum begrenzen." },
			{ label: "Automatisch", active: enabled, attrs: { "data-thinkingenabled": "1" } },
			{ label: cap.offLabel || "Reduziert", active: !enabled, attrs: { "data-thinkingenabled": "0" } },
		]);
	}

	const favSet = favModels();
	const rows = (ms) => ms.map((m) => {
		const favKey = `${m.providerId}::${m.id}`;
		const fav = favSet.has(favKey);
		return '<div class="menu-row">' +
			UI.menuItem({ label: m.id === "impala-ai" ? "Impala AI" : m.id, active: m.providerId === curPr && m.id === curModel, attrs: { "data-modelset": favKey } }) +
			UI.iconButton("star", fav ? "Favorit entfernen" : "Als Favorit ganz nach oben pinnen", {
				cls: "model-fav" + (fav ? " on" : ""),
				iconCls: fav ? "i-fill" : "",
				attrs: { "data-modelfav": favKey },
			}) + "</div>";
	}).join("");
	const label = (text) => UI.menuItem({ heading: text });

	const favLive = [];
	const byProvider = new Map();
	for (const m of live) {
		if (favSet.has(`${m.providerId}::${m.id}`)) {
			favLive.push(m);
		} else {
			let list = byProvider.get(m.providerId);
			if (!list) byProvider.set(m.providerId, (list = []));
			list.push(m);
		}
	}

	let body = favLive.length ? label("Favoriten") + rows(favLive) : "";
	for (const pr of providers) {
		const rest = byProvider.get(pr.id);
		if (rest) body += label(pr.name || pr.id) + rows(rest);
	}
	// Beim ersten Öffnen nicht auf einen ausgeschalteten lokalen Server warten: gespeicherte
	// Auswahl und Presets sind sofort nutzbar, die Live-Liste folgt danach.
	if (!body) {
		const knownProviders = new Set(providers.map((p) => p.id));
		const fallback = [];
		const seen = new Set();
		const add = (providerId, id) => {
			const key = `${providerId}::${id}`;
			if (id && knownProviders.has(providerId) && !seen.has(key)) {
				seen.add(key);
				fallback.push({ providerId, id });
			}
		};
		add(curPr, curModel);
		for (const preset of AI.MODEL_PRESETS || []) add(preset.provider, preset.value);
		if (fallback.length) body = label("Gespeichert & Vorschläge") + rows(fallback);
	}

	const loading = S.modelMenuLoading ? '<div class="menu-note model-refresh-note">Modelle werden aktualisiert…</div>' : "";
	return back("Modell") + loading + (body || UI.menuItem({ note: "Gerade ist kein Modell erreichbar oder geladen." }));
}

function renderModelMenu() {
	const anchor = S.modelMenuAnchor || "panel";
	let inner;
	for (const [id, which, btnId] of MODEL_MENUS) {
		const m = $(id);
		if (!m) continue;
		const show = Boolean(S.modelMenuOpen && anchor === which);
		m.hidden = !show;
		if (show) {
			inner ??= modelMenuInnerHtml();
			m.innerHTML = inner;
			POPOVERS.position($(btnId), m, { prefer: "above", gap: 6 });
		}
	}
}

function wsHeadHtml(ws) {
	const key = "ws:" + ws.id;
	return `<div class="ws-head"><button class="row-chevron ws-chevron${COLLAPSE.isCollapsed(key) ? "" : " open"}" data-collapse="${key}" title="Ein-/Ausklappen">${icon("chevron-right")}</button><span class="ws-name">${esc(ws.name)}</span><button class="ws-add" data-newpage="${ws.id}" title="Neue Seite in ${esc(ws.name)}">${icon("plus")}</button></div>`;
}

// Schnelle O(1)-Abstimmung der aktiven Zeile beim reinen Ansichtswechsel. false = Zeile nicht
// gefunden (neu/eingeklappt) → Aufrufer rendert voll.
function syncActiveSidebarRow(tree) {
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
function isActiveTab(id) {
	if (!id || id !== S.activeTabId) return false;
	if (id.startsWith("chat:")) return S.view === "chat";
	return S.view === "page";
}

function syncActiveTabChip(bar) {
	if (!bar?.firstElementChild) return false;
	const chips = bar.querySelectorAll(".tabchip[data-tabopen]");
	if (chips.length !== S.tabs.length) return false;
	for (let i = 0; i < chips.length; i++) {
		if (chips[i].dataset.tabopen !== S.tabs[i]) return false;
	}
	for (const chip of chips) chip.classList.toggle("active", isActiveTab(chip.dataset.tabopen));

	const canBack = canGoBack();
	const canFwd = canGoForward();
	for (const id of ["btnNavBack", "btnPageNavBack"]) { const b = $(id); if (b) b.disabled = !canBack; }
	for (const id of ["btnNavForward", "btnPageNavForward"]) { const b = $(id); if (b) b.disabled = !canFwd; }
	return true;
}

function repositionSidebarPageMenu(tree) {
	if (!S.pageMenuOpenId) return;
	const anchor = tree.querySelector(`[data-pagemenu="${S.pageMenuOpenId}"]`);
	const menu = tree.querySelector(".page-menu");
	if (anchor && menu) POPOVERS.position(anchor, menu, { align: "end", gap: 2 });
}

// PERF: Chat-Verlauf nur parsen, wenn überhaupt Chat-Tabs offen sind — sonst las jeder
// Render den kompletten Verlauf aus localStorage.
function chatTitlesMap(tabs) {
	const map = new Map();
	if (tabs.some((id) => id.startsWith("chat:"))) {
		try { for (const s of CHATS.load()) map.set(s.id, s); } catch { /* ignore */ }
	}
	return map;
}

function sidebarTabsHtml() {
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

function renderSidebar() {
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
	const sidebarKey = [_sidebarRevision, S.pageMenuOpenId || "", sidebarDeckMenu, S.renamingPageId || "", S.renamingDeck || "", selectionKey, tabsKey].join("|");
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
function chatListHtml() {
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

function branchHtml(parentId, depth, wsId, openTabs) {
	return depth > 8 ? "" : STATE.childrenOf(parentId, wsId).map((pg) => rowHtml(pg, depth, wsId, openTabs)).join("");
}

// keyPrefix: Favoriten zeigen Seiten, die im Baum noch einmal stehen — ohne eigenen Schlüssel
// baute U.morph die zweite Zeile bei jedem Rendern neu.
function rowHtml(pg, depth, wsId, openTabs, keyPrefix = "pg:") {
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
		(S.renamingPageId === pg.id
			? `<input class="row-rename-input" data-renamename="${esc(pg.id)}" value="${esc(pg.title)}" autocomplete="off">`
			: `<span class="row-title"><span class="row-label">${esc(pageTitle(pg))}</span></span>`) +
		(tabOpen ? '<span class="row-tabdot" aria-hidden="true"></span>' : "") +
		`<button class="row-add" data-pagemenu="${pg.id}" title="Weitere Optionen">${icon("dots")}</button>` +
		`<button class="row-add" data-addchild="${pg.id}" title="Unterseite anlegen">${icon("plus")}</button>` +
		(tabOpen ? `<button class="row-add" data-tabclose="${pg.id}" title="Tab schließen">${icon("x")}</button>` : "") +
		(S.pageMenuOpenId === pg.id ? pageMenuHtml(pg) : "") +
		"</div>" + (hasKids && !collapsed && depth < 8 ? kids.map((k) => rowHtml(k, depth + 1, ws, openTabs, keyPrefix)).join("") : "");
}

// Geteilte Menüpunkte für Seiten-⋯ (Sidebar) und Topbar-⋯ — Daten für UI.menu (ui.js).
// Handler: app-click-pages.js.
const pageMenuGroups = (pg) => [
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

function subjectPanel(pg) {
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

function pageMenuHtml(pg) {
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
function syncHeftNavButtons() {
	const back = !canGoBack();
	const fwd = !canGoForward();
	for (const b of document.querySelectorAll("[data-henavback]")) b.disabled = back;
	for (const b of document.querySelectorAll("[data-henavforward]")) b.disabled = fwd;
}

function renderTabs() {
	syncHeftNavButtons();
	const bar = $("tabbar");
	if (!bar) return;
	const rev = String(_tabsRevision);
	if (bar.dataset.renderRevision === rev && syncActiveTabChip(bar)) return;

	const chatById = chatTitlesMap(S.tabs);
	const canBack = canGoBack();
	const canFwd = canGoForward();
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

function fitTitle(el) {
	el._fitValue = el.value;
	el.style.height = "auto";
	el.style.height = Math.max(44, el.scrollHeight) + "px";
}

function renderMain() {
	const main = $("main");
	if (!main) return;
	const pg = S.currentPageId ? S.pages[S.currentPageId] : null;
	const isPage = S.view === "page";
	const isNotePage = isPage && pg?.kind !== "heft";
	// PERF/iPad: Bühnen-Zustände als Body-Klassen statt body:has(...)-Selektoren — die prüften
	// bei jeder DOM-Änderung den ganzen Baum (teuer in Safari beim Tippen und Streaming).
	const cls = document.body.classList;
	cls.toggle("heft-open", isPage && pg?.kind === "heft");
	cls.toggle("page-open", isNotePage);
	if (!isNotePage) { hideOutline(); hideSelBar(); }
	cls.toggle("anki-view-open", S.view === "anki");
	cls.toggle("anki-study-open", S.view === "anki" && S.ankiTab === "study");
	cls.toggle("zs-view-open", S.view === "zeitstrahl");

	// Lernzeit reagiert sofort auf Ansichtswechsel (Idle-Frage verschwindet ohne nächsten Tick).
	LERNZEIT.contextChanged?.();
	// Vollbild-Chats vor dem Wechsel parken statt per innerHTML zerstören: Log, Lesestelle
	// und Entwurf bleiben erhalten.
	parkFullChat(main, S.view === "chat" ? String(S.currentChatId || "") : null);
	// Offenes Heft schließen, sobald die Ansicht es nicht mehr zeigt (speichert implizit).
	if (HEFT.activeId && (!isPage || S.currentPageId !== HEFT.activeId)) HEFT.unmount();
	if (S.view !== "zeitstrahl") { delete main.dataset.zsKey; delete main.dataset.zsNode; }

	// Fremde Renderer verwalten #main selbst; ihr DOM darf nie mit dem Seitenshell-Cache
	// verwechselt werden → _lastPageShellHtml jeweils verwerfen.
	if (Object.hasOwn(MAIN_VIEWS, S.view)) {
		main._lastPageShellHtml = null;
		MAIN_VIEWS[S.view](main);
		return;
	}
	if (S.view === "home" || !pg) {
		main._lastPageShellHtml = null;
		renderHome(main);
		return;
	}

	// Heft = Fokusmodus. FIX: dasselbe gemountete Heft NIE remounten — sonst verlieren
	// Hintergrund-Renders Scroll/Zoom/Undo. data-owned: der Canvas gehört HEFT, U.morph fasst
	// ihn nie an; data-key verhindert, dass der nächste Renderer die Bühne per Position übernimmt.
	if (pg.kind === "heft") {
		main._lastPageShellHtml = null;
		if (HEFT.activeId === pg.id && main.querySelector("#heftStage")) return;
		main.innerHTML = (pg.archived ? `<div class="archived-banner heft-archived-banner"><span>${lead("archive")}Dieses Heft ist archiviert.</span><button class="primary btn-sm" data-pageunarchive="${pg.id}">${lead("undo")}Wiederherstellen</button></div>` : "") +
			`<div id="heftStage" class="heft-stage" data-key="heftstage" data-owned="1" aria-label="${esc(pg.title)}"></div>`;
		const stage = $("heftStage");
		if (stage) HEFT.mount(stage, pg.id);
		return;
	}

	// EINE durchgehend editierbare Ansicht. .page-scroll wird nie ersetzt und behält seinen
	// Scrollstand von selbst. #blockEditor ist data-owned (Cursor/Auswahl gehören dem Editor).
	// #pageTitle ist ein mitwachsendes <textarea>; data-pageid bindet es an seine Seite, weil
	// „change“ beim Seitenwechsel erst nach dem Umschalten von S.currentPageId feuert.
	const canBack = canGoBack();
	const canFwd = canGoForward();
	const pageShellHtml =
		'<div class="page-chrome" data-key="pagechrome"><div class="page-topbar">' +
		'<span class="topbar-sb-nav">' +
		`<button class="navbtn" id="btnPageSidebarToggle" title="Linke Spalte ein-/ausklappen">${icon("sidebar", "", 16)}</button>` +
		`<button class="navbtn topbar-nav-btn" id="btnPageNavBack" data-navback="1" ${canBack ? "" : "disabled"} title="Zurück">${icon("chevron-left", "", 16)}</button>` +
		`<button class="navbtn topbar-nav-btn" id="btnPageNavForward" data-navforward="1" ${canFwd ? "" : "disabled"} title="Vor">${icon("chevron-right", "", 16)}</button>` +
		"</span>" +
		breadcrumbHtml(pg) + topbarActionsHtml(pg) + "</div>" +
		(pg.archived ? `<div class="archived-banner"><span>${lead("archive")}Diese Seite ist archiviert.</span><button class="primary btn-sm" data-pageunarchive="${pg.id}">${lead("undo")}Wiederherstellen</button></div>` : "") + "</div>" +
		'<div class="page-scroll" data-key="pagescroll"><div class="page-meta">' +
			(pg.coverImg || pg.cover
				? `<div class="page-cover ${pg.coverImg ? "has-img" : "cover-" + pg.cover}" data-key="cover:${esc(pg.coverImg || pg.cover || "")}"${pg.coverImg ? ` data-coverimg="${esc(pg.coverImg)}"` : ""}><div class="cover-btns"><button class="btn-sm" data-coverpick="1">Cover ändern</button><button class="btn-sm" data-coverremove="1">Entfernen</button></div></div>`
				: "") +
			'<div class="page-heading">' +
				`<button class="page-icon${pg.icon || pageTitle(pg) !== (pg.title || "") ? " has-custom" : ""}" data-iconpick="1" title="Icon ändern">${pageIcon(pg)}</button>` +
				(!pg.cover && !pg.coverImg ? `<button class="quiet btn-sm addcover-btn" data-coverpick="1">${lead("image")}Cover</button>` : "") +
			"</div>" +
			`<textarea id="pageTitle" data-pageid="${esc(pg.id)}" rows="1" autocomplete="off" aria-label="Seitentitel">${esc(pg.title)}</textarea>` +
			backlinksChipHtml(pg) +
		"</div>" +
		(pg.pdfId ? PDF_EMBED_HTML : "") +
		(pg.db ? dbViewHtml(pg) : "") +
		'<div class="editor-wrap"><div id="blockEditor" class="block-editor" data-owned="1"></div></div>' +
		relatedSlotHtml(pg) + "</div>";

	setHtmlIfChanged(main, pageShellHtml, "_lastPageShellHtml");
	hydrateCovers(main);
	hydrateRelated(main);

	// Das <textarea> überlebt den Render — Listener/ResizeObserver nur EINMAL pro Element,
	// sonst sammeln sich Kopien an. Der Observer reagiert auf Panel-, Dichte-, Split- und
	// Rotationswechsel, statt bei jedem Render Layout zu messen.
	const titleInput = $("pageTitle");
	if (titleInput) {
		if (!titleInput._fitWired) {
			titleInput._fitWired = true;
			const refit = () => fitTitle(titleInput);
			titleInput.addEventListener("input", refit);
			if (typeof ResizeObserver === "function") {
				titleInput._fitObserver = new ResizeObserver(() => requestAnimationFrame(refit));
				titleInput._fitObserver.observe(titleInput);
			}
		}
		if (titleInput._fitValue !== titleInput.value) fitTitle(titleInput);
	}

	const beHost = $("blockEditor");
	if (beHost) EDITOR.mount(beHost, pg.id);
	if (pg.pdfId) {
		const v = $("pdfViewer");
		if (v && v._mountedPdfId !== pg.pdfId) {
			v._mountedPdfId = pg.pdfId;
			PDFS.mountViewer(v, pg.pdfId, { title: pg.title });
		}
	}
	if (SPLIT.isOpen()) SPLIT.refresh();
}

function topbarActionsHtml(pg) {
	return '<div class="topbar-actions">' +
		`<span class="topbar-wrap"><button class="quiet topbar-btn" data-sharemenu="1" title="Exportieren & Teilen">${lead("upload")}Teilen</button>${S.topMenu === "share" ? shareMenuHtml(pg) : ""}</span>` +
		`<button class="icon-btn topbar-btn${pg.favorite ? " fav-active" : ""}" data-pagefav="${pg.id}" title="${pg.favorite ? "Aus Favoriten entfernen" : "Zu Favoriten hinzufügen"}">${icon("star", pg.favorite ? "i-fill" : "")}</button>` +
		`<span class="topbar-wrap"><button class="icon-btn topbar-btn" data-morepagemenu="1" title="Weitere Optionen" aria-label="Weitere Optionen">${icon("dots")}</button>${S.topMenu === "more" ? moreMenuHtml(pg) : ""}</span></div>`;
}

function shareMenuHtml(pg) {
	return UI.menu([
		{ label: "Als PDF exportieren / drucken", icon: "printer", attrs: { "data-exportpdf": pg.id } },
		{ label: "Als Markdown speichern", icon: "download", hint: ".md", attrs: { "data-exportmd": pg.id } },
		{ label: "Internen Link kopieren", icon: "link", attrs: { "data-copylink": pg.id } },
	], { cls: "page-menu top-menu" });
}

function moreMenuHtml(pg) {
	const marks = CORE.clozeMarkCount(pg.content || "");
	return UI.menu({
		root: [
			{ label: "Rückgängig", icon: "undo", hint: "Strg+Z", attrs: { "data-editundo": "1" } },
			{ label: "Wiederholen", icon: "redo", hint: "Strg+Y", attrs: { "data-editredo": "1" } },
			"-",
			{ label: SPLIT.isOpen() ? "Geteilte Ansicht schließen" : "Geteilte Ansicht", icon: "columns", hint: "Alt+S", attrs: { "data-splittoggle": pg.id } },
			{ label: "Verlauf", icon: "history", id: "btnHistory" },
			{ label: "Icon ändern", icon: "smile", attrs: { "data-iconpick": "1" } },
			{ label: "Cover ändern", icon: "image", attrs: { "data-coverpick": "1" } },
			pg.pdfId ? { label: "PDF im neuen Tab öffnen", icon: "external", id: "btnOpenPdfTab", attrs: { "data-pdfid": pg.pdfId } } : null,
			pg.pdfId ? { label: "PDF herunterladen", icon: "download", id: "btnDownloadPdf", attrs: { "data-pdfid": pg.pdfId, "data-pdftitle": pg.title } } : null,
			marks ? { label: "Karten aus Markierungen", hint: String(marks), icon: "cards", attrs: { "data-cardsfromhl": pg.id } } : null,
			...pageMenuGroups(pg),
		],
		subject: subjectPanel(pg),
	}, { cls: "page-menu top-menu" });
}

function backlinksChipHtml(pg) {
	const links = STATE.backlinksOf(pg.id);
	if (!links.length) return "";
	return `<div class="backlinks-row"><button class="quiet btn-sm" data-backlinks="1">${lead("backlink")}${links.length} Rückverweise</button>` +
		(S.backlinksOpen ? '<div class="backlinks">' + links.slice(0, 20).map((l) => `<span class="crumb" data-page="${l.id}">${pageIconHtml(l)}${esc(pageTitle(l))}</span>`).join("") + "</div>" : "") + "</div>";
}

function breadcrumbHtml(pg) {
	const ws = S.workspaces[pg.workspaceId] || { name: "Privat" };
	const anc = ancestorsOf(pg);
	const crumbs = anc.length > 2
		? `<span class="crumb" data-page="${anc[0].id}">${esc(pageTitle(anc[0]))}</span>` +
			`<span class="crumb-sep">/</span><span class="crumb-ellipsis" title="${anc.slice(1, -1).map((a) => esc(pageTitle(a))).join(" / ")}">…</span>` +
			`<span class="crumb-sep">/</span><span class="crumb" data-page="${anc[anc.length - 1].id}">${esc(pageTitle(anc[anc.length - 1]))}</span>`
		: anc.map((a) => `<span class="crumb" data-page="${a.id}">${esc(pageTitle(a))}</span>`).join('<span class="crumb-sep">/</span>');
	return `<nav class="breadcrumb" aria-label="Breadcrumb"><span class="crumb" data-crumbws="1">${esc(ws.name)}</span>` +
		(crumbs ? '<span class="crumb-sep">/</span>' + crumbs : "") +
		`<span class="crumb-sep">/</span><span class="crumb current">${esc(pageTitle(pg, "Unbenannt"))}</span></nav>`;
}

// Startseite: Aufbau in home-view.js; hier nur Daten sammeln. Der Aufklapp-Zustand der
// Lernanalyse (<details data-fold>) bleibt über HOME_FOLD_KEY erhalten.
const homeFolds = () => U.storage.getJson(HOME_FOLD_KEY, {}) || {};
const homeFoldOpen = (id, fb) => { const f = homeFolds(); return f[id] === undefined ? fb : !!f[id]; };
const homeFold = (id, summary, body, fbOpen) => `<details class="home-fold" data-fold="${id}"${homeFoldOpen(id, fbOpen) ? " open" : ""}><summary>${summary}</summary><div class="home-fold-body">${body}</div></details>`;

// „toggle“ blubbert nicht → Capture-Phase.
document.addEventListener("toggle", (e) => {
	const el = e.target;
	if (!el?.matches?.("details[data-fold]")) return;
	U.storage.setJson(HOME_FOLD_KEY, { ...homeFolds(), [el.getAttribute("data-fold")]: el.open });
}, true);

if (typeof window !== "undefined") {
	const rerenderHome = () => { if (S.view === "home") renderMain(); };
	window.addEventListener("lz:goal-changed", rerenderHome);
	window.addEventListener("impala67:backup-status", rerenderHome);
	// Fällige Karten, Wochenzeit und Tagesartikel hängen an der Uhr: Nach längerer Abwesenheit neu zeichnen,
	// sonst zeigt die offene App morgens den Stand von gestern. Nicht im Lernmodus (dort liegt eine Karte).
	let hiddenAt = 0;
	document.addEventListener("visibilitychange", () => {
		if (document.hidden) { hiddenAt = Date.now(); return; }
		const stale = hiddenAt && Date.now() - hiddenAt > 5 * 60 * 1000;
		if (stale && (S.view === "home" || (S.view === "anki" && S.ankiTab !== "study"))) renderMain();
	});
}

function renderHome(main) {
	// Scroll-Anker: als Funktion übergeben, weil .home beim Rebuild ersetzt werden kann.
	const restoreScroll = U.scrollAnchor(() => main.querySelector(".home") || main);
	const activePages = () => STATE.activePages().filter((p) => !isConflictPage(p));
	// Fach nur, wenn es wirklich erkannt ist (sonst käme der Arbeitsbereich als „Fach“ aufs Blatt).
	const sheets = STATE.recentPages(HOME_SHEETS).map(({ page, updated }) => {
		const name = STATE.pageSubject(page.id)?.name;
		return { page, updated, subject: KNOWN_SUBJECTS.includes(name) ? name : "" };
	});
	const now = new Date();
	const lzTotals = LERNZEIT.totalsByDay?.() || null;
	const lz = (LERNZEIT.statsForHome && (lzTotals ? LERNZEIT.statsForHome(lzTotals) : LERNZEIT.statsForHome())) || { goalPct: 0 };
	const la = lernanalyseParts(lzTotals);
	const homeHtml = homeViewHtml({
		greeting: CORE.greeting(now.getHours()),
		name: ((S.settings || {}).homeUserName || "").trim(),
		conflictCount: loadPendingConflicts().length,
		backup: BACKUP.homeHint(),
		sheets,
		favPages: STATE.favoritePages().filter((p) => !isConflictPage(p)),
		study: STATE.studySnapshot(null).counts,
		recall: STATE.homeRecall(),
		hasCards: STATE.activeCards().length > 0,
		weekSeconds: LERNZEIT.weekData(0, lzTotals).reduce((sum, x) => sum + x.seconds, 0),
		goalMin: LERNZEIT.weekGoalMinutes(),
		streak: lz.streakDays || 0,
		timeOpen: homeFoldOpen("time", false),
		analysisHtml: la ? '<section class="la">' + homeFold("insights", la.summary, la.body, false) + "</section>" : "",
		articleHtml: HOME_ARTICLE.homeHtml(),
	});
	HOME_ARTICLE.ensure(activePages);
	if (main._lastHomeHtml === homeHtml && main.querySelector(".home")) return;
	U.morph(main, homeHtml);
	main._lastHomeHtml = homeHtml;
	restoreScroll();
	hydrateHome(main);
}

const trashRow = (kind, id, title, hint) =>
	`<div class="trash-row"><span class="trash-title">${title}</span><span class="hint">${hint}</span><span class="trash-actions">` +
	`<button class="btn-sm" data-${kind}restore="${id}">${lead("undo")}Wiederherstellen</button>` +
	`<button class="icon-btn danger" data-${kind}purge="${id}" title="Endgültig löschen" aria-label="Endgültig löschen">${icon("trash")}</button></span></div>`;

function renderTrash(main) {
	const filter = S.trashFilter || "all";
	const pages = STATE.trashedPages();
	const decks = STATE.trashedDeckRoots?.() || [];
	const cards = STATE.orphanTrashedCards?.() || [];
	const total = pages.length + decks.length + cards.length;
	let html = '<div class="library trash"><div class="trash-page"><header class="trash-head"><div><h1>' + lead("trash") + 'Papierkorb</h1><p class="hint">Seiten, Stapel und Karten — wiederherstellbar, bis du sie endgültig löschst.</p></div>' +
		(total ? '<button class="danger" data-trashclear="1">Papierkorb leeren</button>' : "") + "</header>";
	if (!total) {
		U.morph(main, html + '<p class="empty">Der Papierkorb ist leer.</p></div></div>');
		return;
	}

	html += '<div class="menu-chips trash-filter">' +
		`<button class="menu-chip${filter === "all" ? " active" : ""}" data-trashfilter="all">Alle (${total})</button>` +
		(pages.length ? `<button class="menu-chip${filter === "pages" ? " active" : ""}" data-trashfilter="pages">Seiten (${pages.length})</button>` : "") +
		(decks.length ? `<button class="menu-chip${filter === "decks" ? " active" : ""}" data-trashfilter="decks">Stapel (${decks.length})</button>` : "") +
		(cards.length ? `<button class="menu-chip${filter === "cards" ? " active" : ""}" data-trashfilter="cards">Karten (${cards.length})</button>` : "") +
		"</div>";

	const section = (label, rows) => `<section class="trash-sec"><h2>${label}</h2><div class="card trash-list">${rows}</div></section>`;
	if ((filter === "all" || filter === "pages") && pages.length) {
		html += section("Seiten", pages.map((pg) => trashRow("page", pg.id, pageIconHtml(pg) + esc(pg.title), "gelöscht " + U.fmtDate(pg.trashedAt || pg.updated))).join(""));
	}
	if ((filter === "all" || filter === "decks") && decks.length) {
		const trashedCards = Object.values(S.cards).filter((c) => c.trashed);
		html += section("Stapel", decks.map((name) => {
			let n = 0;
			for (const c of trashedCards) if (STATE.deckInTree(c.deck || "Standard", name)) n++;
			return trashRow("deck", esc(name), lead("cards") + esc(name) + (n ? ` · ${n} Karte(n)` : ""), "gelöscht " + U.fmtDate((S.decks[name] || {}).trashedAt || ""));
		}).join(""));
	}
	if ((filter === "all" || filter === "cards") && cards.length) {
		html += section("Karten", cards.map((c) => {
			const front = (c.front || "").replace(/\s+/g, " ").trim();
			return trashRow("card", c.id, lead("cards") + esc((front.length > 60 ? front.slice(0, 60) + "…" : front) || "(leere Vorderseite)"), esc(c.deck || "Standard") + " · gelöscht " + U.fmtDate(c.trashedAt || ""));
		}).join(""));
	}
	U.morph(main, html + "</div></div>");
}

// Cover/Bilder nach dem Rendern nachladen; Object-URLs kommen aus DB.blobUrl (ein Cache für
// die ganze App, siehe db.js).
async function hydrateCoverEl(el) {
	if (el.dataset.coverHydrated) return;
	el.dataset.coverHydrated = "1";
	// data-owned: Das Hintergrundbild steht im style-Attribut, das im Markup fehlt — ohne
	// Schutz entfernte U.morph es beim nächsten Render (weißes Cover).
	el.dataset.owned = "1";
	const u = await DB.blobUrl(el.dataset.coverimg, "image/jpeg");
	if (u) el.style.backgroundImage = `url('${u}')`;
	else delete el.dataset.coverHydrated; // Datei fehlt noch: später erneut versuchen
}

function hydrateCovers(root) {
	for (const el of (root || document).querySelectorAll("[data-coverimg]")) hydrateCoverEl(el);
}

async function hydrateImageEl(img) {
	const src = img.getAttribute("src");
	const u = await DB.blobUrl(src, "image/png");
	// Verweis in data-hydrated merken: U.morph setzt src sonst bei jedem Render auf „img:…“
	// zurück, und das Bild lud jedes Mal neu (Flackern).
	if (u && img.getAttribute("src") === src) {
		img.dataset.hydrated = src;
		img.src = u;
	}
}

function hydrateImages(root) {
	for (const img of (root || document).querySelectorAll('img[src^="img:"]')) hydrateImageEl(img);
}

function openTemplatePicker() {
	const tpls = STATE.activePages().filter((p) => p.isTemplate);
	openOverlay(UI.dialog({
		title: "Neu anlegen",
		body: '<div class="choice-grid">' +
			'<button type="button" class="choice" data-tplblank="1"><span class="newpage-visual is-notion" aria-hidden="true"><i></i><i></i><i></i></span><b>Notion-Seite</b><small>Blöcke · Markdown · Verlinkungen</small></button>' +
			'<button type="button" class="choice" data-tplheft="1"><span class="newpage-visual is-heft" aria-hidden="true"><span></span></span><b>GoodNotes-Heft</b><small>Papier · Stift · Seiten</small></button>' +
			"</div>" +
			(tpls.length ? '<p class="hint">Oder aus einer Vorlage:</p><div class="modal-list">' +
				tpls.map((p) => `<button type="button" class="menu-item" data-tpluse="${p.id}">${pageIcon(p, "template", "i-lead")}<span class="menu-item-label">${esc(p.title)}</span></button>`).join("") + "</div>" : ""),
		actions: [{ label: "Abbrechen", close: true }],
	}));
}

// Verlauf: Versionsliste (Event-Log) links, Vorschau rechts. Wiederherstellen erzeugt ein NEUES
// Event — der Verlauf bleibt vollständig.
function renderHistoryModal() {
	const vs = S.histVersions || [];
	const idx = Math.max(0, Math.min(S.histIndex, vs.length - 1));
	const v = vs[idx];
	let items = "";
	for (let i = vs.length - 1, min = Math.max(0, vs.length - 50); i >= min; i--) {
		items += `<button type="button" class="menu-item${i === idx ? " active" : ""}" data-histversion="${i}"><span class="menu-item-label">${new Date(vs[i].t).toLocaleString("de-DE", DATETIME_OPTS)}</span>${i === vs.length - 1 ? '<span class="menu-hint">aktuell</span>' : ""}</button>`;
	}
	const o = openOverlay(UI.dialog({
		title: "Verlauf", icon: "history", size: "lg",
		body: '<div class="hist-split"><div class="hist-list">' + (items || '<p class="hint">Keine Versionen</p>') + "</div>" +
			`<div class="hist-preview"><b class="hist-title">${esc(v ? v.title : "")}</b><div class="md hist-md">${v ? U.md(v.content) : ""}</div></div></div>`,
		actions: [{ label: "Diese Version wiederherstellen", variant: "primary", icon: "undo", id: "btnHistRestore", disabled: !v || idx === vs.length - 1 }],
	}));
	const pv = o?.querySelector(".hist-md");
	if (pv) { U.renderMath(pv); U.highlightCode(pv); hydrateImages(pv); }
}

const ICON_COLOR_LABELS = {
	"": "Standard", accent: "Akzent", blue: "Blau", violet: "Violett",
	green: "Grün", orange: "Orange", red: "Rot", teal: "Türkis",
};

function openIconPicker() {
	const pg = S.pages[S.currentPageId];
	if (!pg) return;
	const cur = resolvePageIcon(pg);
	let activeColor = cur.color || "";
	const colors = iconColors();
	const icons = pickerIcons();
	const renderColors = () => '<div class="icon-colors" role="radiogroup" aria-label="Icon-Farbe">' +
		colors.map((c) => `<button type="button" class="icon-color-btn${c ? " ic-col-" + c : ""}${c === activeColor ? " active" : ""}" data-iconcolor="${c}" title="${ICON_COLOR_LABELS[c] || c}" aria-label="${ICON_COLOR_LABELS[c] || c}"></button>`).join("") +
		"</div>";
	const renderGrid = () => '<div class="icon-grid">' +
		icons.map((name) => {
			const val = formatPageIcon(name, activeColor);
			const colCls = activeColor ? " ic-col-" + activeColor : "";
			return `<button type="button" class="icon-opt${colCls}${name === cur.name && pg.icon ? " active" : ""}" data-iconset="${val}" data-iconname="${name}" title="${name}">${icon(name)}</button>`;
		}).join("") +
		"</div>";
	const overlay = openOverlay(UI.dialog({
		title: "Icon wählen",
		body: renderColors() + renderGrid(),
		actions: [{ label: "Entfernen", variant: "quiet", attrs: { "data-iconset": "" } }, "spacer", { label: "Schließen", close: true }],
	}));
	// onclick statt addEventListener: #overlay bleibt bestehen, sonst sammelte sich je Öffnen ein Handler an.
	if (overlay) overlay.onclick = (e) => {
		const btn = e.target.closest("[data-iconcolor]");
		if (!btn) return;
		activeColor = btn.dataset.iconcolor || "";
		overlay.querySelectorAll("[data-iconcolor]").forEach((b) => b.classList.toggle("active", (b.dataset.iconcolor || "") === activeColor));
		overlay.querySelectorAll(".icon-opt[data-iconname]").forEach((opt) => {
			opt.dataset.iconset = formatPageIcon(opt.dataset.iconname, activeColor);
			opt.className = "icon-opt" + (activeColor ? " ic-col-" + activeColor : "") + (opt.dataset.iconname === cur.name && pg.icon ? " active" : "");
		});
	};
}

function openCoverPicker() {
	const pid = S.currentPageId;
	if (!pid) return;
	const o = openOverlay(UI.dialog({
		title: "Cover wählen", size: "lg",
		body: coverSearchHtml() +
			'<div class="field"><span>Farbe oder Muster</span><div class="cover-grid">' + [...LIBRARY.COVER_PRESETS, ...EXTRA_COVERS].map((c) => `<button type="button" class="cover-swatch cover-${c}" data-coverset="${c}" aria-label="Cover ${c}"></button>`).join("") + "</div></div>",
		actions: [
			{ label: "Entfernen", variant: "quiet", attrs: { "data-coverset": "" } }, "spacer",
			{ label: "Eigenes Bild", icon: "image", id: "btnCoverUpload" }, { label: "Schließen", close: true },
		],
	}));
	bindCoverSearch(o, {
		title: S.pages[pid]?.title,
		onPick: async (blobId) => {
			await STATE.dispatch("pageUpdate", { id: pid, patch: { coverImg: blobId, cover: null } });
			U.closeOverlay();
		},
	});
}

export const RENDER = {
	render, onStateChange,
	renderModelMenu, renderModelBar,
	renderSidebar, renderTabs, renderMain, renderHistoryModal,
	renderChat, renderMainChatLog, renderPendingChip, openChangePreview,
	openTemplatePicker, openIconPicker, openCoverPicker,
	localDayKey, ancestorsOf,
	loadPendingConflicts, openConflictResolver, resolveConflict,
	removeProviderFavorites,
	moreMenuHtml,
};

BUS.on("ui:render", (opts) => render(opts));
BUS.on("ui:render-main", () => renderMain());
BUS.on("ui:render-tabs", () => renderTabs());
BUS.on("ui:render-chat", () => renderChat());
BUS.on("ui:render-main-chat-log", () => renderMainChatLog());
BUS.on("ui:render-pending-chip", (type) => renderPendingChip(type));
BUS.on("ui:render-model-bar", () => renderModelBar());
BUS.on("ui:render-status-dot", () => renderStatusDot());
BUS.on("ui:hydrate-images", (root) => hydrateImages(root));
// Der Sync lädt Dateien erst nach den Notizen, die sie zeigen: noch leere Bilder und Cover nachziehen.
BUS.on("ui:files-arrived", () => { hydrateImages(); hydrateCovers(); });
BUS.on("ui:hydrate-covers", (root) => hydrateCovers(root));

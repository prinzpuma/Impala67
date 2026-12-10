"use strict";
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
import { TABS } from "./tabs.js";
import { U } from "./util.js";
import { SETTINGS } from "./settings.js";
import { LIBRARY } from "./library.js";
import { POPOVERS } from "./popovers.js";
import { HEFT } from "./heft.js";
import { LERNZEIT } from "./lernzeit.js";
import { SCHULNOTEN } from "./schulnoten.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { homeViewHtml, hydrateHome } from "./home-view.js";
import { HOME_ARTICLE } from "./home-article.js";
import { FACH } from "./fach.js";
import { canGoBack, canGoForward } from "./nav-history.js";
import { BACKUP } from "./backup-status.js";
import { isConflictPage, loadPendingConflicts, openConflictResolver, resolveConflict } from "./conflict-flow.js";
import { lernanalyseParts } from "./lernanalyse.js";
import { icon, lead, pageIcon } from "./icons.js";
import { UI } from "./ui.js";
import { renderChat, parkFullChat, renderFullChat, renderMainChatLog, openChangePreview, renderPendingChip } from "./render-chat.js";
import { relatedSlotHtml, hydrateRelated } from "./related-pages.js";
import { dbViewHtml } from "./db-view.js";
import { ZS } from "./zeitstrahl.js";

const esc = (s) => U.esc(s);
const $ = (id) => U.el(id);
const lsGet = (k, fb) => U.storage.getJson(k, fb);
const lsSet = (k, v) => U.storage.setJson(k, v);
const DATETIME_OPTS = { day: "2-digit", month: "2-digit", year: "2-digit", hour: "2-digit", minute: "2-digit" };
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

const deckTreeHtml = (...a) => RENDER_ANKI.deckTreeHtml(...a);
const renderAnki = (...a) => RENDER_ANKI.renderAnki(...a);


// Icon: eigenes Emoji > Heft > PDF > Fallback (Sprite-SVG, siehe icons.js pageIcon)
const pageIconHtml = (pg, fb = "note") => pageIcon(pg, fb, "i-lead");

// v14 (25. Juli): inBlockEditor, isEditingBlock, isProtectedFocus, PROTECTED_FOCUS_IDS und der ganze
// _mainRenderPending-Nachhol-Mechanismus sind ersatzlos entfallen. Sie existierten nur,
// weil renderMain() den Hauptbereich per innerHTML komplett neu baute und dabei jeden
// Cursor mitriss. Seit U.morph nur noch Unterschiede angleicht (und fokussierte
// Eingabefelder sowie data-owned-Bereiche gar nicht anfasst), darf jederzeit gerendert
// werden — auch mitten im Tippen. Damit ist auch der Folgefehler weg, dass per Sync
// importierte Daten bis zum nächsten Fokuswechsel unsichtbar blieben.

// render.js — UI-Aufbau im Notion-Stil: Sidebar, Tabs, Seitenkopf, Chat.
function render() {
	const finishProfile = PERF_PROFILER.start("ui.render", { view: S.view }, 20);
	// Expliziter render() storniert einen ausstehenden rAF-Render (sonst Doppel-Aufbau)
	if (_renderRaf) { cancelAnimationFrame(_renderRaf); _renderRaf = 0; }
	renderSidebar();
	renderMain();
	renderTabs();
	renderChat();
	// renderMain() → renderFullChat() baut das Vollbild-Log bereits; der zweite Durchlauf
	// pro Frame war reine Doppelarbeit.
	renderPendingChip("side");
	renderPendingChip("full");
	renderStatusDot();
	renderModelBar();
	finishProfile();
}

// PERF: mehrere dispatches pro Frame → EIN Render (rAF-gebündelt)
let _renderRaf = 0;
// Die Navigations-Schnellpfade dürfen nur bei einem reinen Ansichtswechsel laufen.
// Zuvor genügte "aktive Zeile/Tab stimmt": dadurch blieben z.B. umbenannte Seiten,
// ein-/ausgeklappte Zweige oder geänderte Kartenzähler im alten DOM stehen. Revisions-
// zähler halten den O(1)-Pfad schnell, machen ihn aber bei echten Datenänderungen ungültig.
let _sidebarRevision = 1;
let _tabsRevision = 1;
const SIDEBAR_EVENT_PREFIXES = ["page", "workspace", "deck", "card", "chat"];
function invalidateNavigation(type, payload) {
	if (type === "syncImport") { _sidebarRevision++; _tabsRevision++; return; }
	if (type === "uiTreeSet" || SIDEBAR_EVENT_PREFIXES.some((prefix) => type.startsWith(prefix))) {
		_sidebarRevision++;
	}
	if (type === "uiTabsSet" || type.startsWith("page") || type.startsWith("chat")) {
		_tabsRevision++;
	}
}
function scheduleRender() {
	if (_renderRaf) return;
	_renderRaf = requestAnimationFrame(() => { _renderRaf = 0; render(); });
}
// Popover-Zustand (S.pageMenuOpenId, S.topMenu, S.deckMenuOpenName) wird direkt in
// popovers.js gesetzt, nicht per dispatch. Ohne diesen Anstoss blieb ein geschlossenes
// Menü als Geist im DOM stehen, bis irgendein anderes Ereignis ein Render auslöste.
document.addEventListener("popovers:changed", scheduleRender);

function onStateChange(type, ev) {
	const p = ev?.payload || {};
	invalidateNavigation(type, p);
	// Reiner Content-Patch: Editor besitzt die Live-Ansicht.
	if (type === "pageUpdate" && p.patch && Object.keys(p.patch).length === 1 && "content" in p.patch) {
		// viaEditor = eigener Autosave: der Editor-DOM ist bereits aktuell, ein Render wäre
		// reine Arbeit ohne Wirkung. Der frühere isEditingBlock()-Ausschluss ist entfallen —
		// eine EXTERNE Änderung (Drive-Sync) darf jetzt auch sichtbar werden, während getippt
		// wird, weil U.morph den Cursor nicht mehr zerstört.
		if (p.viaEditor) return;
		if (p.id === S.currentPageId && S.view === "page") renderMain();
		return;
	}
	// Reine Ansichts-Events sichern nur einen Stand, den die Oberfläche schon zeigt: Tabs
	// speichert tabs.js 350 ms nach der Navigation (die selbst gerendert hat), den Baum-
	// Klappzustand zeichnet der Klick-Handler. Vorher folgte jedem Seitenwechsel ein zweiter
	// Komplett-Render samt Editor-Neuaufbau.
	if (type === "uiTabsSet") { renderTabs(); return; }
	if (type === "uiTreeSet") return;
	// Heft: Canvas ist die Live-Ansicht — nur die Bibliothek auffrischen, falls offen
	if (type.startsWith("heft")) {
		if (S.view === "library") renderMain();
		return;
	}
	// Modell-/Thinking-Umschalter: nur die Modell-Leiste
	if (type === "settingsSet") {
		const keys = Object.keys(p);
		if (keys.length && keys.every((k) => k === "aiModel" || k === "aiProviderId" || k === "thinkingLevel")) {
			renderModelBar();
			return;
		}
	}
	scheduleRender();
}

function renderTopbar() {
	// Genau EINE Pille aktiv; expliziter Chat-Modus hat Vorrang vor Anki
	const mode = S.sidebarMode === "chats" ? "chats" : S.view === "anki" ? "anki" : S.view === "zeitstrahl" ? "zeitstrahl" : "files";
	const set = (id, on) => { const b = $(id); if (b) b.classList.toggle("active", on); };
	set("btnHome", mode === "files");
	set("btnChatTab", mode === "chats");
	set("btnAnki", mode === "anki");
	set("btnZeitstrahl", mode === "zeitstrahl");
	// KI-Zeitstrahl ist Opt-in: Pille nur bei eingeschaltetem Modus (oder solange er offen ist).
	const zs = $("btnZeitstrahl");
	if (zs) zs.hidden = !ZS.enabled() && S.view !== "zeitstrahl";
	set("btnLibrary", S.view === "library");
}

function aiStatusMeta() {
	if (S.aiOnline === true) return { cls: "online", dot: "is-ok", title: "KI verbunden", label: "KI online" };
	if (S.aiOnline === false) return { cls: "offline", dot: "is-bad", title: "KI nicht erreichbar (Einstellungen → KI prüfen)", label: "KI offline" };
	return { cls: "checking", dot: "is-busy", title: "KI-Status wird geprüft…", label: "KI …" };
}

// KI-Status-Pille nur im Chat (Side-Panel + Vollbild)
function fillAiStatusChip(chip, meta) {
	if (!chip) return;
	chip.hidden = false;
	// PERF: Der Status wechselt selten, die Pille wurde aber bei JEDEM Frame neu geschrieben.
	// Das kostete nicht nur Arbeit, es setzte auch die Blink-Animation des Punktes ständig
	// zurück — „KI wird geprüft“ wirkte dadurch eingefroren. Label und Titel hängen
	// eindeutig an cls, deshalb genügt cls als Kennung.
	if (chip._statusKey === meta.cls) return;
	chip._statusKey = meta.cls;
	chip.className = "chip ai-status-chip " + meta.cls;
	chip.title = meta.title + " — Klick: erneut prüfen";
	chip.innerHTML = `<span class="status-dot ${meta.dot}"></span><span class="ai-status-label">${esc(meta.label)}</span>`;
}
function renderStatusDot() {
	const meta = aiStatusMeta();
	// FIX: Side-Chip IMMER befüllen (auch bei body.panel-collapsed) — der DOM muss
	// beim Aufklappen aktuell sein, sonst bleibt die Pille im kleinen Chat leer
	fillAiStatusChip($("aiStatusChip"), meta);
	const fullChip = $("aiStatusChipFull");
	if (fullChip) {
		if (S.view === "chat") fillAiStatusChip(fullChip, meta);
		else fullChip.hidden = true;
	}
	// Status-Kopf der KI-Einstellungen und KI-Kachel der Übersicht (schreiben nur bei Änderung)
	SETTINGS.refreshAiStatusUi?.();
}

function currentModelLabel() {
	const cur = S.settings.aiModel || "";
	const pr = (S.settings.aiProviders || []).find((p) => p.id === S.settings.aiProviderId);
	if (!cur) return "Kein Modell";
	if (cur === "impala-ai") return pr?.name || "Impala AI";
	return (pr ? pr.name + " · " : "") + cur;
}

// Beide Auslöser (kleines Panel + großer Chat) bekommen dasselbe Icon/Label
function renderModelBar() {
	const label = currentModelLabel();
	const modelIcon = icon("model");
	for (const id of ["btnModelChipFull", "btnModelMenu"]) {
		const b = $(id);
		if (!b) continue;
		// Das Icon ist konstant — es bei jedem Frame erneut zu parsen war reine Doppelarbeit.
		if (!b._iconSet) { b.innerHTML = modelIcon; b._iconSet = true; }
		b.title = "Modell: " + label;
	}
	renderModelMenu();
}

function currentThinkingCapability() {
	const pr = (S.settings.aiProviders || []).find((p) => p.id === S.settings.aiProviderId);
	const base = String((pr && pr.base) || "").replace(/\/+$/, "");
	const key = [String(S.settings.aiProviderId || ""), base, String(S.settings.aiModel || "")].join("::");
	return (S.thinkingCapabilities || {})[key] || null;
}

// Capture: Stern darf nicht gleichzeitig das Modell umschalten
document.addEventListener("click", (e) => {
	const b = e.target && e.target.closest && e.target.closest("[data-modelfav]");
	if (!b) return;
	e.preventDefault();
	e.stopPropagation();
	toggleFavModel(b.dataset.modelfav);
	renderModelMenu();
	// Favoriten-Liste in den offenen KI-Einstellungen live mitziehen
	if (typeof SETTINGS.paintSettingsModels === "function") SETTINGS.paintSettingsModels();
}, true);

// Modell-Menü (kleines Panel + großer Chat): Startebene mit zwei Untermenüs „Modell“ und
// „Denkaufwand“. Die Ebene steht in S.modelMenuSection (Wechsel: data-modelsubmenu/-back),
// weil das Menü bei jedem Modell-Update neu gezeichnet wird.
function modelMenuInnerHtml() {
	const providers = S.settings.aiProviders || [];
	const curPr = S.settings.aiProviderId || "";
	const curModel = S.settings.aiModel || "";
	const live = S.availableModels || [];
	const section = S.modelMenuSection || "root";
	const back = (title) => UI.menuItem({ back: title, attrs: { "data-modelmenuback": "1" } });
	const enabled = S.settings.thinkingEnabled !== false;
	const capability = currentThinkingCapability();
	const thinkingLabel = capability?.error ? "Nicht steuerbar" : enabled ? "Automatisch" : (capability?.offLabel || "Reduziert");
	if (section === "root") {
		// Thinking-Eintrag nie ausblenden — die Unterseite erklärt die Fähigkeit selbst
		return UI.menuItems([
			{ label: "Modell", icon: "model", hint: currentModelLabel(), arrow: true, attrs: { "data-modelsubmenu": "models" } },
			{ label: "Denkaufwand", icon: "brain", hint: thinkingLabel, arrow: true, attrs: { "data-modelsubmenu": "thinking" } },
		]);
	}
	if (section === "thinking") {
		const cap = capability;
		if (!cap || cap.state === "loading") return back("Denkaufwand") + UI.menuItem({ note: "API-Fähigkeiten werden geprüft…" });
		if (cap.error) return back("Denkaufwand") + UI.menuItem({ note: cap.error });
		return back("Denkaufwand") + UI.menuItems([
			{ note: "Das Modell wählt automatisch eine passende Tiefe; für schnellere Antworten lässt sie sich auf das dokumentierte Minimum begrenzen." },
			{ label: "Automatisch", active: enabled, attrs: { "data-thinkingenabled": "1" } },
			{ label: cap.offLabel || "Reduziert", active: !enabled, attrs: { "data-thinkingenabled": "0" } },
		]);
	}
	const favSet = favModels();
	const opt = (prId, value, active) => {
		const favKey = prId + "::" + value, fav = favSet.has(favKey);
		return '<div class="menu-row">' + UI.menuItem({ label: value === "impala-ai" ? "Impala AI" : value, active, attrs: { "data-modelset": prId + "::" + value } }) +
			UI.iconButton("star", fav ? "Favorit entfernen" : "Als Favorit ganz nach oben pinnen", { cls: "model-fav" + (fav ? " on" : ""), iconCls: fav ? "i-fill" : "", attrs: { "data-modelfav": favKey } }) + "</div>";
	};
	const rows = (ms) => ms.map((m) => opt(m.providerId, m.id, m.providerId === curPr && m.id === curModel)).join("");
	const label = (text) => UI.menuItem({ heading: text });
	// ★ Favoriten quellenübergreifend zuerst
	const favLive = live.filter((m) => favSet.has(m.providerId + "::" + m.id));
	let body = favLive.length ? label("Favoriten") + rows(favLive) : "";
	for (const pr of providers) {
		const rest = live.filter((m) => m.providerId === pr.id && !favSet.has(pr.id + "::" + m.id));
		if (rest.length) body += label(pr.name || pr.id) + rows(rest);
	}
	// Beim ersten Öffnen nicht auf einen ausgeschalteten lokalen Server warten:
	// gespeicherte Auswahl und Presets sind sofort nutzbar, die Live-Liste folgt danach.
	if (!body) {
		const knownProviders = new Set(providers.map((p) => p.id));
		const fallback = [];
		const seen = new Set();
		const add = (m) => {
			const key = m.providerId + "::" + m.id;
			if (m.id && knownProviders.has(m.providerId) && !seen.has(key)) { seen.add(key); fallback.push(m); }
		};
		add({ providerId: curPr, id: curModel });
		for (const preset of AI.MODEL_PRESETS || []) add({ providerId: preset.provider, id: preset.value });
		if (fallback.length) body = label("Gespeichert & Vorschläge") + rows(fallback);
	}
	const loading = S.modelMenuLoading ? '<div class="menu-note model-refresh-note">Modelle werden aktualisiert…</div>' : "";
	return back("Modell") + loading + (body || UI.menuItem({ note: "Gerade ist kein Modell erreichbar oder geladen." }));
}

// EIN Inhalt für beide Dropdown-Container (kleines Panel + großes Chat-Fenster)
function renderModelMenu() {
	const inner = modelMenuInnerHtml();
	for (const id of ["modelMenu", "modelMenuFull"]) {
		const m = $(id);
		if (!m) continue;
		const which = id === "modelMenuFull" ? "full" : "panel";
		const show = S.modelMenuOpen && (S.modelMenuAnchor || "panel") === which;
		m.hidden = !show;
		if (show) {
			m.innerHTML = inner;
			POPOVERS.position($(which === "full" ? "btnModelChipFull" : "btnModelMenu"), m, { prefer: "above", gap: 6 });
		}
	}
}

// ---------- Sidebar (Collapse-Zustand bleibt über Neustarts erhalten) ----------
function wsHeadHtml(ws) {
	const key = "ws:" + ws.id;
	return `<div class="ws-head"><button class="row-chevron ws-chevron${COLLAPSE.isCollapsed(key) ? "" : " open"}" data-collapse="${key}" title="Ein-/Ausklappen">▸</button><span class="ws-name">${esc(ws.name)}</span><button class="mini" data-newpage="${ws.id}" title="Neue Seite in ${esc(ws.name)}">+</button></div>`;
}

// PERF: identisches Markup nicht erneut parsen/layouten — Stringvergleich ist
// um Größenordnungen billiger als innerHTML.
// v14 (25. Juli): Bei Unterschieden wird der Baum jetzt per U.morph ANGEGLICHEN
// statt weggeworfen. Nur wirklich geänderte Knoten fassen wir an; alles andere
// (Fokus, Scroll, offene Menüs, laufende Umbenennungen, positionierte Popover)
// überlebt den Render von selbst. Die Zeilen tragen dafür data-key (s. rowHtml /
// renderTabs), damit Umsortieren/Einfügen keinen Neubau auslöst.
function setHtmlIfChanged(el, html, key = "_lastHtml") {
	if (el[key] === html) return false;
	U.morph(el, html);
	el[key] = html;
	return true;
}

const cssEsc = (s) => (typeof CSS !== "undefined" && typeof CSS.escape === "function" ? CSS.escape(s) : String(s).replace(/["\\]/g, "\\$&"));

// Was die Seitenleiste zeigt: Chatverlauf, Stapel, Zeitstrahlen (Lehrer-Datenbank) oder Seiten.
function sidebarModeOf() {
	if (S.sidebarMode === "chats") return "chats";
	if (S.view === "anki") return "anki";
	if (S.view === "zeitstrahl") return "zeitstrahl";
	return "files";
}

// Schnelle O(1)-Abstimmung für aktive Zeile im Seitenbaum/Chatverlauf — vermeidet
// Voll-Rebuild und DOM-Morphing über den gesamten Bestand beim reinen Tabwechsel.
function syncActiveSidebarRow(tree) {
	if (!tree || !tree.firstElementChild) return false;
	const currentMode = tree.dataset.sbmode || "";
	const targetMode = sidebarModeOf();
	if (currentMode !== targetMode) return false;

	if (targetMode === "chats") {
		const targetId = S.currentChatId;
		const curActive = tree.querySelector(".row.active");
		const targetRow = targetId ? tree.querySelector(`.row[data-chat="${cssEsc(targetId)}"]`) : null;
		if (curActive === targetRow) return true;
		if (targetId && !targetRow) return false; // Chat-Zeile in der Sidebar nicht gefunden -> Fallback auf Voll-Render
		if (curActive) curActive.classList.remove("active");
		if (targetRow) targetRow.classList.add("active");
		return true;
	}

	if (targetMode === "files") {
		const targetId = S.view === "page" ? S.currentPageId : null;
		// Vertikale Tab-Zeilen sind auch .row — sie haben ihre eigene Markierung (tabsKey).
		// Sonst griff querySelector die erste Tab-Zeile und nahm ihr die Markierung weg.
		const curActive = tree.querySelector(".row.active:not(.sidebar-tab-row)");
		const targetRow = targetId ? tree.querySelector(`.row[data-page="${cssEsc(targetId)}"]`) : null;
		if (curActive === targetRow) return true;
		if (targetId && !targetRow) return false; // Seite nicht in der Sidebar (neu/eingeklappt) -> Fallback auf Voll-Render
		if (curActive) curActive.classList.remove("active");
		if (targetRow) targetRow.classList.add("active");
		return true;
	}

	return false;
}

// EINE Regel für „dieser Tab ist markiert“ (Leiste oben UND vertikale Tabs):
// aktiver Tab UND die Ansicht passt zu seiner Art.
function isActiveTab(id) {
	if (!id || id !== S.activeTabId) return false;
	if (id.startsWith("chat:")) return S.view === "chat";
	if (id === "anki:main") return S.view === "anki";
	return S.view === "page";
}

// Schnelle O(1)-Abstimmung für aktiven Tab-Chip und Nav-Buttons.
function syncActiveTabChip(bar) {
	if (!bar || !bar.firstElementChild) return false;
	const chips = [...bar.querySelectorAll(".tabchip[data-tabopen]")];
	if (chips.length !== S.tabs.length) return false;
	for (let i = 0; i < chips.length; i++) {
		if (chips[i].dataset.tabopen !== S.tabs[i]) return false;
	}

	chips.forEach((chip) => chip.classList.toggle("active", isActiveTab(chip.dataset.tabopen)));

	const backBtn = $("btnNavBack"), pageBackBtn = $("btnPageNavBack");
	const canBack = canGoBack();
	if (backBtn) backBtn.disabled = !canBack;
	if (pageBackBtn) pageBackBtn.disabled = !canBack;

	const fwdBtn = $("btnNavForward"), pageFwdBtn = $("btnPageNavForward");
	const canFwd = canGoForward();
	if (fwdBtn) fwdBtn.disabled = !canFwd;
	if (pageFwdBtn) pageFwdBtn.disabled = !canFwd;
	return true;
}

function repositionSidebarPageMenu(tree) {
	if (!S.pageMenuOpenId) return;
	const anchor = tree.querySelector(`[data-pagemenu="${S.pageMenuOpenId}"]`);
	const menu = tree.querySelector(".page-menu");
	if (anchor && menu) POPOVERS.position(anchor, menu, { align: "end", gap: 2 });
}

// Vertikale Tabs: Alle offenen Tabs stehen oben als eigenes Feld; offene Seiten sind
// zusätzlich im Baum markiert (rowHtml).
const tabsInSidebar = () => document.body.classList.contains("tabs-in-sidebar");
function sidebarTabsHtml() {
	if (!tabsInSidebar()) return "";
	if (!Array.isArray(S.tabs) || !S.tabs.length) return "";

	const chatById = new Map();
	if (S.tabs.some((id) => id.startsWith("chat:"))) {
		try { CHATS.load().forEach((s) => chatById.set(s.id, s)); } catch { /* ignore */ }
	}

	let html = '<div class="sidebar-tabs-box"><div class="ws-head ws-tabs-head">' +
		'<span class="ws-name">Offene Tabs</span>' +
		`<button type="button" class="sidebar-tab-head-add" data-tabnew="1" title="Neuen Tab öffnen" aria-label="Neuen Tab öffnen">${icon("plus", "", 14)}</button>` +
		'</div><div class="sidebar-tabs">';

	html += S.tabs.map((id) => {
		const isChat = id.startsWith("chat:"), isAnki = id === "anki:main";
		let tabIcon = lead("file"), title = "Unbenannt";
		if (isChat) {
			tabIcon = "✦ ";
			title = chatById.get(id.slice(5))?.title || "Chat";
		} else if (isAnki) {
			tabIcon = lead("cards");
			title = "Karteikarten";
		} else {
			const pg = S.pages[id];
			if (!pg) return "";
			tabIcon = pageIconHtml(pg, "");
			title = pg.title || "Unbenannt";
		}
		const active = isActiveTab(id) ? " active" : "";

		return `<div class="row sidebar-tab-row${active}" data-tabopen="${id}" data-key="sbtab:${id}" title="${esc(title)}">` +
			'<span class="row-chevron spacer"></span>' +
			`<span class="row-title">${tabIcon}${esc(title)}</span>` +
			`<button type="button" class="row-add sidebar-tab-x" data-tabclose="${id}" title="Tab schließen">${icon("x", "", 12)}</button>` +
			`</div>`;
	}).join("");

	html += '</div></div>';
	return html;
}

// "files" = Workspaces mit Seitenbaum, "chats" = Chat-Verlauf
function renderSidebar() {
	renderTopbar();
	const tree = $("tree");
	if (!tree) return;
	// FIX: Hintergrund-Render darf laufendes Umbenennen (Fokus + Text) nicht zerstören;
	// Commit/Abbrechen leert die Flags VOR render() und läuft normal durch
	const ae = document.activeElement;
	const renameInp = tree.querySelector("[data-renamename], [data-deckrenamename]");
	if ((S.renamingPageId || S.renamingDeck) && (renameInp || (ae && ae.dataset && (ae.dataset.renamename || ae.dataset.deckrenamename)))) return;

	const selectionKey = S.chatSelection instanceof Set ? [...S.chatSelection].sort().join(",") : "";
	const tabsKey = tabsInSidebar() ? ("tabs:" + S.tabs.join(",") + ":" + S.activeTabId) : "";
	const sidebarDeckMenu = S.deckMenuLocation === "sidebar" ? (S.deckMenuOpenName || "") : "";
	const sidebarKey = [_sidebarRevision, S.pageMenuOpenId || "", sidebarDeckMenu,
		S.renamingPageId || "", S.renamingDeck || "", selectionKey, tabsKey].join("|");
	if (tree.dataset.renderKey === sidebarKey && syncActiveSidebarRow(tree)) {
		repositionSidebarPageMenu(tree);
		return;
	}

	const mode = sidebarModeOf();
	if (mode === "zeitstrahl") {
		setHtmlIfChanged(tree, ZS.treeHtml());
		tree.dataset.sbmode = mode;
		tree.dataset.renderKey = sidebarKey;
		return;
	}
	if (S.sidebarMode === "chats") {
		setHtmlIfChanged(tree, chatListHtml());
		tree.dataset.sbmode = mode;
		tree.dataset.renderKey = sidebarKey;
		return;
	}
	if (S.view === "anki") {
		setHtmlIfChanged(tree, deckTreeHtml());
		tree.dataset.sbmode = mode;
		tree.dataset.renderKey = sidebarKey;
		// Offenes ⋯-Menü nach Rebuild fixed neu positionieren, sonst clippt #tree
		if (S.deckMenuOpenName && S.deckMenuLocation === "sidebar") {
			const name = CSS.escape(S.deckMenuOpenName);
			const anchor = tree.querySelector(`[data-deckmenu="${name}"]`);
			const menu = tree.querySelector(`[data-deckmenu-panel="${name}"]`);
			if (anchor && menu) POPOVERS.position(anchor, menu, { align: "end", gap: 2 });
		}
		return;
	}
	// ★ Favoriten immer oben, dann Workspaces mit Seitenbaum
	const favs = STATE.favoritePages();
	let html = favs.length ? '<div class="ws-head"><span class="ws-name">★ Favoriten</span></div>' + favs.map((p) => rowHtml(p, 0, p.workspaceId)).join("") : "";
	for (const ws of Object.values(S.workspaces)) {
		html += wsHeadHtml(ws);
		if (!COLLAPSE.isCollapsed("ws:" + ws.id)) html += branchHtml(null, 0, ws.id) || '<div class="empty small">Keine Seiten</div>';
	}
	html = sidebarTabsHtml() + html;
	setHtmlIfChanged(tree, html);
	tree.dataset.sbmode = mode;
	tree.dataset.renderKey = sidebarKey;
	// dito: offenes Seiten-⋯-Menü nach JEDEM Rebuild neu positionieren
	repositionSidebarPageMenu(tree);
}

// Chat-Verlauf in der Sidebar (Volltextsuche läuft im Befehls-Menü, Strg+K).
// Mehrfachauswahl: das Kästchen je Zeile wählt aus, die Kopfzeile löscht alles Ausgewählte
// in EINEM Schritt. Die Auswahl liegt zur Laufzeit in S.chatSelection (chat-fullscreen.js).
function chatListHtml() {
	const list = CHATS.load();
	const sel = S.chatSelection instanceof Set ? S.chatSelection : (S.chatSelection = new Set());
	// Ausgewählte Chats, die es nicht mehr gibt (Sync, Löschen auf einem anderen Gerät),
	// dürfen nicht als Karteileiche in der Auswahl hängen bleiben.
	if (sel.size) {
		const alive = new Set(list.map((s) => s.id));
		for (const id of [...sel]) if (!alive.has(id)) sel.delete(id);
	}
	const head = sel.size
		? `<div class="row chat-selbar"><span class="row-title">${sel.size} ausgewählt</span>` +
			`<button class="row-add" data-chatselall="1" title="Alle Chats auswählen">Alle</button>` +
			`<button class="row-add" data-chatselnone="1" title="Auswahl aufheben">✕</button>` +
			`<button class="row-add danger" data-chatdelsel="1" title="Ausgewählte Chats löschen">${icon("trash")}</button></div>`
		: `<div class="row row-new" data-newchat="1">${icon("plus")}<span class="row-title">Neuer Chat</span></div>`;
	return head + list.map((s) => {
		const on = sel.has(s.id);
		return `<div class="row chat-row${s.id === S.currentChatId ? " active" : ""}${on ? " selected" : ""}" data-key="chat:${s.id}" data-chat="${s.id}">` +
			(sel.size ? `<button class="row-add chat-sel${on ? " on" : ""}" data-chatsel="${s.id}" aria-pressed="${on ? "true" : "false"}" title="${on ? "Abwählen" : "Auswählen"}">${icon(on ? "check-square" : "square")}</button>` : "") +
			`<span class="row-title">${esc(s.title || "Chat")}</span><span class="hint chat-date">${U.fmtDate(s.updated || s.created)}</span>` +
			`<div class="chat-row-actions">` +
			`<button class="row-add" data-chatrename="${s.id}" title="Chat umbenennen">${icon("pen")}</button>` +
			`<button class="row-add danger" data-chatdel="${s.id}" title="Chat löschen">${icon("trash")}</button>` +
			`</div></div>`;
	}).join("");
}

function branchHtml(parentId, depth, wsId) {
	return depth > 8 ? "" : STATE.childrenOf(parentId, wsId).map((pg) => rowHtml(pg, depth, wsId)).join("");
}

function rowHtml(pg, depth, wsId) {
	const active = pg.id === S.currentPageId && S.view === "page" ? " active" : "";
	const ws = wsId || pg.workspaceId;
	// Kinder EINMAL holen — vorher zweiter childrenOf()-Aufruf (Kopie) über branchHtml().
	const kids = STATE.childrenOf(pg.id, ws);
	const hasKids = kids.length > 0;
	const collapsed = COLLAPSE.isCollapsed(pg.id);
	const tabOpen = tabsInSidebar() && S.tabs.includes(pg.id);
	// Bug-Fix („kommt noch“, 22. Juli): kein draggable="true" mehr — HTML5-DnD wird in
	// iPad startet HTML5-DnD nur per Long-Press. Das Verschieben läuft deshalb über
	// Pointer-Events in app.js (ein Code-Pfad für Maus und Touch).
	// data-key = stabile Identität der Zeile für U.morph: dieselbe Seite behält beim
	// Neu-Rendern ihren DOM-Knoten, auch wenn sie im Baum die Position wechselt.
	return `<div class="row${active}${tabOpen ? " tab-open" : ""}" data-key="pg:${pg.id}" data-page="${pg.id}" style="--row-depth:${depth}">` +
		(hasKids ? `<button class="row-chevron${collapsed ? "" : " open"}" data-collapse="${pg.id}" title="Ein-/Ausklappen">▸</button>` : '<span class="row-chevron spacer"></span>') +
		(S.renamingPageId === pg.id
			? `<input class="row-rename-input" data-renamename="${esc(pg.id)}" value="${esc(pg.title)}" autocomplete="off">`
			: `<span class="row-title">${pageIconHtml(pg, "")}${esc(pg.title)}</span>`) +
		(tabOpen ? '<span class="row-tabdot" aria-hidden="true"></span>' : "") +
		`<button class="row-add" data-pagemenu="${pg.id}" title="Weitere Optionen">⋯</button>` +
		`<button class="row-add" data-addchild="${pg.id}" title="Unterseite anlegen">+</button>` +
		(tabOpen ? `<button class="row-add" data-tabclose="${pg.id}" title="Tab schließen">✕</button>` : "") +
		(S.pageMenuOpenId === pg.id ? pageMenuHtml(pg) : "") +
		"</div>" + (hasKids && !collapsed && depth < 8 ? kids.map((k) => rowHtml(k, depth + 1, ws)).join("") : "");
}

// Geteilte Menüpunkte für Seiten-⋯ (Sidebar) und Topbar-⋯ — Daten für UI.menu (ui.js).
// Gruppen: Öffnen/Bearbeiten · Umwandeln · Ordnen (Fach als Untermenü) · Archiv/Löschen.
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
// Untermenü „Fach“: Auswahl direkt im Menü statt eigenem Dialog (Handler: app-click-pages.js).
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

// ---------- Tab-Leiste (Zurück/Vor + offene Seiten UND Chats) ----------
// Heft-Ecken werden nur beim Aufbau des Hefts gezeichnet — bei jedem Tab-Render mitziehen.
function syncHeftNavButtons() {
	const back = !canGoBack(), fwd = !canGoForward();
	document.querySelectorAll("[data-henavback]").forEach((b) => { b.disabled = back; });
	document.querySelectorAll("[data-henavforward]").forEach((b) => { b.disabled = fwd; });
}

function renderTabs() {
	syncHeftNavButtons();
	const bar = $("tabbar");
	if (!bar) return;
	if (bar.dataset.renderRevision === String(_tabsRevision) && syncActiveTabChip(bar)) return;

	// Chat-Titel einmal laden (nicht pro Tab CHATS.load()) — PERF (Audit 21. Juli):
	// und NUR, wenn überhaupt Chat-Tabs offen sind. Sonst parste jeder einzelne Render
	// den kompletten Chat-Verlauf aus localStorage, obwohl kein Tab ihn braucht.
	const chatById = new Map();
	if (S.tabs.some((id) => id.startsWith("chat:"))) {
		try { CHATS.load().forEach((s) => chatById.set(s.id, s)); } catch { /* ignore */ }
	}
	const canBack = canGoBack();
	const canFwd = canGoForward();
	let html = `<button class="navbtn" id="btnSidebarToggle" title="Linke Spalte ein-/ausklappen">${icon("sidebar", "", 16)}</button>` +
		`<button class="navbtn" id="btnNavBack" ${canBack ? "" : "disabled"} title="Zurück">${icon("chevron-left", "", 16)}</button>` +
		`<button class="navbtn" id="btnNavForward" ${canFwd ? "" : "disabled"} title="Vor">${icon("chevron-right", "", 16)}</button>` +
		'<div class="tabstrip">';
	html += S.tabs.map((id) => {
		const isChat = id.startsWith("chat:"), isAnki = id === "anki:main";
		let title;
		if (isChat) title = "✦ " + esc(chatById.get(id.slice(5))?.title || "Chat"); // ✦ = KI-Markenzeichen wie Home/FAB
		else if (isAnki) title = lead("cards") + "Karteikarten"; // eigener Tab seit 23. Juli
		else {
			const pg = S.pages[id];
			if (!pg) return "";
			title = pageIconHtml(pg) + esc(pg.title);
		}
		const active = isActiveTab(id) ? " active" : "";
		return `<div class="tabchip${active}" data-key="tab:${id}" data-tabopen="${id}"><span class="tabchip-title">${title}</span><button class="tabchip-x" data-tabclose="${id}" title="Schließen">✕</button></div>`;
	}).join("");
	// „+“ öffnet einen neuen Tab (Navigation ersetzt sonst den aktuellen)
	html += '<button class="tabchip tabchip-new" id="btnTabNew" data-tabnew="1" title="Neuen Tab öffnen">+</button></div>';
	setHtmlIfChanged(bar, html);
	bar.dataset.renderRevision = String(_tabsRevision);
}

function renderMain() {
	const main = $("main");
	if (!main) return;
	const pg = S.currentPageId ? S.pages[S.currentPageId] : null;
	// PERF/iPad: Bühnen-Zustände explizit am Body spiegeln. Die bisherigen
	// body:has(...)-Selektoren mussten bei praktisch jeder DOM-Änderung den ganzen
	// App-Baum neu prüfen (besonders teuer in Safari beim Tippen und Chat-Streaming).
	// Klassen sind O(1), werden vor dem DOM-Abgleich gesetzt und verhindern außerdem
	// einen kurzen Zwischenzustand beim Wechsel in Heft- oder Lernansichten.
	document.body.classList.toggle("heft-open", S.view === "page" && pg?.kind === "heft");
	const isNotePage = S.view === "page" && pg?.kind !== "heft";
	document.body.classList.toggle("page-open", isNotePage);
	if (!isNotePage) { hideOutline(); hideSelBar(); }
	document.body.classList.toggle("anki-view-open", S.view === "anki");
	document.body.classList.toggle("anki-study-open", S.view === "anki" && S.ankiTab === "study");
	document.body.classList.toggle("zs-view-open", S.view === "zeitstrahl");
	// Die Lernzeiterfassung reagiert sofort auf Ansichtswechsel. So verschwindet
	// die Idle-Frage beim Verlassen eines Lernkontexts ohne den nächsten Tick abzuwarten.
	if (LERNZEIT.contextChanged) LERNZEIT.contextChanged();
	// Vollbild-Chats vor einem Ansichtswechsel aus dem Dokument nehmen statt sie
	// durch innerHTML zerstoeren zu lassen. So bleiben Log, Lesestelle und Entwurf.
	parkFullChat(main, S.view === "chat" ? String(S.currentChatId || "") : null);
	// Offenes Heft schließen, sobald die Ansicht es nicht mehr zeigt (speichert implizit)
	if (HEFT.activeId && (S.view !== "page" || S.currentPageId !== HEFT.activeId)) HEFT.unmount();
	if (S.view !== "zeitstrahl") { delete main.dataset.zsKey; delete main.dataset.zsNode; }
	const views = { library: (m) => LIBRARY.renderLibrary(m), anki: renderAnki, zeitstrahl: (m) => ZS.render(m), noten: (m) => SCHULNOTEN.render(m), trash: renderTrash, chat: renderFullChat };
	if (views[S.view]) {
		// Fremde Renderer verwalten #main selbst. Ihr DOM darf nie mit einem alten
		// Seitenshell-Cache verwechselt werden, wenn man später zur Seite zurückkehrt.
		main._lastPageShellHtml = null;
		return void views[S.view](main);
	}
	if (S.view === "home" || !pg) {
		main._lastPageShellHtml = null;
		return void renderHome(main);
	}

	// Heft = Fokusmodus: nur die globale Tab-Leiste über der Papierfläche.
	// FIX: dasselbe gemountete Heft NIE remounten — sonst verlieren Hintergrund-
	// Renders Scroll/Zoom/Undo und die Ansicht springt auf eine andere Seite
	if (pg.kind === "heft") {
		main._lastPageShellHtml = null;
		if (HEFT.activeId === pg.id && main.querySelector("#heftStage")) return;
		// data-owned: der Canvas gehört HEFT — U.morph fasst diesen Teilbaum nie an.
		// data-key: sonst gleicht der nächste Renderer (Karten, Bibliothek …) sein
		// schlüsselloses Wurzel-<div> per Position mit der Bühne ab und lässt sie stehen.
		main.innerHTML = (pg.archived ? `<div class="archived-banner heft-archived-banner"><span>${lead("archive")}Dieses Heft ist archiviert.</span><button class="primary btn-sm" data-pageunarchive="${pg.id}">${lead("undo")}Wiederherstellen</button></div>` : "") +
			`<div id="heftStage" class="heft-stage" data-key="heftstage" data-owned="1" aria-label="${esc(pg.title)}"></div>`;
		const stage = $("heftStage");
		if (stage) HEFT.mount(stage, pg.id);
		return;
	}

	// EINE durchgehend editierbare Ansicht (Block-Editor immer aktiv).
	// v14: angleichen statt neu bauen. Die frühere Scroll-Rettung über
	// main.dataset.scrollPageId entfällt — .page-scroll wird gar nicht mehr ersetzt und
	// behält seinen Scrollstand deshalb von selbst. data-key trennt die Ansichten sauber:
	// beim Wechsel Home ↔ Seite wird nicht versucht, fremde Container umzudeuten.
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
				`<button class="page-icon" data-iconpick="1" title="Icon ändern">${pageIcon(pg)}</button>` +
				(!pg.cover && !pg.coverImg ? `<button class="quiet btn-sm addcover-btn" data-coverpick="1">${lead("image")}Cover</button>` : "") +
			"</div>" +
			// Mehrzeilig wachsender Titel (ein <input> würde lange Namen abschneiden). data-pageid
			// bindet das Feld an seine Seite: Beim Seitenwechsel feuert „change“ erst durch das
			// blur(), wenn S.currentPageId schon auf die neue Seite zeigt.
			`<textarea id="pageTitle" data-pageid="${esc(pg.id)}" rows="1" autocomplete="off" aria-label="Seitentitel">${esc(pg.title)}</textarea>` +
			backlinksChipHtml(pg) +
		"</div>" +
		(pg.pdfId ? pdfEmbedBlockHtml(pg) : "") +
		(pg.db ? dbViewHtml(pg) : "") +
		// data-owned: der Block-Editor besitzt seinen DOM selbst (Cursor, Auswahl) —
		// U.morph lässt ihn unangetastet.
		'<div class="editor-wrap"><div id="blockEditor" class="block-editor" data-owned="1"></div></div>' +
		relatedSlotHtml(pg) + "</div>";
	// Hintergrund-Updates erzeugen für die offene Seite meist exakt dasselbe Markup.
	// Dann weder HTML erneut parsen noch den DOM-Baum durchlaufen; Editor, Fokus,
	// Scroll und eingebettete Medien bleiben komplett unberührt.
	setHtmlIfChanged(main, pageShellHtml, "_lastPageShellHtml");
	hydrateCovers(main);
	hydrateRelated(main);
	// Titelhöhe an den Inhalt koppeln. WICHTIG: Das <textarea> überlebt den Render jetzt —
	// der Listener darf deshalb nur EINMAL pro Element hängen, sonst sammeln sich mit
	// jedem Render weitere Kopien an.
	const titleInput = $("pageTitle");
	if (titleInput) {
		const fitTitle = () => {
			titleInput._fitValue = titleInput.value;
			titleInput.style.height = "auto";
			titleInput.style.height = Math.max(44, titleInput.scrollHeight) + "px";
		};
		if (!titleInput._fitWired) {
			titleInput._fitWired = true;
			titleInput.addEventListener("input", fitTitle);
			// Panel, Dichte, Split-View und Rotation ändern die verfügbare Breite. Ein
			// ResizeObserver passt dann gezielt an, statt bei jedem Render Layout zu messen.
			if (typeof ResizeObserver === "function") {
				titleInput._fitObserver = new ResizeObserver(() => requestAnimationFrame(fitTitle));
				titleInput._fitObserver.observe(titleInput);
			}
		}
		if (titleInput._fitValue !== titleInput.value) fitTitle();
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

function pdfEmbedBlockHtml(pg) {
	return '<div class="pdf-embed-wrap" data-key="pdfwrap">' +
		'<div id="pdfViewer" class="pdf-viewer embedded" data-key="pdfviewer" data-owned="1"></div>' +
	'</div>';
}

// Topbar rechts: Teilen, Favoriten-Stern, ⋯ (Stern/Menüpunkte via app.js, Auf/Zu via extras.js)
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

// Topbar-⋯: nur, was nicht schon als eigener Knopf daneben steht (Teilen, Stern).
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

// „↙ N Rückverweise“ unter dem Titel — Klick klappt die Liste auf
function backlinksChipHtml(pg) {
	const links = STATE.backlinksOf(pg.id);
	if (!links.length) return "";
	return `<div class="backlinks-row"><button class="quiet btn-sm" data-backlinks="1">${lead("backlink")}${links.length} Rückverweise</button>` +
		(S.backlinksOpen ? '<div class="backlinks">' + links.slice(0, 20).map((l) => `<span class="crumb" data-page="${l.id}">${pageIconHtml(l)}${esc(l.title)}</span>`).join("") + "</div>" : "") + "</div>";
}

function breadcrumbHtml(pg) {
	const ws = S.workspaces[pg.workspaceId] || { name: "Privat" };
	const anc = ancestorsOf(pg);
	let crumbs = [];
	if (anc.length > 2) {
		crumbs = [
			`<span class="crumb" data-page="${anc[0].id}">${esc(anc[0].title)}</span>`,
			`<span class="crumb-sep">/</span><span class="crumb-ellipsis" title="${anc.slice(1, -1).map((a) => esc(a.title)).join(' / ')}">…</span>`,
			`<span class="crumb-sep">/</span><span class="crumb" data-page="${anc[anc.length - 1].id}">${esc(anc[anc.length - 1].title)}</span>`
		];
	} else {
		crumbs = anc.map((a, i) => `${i > 0 ? '<span class="crumb-sep">/</span>' : ''}<span class="crumb" data-page="${a.id}">${esc(a.title)}</span>`);
	}
	return `<nav class="breadcrumb" aria-label="Breadcrumb"><span class="crumb" data-crumbws="1">${esc(ws.name)}</span>` +
		(crumbs.length ? '<span class="crumb-sep">/</span>' + crumbs.join("") : "") +
		`<span class="crumb-sep">/</span><span class="crumb current">${esc(pg.title || "Unbenannt")}</span></nav>`;
}

// Startseite: Aufbau in home-view.js; hier nur Daten sammeln. Aufklapp-Zustand
// der Lernanalyse (<details data-fold>) bleibt über HOME_FOLD_KEY erhalten.
const HOME_FOLD_KEY = "impala67HomeFolds";
const homeFolds = () => lsGet(HOME_FOLD_KEY, {}) || {};
const homeFoldOpen = (id, fb) => { const f = homeFolds(); return f[id] === undefined ? fb : !!f[id]; };
const homeFold = (id, summary, body, fbOpen) => `<details class="home-fold" data-fold="${id}"${homeFoldOpen(id, fbOpen) ? " open" : ""}><summary>${summary}</summary><div class="home-fold-body">${body}</div></details>`;
// <details>-Zustand persistieren — "toggle" blubbert nicht → Capture-Phase
document.addEventListener("toggle", (e) => {
	const el = e.target;
	if (!el || !el.matches || !el.matches("details[data-fold]")) return;
	lsSet(HOME_FOLD_KEY, { ...homeFolds(), [el.getAttribute("data-fold")]: el.open });
}, true);
if (typeof window !== "undefined") {
	window.addEventListener("lz:goal-changed", () => {
		if (S.view === "home") renderMain();
	});
	window.addEventListener("impala67:backup-status", () => {
		if (S.view === "home") renderMain();
	});
}
function renderHome(main) {
	// Scroll-Anker: jedes Re-Render (Fold, Pins, Sync…) hüpfte sonst nach oben.
	// Zentral in util.js (U.scrollAnchor) — bewusst als Funktion übergeben, weil
	// .home beim Rebuild ersetzt werden kann und dann neu gesucht werden muss.
	const restoreScroll = U.scrollAnchor(() => main.querySelector(".home") || main);
	const pages = STATE.activePages();
	const conflictCount = Math.max(loadPendingConflicts().length, pages.filter(isConflictPage).length);
	const recent = pages.filter((p) => !isConflictPage(p)).sort(U.byNewest).slice(0, 6);
	const homeStudy = STATE.studySnapshot(null).counts;
	const greeting = CORE.greeting(new Date().getHours());
	const dateLine = new Date().toLocaleDateString("de-DE", { weekday: "long", day: "numeric", month: "long" });
	const lzTotals = (LERNZEIT.totalsByDay && LERNZEIT.totalsByDay()) || null;
	const lz = (LERNZEIT.statsForHome && (lzTotals ? LERNZEIT.statsForHome(lzTotals) : LERNZEIT.statsForHome())) || { goalPct: 0 };
	const favPages = STATE.favoritePages().filter((p) => !isConflictPage(p));
	const homeName = ((S.settings || {}).homeUserName || "").trim();
	const homeAnalysisHtml = () => { const la = lernanalyseParts(lzTotals); return la ? '<section class="la">' + homeFold("insights", la.summary, la.body, false) + "</section>" : ""; };
	// Eine Startseite für alle Geräte (home-view.js) — schmale Bildschirme über die Container-Query in css/home.css
	const homeHtml = homeViewHtml({
		greeting, name: homeName, dateLine, conflictCount, backup: BACKUP.homeHint(), last: recent[0], favPages, study: homeStudy, cards: STATE.activeCards(),
		todaySeconds: lz.todaySeconds, week: LERNZEIT.weekData(0, lzTotals), goalMin: LERNZEIT.weekGoalMinutes(),
		streak: lz.streakDays || 0, analysisHtml: homeAnalysisHtml(), articleHtml: HOME_ARTICLE.homeHtml(),
	});
	HOME_ARTICLE.ensure(() => pages.filter((p) => !isConflictPage(p)));
	// PERF: nur neu aufbauen, wenn sich das Markup wirklich geändert hat.
	// v14: angleichen statt ersetzen — offene <details>, Scroll und Hover bleiben
	// dadurch von allein erhalten (der zentrale Scroll-Anker unten greift nur noch,
	// wenn der Bereich komplett neu entsteht).
	if (main._lastHomeHtml === homeHtml && main.querySelector(".home")) return;
	U.morph(main, homeHtml);
	main._lastHomeHtml = homeHtml;
	restoreScroll();
	hydrateHome(main);
}

// Papierkorb: Seiten, Stapel, Karten — Soft-Delete mit Wiederherstellen / Endgültig löschen
const trashRow = (kind, id, title, hint) =>
	`<div class="trash-row"><span class="trash-title">${title}</span><span class="hint">${hint}</span><span class="trash-actions">` +
	`<button class="btn-sm" data-${kind}restore="${id}">${lead("undo")}Wiederherstellen</button>` +
	`<button class="icon-btn danger" data-${kind}purge="${id}" title="Endgültig löschen" aria-label="Endgültig löschen">${icon("trash")}</button></span></div>`;
function renderTrash(main) {
	const filter = S.trashFilter || "all";
	const pages = STATE.trashedPages();
	const decks = (STATE.trashedDeckRoots && STATE.trashedDeckRoots()) || [];
	const cards = (STATE.orphanTrashedCards && STATE.orphanTrashedCards()) || [];
	const total = pages.length + decks.length + cards.length;
	let html = '<div class="library trash"><div class="trash-page"><header class="trash-head"><div><h1>' + lead("trash") + 'Papierkorb</h1><p class="hint">Seiten, Stapel und Karten — wiederherstellbar, bis du sie endgültig löschst.</p></div>' +
		(total ? '<button class="danger" data-trashclear="1">Papierkorb leeren</button>' : "") + "</header>";
	if (!total) {
		U.morph(main, html + '<p class="empty">Der Papierkorb ist leer.</p></div></div>');
		return;
	}
	const filterChips = '<div class="menu-chips trash-filter">' +
		`<button class="menu-chip${filter === "all" ? " active" : ""}" data-trashfilter="all">Alle (${total})</button>` +
		(pages.length ? `<button class="menu-chip${filter === "pages" ? " active" : ""}" data-trashfilter="pages">Seiten (${pages.length})</button>` : "") +
		(decks.length ? `<button class="menu-chip${filter === "decks" ? " active" : ""}" data-trashfilter="decks">Stapel (${decks.length})</button>` : "") +
		(cards.length ? `<button class="menu-chip${filter === "cards" ? " active" : ""}" data-trashfilter="cards">Karten (${cards.length})</button>` : "") +
		'</div>';
	html += filterChips;
	// Je Art ein Abschnitt mit Überschrift und einer Karte voller Zeilen
	const section = (label, rows) => `<section class="trash-sec"><h2>${label}</h2><div class="card trash-list">${rows}</div></section>`;
	if ((filter === "all" || filter === "pages") && pages.length) {
		html += section("Seiten", pages.map((pg) => trashRow("page", pg.id, pageIconHtml(pg) + esc(pg.title), "gelöscht " + U.fmtDate(pg.trashedAt || pg.updated))).join(""));
	}
	if ((filter === "all" || filter === "decks") && decks.length) {
		html += section("Stapel", decks.map((name) => {
			const n = Object.values(S.cards).filter((c) => c.trashed && STATE.deckInTree(c.deck || "Standard", name)).length;
			return trashRow("deck", esc(name), lead("cards") + esc(name) + (n ? ` · ${n} Karte(n)` : ""), "gelöscht " + U.fmtDate((S.decks[name] || {}).trashedAt || ""));
		}).join(""));
	}
	if ((filter === "all" || filter === "cards") && cards.length) {
		html += section("Karten", cards.map((c) => {
			const front = (c.front || "").replace(/\s+/g, " ").trim();
			return trashRow("card", c.id, lead("cards") + esc((front.length > 60 ? front.slice(0, 60) + "…" : front) || "(leere Vorderseite)"), esc(c.deck || "Standard") + " · gelöscht " + U.fmtDate(c.trashedAt || ""));
		}).join(""));
	}
	// U.morph statt innerHTML (Regel aus util.js): Scrollstand und Hover bleiben erhalten,
	// wenn eine Zeile wiederhergestellt oder endgültig gelöscht wird.
	U.morph(main, html + "</div></div>");
}

// Cover/Bilder nach dem Rendern nachladen (innerHTML kann kein async)
// Object-URLs kommen aus DB.blobUrl — ein Cache für die ganze App (siehe db.js).
function hydrateCovers(root) {
	(root || document).querySelectorAll("[data-coverimg]").forEach(async (el) => {
		if (el.dataset.coverHydrated) return;
		el.dataset.coverHydrated = "1";
		// data-owned: das Hintergrundbild steckt in einem style-Attribut, das im erzeugten
		// Markup nicht vorkommt — ohne diesen Schutz würde U.morph es beim nächsten Render
		// wieder entfernen und das Cover wäre weiß. Ein ANDERES Cover hat ein anderes
		// data-key und bekommt darum trotzdem ein frisches Element.
		el.dataset.owned = "1";
		const u = await DB.blobUrl(el.dataset.coverimg, "image/jpeg");
		if (u) el.style.backgroundImage = `url('${u}')`;
	});
}
function hydrateImages(root) {
	(root || document).querySelectorAll('img[src^="img:"]').forEach(async (img) => {
		const src = img.getAttribute("src");
		const u = await DB.blobUrl(src, "image/png");
		// Der Verweis bleibt in data-hydrated: U.morph setzt src sonst bei jedem Render auf
		// „img:…“ zurück, und das Bild lud jedes Mal neu (Flackern).
		if (u && img.getAttribute("src") === src) { img.dataset.hydrated = src; img.src = u; }
	});
}

// Lokaler Tages-Schlüssel "YYYY-MM-DD" (bewusst NICHT toISOString — Zeitzone!)
function localDayKey(x) {
	const d = new Date(x);
	return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0");
}

// Anlege-Dialog: Notion-Seite oder GoodNotes-Heft, Vorlagen darunter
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

// Verlauf: Versionsliste (Event-Log) links, Vorschau rechts; Wiederherstellen
// erzeugt ein NEUES Event — der Verlauf bleibt vollständig
function renderHistoryModal() {
	const vs = S.histVersions || [];
	const idx = Math.max(0, Math.min(S.histIndex, vs.length - 1));
	const v = vs[idx];
	const items = vs.map((x, i) => ({ x, i })).reverse().slice(0, 50).map(({ x, i }) =>
		`<button type="button" class="menu-item${i === idx ? " active" : ""}" data-histversion="${i}"><span class="menu-item-label">${new Date(x.t).toLocaleString("de-DE", DATETIME_OPTS)}</span>${i === vs.length - 1 ? '<span class="menu-hint">aktuell</span>' : ""}</button>`).join("");
	const o = openOverlay(UI.dialog({
		title: "Verlauf", icon: "history", size: "lg",
		body: '<div class="hist-split"><div class="hist-list">' + (items || '<p class="hint">Keine Versionen</p>') + "</div>" +
			`<div class="hist-preview"><b class="hist-title">${esc(v ? v.title : "")}</b><div class="md hist-md">${v ? U.md(v.content) : ""}</div></div></div>`,
		actions: [{ label: "Diese Version wiederherstellen", variant: "primary", icon: "undo", id: "btnHistRestore", disabled: !v || idx === vs.length - 1 }],
	}));
	const pv = o && o.querySelector(".hist-md");
	if (pv) { U.renderMath(pv); U.highlightCode(pv); hydrateImages(pv); }
}


// ---------- Dialoge ----------
function openIconPicker() {
	if (!S.currentPageId) return;
	const icons = ["📝", "📘", "📕", "📙", "📗", "🧪", "🧮", "⚡", "🧢", "📐", "🔬", "💡", "🎯", "📊", "🗂", "📎", "✅", "⭐", "🔥", "🎓", "🧠", "📚", "🛠", "🚀"];
	openOverlay(UI.dialog({
		title: "Icon wählen",
		body: '<div class="icon-grid">' + icons.map((i) => `<button type="button" class="icon-opt" data-iconset="${i}">${i}</button>`).join("") + "</div>",
		actions: [{ label: "Entfernen", variant: "quiet", attrs: { "data-iconset": "" } }, "spacer", { label: "Schließen", close: true }],
	}));
}

function openCoverPicker() {
	if (!S.currentPageId) return;
	openOverlay(UI.dialog({
		title: "Cover wählen",
		body: '<div class="cover-grid">' + [...LIBRARY.COVER_PRESETS, "aurora", "karo", "linien", "punkte"].map((c) => `<button type="button" class="cover-swatch cover-${c}" data-coverset="${c}" aria-label="Cover ${c}"></button>`).join("") + "</div>" +
			'<p class="hint">Oder ein eigenes Bild als Deckblatt (wird lokal gespeichert):</p>' +
			'<div><button type="button" class="btn-sm" id="btnCoverUpload">' + lead("image") + "Eigenes Bild wählen</button></div>",
		actions: [{ label: "Entfernen", variant: "quiet", attrs: { "data-coverset": "" } }, "spacer", { label: "Schließen", close: true }],
	}));
}

export const RENDER = {
	render, onStateChange,
	renderModelMenu, renderModelBar,
	renderSidebar, renderTabs, renderMain, renderHistoryModal,
	renderChat, renderMainChatLog, renderPendingChip, openChangePreview,
	openTemplatePicker, openIconPicker, openCoverPicker,
	localDayKey, ancestorsOf,
	loadPendingConflicts, openConflictResolver, resolveConflict,
	removeProviderFavorites, // Modell-Favoriten (Chat + Einstellungen → KI)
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
BUS.on("ui:hydrate-covers", (root) => hydrateCovers(root));


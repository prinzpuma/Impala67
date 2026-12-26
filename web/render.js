"use strict";
// render.js — UI-Aufbau im Notion-Stil: Seitenansicht, Startseite und Render-Takt.
// Modell-Menü: render-model-menu.js · Sidebar/Tabs: render-sidebar.js · Modals/Medien: render-modals.js.
// Grundregel: Es wird per U.morph ANGEGLICHEN statt per innerHTML neu gebaut. U.morph fasst
// fokussierte Eingabefelder und data-owned-Bereiche nicht an, deshalb darf jederzeit
// gerendert werden — auch mitten im Tippen (Sync-Importe werden sofort sichtbar).
import { CORE } from "./rust-core.js";
import { EDITOR } from "./editor.js";
import { hideOutline } from "./editor-outline.js";
import { hideSelBar } from "./editor-selbar.js";
import { SPLIT } from "./split-view.js";
import { PDFS } from "./pdfs.js";
import { RENDER_ANKI } from "./render-anki.js";
import { S, STATE, ancestorsOf, removeProviderFavorites } from "./state.js";
import { BUS } from "./event-bus.js";
import "./tabs.js";
import { U } from "./util.js";
import { LIBRARY } from "./library.js";
import { HEFT } from "./heft.js";
import { LERNZEIT } from "./lernzeit.js";
import { SCHULNOTEN } from "./schulnoten.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { HOME_SHEETS, homeViewHtml, hydrateHome } from "./home-view.js";
import { HOME_ARTICLE } from "./home-article.js";
import { KNOWN_SUBJECTS } from "./fach.js";
import { canGoBack, canGoForward } from "./nav-history.js";
import { BACKUP } from "./backup-status.js";
import { isConflictPage, loadPendingConflicts, openConflictResolver, resolveConflict } from "./conflict-flow.js";
import { lernanalyseParts } from "./lernanalyse.js";
import { icon, lead, pageIcon, pageTitle } from "./icons.js";
import { UI } from "./ui.js";
import { renderChat, parkFullChat, renderFullChat, renderMainChatLog, openChangePreview, renderPendingChip } from "./render-chat.js";
import { renderStatusDot, renderModelBar, renderModelMenu } from "./render-model-menu.js";
import { invalidateNavigation, setHtmlIfChanged, renderSidebar, renderTabs, pageMenuGroups, subjectPanel } from "./render-sidebar.js";
import { renderTrash, hydrateCovers, hydrateImages, openTemplatePicker, renderHistoryModal, openIconPicker, openCoverPicker } from "./render-modals.js";
import { relatedSlotHtml, hydrateRelated } from "./related-pages.js";
import { dbViewHtml } from "./db-view.js";
import { ZS } from "./zeitstrahl.js";

const esc = (s) => U.esc(s);
const $ = (id) => U.el(id);
const pageIconHtml = (pg, fb = "note") => pageIcon(pg, fb, "i-lead");
const localDayKey = (x) => U.dayKey(x);

const MODEL_SETTING_KEYS = new Set(["aiModel", "aiProviderId", "thinkingLevel"]);
const PDF_EMBED_HTML = '<div class="pdf-embed-wrap" data-key="pdfwrap"><div id="pdfViewer" class="pdf-viewer embedded" data-key="pdfviewer" data-owned="1"></div></div>';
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

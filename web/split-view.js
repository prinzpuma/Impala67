"use strict";

// split-view.js — Geteilte Ansicht: zweite Seite, PDF oder Heft-Vorschau rechts neben
// dem Hauptbereich (Auslöser: ⋯-Menü „Geteilte Ansicht“, Alt+S oder Alt+Klick auf Seite/Tab).

import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { BUS } from "./event-bus.js";
import { TABS } from "./tabs.js";
import { PDFS } from "./pdfs.js";
import { HEFT } from "./heft.js";
import { icon, pageIcon } from "./icons.js";
import { hideOutline, refreshOutline } from "./editor-outline.js";

let splitPageId = null;
let pickerOpen = false;
let pickerQuery = "";
let wired = false;
let splitRatio = 0.5;
let lastRenderedKey = "";
let lastPageId = null;

const paneEl = () => U.el("splitPane");
const resizerEl = () => U.el("splitResizer");
const stageEl = () => U.el("mainStage");

function pickDefaultPage() {
	const cur = S.currentPageId;
	const otherTab = (S.tabs || []).find((id) => id && id !== cur && !String(id).includes(":") && S.pages[id] && !S.pages[id].trashed);
	if (otherTab) return otherTab;
	const recent = STATE.activePages().filter((p) => p.id !== cur).sort(U.byNewest);
	if (recent.length) return recent[0].id;
	return cur && S.pages[cur] ? cur : null;
}

function applyRatio() {
	const stage = stageEl();
	const pane = paneEl();
	if (!stage || !pane || pane.hidden) return;
	const pct = Math.round(splitRatio * 1000) / 10;
	pane.style.flexBasis = pct + "%";
}

function pickerListHtml() {
	const q = pickerQuery.trim().toLowerCase();
	const pages = STATE.activePages()
		.filter((p) => !q || String(p.title || "").toLowerCase().includes(q))
		.sort(U.byNewest)
		.slice(0, 24);
	return pages.map((p) =>
		`<button type="button" class="menu-item split-pick-item${p.id === splitPageId ? " active" : ""}" data-splitselect="${U.esc(p.id)}">` +
		`<span class="split-pick-ic">${pageIcon(p)}</span>` +
		`<span class="split-pick-t">${U.esc(p.title || "Ohne Titel")}</span></button>`
	).join("") || '<div class="split-pick-empty">Keine Seite gefunden</div>';
}

function renderPickerHtml() {
	if (!pickerOpen) return "";
	return '<div class="split-picker" id="splitPicker">' +
		`<input id="splitPickInput" class="search-field" placeholder="Seite wechseln…" value="${U.esc(pickerQuery)}" autocomplete="off">` +
		`<div class="split-pick-list">${pickerListHtml()}</div></div>`;
}

function headerHtml(pg) {
	return '<div class="split-chrome" id="splitChrome">' +
			'<div class="split-head-left">' +
				`<button type="button" class="quiet split-picker-btn" data-splitpick="1" title="Andere Seite in der rechten Spalte wählen">` +
					`<span class="split-head-ic">${pageIcon(pg)}</span>` +
					`<span class="split-head-title">${U.esc(pg.title || "Ohne Titel")}</span>` +
					icon("chevron-down", "", 13) +
				"</button>" +
				renderPickerHtml() +
			"</div>" +
			'<div class="split-head-actions">' +
				`<button type="button" class="icon-btn" data-splitswap="1" title="Links und rechts tauschen" aria-label="Links und rechts tauschen">${icon("arrows-h", "", 15)}</button>` +
				`<button type="button" class="icon-btn" data-splitpromote="1" title="Im Hauptbereich öffnen" aria-label="Im Hauptbereich öffnen">${icon("external", "", 15)}</button>` +
				`<button type="button" class="icon-btn" data-splitclose="1" title="Geteilte Ansicht schließen (Alt+S)" aria-label="Schließen">${icon("x", "", 15)}</button>` +
			"</div>" +
		"</div>";
}

// Seitenauswahl auf/zu: nur die Kopfzeile tauschen. Der Inhalt darunter (Lesestand, PDF) bleibt stehen.
function setPicker(openNow) {
	pickerOpen = openNow;
	pickerQuery = "";
	const chrome = U.el("splitChrome"), pg = S.pages[splitPageId];
	if (!chrome || !pg) return;
	const scrolled = chrome.classList.contains("is-scrolled");
	chrome.outerHTML = headerHtml(pg);
	U.el("splitChrome").classList.toggle("is-scrolled", scrolled);
	focusPicker();
}

function focusPicker() {
	const inp = pickerOpen && U.el("splitPickInput");
	if (!inp) return;
	inp.focus();
	try { inp.setSelectionRange(inp.value.length, inp.value.length); } catch { /* ignore */ }
}

function renderPane(force) {
	const pane = paneEl();
	const resizer = resizerEl();
	if (!pane || !resizer) return;
	if (!splitPageId || !S.pages[splitPageId] || S.pages[splitPageId].trashed) {
		if (splitPageId) close();
		return;
	}
	const pg = S.pages[splitPageId];
	const key = [pg.id, pg.updated, pg.title, pg.icon || "", pg.pdfId || "", pg.kind || ""].join("|");
	if (!force && key === lastRenderedKey && !pane.hidden) return;
	lastRenderedKey = key;

	let bodyHtml = "";
	if (pg.kind === "heft") {
		bodyHtml =
			`<div class="split-heft">` +
				`<div class="split-heft-preview"><img id="splitHeftImg" alt="${U.esc(pg.title || "Heft")}"></div>` +
				`<button type="button" class="tonal btn-sm" data-splitpromote="1">Heft im Hauptbereich bearbeiten</button>` +
			"</div>";
	} else {
		const pdfHtml = pg.pdfId
			? '<div class="split-pdf-wrap"><div id="splitPdfViewer" class="pdf-viewer embedded"></div></div>'
			: "";
		const md = (pg.content || "").trim();
		const contentHtml = md
			? `<div class="split-body md">${U.md(md)}</div>`
			: (!pg.pdfId ? '<p class="split-empty">Diese Seite hat noch keinen Inhalt.</p>' : "");
		bodyHtml = `<h1 class="split-title">${U.esc(pg.title || "Ohne Titel")}</h1>${pdfHtml}${contentHtml}`;
	}

	// Dieselbe Seite mit neuem Stand (z. B. Sync): Leseposition behalten.
	const keepScroll = lastPageId === pg.id ? U.el("splitScroll")?.scrollTop || 0 : 0;
	lastPageId = pg.id;
	pane.innerHTML = `${headerHtml(pg)}<div class="split-scroll" id="splitScroll"><div class="split-doc">${bodyHtml}</div></div>`;

	const sc = U.el("splitScroll");
	if (sc) {
		sc.addEventListener("scroll", () => {
			const scrolled = sc.scrollTop > 6;
			sc.classList.toggle("is-scrolled", scrolled);
			const ch = U.el("splitChrome");
			if (ch) ch.classList.toggle("is-scrolled", scrolled);
		}, { passive: true });
	}
	const bodyEl = pane.querySelector(".split-body");
	if (bodyEl) { U.renderMath(bodyEl); U.highlightCode(bodyEl); BUS.emit("ui:hydrate-images", bodyEl); }
	if (pg.pdfId) {
		const viewer = U.el("splitPdfViewer");
		if (viewer) PDFS.mountViewer(viewer, pg.pdfId, { title: pg.title });
	}
	if (pg.kind === "heft") {
		const img = U.el("splitHeftImg");
		if (img) {
			HEFT.thumbnail(pg.id, HEFT.lastPage(pg.id), 900)
				.then((url) => url || HEFT.thumbnail(pg.id, 0, 900))
				.then((url) => { if (url && img.isConnected) img.src = url; })
				.catch(() => {});
		}
	}
	if (sc && keepScroll) sc.scrollTop = keepScroll;
	focusPicker();
}

function wireSplit() {
	if (wired || typeof document === "undefined") return;
	wired = true;

	document.addEventListener("click", (e) => {
		const pane = paneEl();
		if (!pane || pane.hidden) return;
		if (pickerOpen && !e.target.closest("#splitPicker") && !e.target.closest("[data-splitpick]")) {
			setPicker(false);
			return;
		}
		if (!pane.contains(e.target)) return;

		if (e.target.closest("[data-splitclose]")) { close(); return; }
		if (e.target.closest("[data-splitpick]")) {
			setPicker(!pickerOpen);
			return;
		}
		const pickBtn = e.target.closest("[data-splitselect]");
		if (pickBtn) {
			pickerOpen = false;
			pickerQuery = "";
			open(pickBtn.dataset.splitselect);
			return;
		}
		if (e.target.closest("[data-splitswap]")) {
			const leftId = S.currentPageId;
			const rightId = splitPageId;
			if (rightId && S.pages[rightId]) {
				splitPageId = leftId && S.pages[leftId] ? leftId : rightId;
				lastRenderedKey = "";
				TABS.openPage(rightId);
				renderPane(true);
			}
			return;
		}
		if (e.target.closest("[data-splitpromote]")) {
			const targetId = splitPageId;
			close();
			if (targetId && S.pages[targetId]) TABS.openPage(targetId);
			return;
		}
		const link = e.target.closest(".split-body a[href]");
		if (link) {
			const href = link.getAttribute("href") || "";
			if (href.startsWith("#") && S.pages[href.slice(1)]) {
				e.preventDefault();
				open(href.slice(1));
			}
		}
	});

	document.addEventListener("input", (e) => {
		if (e.target && e.target.id === "splitPickInput") {
			pickerQuery = e.target.value;
			const list = document.querySelector("#splitPicker .split-pick-list");
			if (list) list.innerHTML = pickerListHtml();
		}
	});

	// Teilungs-Griff ziehen (Doppelklick = 50/50)
	let drag = null;
	document.addEventListener("pointerdown", (e) => {
		if (e.button !== undefined && e.button !== 0) return;
		if (!e.target.closest("#splitResizer")) return;
		const stage = stageEl();
		if (!stage) return;
		e.preventDefault();
		drag = { pointerId: e.pointerId, rect: stage.getBoundingClientRect() };
		document.body.classList.add("split-resizing");
	});
	document.addEventListener("pointermove", (e) => {
		if (!drag || e.pointerId !== drag.pointerId) return;
		e.preventDefault();
		const rightW = drag.rect.right - e.clientX;
		splitRatio = Math.max(0.28, Math.min(0.72, rightW / Math.max(320, drag.rect.width)));
		applyRatio();
	}, { passive: false });
	const stopDrag = (e) => {
		if (!drag || (e && e.pointerId !== drag.pointerId)) return;
		drag = null;
		document.body.classList.remove("split-resizing");
	};
	document.addEventListener("pointerup", stopDrag);
	document.addEventListener("pointercancel", stopDrag);
	document.addEventListener("dblclick", (e) => {
		if (!e.target.closest("#splitResizer")) return;
		splitRatio = 0.5;
		applyRatio();
	});
}

export function open(pageId) {
	wireSplit();
	const id = (pageId && S.pages[pageId] && !S.pages[pageId].trashed) ? pageId : pickDefaultPage();
	if (!id) { U.toast("Keine zweite Seite zum Öffnen vorhanden."); return false; }
	splitPageId = id;
	pickerOpen = false;
	pickerQuery = "";
	lastRenderedKey = "";
	const pane = paneEl();
	const resizer = resizerEl();
	if (!pane || !resizer) return false;
	// Bei schmalerem Fenster das KI-Panel einklappen, damit beide Spalten Platz haben
	if (window.innerWidth < 1280) document.body.classList.add("panel-collapsed");
	pane.hidden = false;
	resizer.hidden = false;
	document.body.classList.add("split-open");
	hideOutline();
	applyRatio();
	renderPane(true);
	return true;
}

export function close() {
	splitPageId = null;
	pickerOpen = false;
	pickerQuery = "";
	lastRenderedKey = "";
	lastPageId = null;
	const pane = paneEl();
	const resizer = resizerEl();
	if (pane) { pane.hidden = true; pane.innerHTML = ""; pane.style.flexBasis = ""; }
	if (resizer) resizer.hidden = true;
	document.body.classList.remove("split-open");
	refreshOutline();
}

export function toggle(pageId) {
	if (splitPageId && (!pageId || pageId === splitPageId)) { close(); return false; }
	return open(pageId);
}

export function isOpen() {
	return !!splitPageId;
}

export function getPageId() {
	return splitPageId;
}

export function closePicker() {
	if (!pickerOpen) return false;
	setPicker(false);
	return true;
}

export function refresh() {
	if (!splitPageId) return;
	renderPane(false);
}

export const SPLIT = { open, close, toggle, isOpen, getPageId, closePicker, refresh };

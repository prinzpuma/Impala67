"use strict";

// editor-selbar.js — Schwebende Mini-Leiste bei markiertem Text im Block-Editor.
// Bietet schnelles Formatieren (Fett, Kursiv, Code, Formel, Markieren) plus zwei
// Impala67-Abkürzungen: markierten Text direkt als Karteikarte anlegen oder an die KI schicken.

import { U } from "./util.js";
import { icon } from "./icons.js";
import { PLATFORM } from "./platform.js";
import { RENDER_ANKI } from "./render-anki.js";
import { RENDER } from "./render.js";
import { syncComposer } from "./app-dialogs.js";
import { INLINE_FIELD_SEL } from "./editor-inline.js";

let barEl = null;
let wired = false;
let api = null;
let showTimer = 0;
let savedText = "";

function ensureBar() {
	if (barEl && barEl.isConnected) return barEl;
	barEl = document.getElementById("editorSelBar");
	if (!barEl) {
		barEl = document.createElement("div");
		barEl.id = "editorSelBar";
		barEl.className = "editor-selbar";
		barEl.setAttribute("role", "toolbar");
		barEl.setAttribute("aria-label", "Textformatierung");
		barEl.hidden = true;
		barEl.innerHTML =
			'<button type="button" class="editor-selbar-btn" data-selact="bold" title="Fett (Strg+B)"><strong>B</strong></button>' +
			'<button type="button" class="editor-selbar-btn" data-selact="italic" title="Kursiv (Strg+I)"><em>I</em></button>' +
			'<button type="button" class="editor-selbar-btn" data-selact="code" title="Code (Strg+E)"><code>&lt;/&gt;</code></button>' +
			'<button type="button" class="editor-selbar-btn" data-selact="math" title="Formel ($…$)"><span>∑</span></button>' +
			'<button type="button" class="editor-selbar-btn" data-selact="mark" title="Hervorheben">' + icon("marker", "", 14) + "</button>" +
			'<span class="editor-selbar-sep" aria-hidden="true"></span>' +
			'<button type="button" class="editor-selbar-btn" data-selact="card" title="Auswahl als Karteikarte anlegen">' + icon("cards", "", 14) + "<span>Karte</span></button>" +
			'<button type="button" class="editor-selbar-btn is-accent" data-selact="ai" title="KI zur Auswahl fragen">' + icon("sparkles", "", 14) + "<span>KI</span></button>";
		// mousedown abfangen, damit die Textauswahl beim Klick erhalten bleibt
		barEl.addEventListener("mousedown", (e) => {
			if (e.target.closest("button")) e.preventDefault();
		});
		barEl.addEventListener("click", onBarClick);
		document.body.appendChild(barEl);
	}
	return barEl;
}

function sendSelectionToAi(text) {
	const quote = text.replace(/\r?\n+/g, " ").trim();
	if (!quote) return;
	document.body.classList.remove("panel-collapsed");
	RENDER.renderTabs();
	const inp = U.el("chatInput");
	if (!inp) return;
	const prefix = `> „${quote}“\n\n`;
	const existing = inp.value.trim();
	inp.value = existing ? `${prefix}${existing}` : prefix;
	syncComposer(inp);
	inp.focus();
	try { inp.setSelectionRange(inp.value.length, inp.value.length); } catch { /* ignore */ }
}

function onBarClick(e) {
	const btn = e.target.closest("[data-selact]");
	if (!btn || !api) return;
	const act = btn.dataset.selact;
	const text = savedText || String(window.getSelection() || "").trim();
	hideSelBar();
	if (act === "bold") api.wrapSelection("**", "**");
	else if (act === "italic") api.wrapSelection("*", "*");
	else if (act === "code") api.wrapSelection("\x60", "\x60");
	else if (act === "math") api.wrapSelection("$", "$");
	else if (act === "mark") api.wrapSelection("==", "==");
	else if (act === "card") {
		if (text) RENDER_ANKI.openCardEditor(null, { front: text });
	} else if (act === "ai") {
		if (text) sendSelectionToAi(text);
	}
}

export function hideSelBar() {
	if (showTimer) { clearTimeout(showTimer); showTimer = 0; }
	if (barEl) barEl.hidden = true;
}

function updateSelBar() {
	if (typeof window === "undefined" || PLATFORM.isTouch() || !api) { hideSelBar(); return; }
	if (api.hasOpenMenu && api.hasOpenMenu()) { hideSelBar(); return; }
	const host = document.getElementById("blockEditor");
	if (!host) { hideSelBar(); return; }
	const sel = window.getSelection();
	if (!sel || sel.isCollapsed || !sel.rangeCount) { hideSelBar(); return; }
	const range = sel.getRangeAt(0);
	if (!host.contains(range.startContainer) || !host.contains(range.endContainer)) { hideSelBar(); return; }
	const node = range.commonAncestorContainer.nodeType === 1
		? range.commonAncestorContainer
		: range.commonAncestorContainer.parentElement;
	const field = node && node.closest ? node.closest(INLINE_FIELD_SEL) : null;
	if (!field || (node && node.closest && node.closest("[data-bcode]"))) { hideSelBar(); return; }
	const text = String(sel).trim();
	if (!text) { hideSelBar(); return; }
	const rect = range.getBoundingClientRect();
	if (!rect || (!rect.width && !rect.height)) { hideSelBar(); return; }

	savedText = text;
	const bar = ensureBar();
	bar.hidden = false;
	const bw = bar.offsetWidth || 260;
	const bh = bar.offsetHeight || 36;
	const pad = 10;
	let left = rect.left + rect.width / 2 - bw / 2;
	left = Math.max(pad, Math.min(window.innerWidth - bw - pad, left));
	let top = rect.top - bh - 8;
	if (top < 52) top = rect.bottom + 8;
	bar.style.left = Math.round(left) + "px";
	bar.style.top = Math.round(top) + "px";
}

function scheduleUpdate() {
	if (showTimer) clearTimeout(showTimer);
	showTimer = setTimeout(() => {
		showTimer = 0;
		updateSelBar();
	}, 60);
}

export function wireSelBar(editorApi) {
	api = editorApi;
	if (wired || typeof document === "undefined") return;
	wired = true;
	document.addEventListener("selectionchange", scheduleUpdate);
	document.addEventListener("scroll", hideSelBar, true);
	document.addEventListener("keydown", (e) => {
		if (e.key === "Escape") hideSelBar();
	});
}

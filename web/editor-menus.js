"use strict";

import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { icon, pageIcon } from "./icons.js";
import { PLATFORM } from "./platform.js";
import { slashCommands, turnTargets, TEXTY } from "./editor-markdown.js";
import { inlineMathParts, INLINE_FIELD_SEL } from "./editor-inline.js";

// ---------- Menü- und Popover-Zustand ----------
export let slash = null;      // { items, index, bid, query }
export let linkMenu = null;   // { items, index, query, bid }
export let blockMenuId = null;
export let mathEdit = null;   // { bid, spanEl, delimiters }

export const COLORS = ["gray", "red", "orange", "yellow", "green", "blue", "purple", "pink"];

const esc = (t) => U.esc(String(t ?? ""));

// Schnittstelle zum Editor-Zustand (Host, Selektion, Mutationen, Blöcke)
let env = {
	getHost: () => null,
	getPageId: () => null,
	fieldOf: () => null,
	findBlock: () => null,
	findContext: () => null,
	mutate: (fn) => fn(),
	command: () => false,
	pickFile: () => {},
	syncFieldToModel: () => {},
};

export function initEditorMenus(context) {
	if (context) env = { ...env, ...context };
}

// ---------- Popover-Gerüst (Slash, Links, Blockmenü, Farben, Gleichung) ----------
export function closeMenus() {
	if (typeof document !== "undefined") {
		document.querySelectorAll(".blk-menu, .blk-mathpop").forEach((el) => el.remove());
	}
	slash = null;
	linkMenu = null;
	blockMenuId = null;
	mathEdit = null;
}

export function positionMenu(menu, anchorEl) {
	let r = anchorEl.getBoundingClientRect();
	const selection = typeof window !== "undefined" ? window.getSelection() : null;
	if (selection?.rangeCount && selection.anchorNode && anchorEl.contains(selection.anchorNode)) {
		const caretRange = selection.getRangeAt(0).cloneRange();
		caretRange.collapse(true);
		const caretRect = caretRange.getBoundingClientRect();
		if (caretRect && (caretRect.width || caretRect.height)) r = caretRect;
	}
	const mw = menu.offsetWidth || 280, mh = menu.offsetHeight || 200;
	// iPadOS verkleinert innerHeight nicht, wenn die Bildschirmtastatur offen ist — das
	// Menü landete darunter. visualViewport beschreibt den wirklich sichtbaren Ausschnitt.
	const vv = typeof window !== "undefined" ? window.visualViewport : null;
	const viewTop = vv ? vv.offsetTop : 0;
	const winH = vv ? vv.offsetTop + vv.height : typeof window !== "undefined" ? window.innerHeight : 800;
	const winW = typeof window !== "undefined" ? window.innerWidth : 1200;
	let x = r.left;
	let side = menu.dataset.side;
	if (!side) side = r.bottom + 4 + mh <= winH - 8 ? "below" : "above";
	let y = side === "below" ? r.bottom + 4 : Math.max(viewTop + 8, r.top - mh - 4);
	if (side === "below" && y + mh > winH - 8 && r.top - mh - 4 >= viewTop + 8) {
		side = "above";
		y = r.top - mh - 4;
	}
	if (x + mw > winW - 8) x = Math.max(8, winW - mw - 8);
	menu.dataset.side = side;
	menu.style.left = Math.max(8, x) + "px";
	menu.style.top = y + "px";
}

export function openMenu(anchorEl, html, cls) {
	closeMenus();
	const menu = document.createElement("div");
	menu.className = "blk-menu " + (cls || "");
	menu.innerHTML = html;
	document.body.appendChild(menu);
	positionMenu(menu, anchorEl);
	return menu;
}

// ---------- Slash-Menü ----------
// Katalog und Suche kommen aus dem Kern (impala_markdown::slash_commands), gleich für alle Versionen.

// end = Markdown-Position direkt hinter "/befehl" (Caret beim Tippen).
export function openSlash(bid, query, end) {
	const q = (query || "").toLowerCase();
	const items = slashCommands(q);
	if (!items.length) { closeMenus(); return; }
	const field = env.fieldOf(bid, "text");
	if (!field) return;
	const keepIndex = slash && slash.bid === bid ? Math.min(slash.index, items.length - 1) : 0;
	const html = items.map((s, k) =>
		'<div class="blk-mi' + (k === keepIndex ? " active" : "") + '" data-slashpick="' + s.key + '">' +
		'<span class="blk-mi-ic">' + (s.icon ? icon(s.icon) : esc(s.glyph)) + '</span><span>' + esc(s.label) +
		'<small>' + esc(s.hint) + "</small></span></div>").join("");
	const existing = slash?.bid === bid ? document.querySelector(".blk-slashmenu") : null;
	if (existing) {
		existing.innerHTML = html;
		positionMenu(existing, field);
	} else {
		openMenu(field, html, "blk-slashmenu");
	}
	slash = { items, index: keepIndex, bid, query: q, end, len: 1 + String(query || "").length };
}

// Führt eine Slash-Auswahl aus. Was mit dem Text passiert, regelt der Kern (Befehl `slash`); hier folgt nur,
// was die Oberfläche braucht: Link-Menü, Dateiauswahl, neues Heft.
export async function applySlash(kind) {
	if (!slash) return;
	const { bid, end, len } = slash;
	closeMenus();
	const media = kind === "image" || kind === "file" || kind === "pdf";
	if (!env.command({ op: "slash", id: bid, key: kind, end, query: len - 1 }, !media)) return;
	if (kind === "link") openLinkMenu(bid, "", end - len + 2);
	else if (media) env.pickFile(bid, kind === "image" ? "image/*" : (kind === "pdf" ? "application/pdf,.pdf" : ""));
	else if (kind === "heft") {
		const heftPageId = U.uid();
		const pageId = env.getPageId();
		// Erst die Zielseite dauerhaft anlegen. So kann weder die Vorschau vor der
		// Seite hydriert werden noch bei einem fehlgeschlagenen Dispatch ein verwaister
		// :::heft-Verweis im Dokument landen.
		await STATE.dispatch("pageCreate", {
			id: heftPageId, title: "Heft", parentId: pageId,
			workspaceId: S.pages[pageId] && S.pages[pageId].workspaceId, kind: "heft",
		});
		env.command({ op: "insert", id: bid, block: { id: U.uid(), type: "heft", heftId: heftPageId } }, false);
	}
}

// ---------- [[ Seiten-Link-Menü ----------
// end = Markdown-Position direkt hinter "[[suche" (Caret beim Tippen).
export function openLinkMenu(bid, query, end) {
	const q = (query || "").toLowerCase();
	const pageId = env.getPageId();
	const items = STATE.activePages()
		.filter((p) => p.id !== pageId && (!q || String(p.title || "").toLowerCase().includes(q)))
		.slice(0, 8);
	const field = env.fieldOf(bid, "text");
	if (!field) return;
	const keepIndex = linkMenu && linkMenu.bid === bid ? Math.min(linkMenu.index, Math.max(0, items.length - 1)) : 0;
	const html = items.length
		? items.map((p, k) =>
			'<div class="blk-mi' + (k === keepIndex ? " active" : "") + '" data-linkpick="' + p.id + '">' +
			'<span class="blk-mi-ic">' + pageIcon(p, "file") + "</span><span>" + esc(p.title || "Ohne Titel") + "</span></div>").join("")
		: '<div class="blk-mi disabled">Keine Seite gefunden</div>';
	openMenu(field, html, "blk-linkmenu");
	linkMenu = { items, index: keepIndex, bid, query: q, end, start: end - String(query || "").length };
}

export function applyLink(pid) {
	if (!linkMenu) return;
	const { bid, end } = linkMenu;
	closeMenus();
	const page = S.pages[pid];
	if (page) env.command({ op: "link", id: bid, end, page: pid, title: page.title || "" });
}

// ---------- ⋮⋮-Blockmenü (Umwandeln, Farbe, Duplizieren, Löschen …) ----------
export function openBlockMenu(bid, anchorEl) {
	const b = env.findBlock(bid);
	if (!b) return;
	const turn = TEXTY[b.type] || b.type === "toggle" || b.type === "callout" || b.type === "code"
		? '<div class="blk-msec">Umwandeln in</div>' + turnTargets().map(({ key: k, label }) =>
			'<div class="blk-mi' + (b.type === k ? " active" : "") + '" data-turninto="' + bid + ":" + k + '">' + esc(label) + "</div>").join("")
		: "";
	const colorsHtml = TEXTY[b.type] || b.type === "callout"
		? '<div class="blk-msec">Farbe</div><div class="blk-colorrow">' +
			COLORS.map((cname) => '<button class="blk-cdot c-' + cname + '" data-bcolor="' + bid + ":c:" + cname + '" title="' + cname + '"></button>').join("") +
			'</div><div class="blk-colorrow">' +
			COLORS.map((cname) => '<button class="blk-cdot hl-' + cname + '" data-bcolor="' + bid + ":bg:" + cname + '" title="' + cname + ' Hintergrund"></button>').join("") +
			'<button class="blk-cdot" data-bcolor="' + bid + ':none:" title="Farbe entfernen">✕</button></div>'
		: "";
	const html = turn + colorsHtml +
		'<div class="blk-msec"></div>' +
		'<div class="blk-mi" data-bdup="' + bid + '">Duplizieren <small>Strg+D</small></div>' +
		'<div class="blk-mi" data-bcopy="' + bid + '">Als Markdown kopieren</div>' +
		(TEXTY[b.type] ? '<div class="blk-mi" data-bflash="' + bid + '">Lernkarte erstellen</div>' : "") +
		'<div class="blk-mi danger" data-bdel="' + bid + '">Löschen <small>Entf</small></div>';
	openMenu(anchorEl, html, "blk-blockmenu");
	blockMenuId = bid;
}

// ---------- Gleichungs-Popover (Block- und Inline-Formeln, wie Notion) ----------
export function openMathPop(bid, spanEl) {
	closeMenus();
	const host = env.getHost();
	const anchor = spanEl || (host && host.querySelector('[data-bmath="' + bid + '"]'));
	if (!anchor) return;
	const inline = spanEl ? inlineMathParts(spanEl.dataset.md) : null;
	const src = inline ? inline.formula : String((env.findBlock(bid) || {}).text || "");
	const pop = document.createElement("div");
	pop.className = "blk-mathpop";
	pop.innerHTML = '<textarea class="blk-mathinput" rows="2" placeholder="E = mc^2">' + esc(src) + "</textarea>" +
		'<div class="blk-mathfoot"><small>Esc = abbrechen</small><button class="blk-mathok primary">Fertig ↵</button></div>';
	document.body.appendChild(pop);
	const r = anchor.getBoundingClientRect();
	const winW = typeof window !== "undefined" ? window.innerWidth : 1200;
	pop.style.left = Math.max(8, Math.min(r.left, winW - pop.offsetWidth - 8)) + "px";
	pop.style.top = (r.bottom + 6) + "px";
	mathEdit = { bid, spanEl: spanEl || null, delimiters: inline ? [inline.open, inline.close] : null };
	const ta = pop.querySelector("textarea");
	ta.focus();
	if (!PLATFORM.isTouch()) {
		ta.select();
	} else {
		try {
			const len = ta.value.length;
			ta.setSelectionRange(len, len);
		} catch { /* ignore */ }
	}
}

export function commitMathPop() {
	const pop = typeof document !== "undefined" ? document.querySelector(".blk-mathpop") : null;
	if (!pop || !mathEdit) { closeMenus(); return; }
	const value = pop.querySelector("textarea").value.trim();
	const { bid, spanEl, delimiters } = mathEdit;
	closeMenus();
	if (spanEl) {
		// Inline-Formel: data-md des Chips im Modelltext ersetzen
		const field = spanEl.closest(INLINE_FIELD_SEL);
		if (!field) return;
		if (value) spanEl.dataset.md = (delimiters?.[0] || "$") + value + (delimiters?.[1] || "$");
		else spanEl.remove();
		env.syncFieldToModel(field);
		env.mutate(() => {}, { soft: true });
		return;
	}
	const c = env.findContext(bid);
	if (!c) return;
	env.mutate(() => {
		if (value) c.block.text = value;
		else c.list.splice(c.index, 1, { id: c.block.id, type: "p", text: "" });
	});
}

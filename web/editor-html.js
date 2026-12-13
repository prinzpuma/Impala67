"use strict";

// editor-html.js — Markup der Editor-Blöcke (reine Funktionen: Block → HTML-Text). Aus editor.js
// herausgelöst; den Zustand für einen Render-Durchlauf reicht der Editor als rc herein:
//   rc.listNums    Map Block-ID → Listennummer (vor jedem Render berechnet)
//   rc.boundary    { bid, before, after } — DOM-Marke für die exakte Caret-Position nach Merge
//   rc.diagramEdit Set der Diagramm-Blöcke mit offenem Code (nur Anzeige, nie gespeichert)

import { U } from "./util.js";
import { icon, lead } from "./icons.js";
import { diagramLang } from "./diagram.js";
import { inlineHtml } from "./editor-inline.js";

const esc = (t) => U.esc(String(t ?? ""));

function colorStyle(b) {
	let s = "";
	if (b.textColor) s += `color:var(--c-${b.textColor});`;
	if (b.bgColor) s += `background:var(--bg-${b.bgColor});`;
	return s ? ` style="${s}"` : "";
}

function editable(b, rc, opts) {
	const o = opts || {};
	const attr = o.attr || `data-btext="${b.id}"`;
	const cls = o.cls ? `blk-text ${o.cls}` : "blk-text";
	const raw = o.raw != null ? o.raw : (b.text || "");
	let html = o.plain ? esc(raw) : inlineHtml(raw);
	const boundary = rc.boundary;
	if (!o.plain && boundary && boundary.bid === b.id && o.attr == null) {
		html = `${inlineHtml(boundary.before)}<span data-caret-boundary="1"></span>${inlineHtml(boundary.after)}`;
	}
	return `<div class="${cls}" ${attr} contenteditable="true" spellcheck="false" data-placeholder="${esc(o.ph || "")}"${o.style || ""}>${html}</div>`;
}

// Code ist immer ein contenteditable-<pre>. Highlight nur bei render()/Fokusverlust, nie beim
// Tippen (sonst springt der Caret).
export function codeHtml(text, language) {
	const src = String(text || "");
	if (window.hljs && language) {
		try {
			if (hljs.getLanguage(language)) return hljs.highlight(src, { language }).value;
		} catch { /* fallback */ }
	}
	return esc(src);
}

function diagramBlockHtml(b, rc) {
	const src = String(b.text || "");
	const editing = rc.diagramEdit.has(b.id) || !src.trim();
	const lang = esc(b.language);
	const esrc = esc(src);
	const view = `<div class="blk-diagram" data-bdiagram="${b.id}" data-key="dg:${lang}:${esrc}" data-owned="1" data-dglang="${lang}" data-dgsrc="${esrc}" contenteditable="false"${editing ? "" : ' tabindex="0" role="button" aria-label="Diagramm bearbeiten"'}></div>`;
	if (!editing) return `<div class="blk-codewrap blk-dgwrap">${view}</div>`;
	return `<div class="blk-codewrap blk-dgwrap is-editing"><button class="blk-codelang" data-bcodelang="${b.id}">${lang}</button><pre class="blk-code"><code class="blk-text" data-bcode="${b.id}" contenteditable="true" spellcheck="false">${codeHtml(b.text, b.language === "svg" ? "xml" : "")}</code></pre>${view}</div>`;
}

export function blockHtml(b, nested, rc) {
	const ind = b.indent ? ` style="--indent:${b.indent}"` : "";
	const children = (list) => (list || []).map((ch) => blockHtml(ch, true, rc)).join("");
	let inner = "";

	switch (b.type) {
		case "h1":
		case "h2":
		case "h3":
			inner = editable(b, rc, { cls: `blk-${b.type}`, ph: `Überschrift ${b.type[1]}`, style: colorStyle(b) });
			break;
		case "bullet":
			inner = `<div class="blk-li"${ind}><span class="blk-marker">•</span>${editable(b, rc, { ph: "Liste", style: colorStyle(b) })}</div>`;
			break;
		case "number":
			inner = `<div class="blk-li"${ind}><span class="blk-marker blk-num">${rc.listNums.get(b.id) || 1}.</span>${editable(b, rc, { ph: "Liste", style: colorStyle(b) })}</div>`;
			break;
		case "todo":
			inner = `<div class="blk-li"${ind}><span class="blk-marker"><input type="checkbox" data-btodo="${b.id}"${b.checked ? " checked" : ""}></span>${editable(b, rc, { cls: b.checked ? "blk-done" : "", ph: "To-do", style: colorStyle(b) })}</div>`;
			break;
		case "quote":
			inner = `<blockquote class="blk-quote"${colorStyle(b)}>${editable(b, rc, { ph: "Zitat" })}</blockquote>`;
			break;
		case "divider":
			inner = '<hr class="blk-hr">';
			break;
		case "code":
			inner = diagramLang(b.language)
				? diagramBlockHtml(b, rc)
				: `<div class="blk-codewrap"><button class="blk-codelang" data-bcodelang="${b.id}">${esc(b.language || "text")}</button><pre class="blk-code"><code class="blk-text" data-bcode="${b.id}" contenteditable="true" spellcheck="false">${codeHtml(b.text, b.language)}</code></pre></div>`;
			break;
		case "math": {
			const esrc = esc(b.text);
			inner = `<div class="blk-math" data-bmath="${b.id}" tabindex="0">${
				String(b.text || "").trim()
					? `<span class="blk-mathview" data-key="mv:${esrc}" data-mathsrc="${esrc}">${esrc}</span>`
					: '<span class="blk-mathempty">Neue Gleichung — klicken zum Bearbeiten</span>'
			}</div>`;
			break;
		}
		case "image": {
			const esrc = esc(b.src || "");
			const ealt = esc(b.alt || "");
			inner = `<figure class="blk-img"><img data-key="img:${esrc}" data-imgsrc="${esrc}" alt="${ealt}" draggable="false">${b.alt ? `<figcaption>${ealt}</figcaption>` : ""}</figure>`;
			break;
		}
		case "file": {
			// contenteditable="false": Player-Bedienelemente müssen klickbar bleiben und gehören
			// nie zum Textfluss.
			const esrc = esc(b.src || "");
			inner = `<figure class="blk-file" data-key="file:${esrc}" data-filesrc="${esrc}" data-fileblk="${b.id}" contenteditable="false"><div class="blk-file-row"><span class="blk-file-ic">${icon("paperclip")}</span><span class="blk-file-name">${esc(b.name || "Datei")}</span></div></figure>`;
			break;
		}
		case "heft": {
			// data-owned: Den Inhalt füllt HEFT.hydrateEmbeds — U.morph fasst ihn nie an.
			const hid = esc(b.heftId || "");
			inner = `<button type="button" class="blk-heft" data-key="heft:${hid}" data-owned="1" data-heftembed="${hid}" data-page="${hid}" contenteditable="false" aria-label="Heft öffnen"></button>`;
			break;
		}
		case "table": {
			const rows = (b.rows || []).map((row, ri) => {
				const tag = ri === 0 ? "th" : "td";
				return `<tr>${row.map((cell, ci) => `<${tag}>${editable(b, rc, { attr: `data-bcell="${b.id}:${ri}:${ci}"`, raw: cell, cls: "blk-cell" })}</${tag}>`).join("")}</tr>`;
			}).join("");
			inner = `<div class="blk-tablewrap"><table class="blk-table">${rows}</table><button class="blk-tbtn blk-tbtn-col" data-btablecol="${b.id}" title="Spalte hinzufügen">+</button><button class="blk-tbtn blk-tbtn-row" data-btablerow="${b.id}" title="Zeile hinzufügen">+</button></div>`;
			break;
		}
		case "callout":
			inner = `<div class="blk-callout blk-callout-${b.color || "blue"}"${colorStyle(b)}><button class="blk-calloutdot" data-bcalloutcolor="${b.id}" title="Farbe"></button><div class="blk-children">${children(b.children)}</div></div>`;
			break;
		case "toggle":
			inner = `<div class="blk-toggle${b.open ? " open" : ""}"><div class="blk-togglehead"><button class="blk-togglearrow" data-btogglearrow="${b.id}">${b.open ? "▾" : "▸"}</button>${editable(b, rc, { attr: `data-bsummary="${b.id}"`, raw: b.summary || "", ph: "Toggle" })}</div>${
				b.open ? `<div class="blk-children blk-togglebody">${children(b.children)}</div>` : ""
			}</div>`;
			break;
		case "columns":
			inner = `<div class="blk-columns">${(b.columns || []).map((col, ci) => `<div class="blk-column" data-bcolumn="${b.id}:${ci}">${children(col)}</div>`).join("")}</div>`;
			break;
		default:
			inner = editable(b, rc, { ph: "Schreib etwas, oder drücke „/“ für Befehle …", style: colorStyle(b) });
	}

	return `<div class="blk" data-key="${b.id}" data-blk="${b.id}" data-btype="${b.type}">${
		nested ? "" : `<div class="blk-gutter" contenteditable="false"><button class="blk-plus" data-bplus="${b.id}" title="Block darunter einfügen">+</button><button class="blk-handle" data-bhandle="${b.id}" draggable="true" title="Ziehen oder klicken">⋮⋮</button></div>`
	}<div class="blk-body">${inner}</div></div>`;
}

// Spalten, deren Zellen (samt Kopf) alle höchstens SHORT_COL_CHARS sichtbare Zeichen haben,
// bekommen .blk-col-short: kein Umbruch, minimale Breite (editor.css). Sonst bricht z. B. ein
// Datum „02.11. – 09.11., 00:00“ um, weil die Textspalte daneben den Platz beansprucht.
// Läuft auf dem DOM (sichtbarer Text statt Markdown) nach jedem Render und beim Tippen in Zellen.
const SHORT_COL_CHARS = 26;
export function markShortColumns(table) {
	const rows = table ? [...table.rows] : [];
	const cols = rows[0]?.cells.length || 0;
	for (let ci = 0; ci < cols; ci++) {
		const short = rows.every((r) => (r.cells[ci]?.textContent || "").trim().length <= SHORT_COL_CHARS);
		for (const r of rows) r.cells[ci]?.classList.toggle("blk-col-short", short);
	}
}

export const fileErrorHtml =(msg) => `<div class="blk-file-row"><span class="blk-file-ic">${icon("alert")}</span><span class="blk-file-name">${msg}</span></div>`;

// Inhalt eines Dateiblocks, sobald Typ und URL bekannt sind (Video, Audio, Bild, PDF, Download).
export function fileViewHtml(url, mime, name, bid, src) {
	const cap = name ? `<figcaption>${esc(name)}</figcaption>` : "";
	if (mime.startsWith("video/")) return `<video class="blk-media" src="${esc(url)}" controls preload="metadata" playsinline></video>${cap}`;
	if (mime.startsWith("audio/")) return `<div class="blk-file-row"><span class="blk-file-ic">${icon("headphones")}</span><span class="blk-file-name">${esc(name || "Audio")}</span></div><audio class="blk-media" src="${esc(url)}" controls preload="metadata"></audio>`;
	if (mime.startsWith("image/")) return `<img class="blk-media" src="${esc(url)}" alt="${esc(name)}" draggable="false">${cap}`;
	if (mime === "application/pdf") return `<div class="pdf-viewer embedded" data-key="pdf:${esc(src || bid)}" data-owned="1"></div>`;
	return `<div class="blk-file-row"><span class="blk-file-ic">${icon("paperclip")}</span><span class="blk-file-name">${esc(name || "Datei")}</span><button type="button" class="blk-file-dl" data-fdl="${bid}">${lead("download")}Herunterladen</button></div>`;
}

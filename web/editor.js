"use strict";
import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { DB } from "./db.js";
import { RAG } from "./rag.js";
import { HEFT } from "./heft.js";
import { PDFS } from "./pdfs.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { icon, lead, pageIcon } from "./icons.js";
import {
	parse as parseMarkdown,
	serialize as serializeMarkdown,
	serializeBlock,
	FENCE,
	LISTY,
	mimeFromName,
	plainTextOf,
	shortcutType,
	convertBlock,
	listNumbers,
	wrapMarkers,
	editorTrigger,
} from "./editor-markdown.js";
import {
	initEditorMenus,
	closeMenus,
	openSlash,
	applySlash,
	openLinkMenu,
	applyLink,
	openBlockMenu,
	openMathPop,
	commitMathPop,
	TEXTY,
	slash,
	linkMenu,
	mathEdit,
} from "./editor-menus.js";
import { attachOutline, scheduleOutlineRefresh } from "./editor-outline.js";
import { wireSelBar, hideSelBar } from "./editor-selbar.js";
import {
	inlineHtml,
	prefetchInline,
	mdFromEditable,
	splitFieldAtCaret,
	hydrateKatex,
	hydrateInlineMath,
	visibleLength,
	isSafeHref,
	caretInfo,
	setCaret,
	caretAfterInline,
} from "./editor-inline.js";
import { createBlockKeys } from "./editor-keys.js";
import { diagramLang, renderDiagram } from "./diagram.js";

// Block-Editor (Notion-Stil). Wahrheit ist `blocks` (Blockobjekte); gespeichert wird Markdown
// über STATE.dispatch("pageUpdate", { viaEditor: true }). Jeder Block ist ein eigenes
// contenteditable. Undo/Redo ist app-eigen (Snapshots), NIE die Browser-History.
export const EDITOR = (() => {
	const FIELD_SEL = "[data-btext],[data-bcell],[data-bsummary],[data-bcode]";
	const HISTORY_LIMIT = 200;
	// Verlauf nur für die letzten HISTORY_PAGES Seiten — vorher wuchs der Speicher in langen
	// Sitzungen unbegrenzt (Schnappschüsse JEDER geöffneten Seite).
	const HISTORY_PAGES = 3;
	const CALLOUT_COLORS = ["blue", "green", "yellow", "red", "gray", "purple"];
	const BLOCK_TYPE_SHORTCUTS = { 0: "p", 1: "h1", 2: "h2", 3: "h3", 4: "todo", 5: "bullet", 6: "number", 7: "toggle", 8: "code" };
	const LEGACY_BLOB_RE = /^blob:([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$/i;
	const INLINE_TRIGGER_CHAR_RE = /[*\x60~=$)\/}>]/;
	const INLINE_TRIGGER_PATTERN_RE = /(\*\*[^*]+\*\*|(^|[^*])\*[^*\n]+\*|\x60[^\x60]+\x60|~~[^~]+~~|==[^=\n]+==|<u>[\s\S]*?<\/u>|\$[^$\n]+\$|\\\(.+?\\\)|\[[^\]]+\]\([^)\s]+\)|\{(bg-)?[a-z]+\}[\s\S]*?\{\/\})/;
	const PASTE_MD_RE = /\n\s*\n|^(#{1,3}\s|[-*+]\s|\d+[.)]\s|>|\||\$\$|\\\[)/m;
	const DIGIT_CODE_RE = /^(?:Digit|Numpad)([0-8])$/;
	const PDF_EXT_RE = /\.pdf$/i;
	const PDF_QUOTE_RE = /^📄\s*(\*\*.*?\*\*|[^\n]+?\.pdf)\s*·/i;
	const PDF_QUOTE_HINT_RE = /\.pdf\b|Seiten\b|\b(?:KB|MB)\b/i;

	let host = null;
	let pageId = null;
	let blocks = [];
	let linkMenuTimer = 0; // PERF: Debounce für openLinkMenu beim Tippen hinter "[["
	let previewTimer = 0;
	let dragBid = null;
	let dropMarkEl = null;
	let mouseSelFrom = -1;
	let crossSelJust = false; // Klick direkt nach Cross-Block-Drag darf die Auswahl nicht löschen
	let composing = false; // IME aktiv → keine Live-Transformationen
	let selRange = null; // Blockauswahl { from, to } (Indizes in blocks)
	let selAnchor = null;
	let ctrlAArmed = false; // zweistufiges Strg+A wie in Notion
	let lastColor = "bg:yellow"; // Strg+Shift+H = letzte Farbe erneut
	let saveTimer = 0;
	// Stand, den der Editor selbst zuletzt geschrieben hat: unterscheidet EXTERNE Änderungen (Sync)
	// von eigenen, ohne bei jedem Render die Seite zu serialisieren.
	let lastSaved = "";
	let histTimer = 0;
	let histPending = false;
	let histState = "";
	let histFocus = null;
	let renderBoundary = null; // einmalige DOM-Marke für die exakte Caret-Position nach Merge
	let listNums = new Map(); // Block-ID → Listennummer, vor jedem render() berechnet
	let globalWired = false;
	// PERF: Blockzugriff über Index statt Baumsuche — findContext lief bei JEDEM Tastendruck
	// mehrfach rekursiv durch den ganzen Baum (Haupt-Ruckeln auf langen Seiten). Tippen ändert
	// die Struktur nicht; mutate() verwirft den Index und sucht währenddessen direkt (ctxLive).
	let ctxIdx = null;
	let ctxLive = true;
	let morphTpl = null;
	let scratchDiv = null;

	const ownPending = new Map(); // pageId → Zahl eigener, noch nicht angewandter pageUpdate-Dispatches
	const undoStacks = {};
	const redoStacks = {};
	const histPages = [];
	// mount() läuft für denselben Host mehrfach. Doppelte Listener erzeugten doppelte Mutationen
	// und eine History, die scheinbar zufällig Schritte überspringt.
	const wiredHosts = new WeakSet();
	const diagramEdit = new Set(); // Diagramm-Blöcke mit offenem Code (nur Anzeige, nie gespeichert)

	const uid = () => U.uid();
	const esc = (t) => U.esc(String(t ?? ""));
	const bustCtxIdx = () => { ctxIdx = null; };
	const getMorphTpl = () => morphTpl || (morphTpl = document.createElement("template"));
	const getScratch = () => scratchDiv || (scratchDiv = document.createElement("div"));
	const focusKindOf = (type) => (type === "toggle" ? "summary" : type === "code" ? "code" : "text");
	const dropKeys = (obj, keys) => { for (const k of keys) delete obj[k]; };

	function touchHistoryPage(pid) {
		const k = histPages.indexOf(pid);
		if (k >= 0) histPages.splice(k, 1);
		histPages.unshift(pid);
		for (const alt of histPages.splice(HISTORY_PAGES)) {
			delete undoStacks[alt];
			delete redoStacks[alt];
		}
	}

	// Eine Blockauswahl erzeugt NUR Struktur, nie Platzhaltertext.
	function newBlock(kind) {
		const id = uid();
		switch (kind) {
			case "table": return { id, type: "table", rows: [["", ""], ["", ""]] };
			case "columns": return { id, type: "columns", columns: [[newBlock("p")], [newBlock("p")]] };
			case "code": return { id, type: "code", language: "javascript", text: "" };
			case "mermaid":
			case "svg": return { id, type: "code", language: kind, text: "" };
			case "math": return { id, type: "math", text: "" };
			case "divider": return { id, type: "divider" };
			case "callout": return { id, type: "callout", color: "blue", children: [newBlock("p")] };
			case "toggle": return { id, type: "toggle", summary: "", open: true, children: [newBlock("p")] };
			case "todo": return { id, type: "todo", checked: false, indent: 0, text: "" };
			case "bullet":
			case "number": return { id, type: kind, indent: 0, text: "" };
			case "h1":
			case "h2":
			case "h3":
			case "quote": return { id, type: kind, text: "" };
			default: return { id, type: "p", text: "" };
		}
	}

	function scanContext(id, list, parent) {
		for (let index = 0; index < list.length; index++) {
			const block = list[index];
			if (block.id === id) return { list, index, block, parent };
			if (block.children) {
				const nested = scanContext(id, block.children, block);
				if (nested) return nested;
			}
			if (block.columns) {
				for (const column of block.columns) {
					const found = scanContext(id, column, block);
					if (found) return found;
				}
			}
		}
		return null;
	}

	function buildCtxIdx(list, parent, map) {
		for (let index = 0; index < list.length; index++) {
			const block = list[index];
			if (!map.has(block.id)) map.set(block.id, { list, index, block, parent });
			if (block.children) buildCtxIdx(block.children, block, map);
			if (block.columns) for (const column of block.columns) buildCtxIdx(column, block, map);
		}
		return map;
	}

	function findContext(id) {
		if (!ctxLive) return scanContext(id, blocks, null);
		if (!ctxIdx) ctxIdx = buildCtxIdx(blocks, null, new Map());
		return ctxIdx.get(id) || null;
	}

	const findBlock = (id) => {
		const c = findContext(id);
		return c && c.block;
	};

	// Index im TOP-LEVEL-Array; für verschachtelte Blöcke den Elternpfad hochwandern
	// (sonst fand selectBlocks z. B. ein Bild in einem Callout nie).
	function topIndexOf(b) {
		if (!b) return -1;
		let c = findContext(b.id || b);
		while (c && c.parent) c = findContext(c.parent.id);
		return c ? c.index : -1;
	}

	function directTopIndex(id) {
		const c = findContext(id);
		return c && !c.parent ? c.index : -1;
	}

	function selectTopOf(b) {
		const i = topIndexOf(b);
		if (i < 0) return false;
		selAnchor = i;
		selectBlocks(i, i);
		return true;
	}

	// Tiefe Kopie mit NEUEN IDs (Duplizieren) — sonst kollidieren DOM-Anker.
	function reassignIds(b) {
		b.id = uid();
		if (b.children) b.children.forEach(reassignIds);
		if (b.columns) b.columns.forEach((col) => col.forEach(reassignIds));
		return b;
	}
	const cloneBlock = (b) => reassignIds(JSON.parse(JSON.stringify(b)));

	const parse = (md, customUid) => PERF_PROFILER.measure(
		"editor.parse",
		() => parseMarkdown(md, customUid || uid),
		{ length: (md || "").length },
		15,
	);
	const serializeList = (list) => serializeMarkdown(list);
	const serialize = (customBlocks) => PERF_PROFILER.measure(
		"editor.serialize",
		() => serializeMarkdown(customBlocks !== undefined ? customBlocks : blocks),
		{ blocks: (customBlocks || blocks)?.length },
		15,
	);

	// Genau EIN Seitenscroller (.page-scroll); niemals #blockEditor oder einen Vorfahr bewegen.
	const scrollRoot = () => host && (host.closest(".page-scroll") || host);

	function scrollRectIntoView(rect, pad) {
		const root = scrollRoot();
		if (!root || !rect) return;
		const rr = root.getBoundingClientRect();
		if (rect.top < rr.top + pad) root.scrollTop -= rr.top + pad - rect.top;
		else if (rect.bottom > rr.bottom - pad) root.scrollTop += rect.bottom - (rr.bottom - pad);
	}

	function keepCaretVisible() {
		const sel = window.getSelection();
		if (!scrollRoot() || !sel || !sel.rangeCount) return;
		let cr = sel.getRangeAt(0).getBoundingClientRect();
		if (!cr || (!cr.width && !cr.height)) {
			const an = sel.anchorNode;
			const el = an && (an.nodeType === 1 ? an : an.parentElement);
			cr = el?.getBoundingClientRect ? el.getBoundingClientRect() : null;
		}
		scrollRectIntoView(cr, 18);
	}

	function focusBoundary(marker) {
		if (!marker) return false;
		const field = marker.closest("[data-btext]");
		if (!field) return false;
		field.focus({ preventScroll: true });
		const sel = window.getSelection();
		const range = document.createRange();
		range.setStartBefore(marker);
		range.collapse(true);
		sel.removeAllRanges();
		sel.addRange(range);
		// Die Marke darf beim nächsten Backspace nicht als „leeres Zeichen“ im Weg stehen.
		marker.remove();
		keepCaretVisible();
		return true;
	}

	function fieldOf(bid, kind, cell) {
		if (!host) return null;
		if (kind === "cell" && cell) return host.querySelector(`[data-bcell="${cell}"]`);
		const attr = kind === "summary" ? "data-bsummary" : kind === "code" ? "data-bcode" : "data-btext";
		return host.querySelector(`[${attr}="${bid}"]`);
	}

	function focusBlock(bid, offset, kind, cell) {
		const field = fieldOf(bid, kind || "text", cell);
		if (field) {
			if (selRange) clearSelection();
			setCaret(field, offset);
			return;
		}
		// Nicht-Text-Block (Bild, Trennlinie …) → äußersten Top-Level-Block auswählen.
		const c = findContext(bid);
		if (c) selectTopOf(c.block);
	}

	// U.morph/patchBlocks bewahren das fokussierte Feld absichtlich, damit Tippen nie überschrieben
	// wird. Befehle, die den Text des fokussierten Felds ändern, müssen ihn deshalb hier selbst malen.
	function paintTextField(bid, text, offset, refocus = true) {
		const field = fieldOf(bid, "text");
		if (!field) return false;
		field.innerHTML = inlineHtml(text);
		hydrateInlineMath(field);
		if (refocus) setCaret(field, offset);
		return true;
	}

	const snapshotJson = () => JSON.stringify(blocks);

	function commitHistory(skipSnapshot) {
		if (!histPending) return;
		histPending = false;
		const stack = undoStacks[pageId] || (undoStacks[pageId] = []);
		const root = scrollRoot();
		stack.push({ json: histState, focus: histFocus, scrollTop: root ? root.scrollTop : 0 });
		if (stack.length > HISTORY_LIMIT) stack.shift();
		redoStacks[pageId] = [];
		if (!skipSnapshot) histState = snapshotJson();
	}

	function checkpoint(force, skipSnapshot) {
		if (!histPending) {
			histPending = true;
			histFocus = caretInfo();
		}
		clearTimeout(histTimer);
		if (force) commitHistory(skipSnapshot);
		else histTimer = setTimeout(commitHistory, 700);
	}

	function undoRedo(redo) {
		commitHistory();
		const from = redo ? redoStacks[pageId] : undoStacks[pageId];
		const to = redo
			? (undoStacks[pageId] || (undoStacks[pageId] = []))
			: (redoStacks[pageId] || (redoStacks[pageId] = []));
		if (!from?.length) {
			U.toast(redo ? "Nichts zu wiederholen" : "Nichts rückgängig zu machen");
			return;
		}
		const entry = from.pop();
		const root = scrollRoot();
		to.push({ json: snapshotJson(), focus: caretInfo(), scrollTop: root ? root.scrollTop : 0 });
		if (to.length > HISTORY_LIMIT) to.shift();
		blocks = JSON.parse(entry.json);
		bustCtxIdx();
		histState = entry.json;
		histPending = false;
		selRange = null;
		selAnchor = null;
		const active = document.activeElement;
		if (active && host?.contains(active) && typeof active.blur === "function") active.blur();
		render({ anchorId: entry.focus && entry.focus.bid });
		if (entry.focus) focusBlock(entry.focus.bid, entry.focus.offset, entry.focus.kind, entry.focus.cell);
		// Scroll NACH dem Fokus wiederherstellen, sonst zieht focus den Viewport an den Anfang.
		if (root && typeof entry.scrollTop === "number") {
			root.scrollTop = entry.scrollTop;
			requestAnimationFrame(() => { root.scrollTop = entry.scrollTop; });
		}
		save(true);
	}

	function save(now) {
		scheduleOutlineRefresh();
		clearTimeout(saveTimer);
		saveTimer = 0;
		const run = () => {
			const pg = S.pages[pageId];
			if (!pg) return;
			const content = serialize();
			lastSaved = content;
			if (content === pg.content) return;
			const pid = pageId;
			ownPending.set(pid, (ownPending.get(pid) || 0) + 1);
			STATE.dispatch("pageUpdate", { id: pid, patch: { content }, viaEditor: true }).finally(() => {
				const n = (ownPending.get(pid) || 1) - 1;
				if (n) ownPending.set(pid, n);
				else ownPending.delete(pid);
			});
			RAG.queuePage(pid);
		};
		if (now) run();
		else saveTimer = setTimeout(() => { saveTimer = 0; run(); }, 450);
	}

	// Die eine Transaktions-Klammer für ALLE Strukturänderungen. Danach muss histState dem
	// IST-Zustand entsprechen — sonst stellt Strg+Z oft denselben Stand wieder her.
	// checkpoint() hat den Vorzustand bereits festgeschrieben.
	function mutate(fn, opts) {
		const soft = !!opts?.soft;
		checkpoint(!soft, true);
		ctxLive = false;
		try {
			fn();
		} finally {
			bustCtxIdx();
			ctxLive = true;
			if (!soft) {
				histState = snapshotJson();
				histPending = false;
			}
		}
		if (!opts?.noRender) render(opts);
		save(!!opts?.saveNow);
	}

	function colorStyle(b) {
		let s = "";
		if (b.textColor) s += `color:var(--c-${b.textColor});`;
		if (b.bgColor) s += `background:var(--bg-${b.bgColor});`;
		return s ? ` style="${s}"` : "";
	}

	function editable(b, opts) {
		const o = opts || {};
		const attr = o.attr || `data-btext="${b.id}"`;
		const cls = o.cls ? `blk-text ${o.cls}` : "blk-text";
		const raw = o.raw != null ? o.raw : (b.text || "");
		let html = o.plain ? esc(raw) : inlineHtml(raw);
		if (!o.plain && renderBoundary && renderBoundary.bid === b.id && o.attr == null) {
			html = `${inlineHtml(renderBoundary.before)}<span data-caret-boundary="1"></span>${inlineHtml(renderBoundary.after)}`;
		}
		return `<div class="${cls}" ${attr} contenteditable="true" spellcheck="false" data-placeholder="${esc(o.ph || "")}"${o.style || ""}>${html}</div>`;
	}

	// Code ist immer ein contenteditable-<pre>. Highlight nur bei render()/Fokusverlust, nie beim
	// Tippen (sonst springt der Caret).
	function codeHtml(text, language) {
		const src = String(text || "");
		if (window.hljs && language) {
			try {
				if (hljs.getLanguage(language)) return hljs.highlight(src, { language }).value;
			} catch { /* fallback */ }
		}
		return esc(src);
	}

	function diagramBlockHtml(b) {
		const src = String(b.text || "");
		const editing = diagramEdit.has(b.id) || !src.trim();
		const lang = esc(b.language);
		const esrc = esc(src);
		const view = `<div class="blk-diagram" data-bdiagram="${b.id}" data-key="dg:${lang}:${esrc}" data-owned="1" data-dglang="${lang}" data-dgsrc="${esrc}" contenteditable="false"${editing ? "" : ' tabindex="0" role="button" aria-label="Diagramm bearbeiten"'}></div>`;
		if (!editing) return `<div class="blk-codewrap blk-dgwrap">${view}</div>`;
		return `<div class="blk-codewrap blk-dgwrap is-editing"><button class="blk-codelang" data-bcodelang="${b.id}">${lang}</button><pre class="blk-code"><code class="blk-text" data-bcode="${b.id}" contenteditable="true" spellcheck="false">${codeHtml(b.text, b.language === "svg" ? "xml" : "")}</code></pre>${view}</div>`;
	}

	function blockHtml(b, nested) {
		const ind = b.indent ? ` style="--indent:${b.indent}"` : "";
		let inner = "";

		switch (b.type) {
			case "h1":
			case "h2":
			case "h3":
				inner = editable(b, { cls: `blk-${b.type}`, ph: `Überschrift ${b.type[1]}`, style: colorStyle(b) });
				break;
			case "bullet":
				inner = `<div class="blk-li"${ind}><span class="blk-marker">•</span>${editable(b, { ph: "Liste", style: colorStyle(b) })}</div>`;
				break;
			case "number":
				inner = `<div class="blk-li"${ind}><span class="blk-marker blk-num">${listNums.get(b.id) || 1}.</span>${editable(b, { ph: "Liste", style: colorStyle(b) })}</div>`;
				break;
			case "todo":
				inner = `<div class="blk-li"${ind}><span class="blk-marker"><input type="checkbox" data-btodo="${b.id}"${b.checked ? " checked" : ""}></span>${editable(b, { cls: b.checked ? "blk-done" : "", ph: "To-do", style: colorStyle(b) })}</div>`;
				break;
			case "quote":
				inner = `<blockquote class="blk-quote"${colorStyle(b)}>${editable(b, { ph: "Zitat" })}</blockquote>`;
				break;
			case "divider":
				inner = '<hr class="blk-hr">';
				break;
			case "code":
				inner = diagramLang(b.language)
					? diagramBlockHtml(b)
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
					return `<tr>${row.map((cell, ci) => `<${tag}>${editable(b, { attr: `data-bcell="${b.id}:${ri}:${ci}"`, raw: cell, cls: "blk-cell" })}</${tag}>`).join("")}</tr>`;
				}).join("");
				inner = `<div class="blk-tablewrap"><table class="blk-table">${rows}</table><button class="blk-tbtn blk-tbtn-col" data-btablecol="${b.id}" title="Spalte hinzufügen">+</button><button class="blk-tbtn blk-tbtn-row" data-btablerow="${b.id}" title="Zeile hinzufügen">+</button></div>`;
				break;
			}
			case "callout":
				inner = `<div class="blk-callout blk-callout-${b.color || "blue"}"${colorStyle(b)}><button class="blk-calloutdot" data-bcalloutcolor="${b.id}" title="Farbe"></button><div class="blk-children">${(b.children || []).map((ch) => blockHtml(ch, true)).join("")}</div></div>`;
				break;
			case "toggle":
				inner = `<div class="blk-toggle${b.open ? " open" : ""}"><div class="blk-togglehead"><button class="blk-togglearrow" data-btogglearrow="${b.id}">${b.open ? "▾" : "▸"}</button>${editable(b, { attr: `data-bsummary="${b.id}"`, raw: b.summary || "", ph: "Toggle" })}</div>${
					b.open ? `<div class="blk-children blk-togglebody">${(b.children || []).map((ch) => blockHtml(ch, true)).join("")}</div>` : ""
				}</div>`;
				break;
			case "columns":
				inner = `<div class="blk-columns">${(b.columns || []).map((col, ci) => `<div class="blk-column" data-bcolumn="${b.id}:${ci}">${col.map((ch) => blockHtml(ch, true)).join("")}</div>`).join("")}</div>`;
				break;
			default:
				inner = editable(b, { ph: "Schreib etwas, oder drücke „/“ für Befehle …", style: colorStyle(b) });
		}

		return `<div class="blk" data-key="${b.id}" data-blk="${b.id}" data-btype="${b.type}">${
			nested ? "" : `<div class="blk-gutter" contenteditable="false"><button class="blk-plus" data-bplus="${b.id}" title="Block darunter einfügen">+</button><button class="blk-handle" data-bhandle="${b.id}" draggable="true" title="Ziehen oder klicken">⋮⋮</button></div>`
		}<div class="blk-body">${inner}</div></div>`;
	}

	function childPagesHtml() {
		const pg = S.pages[pageId];
		if (!pg || pg.db) return "";
		const allChildren = STATE.childrenOf(pageId, pg.workspaceId);
		if (!allChildren.length) return "";
		const embedded = new Set();
		const collect = (list) => {
			if (!list) return;
			for (const block of list) {
				if (block.type === "heft" && block.heftId) embedded.add(block.heftId);
				if (block.children) collect(block.children);
				if (block.columns) block.columns.forEach(collect);
			}
		};
		collect(blocks);
		const kinder = allChildren.filter((child) => !embedded.has(child.id));
		if (!kinder.length) return "";
		return `<div class="child-pages" data-key="childpages" contenteditable="false">${kinder.map((k) => {
			const icHtml = /^(https?:|data:)/.test(k.icon || "") ? `<img class="cp-img" src="${esc(k.icon)}" alt="">` : pageIcon(k);
			return `<button type="button" class="child-page-row" data-page="${esc(k.id)}"><span class="cp-icon">${icHtml}</span><span class="cp-title">${esc(k.title || "Ohne Titel")}</span></button>`;
		}).join("")}</div>`;
	}

	function isPdfDuplicateBlock(b, pg) {
		if (!pg?.pdfId) return false;
		if (b.type === "file") {
			const s = String(b.src || "");
			if (s.includes(pg.pdfId)) return true;
			if (b.name && pg.title && pg.title.toLowerCase().includes(b.name.replace(PDF_EXT_RE, "").toLowerCase())) return true;
		}
		if (b.type === "quote") {
			const txt = String(b.text || "").trim();
			if (PDF_QUOTE_RE.test(txt)) return true;
			if (txt.startsWith("📄") && txt.includes("·") && PDF_QUOTE_HINT_RE.test(txt)) return true;
		}
		return false;
	}

	// PERF: Listennummern stehen schon im erzeugten HTML (vorher „1.“ + DOM-Korrektur nach jedem
	// Render = zwei Textänderungen pro Listenpunkt und Tastendruck).
	function numberBlocks() {
		const res = listNumbers(blocks);
		if (res instanceof Map) return res;
		return res && typeof res === "object" ? new Map(Object.entries(res)) : new Map();
	}

	// Gleicht die Top-Level-Blöcke per data-key an. Weggefallene/fremde Knoten zuerst entfernen —
	// sonst müssten die übrigen verschoben werden (ein verschobenes Feld verliert den Fokus).
	// _edHtml merkt das zuletzt gesetzte Markup; der Block mit Fokus wird nie als „gleich“ gemerkt.
	function patchBlocks(parts) {
		const wanted = new Set();
		for (const p of parts) wanted.add(p[0]);
		const old = new Map();
		for (let n = host.firstChild, next; n; n = next) {
			next = n.nextSibling;
			const k = n.nodeType === 1 ? n.getAttribute("data-key") : null;
			if (k != null && wanted.has(k) && !old.has(k)) old.set(k, n);
			else n.remove();
		}
		const active = document.activeElement;
		const activeInHost = active && host.contains(active) ? active : null;
		const tpl = getMorphTpl();
		let cursor = host.firstChild;
		for (const [key, html] of parts) {
			let node = old.get(key);
			if (!node || node._edHtml !== html) {
				tpl.innerHTML = html;
				const fresh = tpl.content.firstElementChild;
				if (node && node.nodeName === fresh.nodeName) U.morphNode(node, fresh);
				else {
					if (node) {
						if (node === cursor) cursor = node.nextSibling;
						node.remove();
					}
					node = fresh;
				}
			}
			if (node === cursor) cursor = node.nextSibling;
			else host.insertBefore(node, cursor);
			node._edHtml = (activeInHost && node.contains(activeInHost)) || html.includes("data-caret-boundary") ? null : html;
		}
		tpl.innerHTML = "";
	}

	function render(opts) {
		if (!host) return;
		const finish = PERF_PROFILER.start("editor.render", { blocks: blocks?.length }, 16);
		if (!blocks.length) {
			blocks.push(newBlock("p"));
			bustCtxIdx();
		}
		renderBoundary = opts?.boundary || null;
		const pg = S.pages[pageId];
		const displayBlocks = pg?.pdfId ? blocks.filter((b) => !isPdfDuplicateBlock(b, pg)) : blocks;
		listNums = numberBlocks();
		// Inline-Markdown aller Blöcke in EINEM Kern-Aufruf vorwärmen (siehe editor-inline.js).
		const texts = [];
		const collectTexts = (bs) => {
			for (const b of bs) {
				if (b.text) texts.push(b.text);
				if (b.children) collectTexts(b.children);
			}
		};
		collectTexts(displayBlocks);
		prefetchInline(texts);
		const parts = displayBlocks.map((b) => [b.id, blockHtml(b, false)]);
		const kids = childPagesHtml();
		if (kids) parts.push(["childpages", kids]);
		parts.push(["tail", '<div class="blk-tail" data-key="tail" data-btail="1"></div>']);
		patchBlocks(parts);
		renderBoundary = null;
		hydrate();
		applySelectionClasses();
		finish();
	}

	const fileErrorHtml = (msg) => `<div class="blk-file-row"><span class="blk-file-ic">${icon("alert")}</span><span class="blk-file-name">${msg}</span></div>`;

	function fileViewHtml(url, mime, name, bid, src) {
		const cap = name ? `<figcaption>${esc(name)}</figcaption>` : "";
		if (mime.startsWith("video/")) return `<video class="blk-media" src="${esc(url)}" controls preload="metadata" playsinline></video>${cap}`;
		if (mime.startsWith("audio/")) return `<div class="blk-file-row"><span class="blk-file-ic">${icon("headphones")}</span><span class="blk-file-name">${esc(name || "Audio")}</span></div><audio class="blk-media" src="${esc(url)}" controls preload="metadata"></audio>`;
		if (mime.startsWith("image/")) return `<img class="blk-media" src="${esc(url)}" alt="${esc(name)}" draggable="false">${cap}`;
		if (mime === "application/pdf") return `<div class="pdf-viewer embedded" data-key="pdf:${esc(src || bid)}" data-owned="1"></div>`;
		return `<div class="blk-file-row"><span class="blk-file-ic">${icon("paperclip")}</span><span class="blk-file-name">${esc(name || "Datei")}</span><button type="button" class="blk-file-dl" data-fdl="${bid}">${lead("download")}Herunterladen</button></div>`;
	}

	async function hydrateImage(img) {
		const src = img.dataset.imgsrc;
		if (!src) return;
		img.dataset.hydrated = "1";
		const legacyId = LEGACY_BLOB_RE.exec(src)?.[1];
		if (!src.startsWith("img:") && !legacyId) {
			img.src = src;
			return;
		}
		// blob:<uuid> = Alt-Verweis aus der früheren "notion"-DB, DB.blobUrl liest ihn weiter.
		try {
			const u = await DB.blobUrl(legacyId || src, "image/png");
			if (u) img.src = u;
			else img.alt = "Bild fehlt";
		} catch {
			img.alt = "Bild fehlt";
		}
	}

	async function hydrateFileBlock(fig) {
		if (fig.dataset.hydrated) return;
		fig.dataset.hydrated = "1";
		// data-owned: Der Teilbaum gehört ab jetzt dem Medien-Player; ein laufendes Video läuft
		// während Hintergrund-Renders weiter.
		fig.dataset.owned = "1";
		const src = fig.dataset.filesrc || "";
		const bid = fig.dataset.fileblk || "";
		const name = findBlock(bid)?.name || "";
		let url = src;
		let mime = mimeFromName(name) || mimeFromName(src);
		let isPdf = mime === "application/pdf" || (name && PDF_EXT_RE.test(name)) || (src && PDF_EXT_RE.test(src));
		if (src.startsWith("file:") || (!src.includes("/") && !src.startsWith("http"))) {
			try {
				const rec = await DB.getBlob(src);
				if (!rec) { fig.innerHTML = fileErrorHtml(`Datei fehlt: ${esc(name || src)}`); return; }
				mime = rec.meta?.type || mime;
				if (mime === "application/pdf" || (rec.meta && PDF_EXT_RE.test(rec.meta.name))) isPdf = true;
				if (!isPdf) {
					const u = await DB.blobUrl(src, mime);
					if (!u) { fig.innerHTML = fileErrorHtml(`Datei fehlt: ${esc(name || src)}`); return; }
					url = u;
				}
			} catch {
				fig.innerHTML = fileErrorHtml("Datei konnte nicht geladen werden");
				return;
			}
		}
		if (isPdf) mime = "application/pdf";
		fig.innerHTML = fileViewHtml(url, mime || "", name, bid, src);
		if (mime === "application/pdf") {
			const viewer = fig.querySelector(".pdf-viewer");
			if (viewer) PDFS.mountViewer(viewer, src, { title: name });
		}
	}

	function hydrate() {
		host.querySelectorAll("img[data-imgsrc]:not([data-hydrated])").forEach(hydrateImage);
		host.querySelectorAll(".blk-file[data-filesrc]:not([data-hydrated])").forEach(hydrateFileBlock);
		try { HEFT.hydrateEmbeds(host); } catch { /* optional */ }
		host.querySelectorAll(".blk-diagram[data-dgsrc]:not([data-hydrated])").forEach((el) => {
			el.dataset.hydrated = "1";
			renderDiagram(el, el.dataset.dglang, el.dataset.dgsrc);
		});
		host.querySelectorAll(".blk-mathview").forEach((el) => {
			hydrateKatex(el, String(el.dataset.mathsrc || el.textContent || ""), true);
		});
		hydrateInlineMath(host);
	}

	function editDiagram(bid) {
		const b = findBlock(bid);
		if (!b) return;
		diagramEdit.add(bid);
		render();
		focusBlock(bid, String(b.text || "").length, "code");
	}

	function previewDiagram(bid) {
		const b = findBlock(bid);
		if (!b || !diagramLang(b.language)) return;
		clearTimeout(previewTimer);
		previewTimer = setTimeout(() => {
			const view = host?.querySelector(`[data-bdiagram="${bid}"]`);
			if (view) renderDiagram(view, b.language, b.text);
		}, 350);
	}

	function rehighlight(bid) {
		const b = findBlock(bid);
		const el = fieldOf(bid, "code");
		if (b && el && document.activeElement !== el) el.innerHTML = codeHtml(b.text, b.language);
	}

	function applySelectionClasses() {
		host.querySelectorAll(".blk.selected").forEach((el) => el.classList.remove("selected"));
		if (!selRange) return;
		const { from, to } = selRange;
		if (to - from < 8) {
			for (let k = from; k <= to; k++) {
				const b = blocks[k];
				const el = b && host.querySelector(`[data-blk="${b.id}"]`);
				if (el) el.classList.add("selected");
			}
			return;
		}
		const ids = new Set();
		for (let k = from; k <= to; k++) if (blocks[k]) ids.add(blocks[k].id);
		for (const el of host.children) {
			if (ids.has(el.dataset?.blk)) el.classList.add("selected");
		}
	}

	function selectBlocks(from, to) {
		if (from < 0 || to < 0 || !blocks.length) { clearSelection(); return; }
		selRange = { from: Math.min(from, to), to: Math.max(from, to) };
		if (selAnchor == null) selAnchor = from;
		window.getSelection()?.removeAllRanges();
		applySelectionClasses();
		const erster = blocks[selRange.from];
		const el = erster && host?.querySelector(`.blk[data-blk="${erster.id}"]`);
		if (el) scrollRectIntoView(el.getBoundingClientRect(), 8);
	}

	function clearSelection() {
		selRange = null;
		selAnchor = null;
		ctrlAArmed = false;
		if (host) applySelectionClasses();
	}

	function deleteSelectedBlocks(directionKey) {
		if (!selRange) return;
		const { from, to } = selRange;
		const prevBlock = from > 0 ? blocks[from - 1] : null;
		const nextBlock = to + 1 < blocks.length ? blocks[to + 1] : null;
		mutate(() => { blocks.splice(from, to - from + 1); });
		clearSelection();
		// Backspace: ans ENDE des vorherigen Blocks; Entf: an den ANFANG des folgenden (wie Notion).
		if (directionKey === "Backspace" && prevBlock && findBlock(prevBlock.id)) focusNeighbor(prevBlock, -1);
		else if (nextBlock && findBlock(nextBlock.id)) focusNeighbor(nextBlock, 1);
		else if (prevBlock && findBlock(prevBlock.id)) focusNeighbor(prevBlock, -1);
		else if (blocks[0]) focusNeighbor(blocks[0], 1);
	}

	function pickFile(bid, accept) {
		const input = document.createElement("input");
		input.type = "file";
		if (accept) input.accept = accept;
		input.multiple = true;
		input.onchange = async () => {
			let after = bid;
			for (const file of input.files || []) after = await insertFileBlock(file, after);
		};
		input.click();
	}

	// EINE Funktion für ALLE Uploads: Bilder → Bildblock, alles andere → Dateiblock. Liefert die
	// neue ID, damit sich mehrere Dateien der Reihe nach anhängen.
	async function insertFileBlock(file, afterBid) {
		const isImg = (file.type || mimeFromName(file.name)).startsWith("image/");
		const isPdf = file.type === "application/pdf" || PDF_EXT_RE.test(file.name);
		const mime = file.type || (isPdf ? "application/pdf" : mimeFromName(file.name));
		const buf = await U.readAsBuffer(file);
		const blobId = (isImg ? "img:" : "file:") + uid();
		await DB.putBlob(blobId, buf, { type: mime, name: file.name });
		if (isPdf) {
			try {
				const { text } = await PDFS.extractText(buf.slice(0));
				if (text) await DB.putBlob(`pdftext:${blobId}`, new TextEncoder().encode(text).buffer, { name: `${file.name}.txt`, type: "text/plain" });
			} catch (e) {
				console.warn("PDF-Textextraktion fehlgeschlagen:", e);
			}
		}
		const nb = isImg
			? { id: uid(), type: "image", src: blobId, alt: file.name.replace(/\.[a-z0-9]+$/i, "") }
			: { id: uid(), type: "file", src: blobId, name: file.name };
		mutate(() => {
			const c = afterBid && findContext(afterBid);
			if (!c) { blocks.push(nb); return; }
			if (TEXTY[c.block.type] && !String(c.block.text || "").trim()) c.list.splice(c.index, 1, nb);
			else c.list.splice(c.index + 1, 0, nb);
		});
		return nb.id;
	}

	function turnInto(b, kind) {
		if (b.type === kind) return;
		const keepText = plainTextOf(b);
		if (kind === "callout") {
			const child = { id: uid(), type: "p", text: TEXTY[b.type] ? String(b.text || "") : keepText };
			dropKeys(b, ["text", "indent", "checked", "summary", "open", "rows", "columns"]);
			b.type = "callout";
			b.color = b.color || "blue";
			b.children = [child];
			return;
		}
		if (kind === "toggle") {
			b.summary = TEXTY[b.type] ? String(b.text || "") : "";
			dropKeys(b, ["text", "indent", "checked", "color", "rows", "columns"]);
			b.type = "toggle";
			b.open = true;
			b.children = b.children || [newBlock("p")];
			return;
		}
		if (kind === "code") {
			b.text = keepText;
			b.language = b.language || "javascript";
			dropKeys(b, ["children", "indent", "checked", "summary", "open", "color", "rows", "columns"]);
			b.type = "code";
			return;
		}
		const baseText = TEXTY[b.type] || b.type === "code" ? String(b.text || "") : keepText;
		const keepChecked = !!b.checked;
		const conv = convertBlock({ ...b, text: baseText }, kind);
		dropKeys(b, Object.keys(b));
		Object.assign(b, conv);
		if (kind === "todo") b.checked = keepChecked;
	}

	function writeFieldModel(kind, bid, cell, val) {
		if (kind === "cell") {
			const [id, ri, ci] = cell.split(":");
			const b = findBlock(id);
			if (b?.rows?.[+ri]) b.rows[+ri][+ci] = val.replace(/\n/g, "<br>");
			return id;
		}
		const b = findBlock(bid);
		if (b) {
			if (kind === "summary") b.summary = val;
			else b.text = val;
		}
		return bid;
	}

	function syncFieldToModel(field) {
		const ds = field.dataset;
		if (ds.bcode) return writeFieldModel("code", ds.bcode, null, field.textContent || "");
		const md = mdFromEditable(field);
		if (ds.bcell) return writeFieldModel("cell", null, ds.bcell, md);
		if (ds.bsummary) return writeFieldModel("summary", ds.bsummary, null, md);
		return writeFieldModel("text", ds.btext, null, md);
	}

	function handleLiveTriggers(field, e) {
		if (composing || !field.dataset.btext) return false;
		const bid = field.dataset.btext;
		const c = findContext(bid);
		if (!c || !TEXTY[c.block.type]) return false;
		const text = String(c.block.text || "");
		const split = splitFieldAtCaret(field, text);
		const upto = split.vor;
		const trigger = editorTrigger(upto);

		if (trigger?.kind === "slash") {
			openSlash(bid, trigger.query, upto.length);
			return false;
		}
		if (slash) closeMenus();

		// [[ Link-Menü: erstes Öffnen sofort, Suche beim Weitertippen 80 ms gebündelt. Der Guard im
		// Timer verhindert ein Wiederöffnen nach closeMenus().
		if (trigger?.kind === "link") {
			clearTimeout(linkMenuTimer);
			if (!linkMenu) openLinkMenu(bid, trigger.query, upto.length);
			else linkMenuTimer = setTimeout(() => { if (linkMenu) openLinkMenu(bid, trigger.query, upto.length); }, 80);
			return false;
		}
		if (linkMenu) {
			clearTimeout(linkMenuTimer);
			closeMenus();
		}

		if (e?.data === " " && c.block.type === "p") {
			const st = shortcutType(upto);
			if (st && st.type !== "code" && !st.rest) {
				const remaining = text.slice(upto.length);
				mutate(() => {
					turnInto(c.block, st.type);
					if (st.type === "todo" && st.checked) c.block.checked = true;
					c.block.text = remaining;
				});
				paintTextField(bid, remaining, 0);
				return true;
			}
		}
		if (text === "---") {
			const nb = newBlock("p");
			mutate(() => { c.list.splice(c.index, 1, { id: c.block.id, type: "divider" }, nb); });
			focusBlock(nb.id, 0);
			return true;
		}
		if (text.startsWith(FENCE)) {
			const language = text.slice(3).trim() || "javascript";
			mutate(() => { c.list.splice(c.index, 1, { id: c.block.id, type: "code", language, text: "" }); });
			focusBlock(c.block.id, 0, "code");
			return true;
		}
		if (text === "$$") {
			mutate(() => {
				c.list.splice(c.index, 1, { id: c.block.id, type: "math", text: "" });
				setTimeout(() => openMathPop(c.block.id), 0);
			});
			return true;
		}
		if (e && INLINE_TRIGGER_CHAR_RE.test(e.data || "") && INLINE_TRIGGER_PATTERN_RE.test(upto)) {
			const probe = getScratch();
			probe.innerHTML = inlineHtml(split.vor);
			const off = visibleLength(probe);
			probe.textContent = "";
			field.innerHTML = inlineHtml(text);
			hydrateInlineMath(field);
			setCaret(field, off);
			caretAfterInline(field);
		}
		return false;
	}

	function fragToMd(frag) {
		const box = getScratch();
		box.appendChild(frag);
		const md = mdFromEditable(box);
		box.textContent = "";
		return md;
	}

	function wrapSelection(before, after) {
		const sel = window.getSelection();
		if (!sel || sel.isCollapsed || !sel.rangeCount) return;
		const caret = caretInfo();
		if (!caret) return;
		const field = fieldOf(caret.bid, caret.kind, caret.cell);
		if (!field) return;
		const r = sel.getRangeAt(0);
		const vorR = document.createRange();
		vorR.selectNodeContents(field);
		vorR.setEnd(r.startContainer, r.startOffset);
		const nachR = document.createRange();
		nachR.selectNodeContents(field);
		nachR.setStart(r.endContainer, r.endOffset);
		const vorFrag = vorR.cloneContents();
		const midFrag = r.cloneContents();
		const domStartOff = visibleLength(vorFrag);
		const domMidLen = visibleLength(midFrag);
		const pre = fragToMd(vorFrag);
		const mid = fragToMd(midFrag);
		const post = fragToMd(nachR.cloneContents());
		const [next] = wrapMarkers(pre + mid + post, pre.length, pre.length + mid.length, before, after);
		checkpoint(true);
		writeFieldModel(caret.kind, caret.bid, caret.cell, next);
		field.innerHTML = inlineHtml(next);
		hydrateInlineMath(field);
		setCaret(field, domStartOff + domMidLen);
		save();
	}

	function colorWrap(spec) {
		lastColor = spec;
		const [kind2, cname] = spec.split(":");
		wrapSelection(`{${kind2 === "bg" ? "bg-" : ""}${cname}}`, "{/}");
	}

	const INLINE_SHORTCUTS = {
		b: { wrap: ["**", "**"], when: () => !window.getSelection()?.isCollapsed },
		i: { wrap: ["*", "*"] },
		u: { wrap: ["<u>", "</u>"] },
		e: { wrap: ["\x60", "\x60"] },
		"shift+s": { wrap: ["~~", "~~"] },
		"shift+h": { run: () => colorWrap(lastColor) },
		k: { run: () => { const url = prompt("Link-Adresse:"); if (url) wrapSelection("[", `](${url})`); } },
	};

	function runSlash(key) {
		void applySlash(key).catch((error) => {
			console.warn("Slash-Befehl fehlgeschlagen", error);
			U.toast("Befehl konnte nicht ausgeführt werden", "error");
		});
	}

	function handleSummaryKeys(e, field) {
		const bid = field.dataset.bsummary;
		if (e.key === "Enter" && !e.shiftKey) {
			e.preventDefault();
			const b = findBlock(bid);
			if (!b) return true;
			mutate(() => {
				b.open = true;
				if (!b.children?.length) b.children = [newBlock("p")];
			});
			focusBlock(b.children[0].id, 0);
			return true;
		}
		if (e.key === "Backspace") {
			const b = findBlock(bid);
			const caret = caretInfo();
			if (b && caret && caret.offset === 0 && !String(b.summary || "").length) {
				e.preventDefault();
				const c = findContext(b.id);
				if (c) {
					// Nur leere TEXT-Kinder dürfen mit dem Toggle verschwinden — ein Bild oder eine
					// Tabelle ohne .text wäre sonst kommentarlos gelöscht worden.
					const kids = b.children || [];
					const leer = !kids.length || (kids.length === 1 && TEXTY[kids[0].type] && !String(kids[0].text || "").trim());
					mutate(() => {
						if (leer) turnInto(b, "p");
						else c.list.splice(c.index, 1, ...kids);
					});
					if (leer) focusBlock(b.id, 0);
					else focusNeighbor(kids[0], 1);
					return true;
				}
			}
		}
		if (e.key === "ArrowUp" || e.key === "ArrowDown") {
			const b = findBlock(bid);
			const caret = caretInfo();
			const d = e.key === "ArrowUp" ? -1 : 1;
			// Sichtlänge statt Markdown-Länge: bei **fett** im Titel kam ↓ sonst nie heraus.
			const edge = d < 0 ? caret && caret.offset === 0 : caret && caret.offset >= visibleLength(field);
			if (edge) {
				const c = findContext(bid);
				if (d > 0 && b?.open && b.children?.length) {
					e.preventDefault();
					focusNeighbor(b.children[0], 1);
					return true;
				}
				const neighbor = c && c.list[c.index + d];
				if (neighbor) {
					e.preventDefault();
					focusNeighbor(neighbor, d);
					return true;
				}
			}
		}
		return false;
	}

	function onKeydown(e) {
		const field = e.target.closest?.(FIELD_SEL);
		const mod = e.ctrlKey || e.metaKey;
		const menu = slash || linkMenu;

		if (menu && (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Enter" || e.key === "Tab" || e.key === "Escape")) {
			e.preventDefault();
			if (e.key === "Escape") { closeMenus(); return; }
			if (e.key === "ArrowDown" || e.key === "ArrowUp") {
				menu.index = (menu.index + (e.key === "ArrowDown" ? 1 : -1) + menu.items.length) % Math.max(1, menu.items.length);
				document.querySelectorAll(".blk-menu .blk-mi").forEach((el, k) => el.classList.toggle("active", k === menu.index));
				return;
			}
			if (slash?.items[slash.index]) runSlash(slash.items[slash.index].key);
			else if (linkMenu?.items[linkMenu.index]) applyLink(linkMenu.items[linkMenu.index].id);
			return;
		}
		if (mathEdit && e.key === "Escape") { e.preventDefault(); closeMenus(); return; }

		const keyLow = (e.key || "").toLowerCase();
		if (mod && !e.shiftKey && keyLow === "z") { e.preventDefault(); undoRedo(false); return; }
		if (mod && (keyLow === "y" || (e.shiftKey && keyLow === "z"))) { e.preventDefault(); undoRedo(true); return; }
		if (selRange && handleSelectionKeys(e)) return;
		if (!field) return;

		const caret = caretInfo();
		if (e.key === "Escape") {
			const c0 = caret && findContext(caret.bid);
			if (c0 && selectTopOf(c0.block)) {
				e.preventDefault();
				e.target.blur();
			}
			return;
		}

		if (mod && keyLow === "a") {
			const fieldText = field.textContent || "";
			if (ctrlAArmed || (fieldText && String(window.getSelection()) === fieldText)) {
				e.preventDefault();
				selAnchor = 0;
				selectBlocks(0, blocks.length - 1);
				e.target.blur();
				return;
			}
			ctrlAArmed = true;
			return;
		}
		ctrlAArmed = false;

		const inline = mod && INLINE_SHORTCUTS[(e.shiftKey ? "shift+" : "") + keyLow];
		if (inline && (!inline.when || inline.when())) {
			e.preventDefault();
			if (inline.wrap) wrapSelection(...inline.wrap);
			else inline.run();
			return;
		}

		const bid = caret?.bid;
		const c = bid && findContext(bid);

		if (mod && !e.shiftKey && keyLow === "d" && c) {
			e.preventDefault();
			mutate(() => { c.list.splice(c.index + 1, 0, cloneBlock(c.block)); });
			return;
		}

		const digitMatch = DIGIT_CODE_RE.exec(String(e.code || ""));
		const blockShortcut = digitMatch ? digitMatch[1] : (/^[0-8]$/.test(e.key) ? e.key : null);
		if (mod && e.shiftKey && blockShortcut != null && c) {
			e.preventDefault();
			const type = BLOCK_TYPE_SHORTCUTS[blockShortcut];
			const off = caret.offset;
			mutate(() => { turnInto(c.block, type); });
			focusBlock(bid, off, focusKindOf(type));
			return;
		}

		if (mod && e.shiftKey && (e.key === "ArrowUp" || e.key === "ArrowDown") && c) {
			e.preventDefault();
			const ni = c.index + (e.key === "ArrowUp" ? -1 : 1);
			if (ni < 0 || ni >= c.list.length) return;
			const off = caret.offset;
			mutate(() => { c.list.splice(ni, 0, c.list.splice(c.index, 1)[0]); });
			focusBlock(bid, off, caret.kind, caret.cell);
			return;
		}

		if (field.dataset.bcell && handleTableKeys(e, field)) return;
		if (field.dataset.bcode && handleCodeKeys(e, field)) return;
		if (field.dataset.bsummary && handleSummaryKeys(e, field)) return;
		if (!c || !field.dataset.btext) return;
		handleTextBlockKeys(e, field, c, caret);
	}

	initEditorMenus({
		getHost: () => host,
		getPageId: () => pageId,
		fieldOf,
		findBlock,
		findContext,
		mutate,
		paintTextField,
		pickFile,
		newBlock,
		focusBlock,
		turnInto,
		syncFieldToModel,
	});

	const { handleTextBlockKeys, focusNeighbor, handleTableKeys, handleCodeKeys } = createBlockKeys({
		getHost: () => host,
		getBlocks: () => blocks,
		mutate,
		focusBlock,
		findBlock,
		findContext,
		turnInto,
		newBlock,
		focusBoundary,
		selectTopOf,
		selectBlockAt: (i) => { selAnchor = i; selectBlocks(i, i); },
	});

	function copyMarkdown(md) {
		const ta = document.createElement("textarea");
		ta.value = md;
		ta.setAttribute("readonly", "");
		ta.style.cssText = "position:fixed;left:-9999px;top:0";
		document.body.appendChild(ta);
		ta.select();
		let copied = false;
		try { copied = document.execCommand("copy"); } catch { /* fallback */ }
		ta.remove();
		if (copied) return true;
		return navigator.clipboard?.writeText ? navigator.clipboard.writeText(md) : false;
	}

	const selectedMarkdown = () => serializeList(blocks.slice(selRange.from, selRange.to + 1));

	function moveSelection(d, extend) {
		if (extend) {
			const edge = d < 0
				? (selRange.from < selAnchor ? selRange.from : selRange.to)
				: (selRange.to > selAnchor ? selRange.to : selRange.from);
			const ne = Math.max(0, Math.min(blocks.length - 1, edge + d));
			selectBlocks(Math.min(selAnchor, ne), Math.max(selAnchor, ne));
			return;
		}
		const k = Math.max(0, Math.min(blocks.length - 1, (d < 0 ? selRange.from : selRange.to) + d));
		selAnchor = k;
		selectBlocks(k, k);
	}

	const SELECTION_KEYS = {
		Escape: () => clearSelection(),
		Backspace: () => deleteSelectedBlocks("Backspace"),
		Delete: () => deleteSelectedBlocks("Delete"),
		// Enter = Bearbeiten. focusNeighbor gibt true bei Blockauswahl zurück, sonst setzt es den Caret.
		Enter: () => {
			const b = blocks[selRange.from];
			clearSelection();
			if (b && !focusNeighbor(b, 1)) focusBlock(b.id, 0);
		},
		ArrowUp: (e) => moveSelection(-1, e.shiftKey),
		ArrowDown: (e) => moveSelection(1, e.shiftKey),
		// FIX „Strg+A doppelt → Strg+C kopiert nichts“: Stufe 2 blurt das Feld, der Browser hat dann
		// nichts zu kopieren — deshalb die Blöcke selbst als Markdown in die Zwischenablage.
		"mod+c": () => {
			const result = copyMarkdown(selectedMarkdown());
			if (result === true) U.toast("Kopiert");
			else if (result) result.then(() => U.toast("Kopiert"), () => U.toast("Kopieren fehlgeschlagen", "error"));
			else U.toast("Kopieren fehlgeschlagen", "error");
		},
		// Ausschneiden löscht gleich danach — scheitert das Kopieren, muss der Nutzer es erfahren
		// (FIX: ohne Clipboard-API wurde früher kommentarlos gelöscht).
		"mod+x": () => {
			const result = copyMarkdown(selectedMarkdown());
			const cutFailed = (err) => {
				if (err) PERF_PROFILER.error("clipboard-error", err, { source: "editor-cut" });
				U.toast("Ausschneiden: Zwischenablage nicht verfügbar — mit Strg+Z rückgängig machen.", "error");
			};
			if (result === false) cutFailed();
			else if (result !== true) result.catch(cutFailed);
			deleteSelectedBlocks("Delete");
		},
		"mod+d": () => {
			const { from, to } = selRange;
			mutate(() => { blocks.splice(to + 1, 0, ...blocks.slice(from, to + 1).map(cloneBlock)); });
			selectBlocks(to + 1, to + 1 + (to - from));
		},
	};

	function handleSelectionKeys(e) {
		const run = ((e.ctrlKey || e.metaKey) && SELECTION_KEYS[`mod+${(e.key || "").toLowerCase()}`]) || SELECTION_KEYS[e.key];
		if (!run) return false;
		e.preventDefault();
		run(e);
		return true;
	}

	function dispatchClick(target, e, actions) {
		if (!target?.closest) return false;
		for (const [sel, run] of actions) {
			const el = target.closest(sel);
			if (el) { run(el, e); return true; }
		}
		return false;
	}

	// Klick-Aktionen: [Selektor, Aktion(element, event)]. Der erste Selektor, den das Klickziel
	// (oder ein Vorfahr) trifft, gewinnt.
	const BLOCK_CLICK_ACTIONS = [
		["[data-btodo]", (el) => {
			const b = findBlock(el.dataset.btodo);
			if (b) mutate(() => { b.checked = el.checked; });
		}],
		["[data-bplus]", (el) => {
			const c = findContext(el.dataset.bplus);
			if (!c) return;
			const nb = newBlock("p");
			nb.text = "/";
			mutate(() => { c.list.splice(c.index + 1, 0, nb); });
			focusBlock(nb.id, 1);
			openSlash(nb.id, "", 1);
		}],
		["[data-bhandle]", (el, e) => { e.preventDefault(); openBlockMenu(el.dataset.bhandle, el); }],
		["[data-btogglearrow]", (el) => {
			const b = findBlock(el.dataset.btogglearrow);
			if (b) mutate(() => { b.open = !b.open; }, { soft: true });
		}],
		["[data-btablerow]", (el) => {
			const b = findBlock(el.dataset.btablerow);
			if (!b?.rows) return;
			const colCount = b.rows[0]?.length || 2;
			mutate(() => { b.rows.push(Array(colCount).fill("")); });
		}],
		["[data-btablecol]", (el) => {
			const b = findBlock(el.dataset.btablecol);
			if (b?.rows) mutate(() => { b.rows.forEach((r) => r.push("")); });
		}],
		["[data-bcalloutcolor]", (el) => {
			const b = findBlock(el.dataset.bcalloutcolor);
			if (b) mutate(() => { b.color = CALLOUT_COLORS[(CALLOUT_COLORS.indexOf(b.color || "blue") + 1) % CALLOUT_COLORS.length]; });
		}],
		["[data-bcodelang]", (el) => {
			const b = findBlock(el.dataset.bcodelang);
			if (!b) return;
			const next = prompt("Sprache:", b.language || "javascript");
			if (next != null) mutate(() => { b.language = next.trim() || "text"; });
		}],
		[".blk-dgwrap:not(.is-editing) [data-bdiagram]", (el) => editDiagram(el.dataset.bdiagram)],
		["[data-bmath]", (el) => openMathPop(el.dataset.bmath)],
		[".blk-imath", (el) => { const caret = caretInfo(); openMathPop(caret && caret.bid, el); }],
		["[data-fdl]", (el) => {
			const b = findBlock(el.dataset.fdl);
			if (b && String(b.src || "").startsWith("file:")) {
				DB.getBlob(b.src).then((rec) => {
					if (rec) U.downloadBlob(b.name || "Datei", new Blob([rec.buf || rec.data], { type: rec.meta?.type || "" }));
					else U.toast("Datei nicht gefunden", "error");
				});
			} else if (b?.src) {
				window.open(b.src, "_blank", "noopener");
			}
		}],
	];

	const GLOBAL_CLICK_ACTIONS = [
		["[data-slashpick]", (el) => runSlash(el.dataset.slashpick)],
		["[data-linkpick]", (el) => applyLink(el.dataset.linkpick)],
		["[data-turninto]", (el) => {
			const [bid, kind] = el.dataset.turninto.split(":");
			closeMenus();
			const b = findBlock(bid);
			if (b) {
				mutate(() => { turnInto(b, kind); });
				focusBlock(bid, null, focusKindOf(kind));
			}
		}],
		["[data-bcolor]", (el) => {
			const [bid, kind, cname] = el.dataset.bcolor.split(":");
			closeMenus();
			const b = findBlock(bid);
			if (b) mutate(() => {
				if (kind === "none") { delete b.textColor; delete b.bgColor; }
				else if (kind === "c") { b.textColor = cname; delete b.bgColor; }
				else { b.bgColor = cname; delete b.textColor; }
			});
		}],
		["[data-bdup]", (el) => {
			const c = findContext(el.dataset.bdup);
			closeMenus();
			if (c) mutate(() => { c.list.splice(c.index + 1, 0, cloneBlock(c.block)); });
		}],
		["[data-bcopy]", (el) => {
			const b = findBlock(el.dataset.bcopy);
			closeMenus();
			if (b && navigator.clipboard?.writeText) {
				navigator.clipboard.writeText(serializeBlock(b)).then(
					() => U.toast("Als Markdown kopiert"),
					() => U.toast("Kopieren fehlgeschlagen", "error"),
				);
			}
		}],
		["[data-bflash]", (el) => {
			const b = findBlock(el.dataset.bflash);
			closeMenus();
			if (b) {
				STATE.dispatch("cardCreate", { id: uid(), front: plainTextOf(b), back: "", pageId });
				U.toast("Lernkarte erstellt — Rückseite in Anki ergänzen");
			}
		}],
		["[data-bdel]", (el) => {
			const c = findContext(el.dataset.bdel);
			closeMenus();
			if (c) mutate(() => { c.list.splice(c.index, 1); });
		}],
		[".blk-mathok", () => commitMathPop()],
	];

	function clearDropMarks() {
		if (!dropMarkEl) return;
		dropMarkEl.classList.remove("drop-above", "drop-below");
		dropMarkEl = null;
	}

	function wire() {
		if (!host || wiredHosts.has(host)) return;
		wiredHosts.add(host);

		host.addEventListener("compositionstart", () => { composing = true; });
		host.addEventListener("compositionend", (e) => {
			composing = false;
			const field = e.target.closest?.(FIELD_SEL);
			if (field) { checkpoint(); syncFieldToModel(field); save(); }
		});

		host.addEventListener("input", (e) => {
			let top = e.target;
			while (top && top.parentNode !== host) top = top.parentNode;
			if (top) top._edHtml = null; // getippt: Block weicht jetzt vom gemerkten Markup ab
			if (composing) return;
			const field = e.target.closest?.(FIELD_SEL);
			if (!field) return;
			checkpoint();
			syncFieldToModel(field);
			// Nach dem letzten gelöschten Zeichen bleibt ein <br>: :empty greift dann nicht und der
			// Platzhalter („To-do“, „Liste“ …) fehlt.
			if (field.childNodes.length === 1 && field.firstChild.nodeName === "BR") {
				field.textContent = "";
				setCaret(field, 0);
			}
			handleLiveTriggers(field, e);
			if (field.dataset.bcode) previewDiagram(field.dataset.bcode);
			save();
		});

		host.addEventListener("keydown", onKeydown);

		host.addEventListener("focusout", (e) => {
			const code = e.target.closest?.("[data-bcode]");
			if (code) {
				const bid = code.dataset.bcode;
				if (diagramLang(findBlock(bid)?.language)) {
					setTimeout(() => {
						if (code.closest(".blk-dgwrap")?.contains(document.activeElement)) return;
						diagramEdit.delete(bid);
						render();
					}, 0);
				} else {
					setTimeout(() => rehighlight(bid), 0);
				}
			}
			commitHistory();
		});

		host.addEventListener("click", (e) => {
			const t = e.target;
			if (dispatchClick(t, e, BLOCK_CLICK_ACTIONS)) return;

			// contenteditable folgt externen Links nicht selbst. Interne #-Links laufen bis zum
			// zentralen App-Handler weiter (sonst entstünde ein falsches "navigate"-Ereignis).
			const a = t.closest?.("a[href]");
			if (a && host.contains(a)) {
				const href = a.getAttribute("href") || "";
				if (href.startsWith("#")) return;
				e.preventDefault();
				if (isSafeHref(href)) window.open(href, "_blank", "noopener");
				return;
			}

			if (t.dataset?.btail != null) {
				const last = blocks[blocks.length - 1];
				if (last && TEXTY[last.type] && !String(last.text || "").trim()) {
					focusBlock(last.id, 0);
				} else {
					const nb = newBlock("p");
					mutate(() => { blocks.push(nb); });
					focusBlock(nb.id, 0);
				}
				return;
			}

			if (crossSelJust) { crossSelJust = false; return; }
			if (selRange && t.closest?.("[data-blk]")) clearSelection();
		});

		// Markieren über Blockgrenzen: Jeder Block ist ein eigenes contenteditable, native
		// Textauswahl endet an der Grenze. Zieht die Maus in einen anderen Block, wechseln wir in
		// die Blockauswahl (selectBlocks) — Kopieren/Löschen laufen dann über SELECTION_KEYS.
		host.addEventListener("mousedown", (e) => {
			mouseSelFrom = -1;
			if (e.button !== 0) return;
			if (e.target.closest('.blk-gutter, button, input, a, [contenteditable="false"]')) return;
			const over = e.target.closest("[data-blk]");
			if (over) mouseSelFrom = directTopIndex(over.dataset.blk);
		});

		host.addEventListener("mouseover", (e) => {
			if (mouseSelFrom < 0 || !(e.buttons & 1)) return;
			const over = e.target.closest("[data-blk]");
			if (!over) return;
			const idx = directTopIndex(over.dataset.blk);
			if (idx === -1) return;
			if (idx === mouseSelFrom) {
				if (selRange) { clearSelection(); crossSelJust = false; }
				return;
			}
			selAnchor = mouseSelFrom;
			selectBlocks(Math.min(mouseSelFrom, idx), Math.max(mouseSelFrom, idx));
			crossSelJust = true;
		});

		host.addEventListener("dragstart", (e) => {
			const handle = e.target.closest?.("[data-bhandle]");
			if (!handle) { e.preventDefault(); return; }
			dragBid = handle.dataset.bhandle;
			e.dataTransfer.effectAllowed = "move";
			e.dataTransfer.setData("text/plain", dragBid);
		});

		host.addEventListener("dragover", (e) => {
			const types = e.dataTransfer?.types;
			const isFileDrag = types && (types.includes("Files") || types.includes("public.file-url"));
			if (!dragBid && !isFileDrag) return;
			e.preventDefault();
			const over = e.target.closest?.("[data-blk]");
			if (!over) { clearDropMarks(); return; }
			const r = over.getBoundingClientRect();
			const cls = e.clientY < r.top + r.height / 2 ? "drop-above" : "drop-below";
			if (dropMarkEl !== over || !over.classList.contains(cls)) {
				clearDropMarks();
				over.classList.add(cls);
				dropMarkEl = over;
			}
		});

		host.addEventListener("drop", async (e) => {
			e.preventDefault();
			clearDropMarks();
			const over = e.target.closest?.("[data-blk]");
			if (e.dataTransfer.files?.length) {
				let after = over?.dataset.blk;
				for (const f of e.dataTransfer.files) after = await insertFileBlock(f, after);
				dragBid = null;
				return;
			}
			if (!dragBid) return;
			const src = findContext(dragBid);
			dragBid = null;
			if (!over || !src || src.parent) return;
			const dst = findContext(over.dataset.blk);
			if (!dst || dst.parent || dst.block.id === src.block.id) return;
			const r = over.getBoundingClientRect();
			const before = e.clientY < r.top + r.height / 2;
			mutate(() => {
				const [moved] = blocks.splice(src.index, 1);
				let di = blocks.findIndex((x) => x.id === dst.block.id);
				if (!before) di++;
				blocks.splice(di, 0, moved);
			});
		});

		host.addEventListener("dragend", () => { dragBid = null; clearDropMarks(); });

		host.addEventListener("paste", async (e) => {
			const field = e.target.closest?.(FIELD_SEL);
			for (const item of e.clipboardData?.items || []) {
				if (item.kind === "file") {
					const f = item.getAsFile();
					if (!f) continue;
					e.preventDefault();
					const caret = caretInfo();
					await insertFileBlock(f, caret && caret.bid);
					return;
				}
			}
			if (!field) return;
			e.preventDefault();
			const text = e.clipboardData.getData("text/plain") || "";
			if (!text) return;
			if (field.dataset.btext && PASTE_MD_RE.test(text) && text.includes("\n")) {
				const c = findContext(field.dataset.btext);
				if (c) {
					const pasted = parse(text);
					const teile = splitFieldAtCaret(field, c.block.text);
					const last = pasted[pasted.length - 1];
					if (teile.nach) {
						pasted.push(LISTY[c.block.type]
							? { id: uid(), type: c.block.type, indent: c.block.indent || 0, text: teile.nach, ...(c.block.type === "todo" ? { checked: false } : {}) }
							: { id: uid(), type: "p", text: teile.nach });
					}
					field.innerHTML = inlineHtml(teile.vor);
					hydrateInlineMath(field);
					mutate(() => {
						c.block.text = teile.vor;
						c.list.splice(c.index + 1, 0, ...pasted);
						if (!teile.vor.trim() && c.block.type === "p") c.list.splice(c.index, 1);
					});
					if (last) focusBlock(last.id, null);
					return;
				}
			}
			// Verlaufsmarke erst HIER: im Block-Pfad setzt mutate() eine eigene; zwei Marken ließen das
			// erste Strg+Z wirkungslos erscheinen. insertText hält den Caret korrekt.
			checkpoint(true);
			document.execCommand("insertText", false, text);
		});
	}

	function wireGlobal() {
		if (globalWired) return;
		globalWired = true;

		document.addEventListener("click", (e) => {
			const t = e.target;
			if (dispatchClick(t, e, GLOBAL_CLICK_ACTIONS)) return;
			if (!t.closest?.(".blk-menu") && !t.closest?.(".blk-mathpop")) {
				if (mathEdit) commitMathPop();
				else closeMenus();
			}
			if (selRange && host && !host.contains(t)) clearSelection();
		}, true);

		document.addEventListener("keydown", (e) => {
			if (mathEdit && e.target.closest?.(".blk-mathpop")) {
				if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); commitMathPop(); }
				if (e.key === "Escape") { e.preventDefault(); closeMenus(); }
				return;
			}
			// Bereits behandelte Events ignorieren: Sonst löscht derselbe Backspace, der einen
			// Strukturblock gerade ausgewählt hat, ihn im selben Tastendruck (Datenverlust).
			// Erster Backspace wählt aus, erst der zweite löscht.
			if (e.defaultPrevented) return;
			const ae = document.activeElement;
			if (selRange && host && ae && !host.contains(ae)) {
				handleSelectionKeys(e);
				if (e.defaultPrevented) return;
			}
			// Strg+Z/Y wirken IMMER auf den Editor, auch mit Fokus außerhalb (z. B. body nach
			// Blockauswahl). Fremde Eingabefelder (Titel, Suche, Popover) behalten ihr Browser-Undo.
			if ((e.ctrlKey || e.metaKey) && host && document.body.contains(host)) {
				const fremdesFeld = ae && (ae.tagName === "INPUT" || ae.tagName === "TEXTAREA" || (ae.isContentEditable && !host.contains(ae)));
				if (!fremdesFeld && !(ae && host.contains(ae))) {
					const k = (e.key || "").toLowerCase();
					if (k === "z" && !e.shiftKey) { e.preventDefault(); undoRedo(false); return; }
					if (k === "y" || (k === "z" && e.shiftKey)) { e.preventDefault(); undoRedo(true); }
				}
			}
		});

		const flushSave = () => { if (saveTimer) save(true); };
		document.addEventListener("visibilitychange", () => { if (document.hidden) flushSave(); });
		window.addEventListener("pagehide", flushSave);
		window.addEventListener("freeze", flushSave);
	}

	function mount(el, pid) {
		const pg = S.pages[pid];
		if (!el || !pg) return;
		const finish = PERF_PROFILER.start("editor.mount", { pid }, 20);
		try {
			const pageChanged = pid !== pageId;
			if (pageChanged && pageId) {
				if (saveTimer) save(true);
				commitHistory();
			}
			const content = pg.content || "";
			const externallyChanged = !pageChanged && content !== lastSaved && !histPending && !ownPending.has(pid);
			host = el;
			host.classList.add("block-editor");
			if (pageChanged || externallyChanged || !blocks.length) {
				if (pageChanged) {
					clearSelection();
					closeMenus();
					touchHistoryPage(pid);
				}
				pageId = pid;
				blocks = parse(content);
				if (pg.pdfId) {
					const filtered = blocks.filter((b) => !isPdfDuplicateBlock(b, pg));
					if (filtered.length !== blocks.length) blocks = filtered.length ? filtered : [newBlock("p")];
				}
				bustCtxIdx();
				lastSaved = content;
				histState = snapshotJson();
				histPending = false;
			}
			render();
			wire();
			wireGlobal();
			attachOutline(host);
			wireSelBar({ wrapSelection, hasOpenMenu: () => !!(slash || linkMenu || mathEdit) });
			if (pageChanged) hideSelBar();
		} finally {
			finish();
		}
	}

	return { mount, undoRedo };
})();

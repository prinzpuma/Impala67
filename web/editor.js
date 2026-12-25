"use strict";
import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { BUS } from "./event-bus.js";
import { DB } from "./db.js";
import { RAG } from "./rag.js";
import { HEFT } from "./heft.js";
import { PDFS } from "./pdfs.js";
import { CORE } from "./rust-core.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { pageIcon } from "./icons.js";
import {
	parse as parseMarkdown,
	serialize as serializeMarkdown,
	serializeBlock,
	keepIds,
	FENCE,
	LISTY,
	TEXTY,
	mimeFromName,
	plainTextOf,
	shortcutType,
	turnIntoBlock,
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
	visibleOffset,
	caretAfterInline,
	keepCaretVisible,
	caretOnEdgeLine,
	caretX,
	scrollRectIntoView as scrollRectIn,
	FIELD_SEL,
} from "./editor-inline.js";
import { createBlockKeys, plainVertical } from "./editor-keys.js";
import { diagramLang, renderDiagram } from "./diagram.js";
import { blockHtml, codeHtml, fileViewHtml, fileErrorHtml, markShortColumns } from "./editor-html.js";

// Block-Editor (Notion-Stil). Wahrheit ist `blocks` (Blockobjekte); gespeichert wird Markdown
// über STATE.dispatch("pageUpdate", { viaEditor: true }). Jeder Block ist ein eigenes
// contenteditable. Undo/Redo ist app-eigen, NIE die Browser-History: Verlauf und Tastenregeln
// (Enter, Rücktaste, Entf, Tab, Verschieben …) stehen im Kern (EditSession, core/impala-markdown).
export const EDITOR = (() => {
	const TYPING_PAUSE = 700; // ms, wie TYPING_PAUSE_MS im Kern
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
	let linkMenuPending = null; // noch nicht ausgeführte Suche des Link-Menüs
	let menuDismissed = ""; // per Esc geschlossenes Menü („bid:art:start“), bis der Auslöser wechselt
	let previewTimer = 0;
	let dragBid = null;
	let dropMarkEl = null;
	let mouseSelFrom = -1;
	let crossSelJust = false; // Klick direkt nach Cross-Block-Drag darf die Auswahl nicht löschen
	let composing = false; // IME aktiv → keine Live-Transformationen
	let compositionEndAt = -Infinity;
	let selRange = null; // Blockauswahl { from, to } (Indizes in blocks) samt IDs { first, last }
	let selAnchor = null;
	let ctrlAArmed = false; // zweistufiges Strg+A wie in Notion
	let lastColor = "bg:yellow"; // Strg+Shift+H = letzte Farbe erneut
	let saveTimer = 0;
	// Fehlgeschlagene Speicherungen in Folge (z. B. Speicher voll): Solange ist der Text hier der einzige Stand.
	let saveFails = 0;
	let foreignTimer = 0; // fremde Änderung nachholen, siehe mount()
	// Stand, den der Editor selbst zuletzt geschrieben hat: unterscheidet EXTERNE Änderungen (Sync)
	// von eigenen, ohne bei jedem Render die Seite zu serialisieren.
	let lastSaved = "";
	// Ausgangsstand für das Speichern: Weicht der gespeicherte Text davon ab, kam etwas Fremdes dazu, und der
	// Kern führt zusammen. Eigenes Objekt je geladenem Stand, weil Speichern über Seitenwechsel hinweg läuft.
	let source = { base: "" };
	let session = null; // EditSession der offenen Seite
	let sent = []; // JSON je oberstem Block, wie ihn die Sitzung kennt
	let typedAt = -Infinity; // letzte Texteingabe, solange ihr Verlaufsschritt offen ist
	let globalWired = false;
	// PERF: Blockzugriff über Index statt Baumsuche — findContext lief bei JEDEM Tastendruck
	// mehrfach rekursiv durch den ganzen Baum (Haupt-Ruckeln auf langen Seiten). Tippen ändert
	// die Struktur nicht; mutate() verwirft den Index und sucht währenddessen direkt (ctxLive).
	let ctxIdx = null;
	let ctxLive = true;
	let morphTpl = null;
	let scratchDiv = null;

	const ownPending = new Map(); // pageId → { n: Zahl eigener, noch nicht angewandter pageUpdate-Dispatches, content: jüngster Stand, source }
	const sessions = new Map(); // pageId → EditSession, zuletzt geöffnete am Ende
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

	// Sitzung der Seite öffnen; ein früherer Verlauf dieser Seite bleibt.
	function openSession(pid) {
		sent = blocks.map((b) => JSON.stringify(b));
		session = sessions.get(pid) || null;
		sessions.delete(pid);
		if (session) session.replace(`[${sent}]`);
		else session = new CORE.EditSession(`[${sent}]`);
		sessions.set(pid, session);
		typedAt = -Infinity;
		for (const [old, unused] of sessions) {
			if (sessions.size <= HISTORY_PAGES) break;
			sessions.delete(old);
			unused.free();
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
	// Genau EIN Seitenscroller (.page-scroll); niemals #blockEditor oder einen Vorfahr bewegen.
	const scrollRoot = () => host && (host.closest(".page-scroll") || host);

	const scrollRectIntoView = (rect, pad) => scrollRectIn(scrollRoot(), rect, pad);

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
		keepCaretVisible(field);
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
	// Das Feld weicht ab jetzt vom gemerkten Markup ab (getippt oder von Hand gemalt). Ohne das hielte
	// patchBlocks den Block nach „Rückgängig“ für unverändert und ließe die alte Anzeige stehen.
	function forgetHtml(node) {
		while (node && node.parentNode !== host) node = node.parentNode;
		if (node) node._edHtml = null;
	}

	function paintTextField(bid, text, offset, refocus = true) {
		const field = fieldOf(bid, "text");
		if (!field) return false;
		forgetHtml(field);
		field.innerHTML = inlineHtml(text);
		hydrateInlineMath(field);
		if (refocus) setCaret(field, visibleOffset(text, offset));
		return true;
	}

	const viewState = () => JSON.stringify({ focus: caretInfo(), scrollTop: scrollRoot()?.scrollTop || 0 });

	function send(from, removed, fresh, typing, view) {
		const len = sent.length;
		sent.splice(from, removed, ...fresh);
		// Passt der Stand nicht (dürfte nie vorkommen), gilt der des Editors.
		if (!session.splice(len, from, removed, `[${fresh}]`, typing, performance.now(), view)) session.replace(`[${sent}]`);
		typedAt = typing ? performance.now() : -Infinity;
	}

	// Alle Änderungen am Modell an die Sitzung melden. `view` = Caret und Scrollstand davor.
	function report(typing, view) {
		const next = blocks.map((b) => JSON.stringify(b));
		const min = Math.min(next.length, sent.length);
		let from = 0;
		while (from < min && next[from] === sent[from]) from++;
		let end = 0;
		while (end < min - from && next[next.length - 1 - end] === sent[sent.length - 1 - end]) end++;
		const removed = sent.length - end - from;
		if (removed || next.length - end > from) send(from, removed, next.slice(from, next.length - end), typing, view ?? viewState());
	}

	// PERF: Beim Tippen nur den einen Block vergleichen, nicht die ganze Seite.
	function reportTyping(bid) {
		const i = topIndexOf(bid);
		if (i < 0 || blocks.length !== sent.length) { report(true); return; }
		const json = JSON.stringify(blocks[i]);
		if (json === sent[i]) return;
		const continues = performance.now() - typedAt < TYPING_PAUSE;
		send(i, 1, [json], true, continues ? "" : viewState());
	}

	function settleTyping() {
		typedAt = -Infinity;
		session?.settle();
	}

	function applyPatch({ from, removed, blocks: fresh }) {
		blocks.splice(from, removed, ...fresh);
		sent.splice(from, removed, ...fresh.map((b) => JSON.stringify(b)));
		bustCtxIdx();
	}

	function moveCaret({ id, at, offset }) {
		const b = findBlock(id);
		if (!b) return;
		if (at === "join" && focusBoundary(host.querySelector("[data-caret-boundary]"))) return;
		if (at === "inside") focusNeighbor(b, -1);
		else if (at === "select") {
			if (selectTopOf(b)) document.activeElement?.closest?.(FIELD_SEL)?.blur();
		} else focusBlock(id, at === "offset" ? offset : null, at === "summary" ? "summary" : focusKindOf(b.type));
	}

	// Befehl im Kern ausführen ({ op, id, … }, siehe EditCommand in core/impala-markdown/src/ops.rs).
	// Danach sind Blockobjekte von vorher veraltet. Liefert true, wenn sich etwas geändert hat.
	function command(cmd, caret = true) {
		const view = viewState();
		report(false, view);
		const field = document.activeElement?.closest?.("[data-btext]");
		const bid = field && host.contains(field) ? field.dataset.btext : null;
		const textBefore = bid && findBlock(bid)?.text;
		const { patch, focus } = session.run(JSON.stringify(cmd), uid, performance.now(), view);
		if (patch) {
			applyPatch(patch);
			typedAt = -Infinity;
			// Nahtstelle als DOM-Grenze statt Zahl: <br>, Links und KaTeX-Chips haben im DOM andere
			// Längen als im gespeicherten Text.
			let boundary = null;
			if (caret && focus?.at === "join") {
				const text = findBlock(focus.id).text;
				boundary = { bid: focus.id, before: text.slice(0, focus.offset), after: text.slice(focus.offset) };
			}
			// Das fokussierte Feld lässt der DOM-Abgleich unangetastet. Ohne Neumalen schriebe das nächste
			// Tippen den alten Feldinhalt zurück ins Modell.
			const b = bid && findBlock(bid);
			if (b && b.text !== textBefore) {
				field.innerHTML = boundary?.bid === bid
					? `${inlineHtml(boundary.before)}<span data-caret-boundary="1"></span>${inlineHtml(boundary.after)}`
					: inlineHtml(b.text || "");
				hydrateInlineMath(field);
			}
			render({ boundary });
			save();
		}
		if (caret && focus) moveCaret(focus);
		return !!patch;
	}

	function undoRedo(redo) {
		const root = scrollRoot();
		const view = viewState();
		report(false, view);
		const step = session.step(redo, view);
		if (!step) {
			U.toast(redo ? "Nichts zu wiederholen" : "Nichts rückgängig zu machen");
			return;
		}
		const { focus, scrollTop } = JSON.parse(step.meta || "{}");
		applyPatch(step.patch);
		typedAt = -Infinity;
		selRange = null;
		selAnchor = null;
		const active = document.activeElement;
		if (active && host?.contains(active) && typeof active.blur === "function") active.blur();
		render();
		if (focus) focusBlock(focus.bid, focus.offset, focus.kind, focus.cell);
		// Scroll NACH dem Fokus wiederherstellen, sonst zieht focus den Viewport an den Anfang.
		if (root && typeof scrollTop === "number") {
			root.scrollTop = scrollTop;
			requestAnimationFrame(() => { root.scrollTop = scrollTop; });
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
			// Sicherheitsnetz: Was noch nicht gemeldet ist, darf beim Speichern nicht fehlen.
			report(true);
			const content = PERF_PROFILER.measure("editor.serialize", () => session.serialize(), { blocks: blocks.length }, 15);
			lastSaved = content;
			const pid = pageId;
			const pending = ownPending.get(pid);
			// Läuft noch ein Speichern, zählt dessen Stand: Eine eben zurückgenommene Änderung gälte sonst als
			// „nichts zu tun“, und der ältere Stand bliebe gespeichert.
			if (content === (pending ? pending.content : pg.content)) return;
			const from = source;
			let base;
			ownPending.set(pid, { n: (pending?.n || 0) + 1, content, source: from });
			STATE.dispatchBuilt((core) => {
				base = from.base;
				const events = JSON.parse(core.pageSave(pid, content, base, U.uid()));
				from.base = content;
				if (events.some(([type]) => type === "pageCreate")) U.toast("Zeitgleich geändert: Die andere Fassung liegt als „⚠ Konflikt“ neben der Seite.");
				return events.map(([type, payload]) => [type, type === "pageUpdate" ? { ...payload, viaEditor: true } : payload]);
			}).then(() => {
				saveFails = 0;
				// Mit Fremdem zusammengeführt: nach der Tipp-Pause anzeigen.
				if (pageId === pid && host?.isConnected && S.pages[pid] && (S.pages[pid].content || "") !== content) mount(host, pid);
			}, () => {
				if (base !== undefined) from.base = base;
				// Die Meldung zeigt dispatch. Hier begrenzt nachholen, sonst fehlte der Text bis zum nächsten Tippen.
				if (pageId !== pid || ++saveFails > 3 || saveTimer) return;
				saveTimer = setTimeout(() => { saveTimer = 0; run(); }, 3000 * saveFails);
			}).finally(() => {
				const p = ownPending.get(pid);
				if (p && --p.n <= 0) ownPending.delete(pid);
			});
			RAG.queuePage(pid);
		};
		if (now) run();
		else saveTimer = setTimeout(() => { saveTimer = 0; run(); }, 450);
	}

	// Die eine Klammer für Änderungen, die der Editor selbst am Modell vornimmt (Befehle: command()).
	// `soft`: zählt wie Tippen, mehrere kurz nacheinander sind ein Verlaufsschritt.
	function mutate(fn, opts) {
		const view = viewState();
		ctxLive = false;
		try {
			fn();
		} finally {
			bustCtxIdx();
			ctxLive = true;
		}
		report(!!opts?.soft, view);
		if (!opts?.noRender) render();
		save(!!opts?.saveNow);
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
			// Nur derselbe Name wie die Seite: Ein Teilstring (oder leerer Name „.pdf“) entfernte sonst
			// andere Dateien dieser Seite aus dem Modell, und das nächste Speichern löschte sie.
			const name = b.name ? b.name.replace(PDF_EXT_RE, "").trim().toLowerCase() : "";
			if (name && pg.title && pg.title.trim().toLowerCase() === name) return true;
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
	const numberBlocks = () => new Map(Object.entries(session.listNumbers()));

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
			sent = blocks.map((b) => JSON.stringify(b));
			session.replace(`[${sent}]`); // kein Verlaufsschritt
		}
		// PDF-Doppelblöcke filtert mount() schon aus dem Modell (ein zweiter Filter hier machte später
		// eingefügte unsichtbar, gespeichert wurden sie trotzdem).
		const rc = { listNums: numberBlocks(), boundary: opts?.boundary || null, diagramEdit };
		// Inline-Markdown aller Blöcke in EINEM Kern-Aufruf vorwärmen (siehe editor-inline.js).
		const texts = [];
		const collectTexts = (bs) => {
			for (const b of bs) {
				if (b.text) texts.push(b.text);
				if (b.summary) texts.push(b.summary);
				if (b.children) collectTexts(b.children);
				if (b.columns) b.columns.forEach(collectTexts);
			}
		};
		collectTexts(blocks);
		prefetchInline(texts);
		const parts = blocks.map((b) => [b.id, blockHtml(b, false, rc)]);
		const kids = childPagesHtml();
		if (kids) parts.push(["childpages", kids]);
		parts.push(["tail", '<div class="blk-tail" data-key="tail" data-btail="1"></div>']);
		patchBlocks(parts);
		hydrate();
		followSelection();
		applySelectionClasses();
		finish();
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
			const alt = img._missingAlt ?? img.alt;
			const u = await DB.blobUrl(legacyId || src, "image/png");
			img._missingAlt = u ? null : alt;
			if (u) { img.src = u; img.alt = alt; }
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
				if (!rec) { fig._missing = true; fig.innerHTML = fileErrorHtml(`Datei fehlt: ${esc(name || src)}`); return; }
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

	// Der Sync lädt Dateien erst nach der Notiz: „fehlt“ gilt nur, bis er fertig ist.
	BUS.on("ui:files-arrived", () => {
		if (!host?.isConnected) return;
		for (const el of host.querySelectorAll("[data-hydrated]")) {
			if (el._missingAlt == null && !el._missing) continue;
			delete el._missing;
			delete el.dataset.hydrated;
		}
		hydrate();
	});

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
		host.querySelectorAll(".blk-table").forEach(markShortColumns);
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
		const lo = Math.min(from, to), hi = Math.max(from, to);
		selRange = { from: lo, to: hi, first: blocks[lo]?.id, last: blocks[hi]?.id };
		if (selAnchor == null) selAnchor = from;
		window.getSelection()?.removeAllRanges();
		applySelectionClasses();
		const erster = blocks[selRange.from];
		const el = erster && host?.querySelector(`.blk[data-blk="${erster.id}"]`);
		if (el) scrollRectIntoView(el.getBoundingClientRect(), 8);
	}

	// Kommen über der Auswahl Blöcke dazu oder fallen weg (Sync, Blockmenü, Ziehen), wandert sie mit ihren
	// Blöcken mit. Mit den alten Indizes träfe Entf sonst fremde Blöcke.
	function followSelection() {
		if (!selRange) return;
		const from = blocks.findIndex((b) => b.id === selRange.first);
		const to = blocks.findIndex((b) => b.id === selRange.last);
		if (from < 0 || to - from !== selRange.to - selRange.from) {
			selRange = null;
			selAnchor = null;
			return;
		}
		selAnchor += from - selRange.from;
		selRange.from = from;
		selRange.to = to;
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
		input.onchange = () => insertFiles(input.files, bid);
		input.click();
	}

	// EINE Funktion für ALLE Uploads: Bilder → Bildblock, alles andere → Dateiblock. Liefert die
	// neue ID, damit sich mehrere Dateien der Reihe nach anhängen.
	// Mehrere Dateien gehören zur Seite, auf der das Einfügen begann (Seitenwechsel beendet es).
	async function insertFiles(files, after) {
		const pid = pageId;
		for (const file of [...(files || [])]) if (pageId === pid) after = await insertFileBlock(file, after);
	}

	async function insertFileBlock(file, afterBid) {
		const pid = pageId;
		const isImg = (file.type || mimeFromName(file.name)).startsWith("image/");
		const isPdf = file.type === "application/pdf" || PDF_EXT_RE.test(file.name);
		const mime = file.type || (isPdf ? "application/pdf" : mimeFromName(file.name));
		const buf = await U.readAsBuffer(file);
		const blobId = (isImg ? "img:" : "file:") + uid();
		await DB.putBlob(blobId, buf, { type: mime, name: file.name });
		if (isPdf) {
			try {
				const { text, numPages } = await PDFS.extractText(buf.slice(0));
				if (text) await DB.putBlob(`pdftext:${blobId}`, new TextEncoder().encode(text).buffer, { name: `${file.name}.txt`, type: "text/plain", pages: numPages });
			} catch (e) {
				console.warn("PDF-Textextraktion fehlgeschlagen:", e);
			}
		}
		// Während des Einlesens (große PDFs) die Seite gewechselt: nicht in die falsche Seite schreiben.
		if (pageId !== pid) {
			U.toast(`„${file.name}“ nicht eingefügt – Seite wurde gewechselt`, "error");
			return null;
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

	// Regeln im Kern (turn_into): Text, Haken, Einzug und Farben bleiben; Tabellen/Toggles geben ihren
	// Klartext ab, Code/Tabelle/Bild werden als Ganzes Kind eines neuen Toggles/Callouts. Das Objekt
	// selbst bleibt (Aufrufer halten Verweise darauf).
	function turnInto(b, kind) {
		if (b.type === kind) return;
		const conv = turnIntoBlock(b, kind);
		dropKeys(b, Object.keys(b));
		Object.assign(b, conv);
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

	const triggerKey = (bid, kind, start) => bid + ":" + kind + ":" + start;

	function runLinkMenuPending() {
		clearTimeout(linkMenuTimer);
		const run = linkMenuPending;
		linkMenuPending = null;
		run?.();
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
		const key = trigger ? triggerKey(bid, trigger.kind, upto.length - trigger.query.length) : "";
		if (menuDismissed !== key) menuDismissed = "";
		else if (key) return false;

		if (trigger?.kind === "slash") {
			openSlash(bid, trigger.query, upto.length);
			return false;
		}
		if (slash) closeMenus();

		// [[ Link-Menü: erstes Öffnen sofort, Suche beim Weitertippen 80 ms gebündelt. Der Guard im
		// Timer verhindert ein Wiederöffnen nach closeMenus().
		if (trigger?.kind === "link") {
			clearTimeout(linkMenuTimer);
			linkMenuPending = null;
			if (!linkMenu) openLinkMenu(bid, trigger.query, upto.length);
			else {
				linkMenuPending = () => { if (linkMenu) openLinkMenu(bid, trigger.query, upto.length); };
				linkMenuTimer = setTimeout(runLinkMenuPending, 80);
			}
			return false;
		}
		if (linkMenu) {
			clearTimeout(linkMenuTimer);
			linkMenuPending = null;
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
		// Nur „```sprache“ als GANZER Blocktext mit Caret am Ende. Vorher reichte startsWith: drei
		// Backticks vor bestehendem Text machten ihn zur „Sprache“ und der Text war weg.
		if (upto === text && text.startsWith(FENCE) && !/[\s\x60]/.test(text.slice(3))) {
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
		const view = viewState();
		writeFieldModel(caret.kind, caret.bid, caret.cell, next);
		report(false, view);
		forgetHtml(field);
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
		// Ohne Markierung bleibt Strg+K das Befehls-Menü (shortcuts.js).
		k: { run: () => { const url = prompt("Link-Adresse:"); if (url) wrapSelection("[", `](${url})`); }, when: () => !window.getSelection()?.isCollapsed },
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
		if (plainVertical(e)) {
			const b = findBlock(bid);
			const caret = caretInfo();
			const d = e.key === "ArrowUp" ? -1 : 1;
			// Sichtlänge statt Markdown-Länge: bei **fett** im Titel kam ↓ sonst nie heraus.
			const edge = d < 0
				? (caret && caret.offset === 0) || caretOnEdgeLine(field, -1)
				: (caret && caret.offset >= visibleLength(field)) || caretOnEdgeLine(field, 1);
			if (edge) {
				const c = findContext(bid);
				const x = caretX();
				if (d > 0 && b?.open && b.children?.length) {
					e.preventDefault();
					focusNeighbor(b.children[0], 1, x);
					return true;
				}
				const neighbor = c && c.list[c.index + d];
				if (neighbor) {
					e.preventDefault();
					focusNeighbor(neighbor, d, x);
					return true;
				}
			}
		}
		return false;
	}

	function onKeydown(e) {
		// IME-Eingabe (Japanisch, Chinesisch, Tottasten): Das Enter, das die Komposition bestätigt,
		// gehört ihr, nicht dem Editor (sonst Blockteilung mitten im Wort). Safari schickt es erst
		// NACH compositionend, mit keyCode 229 – daher der kurze Zeitvergleich statt jedes 229.
		if (e.isComposing || (e.keyCode === 229 && e.timeStamp - compositionEndAt < 100)) return;
		const field = e.target.closest?.(FIELD_SEL);
		const mod = e.ctrlKey || e.metaKey;
		const menuKey = e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Enter" || e.key === "Tab" || e.key === "Escape";
		// Schnell „[[Proj“ + Enter: die 80-ms-Suche erst nachholen, sonst greift der alte Treffer und
		// der letzte Buchstabe bliebe hinter dem Link stehen.
		if (menuKey && linkMenuPending) runLinkMenuPending();
		const menu = slash || linkMenu;
		// Ohne Treffer gehören Enter/Tab wieder dem Text.
		if (menu && !menu.items.length && (e.key === "Enter" || e.key === "Tab")) closeMenus();
		else if (menu && menuKey) {
			e.preventDefault();
			if (e.key === "Escape") {
				// Weitertippen am selben „/…“ bzw. „[[…“ öffnet das Menü nicht gleich wieder.
				menuDismissed = slash ? triggerKey(slash.bid, "slash", slash.end - slash.len + 1) : triggerKey(linkMenu.bid, "link", linkMenu.start);
				closeMenus();
				return;
			}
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
			// Code ist reiner Text: Strg+B/I/… schrieben sonst „**“ in den Quelltext.
			if (field.dataset.bcode) return;
			if (inline.wrap) wrapSelection(...inline.wrap);
			else inline.run();
			return;
		}

		const bid = caret?.bid;
		const c = bid && findContext(bid);

		if (mod && !e.shiftKey && keyLow === "d" && c) {
			e.preventDefault();
			command({ op: "duplicate", id: bid });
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
			if (command({ op: "move", id: bid, delta: e.key === "ArrowUp" ? -1 : 1 })) focusBlock(bid, caret.offset, caret.kind, caret.cell);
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
		command,
		focusBlock,
		findBlock,
		findContext,
		turnInto,
		newBlock,
		selectTopOf,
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
			closeMenus();
			command({ op: "duplicate", id: el.dataset.bdup });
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
			closeMenus();
			command({ op: "delete", id: el.dataset.bdel }, false);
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
			compositionEndAt = e.timeStamp;
			const field = e.target.closest?.(FIELD_SEL);
			if (field) { reportTyping(syncFieldToModel(field)); save(); }
		});

		host.addEventListener("input", (e) => {
			forgetHtml(e.target);
			if (composing) return;
			const field = e.target.closest?.(FIELD_SEL);
			if (!field) return;
			reportTyping(syncFieldToModel(field));
			// Nach dem letzten gelöschten Zeichen bleibt ein <br>: :empty greift dann nicht und der
			// Platzhalter („To-do“, „Liste“ …) fehlt.
			if (field.childNodes.length === 1 && field.firstChild.nodeName === "BR") {
				field.textContent = "";
				setCaret(field, 0);
			}
			handleLiveTriggers(field, e);
			if (field.dataset.bcode) previewDiagram(field.dataset.bcode);
			// Tippen rendert nicht neu: wird eine kurze Spalte lang, muss sie wieder umbrechen dürfen.
			if (field.dataset.bcell) markShortColumns(field.closest(".blk-table"));
			save();
		});

		host.addEventListener("keydown", onKeydown);

		host.addEventListener("focusout", (e) => {
			// Manche Browser melden kein compositionend, wenn der Fokus mitten in der IME-Eingabe
			// wechselt: dann blieb `composing` hängen und keine Eingabe wurde mehr gespeichert.
			if (composing) {
				composing = false;
				const field = e.target.closest?.(FIELD_SEL);
				if (field) { reportTyping(syncFieldToModel(field)); save(); }
			}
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
			settleTyping();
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
				dragBid = null;
				await insertFiles(e.dataTransfer.files, over?.dataset.blk);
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
			command({ op: "place", id: src.block.id, before: before ? dst.block.id : blocks[dst.index + 1]?.id ?? null });
		});

		host.addEventListener("dragend", () => { dragBid = null; clearDropMarks(); });

		host.addEventListener("paste", async (e) => {
			const field = e.target.closest?.(FIELD_SEL);
			// Alle eingefügten Dateien der Reihe nach (vorher nur die erste).
			const files = [...(e.clipboardData?.items || [])].filter((item) => item.kind === "file").map((item) => item.getAsFile()).filter(Boolean);
			if (files.length && !(field && U.isRichTextPaste(e.clipboardData))) {
				e.preventDefault();
				await insertFiles(files, caretInfo()?.bid);
				return;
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
			// Einfügen ist ein eigener Schritt, nicht Teil des Tippens davor oder danach. Gemeldet wird es
			// im input-Handler; insertText hält den Caret korrekt.
			settleTyping();
			document.execCommand("insertText", false, text);
			reportTyping(syncFieldToModel(field));
			settleTyping();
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
			// Fremde Eingabefelder (Titel, Suche, Popover) behalten ihre Tasten: Rücktaste im Titel
			// darf keine noch ausgewählten Blöcke löschen.
			const fremdesFeld = ae && (ae.tagName === "INPUT" || ae.tagName === "TEXTAREA" || ae.tagName === "SELECT" || (ae.isContentEditable && !host?.contains(ae)));
			if (selRange && host && ae && !host.contains(ae) && !fremdesFeld) {
				handleSelectionKeys(e);
				if (e.defaultPrevented) return;
			}
			// Strg+Z/Y wirken IMMER auf den Editor, auch mit Fokus außerhalb (z. B. body nach
			// Blockauswahl). Fremde Eingabefelder behalten ihr Browser-Undo.
			if ((e.ctrlKey || e.metaKey) && host && document.body.contains(host)) {
				if (!fremdesFeld && !(ae && host.contains(ae))) {
					const k = (e.key || "").toLowerCase();
					if (k === "z" && !e.shiftKey) { e.preventDefault(); undoRedo(false); return; }
					if (k === "y" || (k === "z" && e.shiftKey)) { e.preventDefault(); undoRedo(true); }
				}
			}
		});

		const flushSave = () => { if (saveTimer || saveFails) save(true); };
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
				if (saveTimer || saveFails) save(true);
				saveFails = 0;
				settleTyping();
			}
			// Zurück auf der Seite, während ihr letztes Speichern noch läuft: mit dessen Stand weiterarbeiten.
			// S.pages hält noch den davor; das nächste Tippen hätte die letzten Eingaben überschrieben.
			const content = (pageChanged ? ownPending.get(pid)?.content : null) ?? (pg.content || "");
			const foreign = !pageChanged && content !== lastSaved;
			const busy = performance.now() - typedAt < TYPING_PAUSE || ownPending.has(pid) || saveFails > 0;
			const externallyChanged = foreign && !busy;
			clearTimeout(foreignTimer);
			// Nur die Tipp-Pause oder ein laufendes Speichern hält auf: später erneut prüfen. Sonst bliebe die
			// fremde Änderung unsichtbar und das nächste Tippen überschriebe sie. Ungespeichertes
			// führt das Speichern mit ihr zusammen.
			if (foreign && busy && !saveTimer && !saveFails) {
				foreignTimer = setTimeout(() => {
					if (host === el && el.isConnected && pageId === pid && S.pages[pid] && (S.pages[pid].content || "") !== lastSaved) mount(el, pid);
				}, TYPING_PAUSE);
			}
			host = el;
			host.classList.add("block-editor");
			if (pageChanged || externallyChanged || !blocks.length) {
				if (pageChanged) {
					clearSelection();
					closeMenus();
				}
				pageId = pid;
				blocks = pageChanged || !blocks.length ? parse(content) : keepIds(blocks, parse(content));
				if (pg.pdfId) {
					const filtered = blocks.filter((b) => !isPdfDuplicateBlock(b, pg));
					if (filtered.length !== blocks.length) blocks = filtered.length ? filtered : [newBlock("p")];
				}
				bustCtxIdx();
				lastSaved = content;
				source = (pageChanged && ownPending.get(pid)?.source) || { base: content };
				openSession(pid);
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

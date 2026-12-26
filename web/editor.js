"use strict";
import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { RAG } from "./rag.js";
import { CORE } from "./rust-core.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { pageIcon } from "./icons.js";
import {
	parse as parseMarkdown,
	keepIds,
	TEXTY,
	turnIntoBlock,
	wrapMarkers,
} from "./editor-markdown.js";
import {
	initEditorMenus,
	closeMenus,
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
	hydrateInlineMath,
	visibleLength,
	isSafeHref,
	caretInfo,
	setCaret,
	visibleOffset,
	keepCaretVisible,
	scrollRectIntoView as scrollRectIn,
	FIELD_SEL,
} from "./editor-inline.js";
import { createBlockKeys } from "./editor-keys.js";
import { blockHtml, markShortColumns } from "./editor-html.js";
import { createEditorSelection } from "./editor-selection.js";
import { createEditorMedia } from "./editor-media.js";
import { createEditorActions } from "./editor-actions.js";

// Block-Editor (Notion-Stil). Wahrheit ist `blocks` (Blockobjekte); gespeichert wird Markdown
// über STATE.dispatch("pageUpdate", { viaEditor: true }). Jeder Block ist ein eigenes
// contenteditable. Undo/Redo ist app-eigen, NIE die Browser-History: Verlauf und Tastenregeln
// (Enter, Rücktaste, Entf, Tab, Verschieben …) stehen im Kern (EditSession, core/impala-markdown).
export const EDITOR = (() => {
	const TYPING_PAUSE = 700; // ms, wie TYPING_PAUSE_MS im Kern
	// Verlauf nur für die letzten HISTORY_PAGES Seiten — vorher wuchs der Speicher in langen
	// Sitzungen unbegrenzt (Schnappschüsse JEDER geöffneten Seite).
	const HISTORY_PAGES = 3;

	let host = null;
	let pageId = null;
	let blocks = [];
	let composing = false; // IME aktiv → keine Live-Transformationen
	let compositionEndAt = -Infinity;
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
			if (selection.hasRange()) selection.clear();
			setCaret(field, offset);
			return;
		}
		// Nicht-Text-Block (Bild, Trennlinie …) → äußersten Top-Level-Block auswählen.
		const c = findContext(bid);
		if (c) selection.selectTopOf(c.block);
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
			if (selection.selectTopOf(b)) document.activeElement?.closest?.(FIELD_SEL)?.blur();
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
		selection.reset();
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
		const rc = { listNums: numberBlocks(), boundary: opts?.boundary || null, diagramEdit: media.diagramEdit };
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
		media.hydrate();
		selection.follow();
		selection.applyClasses();
		finish();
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

	function tryInlineShortcut(keyLow, e, field) {
		const inline = INLINE_SHORTCUTS[(e.shiftKey ? "shift+" : "") + keyLow];
		if (!inline || (inline.when && !inline.when())) return false;
		e.preventDefault();
		// Code ist reiner Text: Strg+B/I/… schrieben sonst „**“ in den Quelltext.
		if (field.dataset.bcode) return true;
		if (inline.wrap) wrapSelection(...inline.wrap);
		else inline.run();
		return true;
	}

	const media = createEditorMedia({
		getHost: () => host,
		getPageId: () => pageId,
		getBlocks: () => blocks,
		findBlock,
		findContext,
		fieldOf,
		focusBlock,
		mutate,
		render,
		parse,
		reportTyping,
		syncFieldToModel,
		settleTyping,
		uid,
	});

	const selection = createEditorSelection({
		getHost: () => host,
		getBlocks: () => blocks,
		topIndexOf,
		directTopIndex,
		findBlock,
		focusBlock,
		focusNeighbor: (...args) => focusNeighbor(...args),
		mutate,
		cloneBlock,
		scrollRectIntoView,
	});

	initEditorMenus({
		getHost: () => host,
		getPageId: () => pageId,
		fieldOf,
		findBlock,
		findContext,
		mutate,
		paintTextField,
		pickFile: (bid, accept) => media.pickFile(bid, accept),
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
		selectTopOf: (b) => selection.selectTopOf(b),
	});

	const actions = createEditorActions({
		getPageId: () => pageId,
		getBlocks: () => blocks,
		isComposing: () => composing,
		getCompositionEndAt: () => compositionEndAt,
		getScratch,
		findBlock,
		findContext,
		newBlock,
		turnInto,
		mutate,
		command,
		undoRedo,
		focusBlock,
		focusNeighbor,
		handleTableKeys,
		handleCodeKeys,
		handleTextBlockKeys,
		paintTextField,
		focusKindOf,
		tryInlineShortcut,
		selection,
		editDiagram: (bid) => media.editDiagram(bid),
		downloadFile: (bid) => media.downloadFile(bid),
		insertFiles: (files, after) => media.insertFiles(files, after),
		uid,
	});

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
			actions.handleLiveTriggers(field, e);
			if (field.dataset.bcode) media.previewDiagram(field.dataset.bcode);
			// Tippen rendert nicht neu: wird eine kurze Spalte lang, muss sie wieder umbrechen dürfen.
			if (field.dataset.bcell) markShortColumns(field.closest(".blk-table"));
			save();
		});

		host.addEventListener("keydown", actions.onKeydown);

		host.addEventListener("focusout", (e) => {
			// Manche Browser melden kein compositionend, wenn der Fokus mitten in der IME-Eingabe
			// wechselt: dann blieb `composing` hängen und keine Eingabe wurde mehr gespeichert.
			if (composing) {
				composing = false;
				const field = e.target.closest?.(FIELD_SEL);
				if (field) { reportTyping(syncFieldToModel(field)); save(); }
			}
			const code = e.target.closest?.("[data-bcode]");
			if (code) media.handleCodeFocusout(code);
			settleTyping();
		});

		host.addEventListener("click", (e) => {
			const t = e.target;
			if (actions.dispatchBlockClick(t, e)) return;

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

			if (selection.consumeCrossSelClick()) return;
			if (selection.hasRange() && t.closest?.("[data-blk]")) selection.clear();
		});

		selection.wireMouseSelection(host);
		actions.wireDragAndDrop(host);
		host.addEventListener("paste", media.handlePaste);
	}

	function wireGlobal() {
		if (globalWired) return;
		globalWired = true;

		document.addEventListener("click", (e) => {
			const t = e.target;
			if (actions.dispatchGlobalClick(t, e)) return;
			if (!t.closest?.(".blk-menu") && !t.closest?.(".blk-mathpop")) {
				if (mathEdit) commitMathPop();
				else closeMenus();
			}
			if (selection.hasRange() && host && !host.contains(t)) selection.clear();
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
			if (selection.hasRange() && host && ae && !host.contains(ae) && !fremdesFeld) {
				selection.handleKeys(e);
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
					selection.clear();
					closeMenus();
				}
				pageId = pid;
				blocks = pageChanged || !blocks.length ? parse(content) : keepIds(blocks, parse(content));
				if (pg.pdfId) {
					const filtered = blocks.filter((b) => !media.isPdfDuplicateBlock(b, pg));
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

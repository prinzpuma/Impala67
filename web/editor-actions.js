"use strict";

// Klick- und Tasten-Tabellen, Live-Auslöser (Slash, [[Link]], Markdown-Shortcuts) sowie
// Drag-&-Drop für den Block-Editor. Zustand bleibt in editor.js und kommt über den Kontext.

import { STATE } from "./state.js";
import { U } from "./util.js";
import {
	FENCE,
	TEXTY,
	plainTextOf,
	serializeBlock,
	shortcutType,
	editorTrigger,
} from "./editor-markdown.js";
import {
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
import {
	inlineHtml,
	splitFieldAtCaret,
	hydrateInlineMath,
	visibleLength,
	caretInfo,
	setCaret,
	caretAfterInline,
	caretOnEdgeLine,
	caretX,
	FIELD_SEL,
} from "./editor-inline.js";
import { plainVertical } from "./editor-keys.js";

const CALLOUT_COLORS = ["blue", "green", "yellow", "red", "gray", "purple"];
const BLOCK_TYPE_SHORTCUTS = { 0: "p", 1: "h1", 2: "h2", 3: "h3", 4: "todo", 5: "bullet", 6: "number", 7: "toggle", 8: "code" };
const INLINE_TRIGGER_CHAR_RE = /[*\x60~=$)\/}>]/;
const INLINE_TRIGGER_PATTERN_RE = /(\*\*[^*]+\*\*|(^|[^*])\*[^*\n]+\*|\x60[^\x60]+\x60|~~[^~]+~~|==[^=\n]+==|<u>[\s\S]*?<\/u>|\$[^$\n]+\$|\\\(.+?\\\)|\[[^\]]+\]\([^)\s]+\)|\{(bg-)?[a-z]+\}[\s\S]*?\{\/\})/;
const DIGIT_CODE_RE = /^(?:Digit|Numpad)([0-8])$/;

export function createEditorActions(ctx) {
	const {
		getPageId,
		getBlocks,
		isComposing,
		getCompositionEndAt,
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
		paintTextField,
		focusKindOf,
		tryInlineShortcut,
		selection,
		editDiagram,
		downloadFile,
		insertFiles,
		uid,
	} = ctx;

	let linkMenuTimer = 0; // PERF: Debounce für openLinkMenu beim Tippen hinter "[["
	let linkMenuPending = null; // noch nicht ausgeführte Suche des Link-Menüs
	let menuDismissed = ""; // per Esc geschlossenes Menü („bid:art:start“), bis der Auslöser wechselt
	let dragBid = null;
	let dropMarkEl = null;

	const triggerKey = (bid, kind, start) => bid + ":" + kind + ":" + start;

	function runLinkMenuPending() {
		clearTimeout(linkMenuTimer);
		const run = linkMenuPending;
		linkMenuPending = null;
		run?.();
	}

	function handleLiveTriggers(field, e) {
		if (isComposing() || !field.dataset.btext) return false;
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
		if (e.isComposing || (e.keyCode === 229 && e.timeStamp - getCompositionEndAt() < 100)) return;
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
		if (selection.hasRange() && selection.handleKeys(e)) return;
		if (!field) return;

		const caret = caretInfo();
		if (e.key === "Escape") {
			const c0 = caret && findContext(caret.bid);
			if (c0 && selection.selectTopOf(c0.block)) {
				e.preventDefault();
				e.target.blur();
			}
			return;
		}

		if (mod && keyLow === "a") {
			selection.handleCtrlA(e, field);
			return;
		}
		selection.disarmCtrlA();

		if (mod && tryInlineShortcut(keyLow, e, field)) return;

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

		if (field.dataset.bcell && ctx.handleTableKeys(e, field)) return;
		if (field.dataset.bcode && ctx.handleCodeKeys(e, field)) return;
		if (field.dataset.bsummary && handleSummaryKeys(e, field)) return;
		if (!c || !field.dataset.btext) return;
		ctx.handleTextBlockKeys(e, field, c, caret);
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
		["[data-fdl]", (el) => downloadFile(el.dataset.fdl)],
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
				STATE.dispatch("cardCreate", { id: uid(), front: plainTextOf(b), back: "", pageId: getPageId() });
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

	function wireDragAndDrop(host) {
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
			command({ op: "place", id: src.block.id, before: before ? dst.block.id : getBlocks()[dst.index + 1]?.id ?? null });
		});

		host.addEventListener("dragend", () => { dragBid = null; clearDropMarks(); });
	}

	return {
		handleLiveTriggers,
		onKeydown,
		dispatchBlockClick: (target, e) => dispatchClick(target, e, BLOCK_CLICK_ACTIONS),
		dispatchGlobalClick: (target, e) => dispatchClick(target, e, GLOBAL_CLICK_ACTIONS),
		wireDragAndDrop,
	};
}

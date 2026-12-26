"use strict";

// Blockauswahl über einen oder mehrere Top-Level-Blöcke (Tastatur, Maus-Drag über
// Blockgrenzen, Kopieren/Ausschneiden/Duplizieren/Löschen). Zustand bleibt hier gekapselt;
// Zugriff auf Host, Blockliste und Fokus läuft über den übergebenen Getter/Setter-Kontext.

import { U } from "./util.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { serialize as serializeMarkdown } from "./editor-markdown.js";

export function createEditorSelection(ctx) {
	const {
		getHost,
		getBlocks,
		topIndexOf,
		directTopIndex,
		findBlock,
		focusBlock,
		focusNeighbor,
		mutate,
		cloneBlock,
		scrollRectIntoView,
	} = ctx;

	let selRange = null; // Blockauswahl { from, to } (Indizes in blocks) samt IDs { first, last }
	let selAnchor = null;
	let ctrlAArmed = false; // zweistufiges Strg+A wie in Notion
	let mouseSelFrom = -1;
	let crossSelJust = false; // Klick direkt nach Cross-Block-Drag darf die Auswahl nicht löschen

	function applySelectionClasses() {
		const host = getHost();
		const blocks = getBlocks();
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
		const blocks = getBlocks();
		if (from < 0 || to < 0 || !blocks.length) { clearSelection(); return; }
		const lo = Math.min(from, to), hi = Math.max(from, to);
		selRange = { from: lo, to: hi, first: blocks[lo]?.id, last: blocks[hi]?.id };
		if (selAnchor == null) selAnchor = from;
		window.getSelection()?.removeAllRanges();
		applySelectionClasses();
		const erster = blocks[selRange.from];
		const el = erster && getHost()?.querySelector(`.blk[data-blk="${erster.id}"]`);
		if (el) scrollRectIntoView(el.getBoundingClientRect(), 8);
	}

	function selectTopOf(b) {
		const i = topIndexOf(b);
		if (i < 0) return false;
		selAnchor = i;
		selectBlocks(i, i);
		return true;
	}

	// Kommen über der Auswahl Blöcke dazu oder fallen weg (Sync, Blockmenü, Ziehen), wandert sie mit ihren
	// Blöcken mit. Mit den alten Indizes träfe Entf sonst fremde Blöcke.
	function followSelection() {
		if (!selRange) return;
		const blocks = getBlocks();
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
		if (getHost()) applySelectionClasses();
	}

	function resetSelection() {
		selRange = null;
		selAnchor = null;
	}

	function deleteSelectedBlocks(directionKey) {
		if (!selRange) return;
		const blocks = getBlocks();
		const { from, to } = selRange;
		const prevBlock = from > 0 ? blocks[from - 1] : null;
		const nextBlock = to + 1 < blocks.length ? blocks[to + 1] : null;
		mutate(() => { getBlocks().splice(from, to - from + 1); });
		clearSelection();
		// Backspace: ans ENDE des vorherigen Blocks; Entf: an den ANFANG des folgenden (wie Notion).
		if (directionKey === "Backspace" && prevBlock && findBlock(prevBlock.id)) focusNeighbor(prevBlock, -1);
		else if (nextBlock && findBlock(nextBlock.id)) focusNeighbor(nextBlock, 1);
		else if (prevBlock && findBlock(prevBlock.id)) focusNeighbor(prevBlock, -1);
		else if (getBlocks()[0]) focusNeighbor(getBlocks()[0], 1);
	}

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

	const selectedMarkdown = () => serializeMarkdown(getBlocks().slice(selRange.from, selRange.to + 1));

	function moveSelection(d, extend) {
		const blocks = getBlocks();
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
			const b = getBlocks()[selRange.from];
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
			mutate(() => {
				const blocks = getBlocks();
				blocks.splice(to + 1, 0, ...blocks.slice(from, to + 1).map(cloneBlock));
			});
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

	function handleCtrlA(e, field) {
		const fieldText = field.textContent || "";
		if (ctrlAArmed || (fieldText && String(window.getSelection()) === fieldText)) {
			e.preventDefault();
			selAnchor = 0;
			selectBlocks(0, getBlocks().length - 1);
			e.target.blur();
			return;
		}
		ctrlAArmed = true;
	}

	// Markieren über Blockgrenzen: Jeder Block ist ein eigenes contenteditable, native
	// Textauswahl endet an der Grenze. Zieht die Maus in einen anderen Block, wechseln wir in
	// die Blockauswahl (selectBlocks) — Kopieren/Löschen laufen dann über SELECTION_KEYS.
	function wireMouseSelection(host) {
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
	}

	function consumeCrossSelClick() {
		if (!crossSelJust) return false;
		crossSelJust = false;
		return true;
	}

	return {
		hasRange: () => !!selRange,
		applyClasses: applySelectionClasses,
		follow: followSelection,
		clear: clearSelection,
		reset: resetSelection,
		selectTopOf,
		handleKeys: handleSelectionKeys,
		handleCtrlA,
		disarmCtrlA: () => { ctrlAArmed = false; },
		wireMouseSelection,
		consumeCrossSelClick,
	};
}

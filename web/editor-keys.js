"use strict";

// Tasten in Text-, Tabellen- und Codeblöcken (Enter, Backspace, Entf, Tab, Pfeile) — exakt
// wie Notion. Was Enter, Backspace, Entf und Tab in Textblöcken bewirken, entscheidet der Kern
// (ctx.command, Regeln in core/impala-markdown/src/ops.rs); hier steht, wann sie gelten (Caret
// am Rand?). Zustand (Host, Blockliste, Auswahl) bleibt in editor.js.

import { LISTY, TEXTY } from "./editor-markdown.js";
import { closeMenus } from "./editor-menus.js";
import { splitFieldAtCaret, visibleLength, caretInfo, caretOnEdgeLine, caretX, setCaretAtX, chipBeside } from "./editor-inline.js";

/** ↑/↓ ohne Zusatztaste: nur dann wechselt der Caret den Block (mit Shift wird im Feld markiert). */
export const plainVertical = (e) => (e.key === "ArrowUp" || e.key === "ArrowDown") && !e.shiftKey && !e.ctrlKey && !e.metaKey;

export function createBlockKeys(ctx) {
	const { mutate, command, focusBlock, findBlock, findContext, newBlock, selectTopOf } = ctx;

	// Enter/Backspace/Delete/Tab in normalen Textblöcken — exakt wie Notion.
	function handleTextBlockKeys(e, field, c, caret) {
		const b = c.block;
		const text = String(b.text || "");
		const off = caret ? caret.offset : text.length;
		const atStart = off === 0 && String(window.getSelection()).length === 0 && !chipBeside(field, -1);
		const atEnd = off >= visibleLength(field) && !chipBeside(field, 1);

		// Shift+Enter = weicher Umbruch im selben Block (Browser macht <br>) → ok
		if (e.key === "Enter" && e.shiftKey) return;

		if (e.key === "Enter") {
			e.preventDefault();
			closeMenus();
			const { vor, nach } = atStart || !text.trim() ? { vor: "", nach: text } : splitFieldAtCaret(field, text);
			command({ op: "split", id: b.id, lines: [vor, nach], tail: nach.length });
			return;
		}

		if (e.key === "Tab") {
			e.preventDefault();
			if (LISTY[b.type] && command({ op: "indent", id: b.id, delta: e.shiftKey ? -1 : 1 })) focusBlock(b.id, off);
			return;
		}

		if (e.key === "Backspace" && atStart) {
			e.preventDefault();
			command({ op: "backspace", id: b.id });
			return;
		}

		if (e.key === "Delete" && atEnd && !String(window.getSelection())) {
			e.preventDefault();
			command({ op: "mergeNext", id: b.id });
			return;
		}

		// ↑/↓ in der ersten/letzten Sichtzeile: in den Nachbarblock wechseln, gleiche Spalte.
		if (plainVertical(e)) {
			const d = e.key === "ArrowUp" ? -1 : 1;
			const edge = d < 0 ? off === 0 || caretOnEdgeLine(field, -1) : atEnd || caretOnEdgeLine(field, 1);
			if (!edge) return;
			// Letzter/erster Block in Callout, Toggle oder Spalte: hinaus zum Nachbarn des Containers
			// (vorher blieb der Caret dort stecken).
			const step = stepFrom(c, d);
			if (step?.summaryOf) {
				e.preventDefault();
				focusBlock(step.summaryOf.id, null, "summary");
			} else if (step) {
				e.preventDefault();
				focusNeighbor(step.block, d, caretX());
			}
		}
	}

	// Fokus sinnvoll in einen Nachbarblock setzen (auch Struktur-Blöcke). x = Caret-Spalte beim
	// Wechsel per ↑/↓; Textblöcke bekommen den Caret dann in dieselbe Spalte.
	// Gibt true zurück, wenn Fokus/Selektion gesetzt wurde (auch bei Blockauswahl).
	// Nächster Block in Richtung d, auch über Containergrenzen hinweg; nach oben aus einem Toggle
	// heraus ist das dessen Titel ({ summaryOf }).
	function stepFrom(c, d) {
		for (let at = c; at; at = findContext(at.parent.id)) {
			const nb = at.list[at.index + d];
			if (nb) return { block: nb };
			if (!at.parent) return null;
			if (d < 0 && at.parent.type === "toggle") return { summaryOf: at.parent };
		}
		return null;
	}

	function focusNeighbor(nb, d, x) {
		if (!nb) return false;
		if (TEXTY[nb.type]) {
			const field = x != null && ctx.getHost()?.querySelector(`[data-btext="${nb.id}"]`);
			if (!field || !setCaretAtX(field, x, d)) focusBlock(nb.id, d < 0 ? null : 0);
			return true;
		}
		if (nb.type === "toggle") {
			if (d < 0 && nb.open && nb.children && nb.children.length) {
				return focusNeighbor(nb.children[nb.children.length - 1], d, x);
			}
			focusBlock(nb.id, d < 0 ? null : 0, "summary");
			return true;
		}
		if (nb.type === "code") { focusBlock(nb.id, d < 0 ? null : 0, "code"); return true; }
		if (nb.type === "table" && nb.rows && nb.rows.length) {
			const ri = d < 0 ? nb.rows.length - 1 : 0;
			const ci = d < 0 ? nb.rows[ri].length - 1 : 0;
			focusBlock(nb.id, null, "cell", nb.id + ":" + ri + ":" + ci);
			return true;
		}
		if (nb.type === "callout" && nb.children && nb.children.length) {
			return focusNeighbor(d < 0 ? nb.children[nb.children.length - 1] : nb.children[0], d, x);
		}
		if (nb.type === "columns" && nb.columns && nb.columns.length) {
			const cols = d < 0 ? [...nb.columns].reverse() : nb.columns;
			const col = cols.find((c) => c && c.length);
			if (col) return focusNeighbor(d < 0 ? col[col.length - 1] : col[0], d, x);
		}
		// Verschachteltes Bild/Divider/Math: darüber hinweg (Auswahl träfe den ganzen Container).
		const nc = findContext(nb.id);
		if (nc?.parent) {
			const step = stepFrom(nc, d);
			if (step?.summaryOf) { focusBlock(step.summaryOf.id, null, "summary"); return true; }
			return step ? focusNeighbor(step.block, d, x) : false;
		}
		// Bild/Divider/Math/Heft (oder leerer Container): Top-Level-Block selektieren
		return selectTopOf(nb);
	}

	// Tabellen: Tab = nächste Zelle (letzte Zelle → neue Zeile), Shift+Tab = zurück,
	// Enter = Zelle darunter (letzte Zeile → neue Zeile), Backspace in leerer
	// Tabelle löscht sie NICHT versehentlich — nur über Blockauswahl/Menü (wie Notion).
	function handleTableKeys(e, field) {
		const [bid, riS, ciS] = field.dataset.bcell.split(":");
		const ri = +riS, ci = +ciS;
		const b = findBlock(bid);
		if (!b || !b.rows) return false;
		const lastRow = b.rows.length - 1, lastCol = b.rows[0].length - 1;

		if (e.key === "Tab") {
			e.preventDefault();
			let nr = ri, nc = ci + (e.shiftKey ? -1 : 1);
			if (nc > lastCol) { nc = 0; nr++; }
			if (nc < 0) { nc = lastCol; nr--; }
			if (nr < 0) return true;
			if (nr > lastRow) {
				mutate(() => { b.rows.push(b.rows[0].map(() => "")); });
			}
			focusBlock(bid, null, "cell", bid + ":" + nr + ":" + nc);
			return true;
		}
		if (e.key === "Enter" && !e.shiftKey) {
			e.preventDefault();
			if (ri >= lastRow) mutate(() => { b.rows.push(b.rows[0].map(() => "")); });
			focusBlock(bid, null, "cell", bid + ":" + (ri + 1) + ":" + ci);
			return true;
		}
		if (e.key === "Backspace") {
			const caret = caretInfo();
			const empty = !(field.textContent || "").length;
			if (empty && caret && caret.offset === 0) {
				e.preventDefault();
				// Leere letzte Zeile per Backspace in Zelle 0 entfernen (Komfort)
				if (ci === 0 && ri === lastRow && ri > 1 && b.rows[ri].every((x) => !String(x).trim())) {
					mutate(() => { b.rows.pop(); });
					focusBlock(bid, null, "cell", bid + ":" + (ri - 1) + ":" + lastCol);
				} else if (ci > 0) {
					focusBlock(bid, null, "cell", bid + ":" + ri + ":" + (ci - 1));
				} else if (ri > 0) {
					focusBlock(bid, null, "cell", bid + ":" + (ri - 1) + ":" + lastCol);
				}
				return true;
			}
			return false;
		}
		// Mit Shift wird markiert, und in mehrzeiligen Zellen geht es erst am Rand der Zelle weiter.
		if (plainVertical(e)) {
			const d = e.key === "ArrowUp" ? -1 : 1;
			if (field.innerText.trim() && !caretOnEdgeLine(field, d)) return false;
			const nr = ri + d;
			if (nr >= 0 && nr <= lastRow) {
				e.preventDefault();
				focusBlock(bid, null, "cell", bid + ":" + nr + ":" + ci);
				return true;
			}
			// Tabelle verlassen
			const c = findContext(bid);
			const step = c && stepFrom(c, d);
			if (step?.summaryOf) { e.preventDefault(); focusBlock(step.summaryOf.id, null, "summary"); return true; }
			if (step) { e.preventDefault(); focusNeighbor(step.block, d); return true; }
		}
		return false;
	}

	// DOM-Bereich zu Textpositionen im Codefeld (nur Textknoten, keine Chips).
	function textRange(field, from, to = from) {
		const r = document.createRange();
		const walk = document.createTreeWalker(field, NodeFilter.SHOW_TEXT);
		let pos = 0;
		let started = false;
		for (let node = walk.nextNode(); node; node = walk.nextNode()) {
			const len = node.nodeValue.length;
			if (!started && from <= pos + len) { r.setStart(node, from - pos); started = true; }
			if (started && to <= pos + len) { r.setEnd(node, to - pos); return r; }
			pos += len;
		}
		return null;
	}

	// Codeblock: Tab = 2 Leerzeichen, Shift+Tab rückt aus, Enter = normaler Umbruch (Browser),
	// Backspace am Anfang eines LEEREN Codeblocks → zurück zu Text.
	function handleCodeKeys(e, field) {
		const bid = field.dataset.bcode;
		if (e.key === "Tab") {
			e.preventDefault();
			if (!e.shiftKey) {
				document.execCommand("insertText", false, "  ");
				return true;
			}
			// Shift+Tab rückt die Zeile aus (bis zu zwei Leerzeichen am Zeilenanfang), statt wie
			// Tab Leerzeichen einzufügen.
			const caret = caretInfo();
			const text = field.textContent || "";
			if (!caret) return true;
			const lineStart = caret.offset > 0 ? text.lastIndexOf("\n", caret.offset - 1) + 1 : 0;
			const n = /^ {0,2}/.exec(text.slice(lineStart))[0].length;
			const cut = n && textRange(field, lineStart, lineStart + n);
			if (!cut) return true;
			const sel = window.getSelection();
			sel.removeAllRanges();
			sel.addRange(cut);
			document.execCommand("delete");
			const back = textRange(field, Math.max(lineStart, caret.offset - n));
			if (back) { sel.removeAllRanges(); sel.addRange(back); }
			return true;
		}
		if (e.key === "Backspace") {
			const b = findBlock(bid);
			const caret = caretInfo();
			if (b && caret && caret.offset === 0 && !String(b.text || "").length) {
				e.preventDefault();
				command({ op: "turnInto", id: bid, target: "p" }, false);
				focusBlock(bid, 0);
				return true;
			}
		}
		if (plainVertical(e)) {
			const b = findBlock(bid);
			const caret = caretInfo();
			const text = String(b && b.text || "");
			const d = e.key === "ArrowUp" ? -1 : 1;
			const edge = d < 0
				? (caret && caret.offset === 0) || caretOnEdgeLine(field, -1)
				: (caret && caret.offset >= text.length) || caretOnEdgeLine(field, 1);
			if (edge) {
				const c = findContext(bid);
				const step = c && stepFrom(c, d);
				if (step?.summaryOf) { e.preventDefault(); focusBlock(step.summaryOf.id, null, "summary"); return true; }
				if (step) { e.preventDefault(); focusNeighbor(step.block, d, caretX()); return true; }
				if (d > 0 && c && !c.parent) {
					// Unter dem letzten Codeblock einen Absatz anlegen (sonst käme man nie raus)
					e.preventDefault();
					const nb = newBlock();
					mutate(() => { ctx.getBlocks().push(nb); });
					focusBlock(nb.id, 0);
					return true;
				}
			}
		}
		return false;
	}

	return { handleTextBlockKeys, focusNeighbor, handleTableKeys, handleCodeKeys };
}

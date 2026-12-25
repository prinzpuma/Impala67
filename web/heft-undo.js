"use strict";

// Rückgängig/Wiederholen im Heft: dünne Hülle um den Rust-Stapel `CORE.HeftUndoStack`
// (core/impala-heft/src/undo.rs) – dieselbe Logik wie in der Android- und der iPad-App.
import { CORE } from "./rust-core.js";

const MAX = 100; // Speicher-Limit: stundenlanges Schreiben ließ den Stapel sonst unbegrenzt wachsen
const KINDS = [["strokes", "s"], ["images", "i"], ["texts", "x"]];
const STRUCTURAL = new Set(["pg+", "pg-", "pgo"]);

// Kopie von Elementen vor einer Geste (Lasso verschieben, drehen, skalieren).
export const snapshotItems = (strokes = [], images = [], texts = []) =>
	structuredClone({ strokes, images, texts });

// Operationen, die die Elemente `before` einer Seite in `after` überführen (je Art: weg, neu, geändert).
function itemOps(pageId, before, after) {
	const ops = [];
	for (const [key, letter] of KINDS) {
		const old = new Set((before[key] || []).map((o) => o.id));
		const now = new Set((after[key] || []).map((o) => o.id));
		const gone = [...old].filter((id) => !now.has(id));
		if (gone.length) ops.push({ t: letter + "-", p: pageId, ids: gone });
		for (const o of after[key] || []) ops.push({ t: letter + (old.has(o.id) ? "=" : "+"), p: pageId, o });
	}
	return ops;
}

// Ausschnitt des Dokuments, den der Kern für `ops` braucht: bei Seiten-Operationen alle Seiten (die nicht
// genannten nur als ID), sonst
// je berührter Seite nur die berührten Elemente (eine volle Seite über die WASM-Grenze wäre zu teuer).
function scope(doc, ops) {
	if (ops.some((op) => STRUCTURAL.has(op.t))) {
		const named = new Set(ops.map((op) => op.p).filter(Boolean));
		return { doc: { pages: doc.pages.map((pg) => (named.has(pg.id) ? pg : { id: pg.id })) }, touched: null, named };
	}
	const touched = new Map();
	for (const op of ops) {
		const ids = touched.get(op.p) || touched.set(op.p, { s: new Set(), i: new Set(), x: new Set() }).get(op.p);
		const set = ids[op.t[0]];
		if (!set) continue;
		if (op.o) set.add(op.o.id);
		for (const id of op.ids || []) set.add(id);
	}
	const pages = doc.pages.filter((pg) => touched.has(pg.id)).map((pg) => {
		const ids = touched.get(pg.id);
		const part = { ...pg };
		for (const [key, letter] of KINDS) part[key] = (pg[key] || []).filter((o) => ids[letter].has(o.id));
		return part;
	});
	return { doc: { pages }, touched };
}

// Teilergebnis des Kerns in die lebende Seite einsetzen: unberührte Elemente bleiben dieselben Objekte,
// geänderte an ihrer Stelle, neue hinten (wie der Reducer).
function mergeItems(live = [], ids, result = []) {
	const fresh = new Map(result.map((o) => [o.id, o]));
	const out = [];
	for (const o of live) {
		if (!ids.has(o.id)) out.push(o);
		else if (fresh.has(o.id)) { out.push(fresh.get(o.id)); fresh.delete(o.id); }
	}
	for (const o of result) if (fresh.has(o.id)) out.push(o);
	return out;
}

export function createHeftUndo(limit = MAX) {
	let stack = new CORE.HeftUndoStack(limit);
	const ensure = () => stack || (stack = new CORE.HeftUndoStack(limit));
	return {
		canUndo: () => (stack ? stack.canUndo() : false),
		canRedo: () => (stack ? stack.canRedo() : false),
		clear() { if (stack) stack.clear(); },
		destroy() {
			if (!stack) return;
			stack.free();
			stack = null;
		},
		// Elemente einer Seite haben sich geändert (schon in der Arbeitskopie): before/after je
		// { strokes, images, texts } mit dem Stand vor bzw. nach der Änderung.
		recordItems(page, before, after) {
			if (!page) return;
			const ops = itemOps(page.id, before, after);
			if (!ops.length) return;
			const part = { ...page, strokes: before.strokes || [], images: before.images || [], texts: before.texts || [] };
			this.record({ pages: [part] }, ops);
		},
		// Allgemein: `ops` wurden auf `before` (Dokument-Ausschnitt vor der Änderung) angewandt.
		record(before, ops) {
			if (!ops?.length) return;
			ensure().record(before, ops);
		},
		// Bereits berechnete Umkehr-Operationen direkt auf den Stapel legen.
		recordInverse(inv) {
			if (!inv?.length) return;
			ensure().recordInverse(inv);
		},
		// Nächsten Schritt auf `doc` anwenden. Liefert die neuen Seiten (vollständig) und ob sich die
		// Seitenfolge geändert haben kann; null, wenn nichts zu tun ist.
		step(doc, isRedo) {
			if (!stack || !doc) return null;
			const peekOps = stack.peek(!!isRedo);
			if (!peekOps?.length) return null;
			const { doc: part, touched, named } = scope(doc, peekOps);
			const nextStep = isRedo ? stack.redo(part) : stack.undo(part);
			if (!nextStep || !nextStep.ops?.length) return null;
			const result = CORE.heftApplyOps(part, nextStep.ops);
			if (!touched) {
				const same = new Map(doc.pages.filter((pg) => !named.has(pg.id)).map((pg) => [pg.id, pg]));
				return { pages: result.map((pg) => same.get(pg.id) || pg), structural: true, pageIds: null };
			}
			const byId = new Map(result.map((pg) => [pg.id, pg]));
			const pages = doc.pages.map((pg) => {
				const next = byId.get(pg.id);
				if (!next) return pg;
				const ids = touched.get(pg.id), merged = { ...next };
				for (const [key, letter] of KINDS) merged[key] = mergeItems(pg[key], ids[letter], next[key]);
				return merged;
			});
			return { pages, structural: false, pageIds: nextStep.touchedPages || [...touched.keys()] };
		},
	};
}

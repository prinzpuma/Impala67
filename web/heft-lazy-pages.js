"use strict";

// Heft seitenweise laden: Ein geöffnetes Heft bekommt zuerst nur die Köpfe seiner Seiten (Papier, Höhe, Bilder,
// Textfelder). Die Striche einer Seite holt erst der erste Zugriff auf `page.strokes` aus dem Kern. Für alle
// anderen Teile des Hefts bleibt eine Seite ein gewöhnliches Objekt.
import { STATE } from "./state.js";

// Ohne page.strokes anzufassen (auch ein replacer von JSON.stringify läse es).
const headText = (page) => JSON.stringify(Object.keys(page).filter((key) => key !== "strokes").map((key) => [key, page[key]]));
// Seiten, die noch genau so sind, wie sie aus dem Kern kamen: ihr Kopf als Text.
const untouched = new WeakMap();

function lazyPage(heftId, page) {
	untouched.set(page, headText(page));
	const settle = (value) => Object.defineProperty(page, "strokes", { value, writable: true, enumerable: true, configurable: true });
	return Object.defineProperty(page, "strokes", {
		enumerable: true, configurable: true,
		get() {
			const full = STATE.heftPageById(heftId, page.id);
			// Im Kern (noch) nicht da: nichts merken, sonst gälten die Striche als gelöscht.
			if (!full) return [];
			untouched.delete(page);
			settle(full.strokes || []);
			return page.strokes;
		},
		set(value) { untouched.delete(page); settle(value); },
	});
}

/** Arbeitskopie eines Hefts, deren Striche erst bei Bedarf geladen werden; null ohne Heft. */
export function openLazyDoc(heftId) {
	const doc = STATE.heftHeads(heftId);
	if (doc) doc.pages = doc.pages.map((page) => lazyPage(heftId, page));
	return doc;
}

/** IDs der Seiten, die sich seit dem Laden geändert haben können – alle übrigen braucht kein Vergleich. */
export function touchedPages(doc, named) {
	const ids = new Set(named || []);
	for (const page of doc.pages) {
		const head = untouched.get(page);
		if (head === undefined) { if (!named) ids.add(page.id); }
		// Einmal geändert, immer verglichen: Zurück auf den alten Stand ist nach dem Speichern wieder eine Änderung.
		else if (ids.has(page.id) || (!named && headText(page) !== head)) { untouched.delete(page); ids.add(page.id); }
	}
	return ids;
}

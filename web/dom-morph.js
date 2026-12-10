"use strict";
// ---- morph(): DOM angleichen statt wegwerfen (Audit 25. Juli), über U.morph ----
// PROBLEM: Die ganze App rendert mit `el.innerHTML = html`. Damit stirbt bei JEDEM
// Render alles, was im DOM lebt: Fokus, Cursor-Position, Scroll-Stand, offene
// <details>, laufende Videos, positionierte Menüs, gerenderte KaTeX-/hljs-Knoten,
// erzeugte Blob-URLs. render.js und editor.js retten das anschließend mit ~17
// Sonderfällen von Hand wieder ein (setHtmlIfChanged, isProtectedFocus,
// _mainRenderPending, keepPageScroll, CHATLOG_CACHE, scrollReserve, …).
//
// LÖSUNG: Was nicht ersetzt wird, muss auch nicht gerettet werden. morph() vergleicht
// das neue HTML kindweise mit dem bestehenden DOM und fasst nur an, was sich wirklich
// geändert hat. Kein Virtual DOM, keine Abhängigkeit, ~120 Zeilen.
//
// REGELN:
// - Gleicher Tag + gleiches data-key  → Knoten wiederverwenden, nur Attribute/Text angleichen.
// - Kein data-key                     → Position entscheidet (gleicher Tag = wiederverwenden).
// - Unterschiedlich                   → ersetzen (wie bisher).
// - data-owned="1"                    → Teilbaum gehört einem Modul (Heft-Canvas,
//                                       #blockEditor, <video>): NIE anfassen. Ersetzt
//                                       sechs Sonderfälle durch ein Attribut.
// - Fokussierte Eingabefelder behalten value/Cursor, solange der Knoten überlebt.
//
// Rückgabe: true, wenn irgendetwas geändert wurde (nützlich für Folgeschritte wie
// hydrate() oder POPOVERS.position).

// Attribute, die Module NACH dem Rendern selbst setzen (Hydrierung). Sie stehen nie
// im frisch erzeugten HTML — morph dürfte sie deshalb nicht als „entfernt“ behandeln,
// sonst liefe jede Hydrierung (Bild-Blob, KaTeX, Video) bei jedem Render erneut.
// „src“ fehlt hier absichtlich: Module setzen es nur an Knoten, die sie beim
// Hydrieren als solche markieren (Bild-Blobs, Cover) — genau die sind unten
// ausgenommen. Pauschales Bewahren machte jedes src UNLÖSCHBAR: ein <iframe>
// (#pdfFrame) behielt für immer die zuletzt gesetzte Datei.
// „data-hl-len“ gehört dazu: highlightCode() merkt sich damit, welcher Codeblock schon
// eingefärbt ist — würde morph die Marke entfernen, liefe die Einfärbung wieder bei jedem Frame.
const KEEP_ATTRS = new Set(["data-hydrated", "data-owned", "data-cover-hydrated", "data-mermaid-done", "data-hl-len"]);
const TEXT_FIELDS = "input:not([type=checkbox]):not([type=radio]), textarea";

export function morph(el, html) {
	if (!el) return false;
	const tpl = document.createElement("template");
	tpl.innerHTML = String(html ?? "");
	return morphChildren(el, tpl.content);
}

function morphKey(node) {
	return node.nodeType === 1 ? (node.getAttribute("data-key") || null) : null;
}

function morphChildren(oldParent, newParent) {
	let changed = false;
	// Index der vorhandenen Kinder mit data-key — erlaubt Umsortieren ohne Neubau.
	const keyed = new Map();
	for (const child of oldParent.childNodes) {
		const k = morphKey(child);
		if (k != null && !keyed.has(k)) keyed.set(k, child);
	}
	const wantedKeys = new Set();
	for (const child of newParent.childNodes) {
		const k = morphKey(child);
		if (k != null) wantedKeys.add(k);
	}
	let cursor = oldParent.firstChild;
	for (const wanted of [...newParent.childNodes]) {
		const key = morphKey(wanted);
		// Weggefallene Key-Knoten sofort entfernen: blieb der Cursor an ihnen hängen,
		// wurden alle ungekeyten Geschwister dahinter unnötig neu gebaut.
		while (cursor && morphKey(cursor) != null && !wantedKeys.has(morphKey(cursor))) {
			const stale = cursor;
			cursor = cursor.nextSibling;
			stale.remove();
			changed = true;
		}
		let match = null;
		if (key != null && keyed.has(key)) {
			const cand = keyed.get(key);
			if (cand.nodeName === wanted.nodeName) match = cand;
		} else if (cursor && cursor.nodeName === wanted.nodeName && morphKey(cursor) == null && key == null) {
			match = cursor;
		}
		if (match) {
			if (match !== cursor) { oldParent.insertBefore(match, cursor); changed = true; }
			if (morphNode(match, wanted)) changed = true;
			cursor = match.nextSibling;
			if (key != null) keyed.delete(key);
		} else {
			oldParent.insertBefore(wanted, cursor);
			changed = true;
		}
	}
	// Übrig gebliebene alte Kinder entfernen.
	while (cursor) {
		const next = cursor.nextSibling;
		cursor.remove();
		changed = true;
		cursor = next;
	}
	return changed;
}

// Einen einzelnen Knoten an einen frisch erzeugten angleichen (auch vom Block-Editor genutzt).
export function morphNode(oldNode, newNode) {
	if (oldNode.nodeType === 3 || oldNode.nodeType === 8) {
		if (oldNode.nodeValue !== newNode.nodeValue) { oldNode.nodeValue = newNode.nodeValue; return true; }
		return false;
	}
	if (oldNode.nodeType !== 1) return false;
	// Teilbaum gehört einem Modul — komplett in Ruhe lassen (Canvas, Editor, Video).
	if (oldNode.dataset && oldNode.dataset.owned) return false;
	// PERF: Unveränderter Teilbaum → nichts zu tun. isEqualNode vergleicht nativ
	// (Attribute, Text, Kinder) statt Knoten für Knoten in JS — auf langen Seiten
	// ~4× schnellere Renders (z. B. bei jedem Enter). Eingabefelder ausgenommen: ihr
	// Live-Wert steht in keinem Attribut und wird unten bewusst angeglichen
	// (Checkboxen haben keinen solchen Wert und dürfen mit).
	if (oldNode.isEqualNode(newNode) && !oldNode.matches(TEXT_FIELDS) && !oldNode.querySelector(TEXT_FIELDS)) return false;
	let changed = false;
	// contenteditable-Inhalte gehören dem Editor, solange der Cursor drin steht —
	// aber nur, wenn der Knoten VOR dem Angleichen schon das Feld war und es bleibt.
	// Nach dem Attribut-Abgleich geprüft, galt beim Typwechsel (Todo → Text) die alte
	// Listen-Hülle als Feld: Checkbox und inneres Feld blieben darin stecken.
	const ownsCaret = oldNode.isContentEditable && oldNode.contains(document.activeElement) &&
		newNode.getAttribute("contenteditable") === "true";
	// Attribute angleichen
	for (const a of [...newNode.attributes]) {
		// Hydriertes Bild (data-hydrated = ursprüngliches src): Blob-URL behalten, solange die Quelle gleich bleibt.
		if (a.name === "src" && oldNode.dataset.hydrated === a.value) continue;
		if (oldNode.getAttribute(a.name) !== a.value) { oldNode.setAttribute(a.name, a.value); changed = true; }
	}
	for (const a of [...oldNode.attributes]) {
		if (newNode.hasAttribute(a.name) || KEEP_ATTRS.has(a.name)) continue;
		// Hydrierte Blob-URLs überleben, fremde src-Reste nicht.
		if (a.name === "src" && (oldNode.dataset.hydrated || oldNode.dataset.coverHydrated)) continue;
		oldNode.removeAttribute(a.name);
		changed = true;
	}
	// Formularzustand nicht über Attribute zerstören (der Nutzer tippt evtl. gerade).
	if (oldNode === document.activeElement && /^(INPUT|TEXTAREA|SELECT)$/.test(oldNode.tagName)) return changed;
	// INPUT *und* TEXTAREA: sobald ein Feld einmal eine „dirty value“ hat, gewinnt sie
	// gegen den Textknoten. Der Seitentitel (#pageTitle) ist ein <textarea> und zeigte
	// nach einer Umbenennung von außen (Sync, KI-Tool) weiter den alten Namen.
	if (/^(INPUT|TEXTAREA)$/.test(oldNode.tagName) && oldNode.value !== newNode.value) { oldNode.value = newNode.value; changed = true; }
	if (ownsCaret) return changed;
	// Hydriert (Code-Färbung, KaTeX): Der Knoten merkt sich den Quelltext, aus dem er
	// entstand. Solange der gleich bleibt, behält morph den fertigen Inhalt – vorher
	// wurde er bei jedem Render wieder zu Rohtext (Code blieb danach ungefärbt, Formeln
	// flackerten und wurden jedes Mal neu gesetzt).
	if (oldNode.__srcHtml !== undefined) {
		if (oldNode.__srcHtml === newNode.innerHTML) return changed;
		delete oldNode.__srcHtml;
	}
	if (morphChildren(oldNode, newNode)) changed = true;
	return changed;
}

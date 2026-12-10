"use strict";
import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { pageImages } from "./heft-document-core.js";
import { purgeOrphanLegacyInk, pruneSnapshots } from "./heft-storage.js";
import { strokeGeometry, scaleStrokeFrom } from "./heft-geometry.js";
import { createHeftUndo } from "./heft-undo.js";
import { lassoSelectionBounds, lassoTouchAction } from "./heft-lasso.js";
import { loadToolPrefs } from "./heft-tools.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { lead } from "./icons.js";
import { BUS } from "./event-bus.js";
import { createHeftViewport } from "./heft-viewport.js";
import { drawStroke } from "./heft-stroke-draw.js";
import { createHeftInput } from "./heft-input.js";
import { createHeftStore } from "./heft-store.js";
import { createHeftPaint } from "./heft-paint.js";
import { createHeftChrome } from "./heft-chrome.js";
import { createHeftActions } from "./heft-actions.js";

// heft.js — GoodNotes-Kern für Impala67 (v13, 25. Juli 2026).
//
// PERSISTENZ-UMBAU: Hefte hatten bisher einen EIGENEN Transportweg — ein Blob je
// Heft in IndexedDB, als Datei nach Drive gespiegelt, im Log stand nur ein Zeiger
// ("heftUpdated" + blobHash). Das war die Ursache für sämtliche Heft-Sync-Fehler:
// zwei Transportwege mit getrennter Reihenfolge, ein Müllsammler, der raten musste,
// welche Datei noch gebraucht wird, Zeiger die ins Leere liefen, und pro Heft nur
// Last-Write-Wins — gleichzeitiges Zeichnen auf zwei Geräten konnte nur EINEN
// Stand überleben lassen.
//
// Jetzt gilt für Hefte dasselbe wie für Seiten und Karten: der Inhalt IST das Log.
// Jede Änderung wird als "heftOps"-Event gespeichert (Strich hinzu, Striche weg,
// Seite hinzu, …), der Rust-Kern spielt sie ab und hält alle Hefte. Der Editor holt das
// geöffnete Heft als eigene Arbeitskopie, zeichnet darauf und schickt beim Speichern nur
// den Unterschied zum zuletzt veröffentlichten Stand als Operationsliste ab.
//
// Folge: keine Heft-Dateien in Drive, kein Müllsammler, keine Hash-Abgleiche, keine
// Konflikt-Kopien — und zwei Geräte, die gleichzeitig im selben Heft zeichnen,
// führen ihre Striche automatisch zusammen.
//
// Scanner: Oberfläche in heft-scanner-ui.js, Bildverarbeitung in heft-scan.js; Scan-Text in heft-indexer.js.

export const HEFT = (() => {
	// Zuletzt angesehene Seite je Heft (Gerätewahl): Öffnen springt dorthin, die Startseite zeigt sie als Vorschau.
	const POS_KEY = "impala67HeftPos";
	const positions = () => { try { return JSON.parse(localStorage.getItem(POS_KEY)) || {}; } catch { return {}; } };
	const lastPage = (p) => positions()[p] || 0;
	function rememberPos() {
		if (!st.pid) return;
		const all = positions();
		if (all[st.pid] === st.idx) return;
		all[st.pid] = st.idx;
		try { localStorage.setItem(POS_KEY, JSON.stringify(all)); } catch { /* Speicher voll: Position ist verzichtbar */ }
	}
	// Genaue Ansicht je Heft (Seite, Ausschnitt, Zoom; Gerätewahl): Öffnen stellt sie wieder her.
	// Eigener Schlüssel, damit POS_KEY für Startseite und native Apps eine reine Seitenzahl bleibt.
	const VIEW_KEY = "impala67HeftView";
	const savedViews = () => { try { return JSON.parse(localStorage.getItem(VIEW_KEY)) || {}; } catch { return {}; } };
	function rememberView() {
		if (!st.pid || !st.doc) return;
		const a = vp.anchor();
		if (!a) return;
		const all = savedViews(), old = all[st.pid];
		if (old && old.i === a.i && old.fx === a.fx && old.fy === a.fy && old.k === a.k) return;
		all[st.pid] = a;
		try { localStorage.setItem(VIEW_KEY, JSON.stringify(all)); } catch { /* Speicher voll: Ansicht ist verzichtbar */ }
	}

	const thumbs = {};
	const THUMB_MAX = 60; // Speicher-Limit: Data-URLs sammelten sich sonst unbegrenzt an
	const dropThumbs = (p) => Object.keys(thumbs).forEach((k) => { if (k.startsWith(p + ":")) delete thumbs[k]; });
	const dropAllThumbs = () => Object.keys(thumbs).forEach((k) => delete thumbs[k]);
	const thumbJobs = {};
	const savedTools = loadToolPrefs();
	// Zustand des geöffneten Hefts: EIN Objekt, das Ansicht (heft-viewport.js) und Stift-Eingabe
	// (heft-input.js) direkt teilen. host/pid/doc/idx: Ort und Dokument; tool … eraserMode: Werkzeug;
	// drawing: laufende Geste; sel: gewähltes Bild/Textfeld; lassoSel: Lasso-Auswahl; die Listen: Zeichenflächen je Seite.
	const st = {
		host: null, pid: null, doc: null, idx: 0,
		canvases: [], detailCanvases: [], wetCanvases: [], pageSlots: [],
		tool: "pen", color: savedTools.color, size: savedTools.size, onlyPen: savedTools.onlyPen,
		eraserSize: savedTools.eraserSize, eraserMode: savedTools.eraserMode, expanded: false,
		drawing: null, sel: null, lassoSel: null,
		// Stift-Favoriten und der gewählte davon.
		pens: savedTools.pens, penSlot: savedTools.penSlot,
		// Textfeld, das gerade im Editor liegt: wird beim Zeichnen ausgelassen. Ansichtszustand
		// gehört nicht ins Dokument (vorher txt.hidden – das wurde mitgespeichert und synchronisiert).
		editingTxtId: null,
		// Leiste und Menüs: offenes Menü (Element), Export-Auswahl (Set<pageIndex>) im Seiten-Menü,
		// eingeklappte Leiste, Einfügeposition neuer Seiten, Klick-Sperre nach Ziehen in der Übersicht.
		pop: null, exportSel: null, chromeMin: false, insertPos: "after", suppressPageClickUntil: 0,
	};
	({ color: st.color, size: st.size } = st.pens[st.penSlot]);
	let resizeFn = null, resizeObserver = null;
	// Zählt Ein-/Aushängen: Ein mount, dessen Laden überholt wurde (Heft öffnen, zurück, wieder
	// öffnen), bricht ab. Der Seiten-ID-Vergleich ließ beide Läufe weiterlaufen – Resize-Listener
	// und ResizeObserver des ersten blieben für immer hängen.
	let mountToken = 0;
	// Rückgängig/Wiederholen: Umkehr-Operationen aus dem Kern (heft-undo.js), über IDs aufgelöst.
	const history = createHeftUndo();
	// Elemente der Seite pageIdx haben sich geändert: Stand davor/danach je { strokes, images, texts }.
	const recordEdit = (pageIdx, before, after = {}) => history.recordItems(st.doc && st.doc.pages[pageIdx], before, after);
	// Seiten-Operationen (neue Seiten, Papier): Umkehr aus dem Stand VOR dem Anwenden; `pages` sind
	// die Seiten, die der Kern dafür braucht (neue Seiten: keine, Papier: die Seite ohne Elemente).
	const recordOps = (pages, ops) => history.record({ pages }, ops);
	const page = () => (st.doc ? st.doc.pages[st.idx] : null);
	const imagesOf = (pg) => (pg.images || (pg.images = []));

	// Teile des Hefts (heft-paint/-store/-chrome/-actions.js): teilen den Zustand st und rufen
	// einander über fx auf (erst beim Aufruf aufgelöst, daher ist die Reihenfolge hier egal).
	const fx = {};
	Object.assign(fx, createHeftStore(st, fx), createHeftPaint(st, fx), createHeftChrome(st, fx), createHeftActions(st, fx));

	// Ansicht (Zoom, Verschieben, Kacheln, Finger-Gesten): heft-viewport.js, liest den Zustand aus st;
	// input (Stift-Eingabe, weiter unten angelegt) erst beim Aufruf auflösen.
	const vp = createHeftViewport(st, {
		penRecently: () => input.penRecently(), touchNavigates: () => input.touchNavigates(),
		drawStroke, renderPageTo: fx.renderPageTo, applyTransform: fx.applyTransform, redrawBasePage: fx.redrawBasePage, redrawBasePageAsync: fx.redrawBasePageAsync, paintLayerAsync: fx.paintLayerAsync, viewChanged,
		// Zwei-/Drei-Finger-Tipp: rückgängig / wiederholen.
		undo, redo,
	});
	const {
		view, viewport, contentSize, scrollEl, navReset, animateTo, layout,
		visiblePageIndices, pageRectForTile, renderDetailTile, renderVisiblePages, applyTouchAction,
		onPenBoundary, onTouchStart, onTouchMove, onTouchEnd, onTouchCancel, onWheelZoom,
	} = vp;
	let scrollSettleTimer = 0;

	// Stift-Eingabe (heft-input.js): arbeitet direkt auf st.
	const input = createHeftInput(st, {
		vp,
		imagesOf, textsOf: fx.textsOf, hitText: fx.hitText, redrawPage: fx.redrawPage, updateChrome: fx.updateChrome, dropLasso: fx.dropLasso, recordEdit, refresh: fx.refresh,
		openTextEditor: fx.openTextEditor, setWriting: fx.setWriting, drawStroke, scheduleSave: fx.scheduleSave, renderThumb: fx.renderThumb,
	});
	const { onDown, onMove, onUp } = input;
	// Ende jeder Geste: liegengebliebene Fremdänderungen jetzt übernehmen (während des Strichs warten sie).
	function onGestureEnd(e) { onUp(e); fx.scheduleAdopt(); }

	// Rückgängig/Wiederholen: der Kern wendet den Schritt an (nur die berührten Elemente gehen über
	// die WASM-Grenze); Auswahl und Lasso folgen über IDs, nur die betroffenen Seiten werden neu gezeichnet.
	function applyHistory(isRedo) {
		PERF_PROFILER.measure("heft.undo-redo", () => {
			const before = st.doc && st.doc.pages.map((pg) => pg.id);
			const step = history.step(st.doc, isRedo);
			if (!step) return;
			st.doc.pages = step.pages;
			if (step.structural) {
				st.sel = null; st.lassoSel = null;
				const fresh = st.doc.pages.findIndex((pg) => !before.includes(pg.id));
				const keep = st.doc.pages.findIndex((pg) => pg.id === before[st.idx]);
				fx.scheduleSave(); rebuildScroll();
				fx.go(fresh >= 0 ? fresh : keep >= 0 ? keep : Math.min(st.idx, st.doc.pages.length - 1));
				return;
			}
			fx.relinkSelection(st.doc);
			if (st.lassoSel) st.lassoSel.bounds = lassoSelectionBounds(st.lassoSel.strokes, st.lassoSel.images, st.lassoSel.texts);
			for (const id of step.pageIds) {
				const i = st.doc.pages.findIndex((pg) => pg.id === id);
				if (i < 0) continue;
				fx.scheduleSave(id); fx.redrawPage(i); fx.renderThumb(i);
			}
			fx.updateChrome();
		}, { isRedo }, 16);
	}
	function undo() { applyHistory(false); }
	function redo() { applyHistory(true); }

	// Nach jeder Ansichtsaenderung: welche Seite ist gerade die aktuelle?
	function viewChanged() {
		if (!st.host || !st.doc) return;
		clearTimeout(scrollSettleTimer);
		scrollSettleTimer = setTimeout(() => {
			scrollSettleTimer = 0;
			if (!st.host || !st.doc) return;
			const best = vp.centerPageIndex();
			if (best >= 0 && best !== st.idx) { st.idx = best; fx.updateChrome(); rememberPos(); }
			rememberView();
		}, 80);
	}

	function bindCanvas() {

		st.canvases = st.host ? [...st.host.querySelectorAll(".heft-canvas")] : [];
		st.pageSlots = st.canvases.map((cv) => cv.closest(".heft-page-slot"));
		const scroll = scrollEl();

		st.detailCanvases = st.pageSlots.map((slot) => {
			if (!slot || !scroll) return null;
			const d = document.createElement("canvas");
			d.className = "heft-detail-canvas";
			d.style.display = "none";
			scroll.appendChild(d);
			return d;
		});

		st.wetCanvases = st.pageSlots.map((slot) => {
			if (!slot || !scroll) return null;
			const d = document.createElement("canvas");
			d.className = "heft-wet-canvas";
			d.style.display = "none";
			scroll.appendChild(d);
			return d;
		});
		st.canvases.forEach((cv) => {
			cv.addEventListener("pointerdown", onDown);
			cv.addEventListener("pointermove", onMove);
			cv.addEventListener("pointerup", onGestureEnd);
			cv.addEventListener("pointercancel", onGestureEnd);

			cv.addEventListener("pointerover", onPenBoundary);
			cv.addEventListener("pointerout", onPenBoundary);
		});

		applyTouchAction();
	}
	function bindScroll() {
		const scroll = st.host.querySelector(".heft-scroll");
		if (!scroll) return;
		scroll.addEventListener("wheel", onWheelZoom, { passive: false });
		scroll.addEventListener("touchstart", onTouchStart, { passive: false });
		scroll.addEventListener("touchmove", onTouchMove, { passive: false });
		scroll.addEventListener("touchend", onTouchEnd, { passive: true });
		scroll.addEventListener("touchcancel", onTouchCancel, { passive: true });
		scroll.style.touchAction = "none";
		scroll.style.overflow = "hidden";
	}

	let pull = null;
	function bindPullToAdd() {
		const scroll = scrollEl();
		if (!scroll || scroll.dataset.hepull) return;
		scroll.dataset.hepull = "1";
		const atEnd = () => { const vp = viewport(); return !!vp && view.y + vp.height / view.k >= contentSize().h - 6; };
		scroll.addEventListener("touchstart", (ev) => { pull = { y0: ev.touches[0].clientY, startAtEnd: atEnd(), armed: false }; }, { passive: true });
		scroll.addEventListener("touchmove", (ev) => {
			if (!pull || !pull.startAtEnd) return;
			const dy = pull.y0 - ev.touches[0].clientY;
			const btn = scroll.querySelector(".heft-addpage");
			// Der Geist-Knopf stand vorher IMMER unter der letzten Seite. Jetzt holt erst das
			// Hochziehen ihn hervor (ab 12px), ab 70px löst Loslassen aus.
			if (btn) btn.classList.toggle("pulling", atEnd() && dy > 12);
			if (atEnd() && dy > 70) { pull.armed = true; if (btn) { btn.classList.add("armed"); btn.innerHTML = lead("arrow-up") + "Loslassen: neue Seite"; } }
			else if (pull.armed) { pull.armed = false; if (btn) { btn.classList.remove("armed"); btn.textContent = "＋ Neue Seite"; } }
		}, { passive: true });
		scroll.addEventListener("touchend", () => {
			const btn = scroll.querySelector(".heft-addpage");
			if (btn) { btn.classList.remove("pulling", "armed"); btn.textContent = "＋ Neue Seite"; }
			if (pull && pull.armed) fx.addPageAtEnd();
			pull = null;
		});
	}
	function rebuildScroll() {
		if (!st.host || !st.doc) return;
		const scroll = st.host.querySelector(".heft-scroll");
		if (!scroll) return;
		// Die Ansicht haengt nur an view, nicht am DOM: merken, neu aufbauen,
		// zurueckschreiben. Kein Scroll-Anker und kein Nachziehen ueber Frames mehr.
		const keep = { x: view.x, y: view.y, k: view.k };
		// Seiten neu angeordnet (einfügen, importieren, Sync): pageIdx der Auswahl zeigte
		// sonst auf eine fremde Seite -> Duplizieren landete dort.
		st.lassoSel = null;
		scroll.innerHTML = fx.pagesHtml();
		bindCanvas();
		view.x = keep.x; view.y = keep.y; view.k = keep.k;
		layout();
	}
	async function mount(container, pageId) {
		const finish = PERF_PROFILER.start("heft.mount", { pageId }, 30);
		let finishView = null;
		try {
			unmount();
			const token = mountToken;
			st.host = container;
			st.pid = pageId;
			if (getComputedStyle(st.host).position === "static") st.host.style.position = "relative";
			st.host.innerHTML = '<div class="heft-loading" role="status">Heft laden…</div>';
			fx.startStore(pageId);
			st.doc = await PERF_PROFILER.run("heft.load", () => fx.load(pageId), { pageId }, 30);
			if (token !== mountToken || st.pid !== pageId) return;
			// Speicher: Bilder zuvor geöffneter Hefte freigeben (Scans sind schnell Hunderte MB).
			STATE.releaseHeftBlobs(st.doc.pages.flatMap((pg) => pageImages(pg).map((im) => im.ref).filter(Boolean)));
			finishView = PERF_PROFILER.start("heft.mount-view", { pages: st.doc.pages.length }, 16);
			st.idx = Math.min(lastPage(pageId), st.doc.pages.length - 1); st.sel = null; history.clear(); st.insertPos = "after";
			view.x = 0; view.y = 0; view.k = 1; navReset();
			st.expanded = false;
			st.host.innerHTML = fx.viewHtml();
			bindPullToAdd();
			st.host.addEventListener("click", fx.onHostClick);
			st.host.addEventListener("pointerdown", fx.onHostPointerDown);
			st.host.addEventListener("pointerup", fx.onHostPointerUp);
			st.host.addEventListener("pointercancel", fx.onHostPointerUp);
			document.addEventListener("keydown", fx.onKey);
			resizeFn = () => layout(true);
			window.addEventListener("resize", resizeFn);

			if (window.ResizeObserver) {
				resizeObserver = new ResizeObserver(() => layout(true));
				resizeObserver.observe(st.host);
			}
			bindCanvas();
			bindScroll();
			fx.bindTrayDrag();
			finishView();
			PERF_PROFILER.measure("heft.layout", () => layout(), { pages: st.doc.pages.length }, 16);
			// Zuletzt gesehene Ansicht (Seite + Ausschnitt + Zoom) genau wiederherstellen; sonst zur letzten Seite.
			const savedView = savedViews()[pageId];
			if (savedView && savedView.i === st.idx && vp.restoreAnchor(savedView)) { /* steht schon richtig */ }
			else if (st.idx) PERF_PROFILER.measure("heft.go", () => fx.go(st.idx), { page: st.idx }, 16);

			purgeOrphanLegacyInk();
			pruneSnapshots(pageId).catch(() => {}); // abgelaufene Verlauf-Snapshots beim Öffnen wegräumen
		} finally {
			finishView?.(); // idempotent: schließt die Messung auch nach einem Fehler
			finish();
		}
	}
	function unmount(discardPending = false) {
		mountToken++;
		rememberPos();
		rememberView();
		fx.closePop();
		fx.resetActions();
		// Offener Text-Editor MUSS vor dem Flush zu: inlineEd überlebte unmount, das nächste
		// openTextEditor committete den alten Text ins dann geladene Heft.
		fx.closeTextEditor(true);

		fx.flushSave(discardPending);
		if (st.host) {
			st.host.removeEventListener("click", fx.onHostClick);
			st.host.removeEventListener("pointerdown", fx.onHostPointerDown);
			st.host.removeEventListener("pointerup", fx.onHostPointerUp);
			st.host.removeEventListener("pointercancel", fx.onHostPointerUp);
			st.host.innerHTML = "";
		}
		document.removeEventListener("keydown", fx.onKey);
		if (resizeFn) { window.removeEventListener("resize", resizeFn); resizeFn = null; }
		if (resizeObserver) { resizeObserver.disconnect(); resizeObserver = null; }
		if (st.pid) dropThumbs(st.pid); // war eine wortgleiche Kopie von dropThumbs
		Object.keys(fx.imgCache).forEach((k) => { fx.imgCache[k].src = ""; delete fx.imgCache[k]; });
		st.host = null; st.pid = null; st.doc = null; st.idx = 0; st.canvases = []; st.pageSlots = []; st.detailCanvases = []; st.wetCanvases = [];
		st.drawing = null; st.sel = null; st.lassoSel = null; history.clear();
		input.reset();

		vp.reset(); clearTimeout(scrollSettleTimer); scrollSettleTimer = 0;
		fx.resetChrome();
	}

	async function thumbnail(pageId, pageIndex, width) {
		const i = pageIndex || 0, w = width || 220;
		const key = pageId + ":" + i + ":" + w;
		if (thumbs[key]) return thumbs[key];

		if (thumbJobs[key]) return thumbJobs[key];
		const job = (async () => {
			const pg = await previewPage(pageId, i);
			if (!pg) return null;
			const imgOf = fx.imagesFor(pageId);
			await fx.decodeImages([pg], imgOf);
			const c = fx.renderPageCanvas(pg, w, -1, imgOf);
			const url = c.toDataURL("image/png");
			thumbs[key] = url;
			// Speicher-Limit (FIFO): Thumbnails vieler Hefte (Embeds/Bibliothek) wuchsen
			// unbegrenzt — älteste Einträge fliegen raus und werden bei Bedarf neu gerendert.
			const keys = Object.keys(thumbs);
			for (let i = 0; i < keys.length - THUMB_MAX; i++) delete thumbs[keys[i]];
			return url;
		})();
		thumbJobs[key] = job;
		try { return await job; }
		finally { delete thumbJobs[key]; }
	}
	async function hydrateEmbeds(root) {
		const nodes = (root || document).querySelectorAll("[data-heftembed]");
		for (const el of nodes) {
			const id = el.dataset.heftembed;
			if (!id || el.dataset.heftdone) continue;
			el.dataset.heftdone = "1";
			try {
				const url = await thumbnail(id, 0, 320);
				el.innerHTML = (url ? '<img class="heft-embed-img" src="' + url + '" alt="Heft-Vorschau">' : "") +
					'<span class="heft-embed-label">' + lead("notebook") + U.esc((S.pages[id] && S.pages[id].title) || "Heft") + " · " + fx.pagesOf(id) + " Seite(n)</span>";
			} catch (e) {
				delete el.dataset.heftdone;
				el.innerHTML = '<span class="heft-embed-label">' + lead("notebook") + U.esc((S.pages[id] && S.pages[id].title) || "Heft") + " öffnen</span>";
				console.warn("Heft: Embed-Vorschau fehlgeschlagen", e);
			}
		}
	}

	// Eine Seite für Vorschau, Miniatur oder Seitenbild: aus der offenen Arbeitskopie (zeigt auch
	// Ungespeichertes), sonst nur diese eine Seite aus dem Kern samt ihrer Bilddaten.
	async function previewPage(pageId, pageIdx) {
		const i = Math.max(0, pageIdx | 0);
		if (pageId === st.pid && st.doc) return st.doc.pages[i] || null;
		const pg = STATE.heftPage(pageId, i);
		const refs = pageImages(pg).map((im) => im.ref).filter(Boolean);
		if (refs.length) await STATE.hydrateHeftBlobs(refs);
		return pg;
	}

	async function pageAsDataUrl(pageId, pageIdx, w = 1200) {
		if (!pageId) return null;
		const pg = await previewPage(pageId, pageIdx || 0);
		if (!pg) return null;
		const imgOf = fx.imagesFor(pageId);
		await fx.decodeImages([pg], imgOf);
		return fx.renderPageCanvas(pg, w, -1, imgOf).toDataURL("image/png");
	}


	Object.assign(fx, { rememberPos, dropThumbs, dropAllThumbs, history, recordEdit, recordOps, page, imagesOf, vp, view, viewport, animateTo, visiblePageIndices, renderDetailTile, renderVisiblePages, applyTouchAction, undo, redo, rebuildScroll });

	return {
		// Arbeitskopie des geöffneten Hefts (sonst null): zeigt auch noch nicht Gespeichertes.
		openDoc: (p) => (p && p === st.pid && st.doc ? st.doc : null),
		mount, unmount, saveNow: fx.saveNow, restoreDoc: fx.restoreDoc, pagesOf: fx.pagesOf, lastPage, thumbnail, hydrateEmbeds, pageAsDataUrl, pdfBlob: fx.pdfBlob, exportPdf: fx.exportPdf, openImportDialog: fx.openImportDialog,
		// Dateien (Bild/PDF) als Seitenvorlagen einfügen, ohne Dialog (MCP): position "start"|"before"|"after"|"end" oder Index.
		importFiles: (targetId, files, position) => fx.importFilesIntoHeft(targetId, files, position),
		// Nur für test/heft.test.mjs nach außen gereicht:
		renderPageTo: fx.renderPageTo, pageRectForTile, strokeGeometry, scaleStrokeFrom, lassoTouchAction,
		get activeId() { return st.pid; },
		get activeDoc() { return st.doc; },
		get activeIndex() { return st.idx; },
		isWriting: () => !!(st.pid && input.isWriting()),
		// Absturz-Spur im Profiler: dekodierte Bilder des offenen Hefts (liegen nicht im DOM)
		memoryStats() {
			let px = 0, n = 0;
			for (const im of Object.values(fx.imgCache)) if (im.naturalWidth) { px += im.naturalWidth * im.naturalHeight; n++; }
			return { imageCount: n, imageMb: Math.round(px * 4 / 104857.6) / 10, heftPages: st.doc ? st.doc.pages.length : 0, heftPage: st.pid ? st.idx : -1 };
		},
	};
})();

BUS.provide("heft:is-writing", () => HEFT.isWriting());


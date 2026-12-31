"use strict";
import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { pageImages } from "./heft-document-core.js";
import { pruneSnapshots } from "./heft-storage.js";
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

// heft.js — GoodNotes-Kern für Impala67 (v13): Log-basierte Heft-Persistenz (heftOps),
// Arbeitskopie im Editor, Sync über Differenzen statt Drive-Blobs.

export const HEFT = (() => {
	// Gecachter JSON-Zugriff auf localStorage: vermeidet wiederholtes JSON.parse im Hot-Path
	// (z. B. viewChanged / Startseiten-Vorschau), bleibt aber bei externen Änderungen konsistent.
	function createJsonStore(key) {
		let rawCache, dataCache;
		return {
			read() {
				let raw = null;
				try { raw = localStorage.getItem(key); } catch { return {}; }
				if (raw === rawCache && dataCache) return dataCache;
				rawCache = raw;
				try {
					const parsed = raw ? JSON.parse(raw) : null;
					dataCache = parsed && typeof parsed === "object" ? parsed : {};
				} catch {
					dataCache = {};
				}
				return dataCache;
			},
			write(data) {
				try {
					const raw = JSON.stringify(data);
					localStorage.setItem(key, raw);
					rawCache = raw;
					dataCache = data;
				} catch {
					rawCache = undefined; // Speicher voll: Cache bei nächstem Read neu synchronisieren
				}
			},
		};
	}

	// POS_KEY bleibt eine reine Seitenzahl-Map (für Startseite & native Apps); VIEW_KEY hält Seite/Ausschnitt/Zoom.
	const posStore = createJsonStore("impala67HeftPos");
	const viewStore = createJsonStore("impala67HeftView");
	const lastPage = (p) => posStore.read()[p] || 0;

	function rememberPos() {
		if (!st.pid) return;
		const all = posStore.read();
		if (all[st.pid] === st.idx) return;
		all[st.pid] = st.idx;
		posStore.write(all);
	}

	function rememberView() {
		if (!st.pid || !st.doc) return;
		const a = vp.anchor();
		if (!a) return;
		const all = viewStore.read(), old = all[st.pid];
		if (old && old.i === a.i && old.fx === a.fx && old.fy === a.fy && old.k === a.k) return;
		all[st.pid] = a;
		viewStore.write(all);
	}

	const thumbs = new Map();
	const thumbJobs = new Map();
	const THUMB_MAX = 60; // FIFO-Limit gegen unbegrenztes Data-URL-Wachstum
	const dropThumbs = (p) => {
		const prefix = p + ":";
		for (const k of thumbs.keys()) if (k.startsWith(prefix)) thumbs.delete(k);
	};
	const dropAllThumbs = () => thumbs.clear();

	const savedTools = loadToolPrefs();
	const st = {
		host: null, pid: null, doc: null, idx: 0,
		canvases: [], detailCanvases: [], wetCanvases: [], pageSlots: [],
		tool: "pen", color: savedTools.color, size: savedTools.size, onlyPen: savedTools.onlyPen,
		eraserSize: savedTools.eraserSize, eraserMode: savedTools.eraserMode, expanded: false,
		drawing: null, sel: null, lassoSel: null, clipboard: null, lassoRecolorOpen: false,
		pens: savedTools.pens, penSlot: savedTools.penSlot,
		editingTxtId: null,
		pop: null, exportSel: null, chromeMin: false, insertPos: "after", suppressPageClickUntil: 0,
	};
	({ color: st.color, size: st.size } = st.pens[st.penSlot]);

	let resizeFn = null, resizeObserver = null, mountToken = 0, scrollSettleTimer = 0;
	const pull = { active: false, y0: 0, pulling: false, armed: false, btn: null };
	const resetPull = () => { pull.active = false; pull.pulling = false; pull.armed = false; pull.btn = null; };

	const history = createHeftUndo();
	const recordEdit = (pageIdx, before, after = {}) => history.recordItems(st.doc?.pages[pageIdx], before, after);
	const recordOps = (pages, ops) => history.record({ pages }, ops);
	const page = () => (st.doc ? st.doc.pages[st.idx] : null);
	const imagesOf = (pg) => (pg.images || (pg.images = []));

	function pushImageRefs(pg, out) {
		const imgs = pageImages(pg);
		for (let i = 0; i < imgs.length; i++) {
			const ref = imgs[i].ref;
			if (ref) out.push(ref);
		}
		return out;
	}

	const fx = {};
	Object.assign(fx, createHeftStore(st, fx), createHeftPaint(st, fx), createHeftChrome(st, fx), createHeftActions(st, fx));

	const vp = createHeftViewport(st, {
		penRecently: () => input.penRecently(), touchNavigates: () => input.touchNavigates(),
		drawStroke, renderPageTo: fx.renderPageTo, applyTransform: fx.applyTransform,
		redrawBasePage: fx.redrawBasePage, redrawBasePageAsync: fx.redrawBasePageAsync,
		paintLayerAsync: fx.paintLayerAsync, viewChanged, undo, redo,
	});
	const {
		view, viewport, contentSize, scrollEl, navReset, animateTo, layout,
		visiblePageIndices, pageRectForTile, renderDetailTile, renderVisiblePages, applyTouchAction,
		onPenBoundary, onTouchStart, onTouchMove, onTouchEnd, onTouchCancel, onWheelZoom,
	} = vp;

	const input = createHeftInput(st, {
		vp, imagesOf, textsOf: fx.textsOf, hitText: fx.hitText, redrawPage: fx.redrawPage,
		updateChrome: fx.updateChrome, dropLasso: fx.dropLasso, recordEdit, refresh: fx.refresh,
		openTextEditor: fx.openTextEditor, textEditorOpen: fx.textEditorOpen, closeTextEditor: fx.closeTextEditor, setWriting: fx.setWriting, drawStroke,
		scheduleSave: fx.scheduleSave, renderThumb: fx.renderThumb,
	});
	const { onDown, onMove, onUp } = input;
	fx.cancelDrawing = input.cancelDrawing;
	function onGestureEnd(e) { onUp(e); fx.scheduleAdopt(); }

	const CANVAS_EVENTS = [
		["pointerdown", onDown],
		["pointermove", onMove],
		["pointerup", onGestureEnd],
		["pointercancel", onGestureEnd],
		["pointerover", onPenBoundary],
		["pointerout", onPenBoundary],
	];
	const SCROLL_EVENTS = [
		["wheel", onWheelZoom, { passive: false }],
		["touchstart", onTouchStart, { passive: false }],
		["touchmove", onTouchMove, { passive: false }],
		["touchend", onTouchEnd, { passive: true }],
		["touchcancel", onTouchCancel, { passive: true }],
	];
	const HOST_EVENTS = [
		["click", fx.onHostClick],
		["pointerdown", fx.onHostPointerDown],
		["pointerup", fx.onHostPointerUp],
		["pointercancel", fx.onHostPointerUp],
	];

	function toggleHostListeners(host, on) {
		const method = on ? "addEventListener" : "removeEventListener";
		for (let i = 0; i < HOST_EVENTS.length; i++) host[method](HOST_EVENTS[i][0], HOST_EVENTS[i][1]);
	}

	function applyHistory(isRedo) {
		PERF_PROFILER.measure("heft.undo-redo", () => {
			input.cancelDrawing();
			const before = st.doc ? st.doc.pages.map((pg) => pg.id) : null;
			const step = history.step(st.doc, isRedo);
			if (!step) return;
			const pages = st.doc.pages = step.pages;
			if (step.structural) {
				st.sel = null; st.lassoSel = null;
				const beforeSet = new Set(before);
				const prevId = before[st.idx];
				let fresh = -1, keep = -1;
				for (let i = 0; i < pages.length; i++) {
					const id = pages[i].id;
					if (!beforeSet.has(id)) { fresh = i; break; }
					if (keep < 0 && id === prevId) keep = i;
				}
				fx.scheduleSave();
				rebuildScroll();
				fx.go(fresh >= 0 ? fresh : keep >= 0 ? keep : Math.min(st.idx, pages.length - 1));
				return;
			}
			// Rückgängig hebt die Auswahl einer Form auf (wie in den Apps); der Lasso-Rahmen bleibt.
			if (st.sel?.shapeId) { const spi = st.sel.pageIdx; st.sel = null; fx.redrawPage(spi); }
			fx.relinkSelection(st.doc);
			if (st.lassoSel) st.lassoSel.bounds = lassoSelectionBounds(st.lassoSel.strokes, st.lassoSel.images, st.lassoSel.texts);
			const idxById = step.pageIds.length > 1 ? new Map(pages.map((pg, i) => [pg.id, i])) : null;
			for (const id of step.pageIds) {
				const i = idxById ? (idxById.get(id) ?? -1) : pages.findIndex((pg) => pg.id === id);
				if (i < 0) continue;
				fx.scheduleSave(id); fx.redrawPage(i); fx.renderThumb(i);
			}
			fx.updateChrome();
		}, { isRedo }, 16);
	}
	function undo() { applyHistory(false); }
	function redo() { applyHistory(true); }

	let handleScale = 0;
	function settleView() {
		scrollSettleTimer = 0;
		if (!st.host || !st.doc) return;
		const best = vp.centerPageIndex();
		if (best >= 0 && best !== st.idx) { st.idx = best; fx.updateChrome(); rememberPos(); }
		rememberView();
		// Nach dem Zoomen die Griffe einer ausgewählten Form wieder in Bildschirmgröße zeichnen.
		if (handleScale !== vp.scale()) {
			handleScale = vp.scale();
			if (st.sel?.shapeId && !st.drawing) fx.redrawPage(st.sel.pageIdx);
		}
	}
	function viewChanged() {
		if (!st.host || !st.doc) return;
		if (scrollSettleTimer) clearTimeout(scrollSettleTimer);
		scrollSettleTimer = setTimeout(settleView, 80);
	}

	function makeOverlayCanvas(cls) {
		const c = document.createElement("canvas");
		c.className = cls;
		c.style.display = "none";
		return c;
	}

	function bindCanvas() {
		const canvases = st.host ? [...st.host.querySelectorAll(".heft-canvas")] : [];
		const n = canvases.length;
		const pageSlots = new Array(n);
		const detailCanvases = new Array(n);
		const wetCanvases = new Array(n);
		const scroll = scrollEl();
		const detailFrag = scroll && n ? document.createDocumentFragment() : null;
		const wetFrag = scroll && n ? document.createDocumentFragment() : null;

		for (let i = 0; i < n; i++) {
			const cv = canvases[i];
			const slot = cv.closest(".heft-page-slot");
			pageSlots[i] = slot;
			if (slot && detailFrag) {
				const d = makeOverlayCanvas("heft-detail-canvas");
				const w = makeOverlayCanvas("heft-wet-canvas");
				detailCanvases[i] = d;
				wetCanvases[i] = w;
				detailFrag.appendChild(d);
				wetFrag.appendChild(w);
			} else {
				detailCanvases[i] = null;
				wetCanvases[i] = null;
			}
			for (let j = 0; j < CANVAS_EVENTS.length; j++) cv.addEventListener(CANVAS_EVENTS[j][0], CANVAS_EVENTS[j][1]);
		}
		if (detailFrag) {
			detailFrag.appendChild(wetFrag);
			scroll.appendChild(detailFrag);
		}
		st.canvases = canvases;
		st.pageSlots = pageSlots;
		st.detailCanvases = detailCanvases;
		st.wetCanvases = wetCanvases;
		applyTouchAction();
	}

	function bindScroll() {
		const scroll = scrollEl();
		if (!scroll) return;
		for (let i = 0; i < SCROLL_EVENTS.length; i++) {
			scroll.addEventListener(SCROLL_EVENTS[i][0], SCROLL_EVENTS[i][1], SCROLL_EVENTS[i][2]);
		}
		scroll.style.touchAction = "none";
		scroll.style.overflow = "clip"; // „hidden“ ließe der Browser beim Tippen scrollen, die Ansicht rechnet nur mit transform
	}

	function bindPullToAdd() {
		const scroll = scrollEl();
		if (!scroll || scroll.dataset.hepull) return;
		scroll.dataset.hepull = "1";
		const atEnd = () => { const v = viewport(); return !!v && view.y + v.height / view.k >= contentSize().h - 6; };
		const finishPull = (trigger) => {
			if (!pull.active) return;
			const wasArmed = pull.armed;
			const btn = pull.btn;
			if (btn && (pull.pulling || wasArmed)) {
				btn.classList.remove("pulling", "armed");
				btn.textContent = "＋ Neue Seite";
			}
			resetPull();
			if (trigger && wasArmed) fx.addPageAtEnd();
		};

		scroll.addEventListener("touchstart", (ev) => {
			// Zeichnet die Berührung (Stift, Finger, Lasso) oder zoomen zwei Finger, ist das kein Hochziehen.
			const startAtEnd = ev.touches.length === 1 && !st.drawing && atEnd();
			resetPull();
			if (!startAtEnd) return;
			pull.active = true;
			pull.y0 = ev.touches[0].clientY;
			pull.btn = scroll.querySelector(".heft-addpage");
		}, { passive: true });

		scroll.addEventListener("touchmove", (ev) => {
			if (!pull.active || !ev.touches.length) return;
			if (st.drawing || ev.touches.length > 1) { finishPull(false); return; }
			const dy = pull.y0 - ev.touches[0].clientY;
			const end = (dy > 12 || pull.pulling || pull.armed) && atEnd();
			const nextPulling = end && dy > 12;
			const nextArmed = end && dy > 70;
			const btn = pull.btn;
			if (nextPulling !== pull.pulling) {
				pull.pulling = nextPulling;
				if (btn) btn.classList.toggle("pulling", nextPulling);
			}
			if (nextArmed !== pull.armed) {
				pull.armed = nextArmed;
				if (btn) {
					btn.classList.toggle("armed", nextArmed);
					if (nextArmed) btn.innerHTML = lead("arrow-up") + "Loslassen: neue Seite";
					else btn.textContent = "＋ Neue Seite";
				}
			}
		}, { passive: true });

		scroll.addEventListener("touchend", () => finishPull(true), { passive: true });
		scroll.addEventListener("touchcancel", () => finishPull(false), { passive: true });
	}

	function rebuildScroll() {
		if (!st.host || !st.doc) return;
		const scroll = scrollEl();
		if (!scroll) return;
		const { x, y, k } = view;
		st.lassoSel = null;
		resetPull();
		scroll.innerHTML = fx.pagesHtml();
		bindCanvas();
		view.x = x; view.y = y; view.k = k;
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

			// Bilder zuvor geöffneter Hefte freigeben (Scans belegen sonst Hunderte MB).
			const refs = [];
			for (let i = 0; i < st.doc.pages.length; i++) pushImageRefs(st.doc.pages[i], refs);
			STATE.releaseHeftBlobs(refs);

			finishView = PERF_PROFILER.start("heft.mount-view", { pages: st.doc.pages.length }, 16);
			st.idx = Math.min(lastPage(pageId), st.doc.pages.length - 1);
			st.sel = null;
			history.clear();
			st.insertPos = "after";
			view.x = 0; view.y = 0; view.k = 1;
			navReset();
			st.expanded = false;
			st.host.innerHTML = fx.viewHtml();

			bindPullToAdd();
			toggleHostListeners(st.host, true);
			document.addEventListener("keydown", fx.onKey);
			resizeFn = () => layout(true);
			window.addEventListener("resize", resizeFn);
			if (window.ResizeObserver) {
				resizeObserver = new ResizeObserver(resizeFn);
				resizeObserver.observe(st.host);
			}
			bindCanvas();
			bindScroll();
			fx.bindTrayDrag();
			finishView();

			PERF_PROFILER.measure("heft.layout", () => layout(), { pages: st.doc.pages.length }, 16);
			const savedView = viewStore.read()[pageId];
			if (!(savedView && savedView.i === st.idx && vp.restoreAnchor(savedView)) && st.idx) {
				PERF_PROFILER.measure("heft.go", () => fx.go(st.idx), { page: st.idx }, 16);
			}
			pruneSnapshots(pageId).catch(() => {});
		} finally {
			finishView?.();
			finish();
		}
	}

	function unmount(discardPending = false) {
		mountToken++;
		rememberPos();
		rememberView();
		fx.closePop();
		fx.resetActions();
		// Offener Text-Editor muss vor dem Flush schließen, damit nichts ins nächste Heft committet.
		fx.closeTextEditor(true);
		fx.cancelDrawing(); // halbe Radier- oder Lasso-Geste zurücknehmen statt ohne Rückgängig-Schritt stehen zu lassen
		fx.flushSave(discardPending);

		if (st.host) {
			toggleHostListeners(st.host, false);
			st.host.innerHTML = "";
		}
		document.removeEventListener("keydown", fx.onKey);
		if (resizeFn) { window.removeEventListener("resize", resizeFn); resizeFn = null; }
		if (resizeObserver) { resizeObserver.disconnect(); resizeObserver = null; }
		if (st.pid) dropThumbs(st.pid);
		for (const k in fx.imgCache) { fx.imgCache[k].src = ""; delete fx.imgCache[k]; }

		st.host = null; st.pid = null; st.doc = null; st.idx = 0;
		st.canvases = []; st.pageSlots = []; st.detailCanvases = []; st.wetCanvases = [];
		input.reset();
		st.drawing = null; st.sel = null; st.lassoSel = null;
		resetPull();
		history.destroy();
		vp.reset();
		if (scrollSettleTimer) { clearTimeout(scrollSettleTimer); scrollSettleTimer = 0; }
		fx.resetChrome();
	}

	async function previewPage(pageId, pageIdx) {
		const i = Math.max(0, pageIdx | 0);
		if (pageId === st.pid && st.doc) return st.doc.pages[i] || null;
		// Eben geschlossen und noch am Speichern: Die Startseite zeigte sonst den Stand davor und merkte ihn sich.
		await fx.pendingSave();
		const pg = STATE.heftPage(pageId, i);
		const refs = pushImageRefs(pg, []);
		if (refs.length) await STATE.hydrateHeftBlobs(refs);
		return pg;
	}

	async function renderPageDataUrl(pageId, pageIdx, width) {
		const pg = await previewPage(pageId, pageIdx);
		if (!pg) return null;
		const imgOf = fx.scratchImages();
		await fx.decodeImages([pg], imgOf);
		return fx.renderPageCanvas(pg, width, -1, imgOf).toDataURL("image/png");
	}

	async function thumbnail(pageId, pageIndex, width) {
		const i = pageIndex || 0, w = width || 220;
		const key = pageId + ":" + i + ":" + w;
		const cached = thumbs.get(key);
		if (cached) return cached;
		const pending = thumbJobs.get(key);
		if (pending) return pending;

		const job = (async () => {
			const url = await renderPageDataUrl(pageId, i, w);
			if (!url) return null;
			thumbs.set(key, url);
			while (thumbs.size > THUMB_MAX) thumbs.delete(thumbs.keys().next().value);
			return url;
		})();
		thumbJobs.set(key, job);
		try { return await job; }
		finally { thumbJobs.delete(key); }
	}

	async function hydrateEmbeds(root) {
		const nodes = (root || document).querySelectorAll("[data-heftembed]");
		if (!nodes.length) return;
		const icon = lead("notebook");
		const jobs = [];
		for (let i = 0; i < nodes.length; i++) {
			const el = nodes[i];
			const id = el.dataset.heftembed;
			if (!id || el.dataset.heftdone) continue;
			el.dataset.heftdone = "1";
			jobs.push((async () => {
				try {
					const url = await thumbnail(id, 0, 320);
					const title = U.esc(S.pages[id]?.title || "Heft");
					el.innerHTML = (url ? '<img class="heft-embed-img" src="' + url + '" alt="Heft-Vorschau">' : "") +
						'<span class="heft-embed-label">' + icon + title + " · " + fx.pagesOf(id) + " Seite(n)</span>";
				} catch (e) {
					delete el.dataset.heftdone;
					const title = U.esc(S.pages[id]?.title || "Heft");
					el.innerHTML = '<span class="heft-embed-label">' + icon + title + " öffnen</span>";
					console.warn("Heft: Embed-Vorschau fehlgeschlagen", e);
				}
			})());
		}
		if (jobs.length) await Promise.all(jobs);
	}

	async function pageAsDataUrl(pageId, pageIdx, w = 1200) {
		return pageId ? renderPageDataUrl(pageId, pageIdx || 0, w) : null;
	}

	Object.assign(fx, {
		rememberPos, dropThumbs, dropAllThumbs, history, recordEdit, recordOps, page, imagesOf,
		vp, view, viewport, animateTo, visiblePageIndices, renderDetailTile, renderVisiblePages,
		applyTouchAction, undo, redo, rebuildScroll,
	});

	return {
		openDoc: (p) => (p && p === st.pid && st.doc ? st.doc : null),
		mount, unmount, saveNow: fx.saveNow, restoreDoc: fx.restoreDoc, pagesOf: fx.pagesOf,
		lastPage, thumbnail, hydrateEmbeds, pageAsDataUrl, pdfBlob: fx.pdfBlob, exportPdf: fx.exportPdf,
		openImportDialog: fx.openImportDialog,
		importFiles: (targetId, files, position) => fx.importFilesIntoHeft(targetId, files, position),
		renderPageTo: fx.renderPageTo, pageRectForTile, strokeGeometry, scaleStrokeFrom, lassoTouchAction,
		get activeId() { return st.pid; },
		get activeDoc() { return st.doc; },
		get activeIndex() { return st.idx; },
		isWriting: () => !!(st.pid && input.isWriting()),
		memoryStats() {
			let px = 0, n = 0;
			const cache = fx.imgCache;
			for (const k in cache) {
				const im = cache[k];
				if (im.naturalWidth) { px += im.naturalWidth * im.naturalHeight; n++; }
			}
			return {
				imageCount: n,
				imageMb: Math.round(px * 4 / 104857.6) / 10,
				heftPages: st.doc ? st.doc.pages.length : 0,
				heftPage: st.pid ? st.idx : -1,
			};
		},
	};
})();

BUS.provide("heft:is-writing", () => HEFT.isWriting());

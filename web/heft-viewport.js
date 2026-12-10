"use strict";

// Heft-Ansicht: Zoom, Verschieben, Seiten- und Detail-Kacheln sowie Finger-Gesten.
// Liest Dokument/Zeichenflächen aus st (heft.js), Zeichenfunktionen über ctx.

import { U } from "./util.js";
import { PAGE_W, PAGE_H, pageHeight } from "./heft-document-core.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { createHeftGestures } from "./heft-gestures.js";

const ZOOM_MIN = 0.4, ZOOM_MAX = 6;
const PAD_X = 18, PAD_BOTTOM = 56;
const MAX_RENDER_DPR = 3, MAX_RENDER_PIXELS = 6_000_000, MAX_CANVAS_DIM = 4096;

const padTop = () => (window.innerWidth < 640 ? 36 : 46);
const snapPx = (v, dpr) => Math.round(v * dpr) / dpr;
const emptyGeometry = () => ({ viewport: null, content: { w: 1, h: 1 }, pages: [] });
const readRadius = (el) => (el ? parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0 : 0);

function clearCtx(x, cv) {
	x.setTransform(1, 0, 0, 1, 0, 0);
	x.clearRect(0, 0, cv.width, cv.height);
}

function tileTransform(x, t) {
	const f = t.dpr * t.k, s = t.dpr * t.scale;
	x.setTransform(s, 0, 0, s, -t.x * f, -t.y * f);
}

function budgetDpr(w, h, nativeDpr) {
	const bw = Math.max(1, w), bh = Math.max(1, h);
	return Math.max(0.5, Math.min(nativeDpr, Math.sqrt(MAX_RENDER_PIXELS / (bw * bh)), MAX_CANVAS_DIM / Math.max(bw, bh)));
}

export function createHeftViewport(st, ctx) {
	let scale = 1, fitScale = 1;
	let detailVisible = new Set();
	let zoomSettleTimer = 0, gesturePrefetchTimer = 0;
	let geometry = emptyGeometry();
	let layoutW = -1, layoutH = -1;
	let cachedHost = null, cachedScroll = null, cachedPages = null, lastTransform = "";

	// Ansicht: { x, y, k } in Basis-Pixeln (Layout ohne Zoom); ausschließlich CSS-transform auf .heft-pages.
	const view = { x: 0, y: 0, k: 1 };
	const gesture = {
		pts: new Map(), pinch: null, last: null, maxCount: 0, moved: false, startedAt: 0, restore: null,
		raf: 0, fling: 0, anim: null, paintZoom: false, vx: 0, vy: 0, lastT: 0,
		lastTap: 0, tapX: 0, tapY: 0, lastTwoTap: 0,
	};

	const clamp = (v, lo, hi) => U.clamp(v, lo, hi);
	const viewport = () => geometry.viewport;
	const contentSize = () => geometry.content;
	const nativeRenderDpr = () => Math.min(MAX_RENDER_DPR, (window.devicePixelRatio || 1) * 1.5);

	function syncDomCache() {
		const host = st.host || null;
		if (host !== cachedHost) {
			cachedHost = host;
			cachedScroll = cachedPages = null;
			lastTransform = "";
		}
	}
	function scrollEl() {
		syncDomCache();
		if (!cachedHost) return null;
		if (!cachedScroll || !cachedScroll.isConnected) cachedScroll = cachedHost.querySelector(".heft-scroll");
		return cachedScroll;
	}
	function pagesEl() {
		syncDomCache();
		if (!cachedHost) return null;
		if (!cachedPages || !cachedPages.isConnected) {
			cachedPages = cachedHost.querySelector(".heft-pages");
			lastTransform = "";
		}
		return cachedPages;
	}

	function refreshGeometry(vp) {
		const scroll = scrollEl(), pgs = pagesEl();
		if (!scroll || !pgs) { geometry = emptyGeometry(); return; }
		const rect = vp || scroll.getBoundingClientRect();
		const slots = st.pageSlots, canvases = st.canvases;
		const pages = new Array(slots.length);
		for (let i = 0; i < slots.length; i++) {
			const slot = slots[i], base = canvases[i];
			if (!slot || !base) { pages[i] = null; continue; }
			const sTop = slot.offsetTop, bLeft = base.offsetLeft, bTop = base.offsetTop;
			pages[i] = {
				top: sTop, height: slot.offsetHeight,
				x: slot.offsetLeft + bLeft, y: sTop + bTop,
				w: base.offsetWidth, h: base.offsetHeight,
				baseLeft: bLeft, baseTop: bTop,
			};
		}
		geometry = {
			viewport: { left: rect.left, top: rect.top, width: rect.width, height: rect.height },
			content: { w: pgs.offsetWidth, h: pgs.offsetHeight },
			pages,
		};
	}

	function stopAnim() {
		if (gesture.raf) cancelAnimationFrame(gesture.raf);
		if (gesture.fling) cancelAnimationFrame(gesture.fling);
		gesture.raf = gesture.fling = 0;
		gesture.paintZoom = false;
		if (gesturePrefetchTimer) { clearTimeout(gesturePrefetchTimer); gesturePrefetchTimer = 0; }
		if (gesture.anim) { gesture.anim(); gesture.anim = null; }
	}
	function navReset() {
		stopAnim();
		gesture.pts.clear();
		gesture.pinch = gesture.last = gesture.restore = null;
		gesture.maxCount = gesture.vx = gesture.vy = gesture.lastTap = gesture.lastTwoTap = 0;
		gesture.moved = false;
	}

	function clampView(v) {
		const vp = geometry.viewport;
		if (!vp) return v;
		const c = geometry.content;
		v.k = clamp(v.k, ZOOM_MIN, ZOOM_MAX);
		const vw = vp.width / v.k, vh = vp.height / v.k;
		v.x = c.w <= vw ? (c.w - vw) / 2 : clamp(v.x, 0, c.w - vw);
		v.y = c.h <= vh ? (c.h - vh) / 2 : clamp(v.y, 0, c.h - vh);
		return v;
	}

	function onPaintFrame() {
		const isZoom = !!gesture.paintZoom;
		gesture.raf = 0;
		gesture.paintZoom = false;
		paintView(false, isZoom);
	}
	function onZoomSettle() {
		zoomSettleTimer = 0;
		sharpen();
	}
	function onGesturePrefetch() {
		gesturePrefetchTimer = 0;
		if (st.host && st.doc) renderVisibleBasePages();
	}

	function paintView(commit, zooming = false) {
		const pgs = pagesEl();
		if (!pgs) return;
		clampView(view);
		scale = fitScale * view.k;
		if (!commit && pgs.style.willChange !== "transform") pgs.style.willChange = "transform";

		const dpr = window.devicePixelRatio || 1;
		const tr = `translate(${snapPx(-view.x * view.k, dpr)}px, ${snapPx(-view.y * view.k, dpr)}px) scale(${view.k.toFixed(4)})`;
		if (tr !== lastTransform) {
			pgs.style.transform = tr;
			lastTransform = tr;
		}
		positionDetailLayers(dpr);

		if (!commit) {
			if (zooming) {
				clearTimeout(zoomSettleTimer);
				zoomSettleTimer = setTimeout(onZoomSettle, 110);
			} else {
				if (gesturePrefetchTimer) clearTimeout(gesturePrefetchTimer);
				gesturePrefetchTimer = setTimeout(onGesturePrefetch, 80);
			}
			return;
		}
		if (gesturePrefetchTimer) { clearTimeout(gesturePrefetchTimer); gesturePrefetchTimer = 0; }
		if (zoomSettleTimer) { clearTimeout(zoomSettleTimer); zoomSettleTimer = 0; }
		sharpen();
	}

	function sharpen() {
		const pgs = pagesEl();
		if (!pgs) return;
		if (pgs.style.willChange !== "auto") pgs.style.willChange = "auto";
		renderVisiblePages(false, true);
		ctx.viewChanged();
	}

	function schedulePaint(zooming = false) {
		gesture.paintZoom = gesture.paintZoom || zooming;
		const pgs = pagesEl();
		if (pgs && pgs.style.willChange !== "transform") pgs.style.willChange = "transform";
		if (!gesture.raf) gesture.raf = requestAnimationFrame(onPaintFrame);
	}

	function ensureBaseCanvas(i, cv, pg, nativeDpr) {
		const pageW = PAGE_W * fitScale, pageH = pageHeight(pg) * fitScale;
		const safeDpr = budgetDpr(pageW, pageH, nativeDpr);
		cv.__heftDpr = safeDpr;
		cv.__heftScale = fitScale;
		const w = Math.max(1, Math.round(pageW * safeDpr));
		const h = Math.max(1, Math.round(pageH * safeDpr));
		if (cv.width !== w || cv.height !== h) {
			if (cv.width !== w) cv.width = w;
			if (cv.height !== h) cv.height = h;
			ctx.redrawBasePageAsync(i);
		}
	}

	function renderVisibleBasePages() {
		if (!st.doc) return;
		const pages = st.doc.pages, canvases = st.canvases, nativeDpr = nativeRenderDpr();
		const vis = visiblePageIndices();
		for (let idx = 0; idx < vis.length; idx++) {
			const i = vis[idx], cv = canvases[i];
			if (cv) ensureBaseCanvas(i, cv, pages[i], nativeDpr);
		}
	}

	function focalZoom(nextK, clientX, clientY) {
		const vp = geometry.viewport;
		if (!vp) return null;
		const k = clamp(nextK, ZOOM_MIN, ZOOM_MAX);
		const dx = clientX - vp.left, dy = clientY - vp.top;
		const inv = 1 / view.k - 1 / k;
		return { x: view.x + dx * inv, y: view.y + dy * inv, k };
	}

	function zoomAt(nextK, clientX, clientY, commit) {
		const target = focalZoom(nextK, clientX, clientY);
		if (!target) return;
		view.x = target.x; view.y = target.y; view.k = target.k;
		if (commit) paintView(true); else schedulePaint(true);
	}

	function animateTo(nx, ny, nk, dur = 300) {
		stopAnim();
		const pgs = pagesEl();
		if (pgs && pgs.style.willChange !== "transform") pgs.style.willChange = "transform";
		const fx = view.x, fy = view.y, fk = view.k;
		const to = clampView({ x: nx, y: ny, k: nk });
		const dx = to.x - fx, dy = to.y - fy, dk = to.k - fk;
		const zooming = Math.abs(dk) > 0.0001;
		gesture.anim = U.animate(dur, (t, e) => {
			view.x = fx + dx * e;
			view.y = fy + dy * e;
			view.k = fk + dk * e;
			paintView(t >= 1, zooming);
			if (t >= 1) gesture.anim = null;
		});
	}

	function animateZoom(target, clientX, clientY, dur = 280) {
		const t = focalZoom(target, clientX, clientY);
		if (t) animateTo(t.x, t.y, t.k, dur);
	}

	function pageIndicesWithin(pad) {
		const vp = geometry.viewport;
		if (!vp) return [];
		const top = view.y - pad, bot = view.y + vp.height / view.k + pad;
		const pages = geometry.pages, out = [];
		for (let i = 0; i < pages.length; i++) {
			const p = pages[i];
			if (p && p.top + p.height >= top && p.top <= bot) out.push(i);
		}
		return out;
	}

	function visiblePageIndices() {
		const vp = geometry.viewport;
		if (!vp) return [];
		return pageIndicesWithin(Math.max(400, (vp.height / view.k) * 1.2));
	}

	function pageRectForTile(r, f = fitScale) {
		const inv = 1 / Math.max(0.0001, f || 1);
		return { x: r.x * inv, y: r.y * inv, w: r.w * inv, h: r.h * inv };
	}

	function layerRectFor(i, over = 64) {
		const vp = geometry.viewport, o = geometry.pages[i];
		if (!vp || !o) return null;
		const invK = 1 / view.k, pad = over * invK;
		const x0 = Math.floor(clamp(view.x - o.x - pad, 0, o.w));
		const y0 = Math.floor(clamp(view.y - o.y - pad, 0, o.h));
		const x1 = Math.ceil(clamp(view.x + vp.width * invK - o.x + pad, 0, o.w));
		const y1 = Math.ceil(clamp(view.y + vp.height * invK - o.y + pad, 0, o.h));
		if (x1 - x0 < 2 || y1 - y0 < 2) return null;
		return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
	}

	function positionDetailLayer(cv, dpr) {
		const t = cv?.__heftTile;
		if (!t || cv.style.display === "none") return;
		const page = geometry.pages[t.pageIndex];
		if (!page) return;
		const k = view.k, s = cv.style;
		const lx = snapPx((page.x + t.x - view.x) * k, dpr);
		const ly = snapPx((page.y + t.y - view.y) * k, dpr);
		if (lx !== t._lx) { s.left = lx + "px"; t._lx = lx; }
		if (ly !== t._ly) { s.top = ly + "px"; t._ly = ly; }
		if (k !== t._lastK || page.w !== t._pw || page.h !== t._ph) {
			s.width = (t.w * k) + "px";
			s.height = (t.h * k) + "px";
			if (t.r) {
				const rr = t.r * k;
				const l = t.x <= 0, tp = t.y <= 0, rt = t.x + t.w >= page.w - 0.5, b = t.y + t.h >= page.h - 0.5;
				s.borderRadius = `${l && tp ? rr : 0}px ${rt && tp ? rr : 0}px ${rt && b ? rr : 0}px ${l && b ? rr : 0}px`;
			} else {
				s.borderRadius = "";
			}
			t._lastK = k; t._pw = page.w; t._ph = page.h;
		}
	}

	function positionDetailLayers(dpr = window.devicePixelRatio || 1) {
		const details = st.detailCanvases, wets = st.wetCanvases;
		for (let i = 0; i < details.length; i++) if (details[i]?.__heftTile) positionDetailLayer(details[i], dpr);
		for (let i = 0; i < wets.length; i++) if (wets[i]?.__heftTile) positionDetailLayer(wets[i], dpr);
	}

	function placeLayer(cv, i, r, dpr, radius) {
		if (!geometry.pages[i]) return;
		const k = view.k, sc = fitScale * k;
		const pw = Math.max(1, Math.round(r.w * dpr * k));
		const ph = Math.max(1, Math.round(r.h * dpr * k));
		if (cv.width !== pw) cv.width = pw;
		if (cv.height !== ph) cv.height = ph;
		cv.style.transformOrigin = "0 0";
		cv.style.transform = "none";
		cv.__heftDpr = dpr;
		cv.__heftScale = sc;
		cv.__heftTile = {
			pageIndex: i, x: r.x, y: r.y, w: r.w, h: r.h, dpr, k, scale: sc, r: radius,
			_lx: NaN, _ly: NaN, _lastK: NaN, _pw: NaN, _ph: NaN,
		};
		if (cv.style.display !== "block") cv.style.display = "block";
		positionDetailLayer(cv, window.devicePixelRatio || 1);
	}

	function hideLayer(cv) {
		if (!cv) return;
		if (cv.style.display !== "none") cv.style.display = "none";
		cv.__heftTile = null;
		if (cv.width || cv.height) { cv.width = 0; cv.height = 0; }
	}

	function paintDetailTile(i, background, rect, radius) {
		const tile = st.detailCanvases[i], wet = st.wetCanvases[i], pg = st.doc?.pages[i];
		if (!tile || !pg) return;
		const drawing = st.drawing;
		if (drawing && drawing.pageIdx === i && drawing.ctx && !drawing.erasing) return;
		const r = rect ?? layerRectFor(i);
		if (!r) { hideLayer(tile); hideLayer(wet); return; }

		// Radius vor allen Style-Writes lesen (vermeidet Layout-Thrashing zwischen tile & wet).
		const rad = radius ?? readRadius(st.canvases[i]);
		const dpr = budgetDpr(r.w * view.k, r.h * view.k, nativeRenderDpr());
		placeLayer(tile, i, r, dpr, rad);

		const x = tile.getContext("2d");
		x.imageSmoothingEnabled = true;
		x.imageSmoothingQuality = "high";
		const t = tile.__heftTile, f = t.dpr * t.k, s = t.dpr * t.scale, cull = pageRectForTile(r);
		if (!background || !ctx.paintLayerAsync(tile, pg, i, [s, 0, 0, s, -t.x * f, -t.y * f], cull, () => tile.__heftTile === t, () => renderDetailTile(i, true))) {
			tile.__heftJob = (tile.__heftJob || 0) + 1;
			tile.__heftPending = false;
			clearCtx(x, tile);
			tileTransform(x, t);
			ctx.renderPageTo(x, pg, i, cull);
		}
		if (wet) {
			placeLayer(wet, i, r, dpr, rad);
			clearCtx(wet.getContext("2d"), wet);
		}
	}

	function renderDetailTile(i, background = false) {
		paintDetailTile(i, background);
	}

	function tileCovers(i) {
		const tile = st.detailCanvases[i], t = tile?.__heftTile;
		if (!t || tile.style.display === "none" || t.k < view.k - 0.0001) return false;
		if (Math.abs(t.scale - fitScale * t.k) > 0.0001) return false;
		const need = layerRectFor(i, 0);
		return !!need && t.x <= need.x + 0.5 && t.y <= need.y + 0.5 &&
			t.x + t.w >= need.x + need.w - 0.5 && t.y + t.h >= need.y + need.h - 0.5;
	}

	function renderDetailTiles(force = false) {
		if (!st.doc) return;
		const finish = PERF_PROFILER.start("heft.render-tiles", { force }, 16);
		const nextList = pageIndicesWithin(Math.max(4, 64 / view.k));
		const next = new Set(nextList);
		const toHide = [], toRender = [];

		// Phase 1: DOM-Reads (getComputedStyle) vor allen DOM-Writes bündeln.
		for (const i of detailVisible) {
			if (!next.has(i)) toHide.push(i);
		}
		const drawing = st.drawing;
		for (let idx = 0; idx < nextList.length; idx++) {
			const i = nextList[idx];
			const r = layerRectFor(i);
			if (!r) { toHide.push(i); continue; }
			if (!force && tileCovers(i)) continue;
			if (!st.detailCanvases[i] || !st.doc.pages[i]) continue;
			if (drawing && drawing.pageIdx === i && drawing.ctx && !drawing.erasing) continue;
			toRender.push(i, r, readRadius(st.canvases[i]));
		}

		// Phase 2: Gebündelte DOM-Writes & Zeichenoperationen.
		for (let idx = 0; idx < toHide.length; idx++) {
			const i = toHide[idx];
			hideLayer(st.detailCanvases[i]);
			hideLayer(st.wetCanvases[i]);
		}
		for (let idx = 0; idx < toRender.length; idx += 3) {
			paintDetailTile(toRender[idx], true, toRender[idx + 1], toRender[idx + 2]);
		}
		detailVisible = next;
		finish();
	}

	function liveInkCtx(i) {
		const wet = st.wetCanvases[i];
		if (wet) {
			if (!wet.__heftTile || wet.style.display === "none") {
				const r = layerRectFor(i);
				if (r) {
					const rad = readRadius(st.canvases[i]);
					placeLayer(wet, i, r, budgetDpr(r.w * view.k, r.h * view.k, nativeRenderDpr()), rad);
				}
			}
			if (wet.__heftTile && wet.style.display !== "none") {
				const x = wet.getContext("2d");
				tileTransform(x, wet.__heftTile);
				return x;
			}
		}
		const x = st.canvases[i].getContext("2d");
		ctx.applyTransform(x);
		return x;
	}

	function clearLiveInk(i) {
		const wet = st.wetCanvases[i];
		if (!wet || !wet.__heftTile || wet.style.display === "none") return false;
		const x = wet.getContext("2d");
		clearCtx(x, wet);
		tileTransform(x, wet.__heftTile);
		return true;
	}

	function paintSubRect(cv, tileMeta, pg, i, rect) {
		const x = cv.getContext("2d");
		let a, d, e, f;
		if (tileMeta) {
			const fk = tileMeta.dpr * tileMeta.k;
			a = d = tileMeta.dpr * tileMeta.scale;
			e = -tileMeta.x * fk;
			f = -tileMeta.y * fk;
		} else {
			ctx.applyTransform(x);
			const m = x.getTransform();
			a = m.a; d = m.d; e = m.e; f = m.f;
		}
		const x0 = Math.max(0, Math.floor(a * rect.minX + e));
		const y0 = Math.max(0, Math.floor(d * rect.minY + f));
		const x1 = Math.min(cv.width, Math.ceil(a * rect.maxX + e));
		const y1 = Math.min(cv.height, Math.ceil(d * rect.maxY + f));
		if (x1 <= x0 || y1 <= y0) return;
		x.save();
		x.setTransform(1, 0, 0, 1, 0, 0);
		x.clearRect(x0, y0, x1 - x0, y1 - y0);
		x.beginPath();
		x.rect(x0, y0, x1 - x0, y1 - y0);
		x.clip();
		if (tileMeta) x.setTransform(a, 0, 0, d, e, f);
		else ctx.applyTransform(x);
		ctx.renderPageTo(x, pg, i, {
			x: (x0 - e) / a - 1, y: (y0 - f) / d - 1,
			w: (x1 - x0) / a + 2, h: (y1 - y0) / d + 2,
		});
		x.restore();
	}

	function redrawRect(i, rect) {
		const pg = st.doc?.pages[i];
		if (!pg || !rect) return false;
		const base = st.canvases[i], tile = st.detailCanvases[i];
		const tileOn = !!(tile && tile.__heftTile && tile.style.display !== "none");
		if (!base || base.width < 2 || base.__heftPending || (tileOn && tile.__heftPending)) return false;
		paintSubRect(base, null, pg, i, rect);
		if (tileOn) paintSubRect(tile, tile.__heftTile, pg, i, rect);
		return true;
	}

	function commitStrokeRender(i, stroke) {
		const finish = PERF_PROFILER.start("heft.stroke", { points: stroke?.pts?.length || 0 }, 8);
		const cv = st.canvases[i];
		if (cv && cv.width > 1) { const x = cv.getContext("2d"); ctx.applyTransform(x); ctx.drawStroke(x, stroke); }
		const tile = st.detailCanvases[i];
		if (tile && tile.__heftTile && tile.style.display !== "none") {
			const x = tile.getContext("2d");
			tileTransform(x, tile.__heftTile);
			ctx.drawStroke(x, stroke);
		}
		clearLiveInk(i);
		finish();
	}

	function renderVisiblePages(skipTiles = false, forceTiles = false) {
		if (!st.doc) return;
		const vp = geometry.viewport;
		const vh = vp ? vp.height / view.k : 0;
		const visPad = vp ? Math.max(400, vh * 1.2) : 0;
		const keepPad = vp ? vh * 3.5 : 0;
		const visTop = view.y - visPad, visBot = view.y + vh + visPad;
		const keepTop = view.y - keepPad, keepBot = view.y + vh + keepPad;
		const pages = st.doc.pages, geomPages = geometry.pages, canvases = st.canvases;
		const nativeDpr = nativeRenderDpr();

		for (let i = 0; i < canvases.length; i++) {
			const cv = canvases[i];
			if (!cv) continue;
			const g = vp ? geomPages[i] : null;
			if (!g || g.top + g.height < visTop || g.top > visBot) {
				if ((!g || g.top + g.height < keepTop || g.top > keepBot) && (cv.width !== 1 || cv.height !== 1)) {
					cv.width = 1; cv.height = 1;
				}
				hideLayer(st.detailCanvases[i]);
				hideLayer(st.wetCanvases[i]);
				continue;
			}
			ensureBaseCanvas(i, cv, pages[i], nativeDpr);
		}
		if (!skipTiles) renderDetailTiles(forceTiles);
	}

	function layout(settle = false) {
		const scroll = scrollEl(), pgs = pagesEl();
		if (!scroll) return;
		const vp = scroll.getBoundingClientRect();
		if (settle && vp.width === layoutW && vp.height === layoutH) return;
		layoutW = vp.width;
		layoutH = vp.height;

		const padT = padTop();
		const availW = Math.max(1, vp.width - 2 * PAD_X);
		const availH = Math.max(1, vp.height - padT - PAD_BOTTOM);
		const prev = fitScale || 1;
		const halfW = (vp.width / view.k) / 2, halfH = (vp.height / view.k) / 2;
		const cx = view.x + halfW, cy = view.y + halfH;
		fitScale = Math.max(0.05, Math.min(availW / PAGE_W, availH / PAGE_H, 1));

		if (pgs) {
			pgs.style.setProperty("--heft-page-w", (PAGE_W * fitScale) + "px");
			pgs.style.padding = `${padT}px ${PAD_X}px ${PAD_BOTTOM}px`;
			pgs.style.transformOrigin = "0 0";
		}
		const f = fitScale / prev;
		view.x = cx * f - halfW;
		view.y = cy * f - halfH;
		refreshGeometry(vp);
		paintView(!settle, settle);
	}

	const touch = createHeftGestures(st, ctx, {
		view, gesture, viewport, scrollEl, paintView, schedulePaint, stopAnim, navReset, zoomAt, animateZoom, ZOOM_MAX,
		clampZoom: (k) => clamp(k, ZOOM_MIN, ZOOM_MAX),
	});

	function centerPageIndex() {
		const vp = geometry.viewport;
		if (!vp) return -1;
		const mid = view.y + (vp.height / view.k) / 2;
		const pages = geometry.pages;
		let best = 0, bestD = Infinity;
		for (let i = 0; i < pages.length; i++) {
			const p = pages[i];
			if (!p) continue;
			const d = Math.abs(p.top + p.height / 2 - mid);
			if (d < bestD) { bestD = d; best = i; }
		}
		return best;
	}

	function anchor() {
		const vp = geometry.viewport, i = centerPageIndex(), pg = geometry.pages[i];
		if (!vp || !pg) return null;
		const cx = view.x + (vp.width / view.k) / 2, cy = view.y + (vp.height / view.k) / 2;
		return {
			i,
			fx: Math.round(((cx - pg.x) / pg.w) * 1e4) / 1e4,
			fy: Math.round(((cy - pg.y) / pg.h) * 1e4) / 1e4,
			k: Math.round(view.k * 1e4) / 1e4,
		};
	}

	function restoreAnchor(a) {
		const vp = geometry.viewport, pg = a && geometry.pages[a.i];
		if (!vp || !pg || !Number.isFinite(a.fx) || !Number.isFinite(a.fy) || !Number.isFinite(a.k)) return false;
		view.k = clamp(a.k, ZOOM_MIN, ZOOM_MAX);
		view.x = pg.x + a.fx * pg.w - (vp.width / view.k) / 2;
		view.y = pg.y + a.fy * pg.h - (vp.height / view.k) / 2;
		paintView(true);
		return true;
	}

	function reset() {
		navReset();
		touch.reset();
		if (zoomSettleTimer) { clearTimeout(zoomSettleTimer); zoomSettleTimer = 0; }
		detailVisible.clear();
		geometry = emptyGeometry();
		cachedHost = cachedScroll = cachedPages = null;
		lastTransform = "";
	}

	return {
		view, gesture, PALM_UNDO_MS: touch.PALM_UNDO_MS, scale: () => scale,
		viewport, contentSize, scrollEl, stopAnim, navReset, animateTo, layout, reset, centerPageIndex, anchor, restoreAnchor,
		visiblePageIndices, pageRectForTile, renderDetailTile, renderVisiblePages,
		liveInkCtx, clearLiveInk, commitStrokeRender, redrawRect, applyTouchAction: touch.applyTouchAction,
		onPenBoundary: touch.onPenBoundary, onTouchStart: touch.onTouchStart, onTouchMove: touch.onTouchMove,
		onTouchEnd: touch.onTouchEnd, onTouchCancel: touch.onTouchCancel, onWheelZoom: touch.onWheelZoom,
	};
}

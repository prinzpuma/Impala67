"use strict";

// Stift- und Maus-Eingabe im Heft: Zeichnen, Radieren, Laser, Lasso (Auswählen,
// Verschieben, Skalieren), Bilder/Textfelder direkt antippen bzw. halten und die
// Formerkennung beim Halten.
// Aus heft.js herausgelöst. Gemeinsamer Zustand (Dokument, Werkzeug, Auswahl, laufender
// Strich) ist das Objekt st aus heft.js, Hilfsfunktionen kommen über H; was nur die
// Eingabe braucht (aktive Stifte, Laser-Timer, Doppeltipp, Radierer-Frame) lebt hier.

import { U } from "./util.js";
import { PAGE_W, PAGE_H, pageHeight } from "./heft-document-core.js";
import { fitStrokeShape, hitBox, strokeBounds, applyGeometries, packStrokes, nearPoint } from "./heft-geometry.js";
import { snapshotItems } from "./heft-undo.js";
import { CORE } from "./rust-core.js";
import {
	lassoSelectionBounds, selectStrokesByLasso, selectItemsByLasso,
	lassoTouchAction, hitLassoHandle, isLassoBodyHit, getLassoRotateHandle, hitLassoRotateHandle,
	transformLassoItem, itemSnapshot, drawLassoPath,
} from "./heft-lasso.js";

export function createHeftInput(st, H) {
	const { vp, imagesOf, textsOf, hitText, redrawPage, updateChrome, dropLasso, recordEdit, refresh, openTextEditor, setWriting, drawStroke, scheduleSave, renderThumb } = H;
	const { stopAnim, applyTouchAction, gesture, PALM_UNDO_MS, liveInkCtx, clearLiveInk, commitStrokeRender, redrawRect } = vp;
	const activePenPointers = new Set();
	let lastPenUpAt = 0, lastStrokeAt = 0;
	const PEN_GRACE_MS = 400;
	const laserTimers = new Set();

	// r: optional vorab gemessenes Rechteck — gebündelte Stift-Events teilen sich eine Messung.
	const pos = (e, cv, r = cv.getBoundingClientRect()) => {
		return [
			Math.round((e.clientX - r.left) / vp.scale() * 10) / 10,
			Math.round((e.clientY - r.top) / vp.scale() * 10) / 10,
			Math.round((e.pressure || 0.5) * 100) / 100,
		];
	};

	const penRecently = () => activePenPointers.size > 0 || Date.now() - lastPenUpAt < PEN_GRACE_MS;
	const rejected = (e) => e.pointerType === "touch" && (st.onlyPen || penRecently());
	const touchNavigates = () => st.onlyPen && !penRecently();
	// Nur der Zeiger, der die Geste begonnen hat, bewegt oder beendet sie.
	const ownsDrawing = (e) => st.drawing.pointerId == null || e.pointerId === st.drawing.pointerId;
	const hitImage = (pg, p) => hitBox(imagesOf(pg), p);
	// PERF: gedrosselter Redraw für Radierer & Lasso — höchstens einer pro Frame und nur im
	// Ausschnitt, der sich geändert hat (dirty: Seitenkoordinaten, null = ganze Seite).
	let eraseFrame = 0, framePage = -1, dirty = null, fullFrame = false, afterFrame = null;
	const grow = (r, b, m) => (b ? (r ? { minX: Math.min(r.minX, b.minX - m), minY: Math.min(r.minY, b.minY - m), maxX: Math.max(r.maxX, b.maxX + m), maxY: Math.max(r.maxY, b.maxY + m) } : { minX: b.minX - m, minY: b.minY - m, maxX: b.maxX + m, maxY: b.maxY + m }) : r);
	// Halbe Linienbreite eines Strichs (Marker 1,5 × size, Stift höchstens 0,8 × size) plus Kantenglättung.
	const inkMargin = (st) => (st.size || 3) * 1.6 + 2;
	function redrawNextFrame(pi, rect, after = null) {
		if (framePage !== pi && framePage >= 0) fullFrame = true;
		framePage = pi;
		if (rect) dirty = grow(dirty, rect, 0); else fullFrame = true;
		afterFrame = after;
		if (eraseFrame) return;
		eraseFrame = requestAnimationFrame(() => {
			const p = framePage, r = dirty, full = fullFrame, then = afterFrame;
			eraseFrame = 0; framePage = -1; dirty = null; fullFrame = false; afterFrame = null;
			if (full || !redrawRect(p, r)) redrawPage(p);
			if (then) then();
		});
	}
	// Ausschnitt eines Lassos: Rahmen samt Eckgriffen (Radius 5,5) alter und neuer Lage, mindestens
	// so breit wie die dickste Linie der Auswahl.
	const lassoRect = (a, b) => {
		const d = st.drawing;
		if (d.inkPad == null) d.inkPad = Math.max(12, ...d.strokes.map(inkMargin));
		return grow(grow(null, a, d.inkPad), b, d.inkPad);
	};
	// Radierer-Feedback ("wo wirkt er?"): ein Ring in echter Radierer-Größe als DOM-Element
	// im Host. Bewusst KEIN Canvas-Zeichnen — das hinterlässt Schlieren auf der Seite oder
	// erzwingt zusätzliche Redraws; dieses Element folgt einfach dem Zeiger.
	function showEraserRing(e) {
		if (!st.host) return;
		let ring = st.host.querySelector(".heft-eraser-ring");
		if (!ring) { ring = document.createElement("div"); ring.className = "heft-eraser-ring"; st.host.appendChild(ring); }
		// GRÖSSE: eraserSize sind Seiten-Einheiten, der Ring lebt im unskalierten Host —
		// maßgeblich ist deshalb scale (= fitScale * view.k). Vorher fehlte fitScale, der
		// Ring war dadurch deutlich größer als die Fläche, die wirklich radiert.
		const box = st.host.getBoundingClientRect(), d = st.eraserSize * 2 * vp.scale();
		ring.style.width = ring.style.height = d + "px";
		ring.style.left = (e.clientX - box.left) + "px";
		ring.style.top = (e.clientY - box.top) + "px";
		ring.hidden = false;
	}
	function hideEraserRing() {
		const ring = st.host && st.host.querySelector(".heft-eraser-ring");
		if (ring) ring.hidden = true;
	}
	// Radierer wie GoodNotes (Kern: impala_heft::eraser): „präzise“ schneidet nur die überfahrene
	// Stelle heraus, die Reste werden eigene Striche; „Strich“ nimmt berührte Striche ganz weg. Der
	// Kern prüft die ganze Bahn seit dem letzten Punkt. Gespeichert wird erst am Gestenende (eine
	// Geste = ein Speichern, ein Rückgängig-Schritt).
	function eraseAt(e) {
		// PERF: erst messen, dann den Ring verschieben — andersherum erzwang jedes
		// Pointer-Event ein zusätzliches synchrones Layout.
		const p0 = pos(e, st.drawing.cv), pg = st.doc.pages[st.drawing.pageIdx];
		showEraserRing(e);
		// Der Radierer des Kerns kennt die Striche der Seite seit Gestenbeginn; Mini-Schritte
		// (unter 35 % des Radius) prüft er nicht erneut.
		const changes = st.drawing.eraser.eraseAt(p0[0], p0[1]);
		if (!changes.length) return;
		const live = st.drawing.live, gone = new Set();
		const pieces = [];
		let rect = null;
		for (const c of changes) {
			const orig = live.get(c.id);
			live.delete(c.id);
			if (!orig) continue;
			gone.add(orig);
			// Die Reste liegen im Rahmen des Originals: dessen Fläche neu zeichnen genügt.
			rect = grow(rect, strokeBounds(orig), inkMargin(orig));
			for (const p of c.pieces) {
				const piece = { ...orig, id: p.id, pts: p.pts, bbox: p.bbox };
				live.set(p.id, piece); pieces.push(piece);
			}
		}
		pg.strokes = pg.strokes.filter((s) => !gone.has(s)).concat(pieces);
		// PERF: höchstens EIN Redraw pro Frame — der Bildschirm zeichnet seltener,
		// als Pointer-Events eintreffen — und nur dort, wo radiert wurde.
		redrawNextFrame(st.drawing.pageIdx, rect);
	}
	function onDown(e) {

		if (e.pointerType === "pen") {
			activePenPointers.add(e.pointerId); stopAnim(); applyTouchAction();
			// Handballen-Nachsorge: hat eine Berührung Millisekunden vorher die Seite
			// verschoben, war das die Hand — zurück auf die alte Position.
			if (gesture.restore && Date.now() - gesture.startedAt < PALM_UNDO_MS) gesture.restore();
			gesture.restore = null;
		}
		// Handballen: eine bereits bestehende blaue Markierung wegräumen (CSS verhindert
		// neue, das hier löst die alte auf — sonst blieb sie sichtbar hängen).
		// nicht 'sel' benennen: verdeckte die Heft-Auswahl im ganzen Block
		if (e.pointerType !== "mouse") { const domSel = window.getSelection?.(); if (domSel && !domSel.isCollapsed) domSel.removeAllRanges(); }
		if (!st.doc) return;
		// Zweiter Finger während eines Finger-Strichs: Das ist ein Pinch, kein Strich. Den
		// angefangenen Strich verwerfen – sonst landeten beide Finger als Zickzack darin.
		if (st.drawing && st.drawing.pts && !st.drawing.lasso && st.drawing.pointerType === "touch" && e.pointerType === "touch" && st.drawing.pointerId !== e.pointerId) {
			const pi0 = st.drawing.pageIdx;
			if (snapTimer) { clearTimeout(snapTimer); snapTimer = null; }
			st.drawing = null;
			setWriting(false);
			if (!clearLiveInk(pi0)) redrawPage(pi0);
			return;
		}
		const cv = e.currentTarget;
		const slot = cv.closest('.heft-page-slot');
		const pi = slot ? Number(slot.dataset.hepage) : st.idx;
		const pg = st.doc.pages[pi];
		if (!pg) return;
		const p = pos(e, cv);
		const activeLassoBox = st.lassoSel && st.lassoSel.pageIdx === pi ? (st.lassoSel.bounds || lassoSelectionBounds(st.lassoSel.strokes, st.lassoSel.images, st.lassoSel.texts)) : null;
		const onLasso = !!activeLassoBox && (isLassoBodyHit(p, activeLassoBox, 20) || hitLassoRotateHandle(p, activeLassoBox, 24));
		// Ein Fingertipp außerhalb beendet Auswahl UND Lasso-Modus. Der Nur-Stift-
		// Schalter darf dagegen Verschieben/Skalieren einer Auswahl per Finger zulassen.
		const touchLasso = lassoTouchAction(e.pointerType, st.tool, onLasso);
		if (touchLasso === "dismiss") {
			// Kurz nach dem Stift ist eine Berührung der Handballen – nicht „Lasso beenden“.
			if (penRecently()) return;
			st.tool = "pen"; st.expanded = true;
			updateChrome();
			return;
		}
		if (grabSelection(e, cv, pg, pi, p)) return;
		if (rejected(e) && touchLasso !== "interact") {
			// „Nur Stift“: Finger blättert; ein Tipp wählt Bild/Text aus, Halten auch Scans.
			// Ein zweiter Finger (Zoom, Rückgängig) ist kein Tipp.
			if (e.pointerType === "touch" && !penRecently() && pickable()) {
				if (pick) cancelPick();
				else armPick(e, cv, pg, pi, p, objectAt(pg, p), true);
			}
			return;
		}
		st.idx = pi;
		e.preventDefault();
		try { cv.setPointerCapture(e.pointerId); } catch {  }

		const x = liveInkCtx(pi);
		if (st.tool === "lasso") {
			const hasLasso = st.lassoSel && st.lassoSel.pageIdx === pi && ((st.lassoSel.strokes?.length || 0) + (st.lassoSel.images?.length || 0) + (st.lassoSel.texts?.length || 0) > 0);
			if (hasLasso) {
				const selStrokes = st.lassoSel.strokes || [];
				const selImages = st.lassoSel.images || [];
				const selTexts = st.lassoSel.texts || [];
				const bb = st.lassoSel.bounds || lassoSelectionBounds(selStrokes, selImages, selTexts);
				if (bb && hitLassoRotateHandle(p, bb, e.pointerType === "touch" ? 24 : 18)) {
					const rot = getLassoRotateHandle(bb);
					st.drawing = {
						pointerId: e.pointerId, pointerType: e.pointerType, pageId: pg.id,
						lassoRotate: true, byTouch: e.pointerType === "touch",
						strokes: selStrokes, images: selImages, texts: selTexts,
						before: snapshotItems(selStrokes, selImages, selTexts),
						origImages: selImages.map((im) => itemSnapshot(im, 1)),
						origTexts: selTexts.map((tb) => itemSnapshot(tb, 36)),
						transform: selStrokes.length ? new CORE.HeftTransform(...packStrokes(selStrokes)) : null,
						cv, pageIdx: pi, cx: rot.cx, cy: rot.cy,
						startAngle: Math.atan2(p[1] - rot.cy, p[0] - rot.cx), angle: 0,
					};
					return;
				}
				const handle = bb && hitLassoHandle(p, bb, e.pointerType === "touch" ? 22 : 18);
				if (handle) {
					const anchor = handle.anchor;
					const startDist = Math.max(12, Math.hypot(p[0] - anchor[0], p[1] - anchor[1]));
					st.drawing = {
						pointerId: e.pointerId, pointerType: e.pointerType, pageId: pg.id,
						lassoResize: true,
						byTouch: e.pointerType === "touch",
						strokes: selStrokes, images: selImages, texts: selTexts,
						before: snapshotItems(selStrokes, selImages, selTexts),
						origImages: selImages.map((im) => itemSnapshot(im, 1)),
						origTexts: selTexts.map((tb) => itemSnapshot(tb, 36)),
						transform: selStrokes.length ? new CORE.HeftTransform(...packStrokes(selStrokes)) : null,
						cv,
						pageIdx: pi,
						anchor,
						bb,
						startPos: [p[0], p[1]],
						startDist,
						factor: 1,
					};
					return;
				}
				if (bb && isLassoBodyHit(p, bb, 12)) {
					st.drawing = {
						pointerId: e.pointerId, pointerType: e.pointerType, pageId: pg.id,
						lassoMove: true, byTouch: e.pointerType === "touch",
						strokes: selStrokes, images: selImages, texts: selTexts,
						before: snapshotItems(selStrokes, selImages, selTexts),
						origImages: selImages.map((im) => itemSnapshot(im, 1)),
						origTexts: selTexts.map((tb) => itemSnapshot(tb, 36)),
						transform: selStrokes.length ? new CORE.HeftTransform(...packStrokes(selStrokes)) : null,
						bounds0: { ...bb }, cv, pageIdx: pi, start: p, dx: 0, dy: 0,
					};
					return;
				}
			}

			// Neue Auswahl: alte Markierung sofort wegräumen (lag sie auf einer anderen
			// Seite, blieb ihr Rahmen dort sonst als Geist stehen).
			dropLasso();
			st.drawing = { pointerId: e.pointerId, pointerType: e.pointerType, pageId: pg.id, lasso: true, pts: [p], cv, ctx: x, pageIdx: pi };
			return;
		}
		if (st.tool === "laser") {

			st.drawing = { pointerId: e.pointerId, pointerType: e.pointerType, pageId: pg.id, laser: true, tool: "pen", color: "#ef4444", size: 7, pts: [p], cv, ctx: x, pageIdx: pi };
			return;
		}
		if (st.sel) { const spi = st.sel.pageIdx; st.sel = null; redrawPage(spi); }
		if (st.tool === "eraser") {
			// Schlüssel je Strich: die ID, bei Altständen ohne (doppelte) ID die Position.
			const list = pg.strokes.slice(), seen = new Set();
			const keys = list.map((s, i) => { const k = s.id && !seen.has(s.id) ? s.id : "\u0000" + i; seen.add(k); return k; });
			st.drawing = {
				pointerId: e.pointerId, pointerType: e.pointerType, pageId: pg.id, erasing: true,
				start: new Map(keys.map((k, i) => [k, list[i]])), live: new Map(keys.map((k, i) => [k, list[i]])),
				eraser: new CORE.HeftEraser(...packStrokes(list), keys, st.eraserSize, st.eraserMode, U.uid()),
				cv, ctx: x, pageIdx: pi,
			};
			eraseAt(e);
		}
		else {
			st.drawing = { pointerId: e.pointerId, pointerType: e.pointerType, pageId: pg.id, tool: st.tool, color: st.color, size: st.size, pts: [p], cv, ctx: x, pageIdx: pi }; armHoldSnap(p);
			// Finger (wenn er zeichnet) oder Maus: Halten auf Bild/Text wählt es aus statt zu zeichnen.
			const obj = e.pointerType !== "pen" && (st.tool === "pen" || st.tool === "marker") ? objectAt(pg, p) : null;
			if (obj) armPick(e, cv, pg, pi, p, obj, false);
		}

		setWriting(true);
	}

	// ── Bilder & Texte direkt auswählen ──
	// Mit „Nur Stift“ wählt ein Fingertipp aus, sonst (Finger zeichnet, Maus) das Halten.
	// Eine bestehende Auswahl greift jeder Zeiger: Griff oben rechts löscht, unten rechts
	// skaliert, die Fläche verschiebt; Antippen eines ausgewählten Texts bearbeitet ihn.
	const PICK_HOLD_MS = 450, PICK_SLOP_PX = 8;
	let pick = null;
	const pickable = () => st.tool !== "lasso" && st.tool !== "laser";
	// Seitenfüllende Bilder (Scans, PDF-Seiten) nur per Halten – sonst griffe jeder Tipp die Seite.
	const pageSized = (im) => im.w * im.h > PAGE_W * PAGE_H * 0.6;
	function objectAt(pg, p) {
		const t = hitText(pg, p);
		if (t) return { im: t, isText: true };
		const im = hitImage(pg, p);
		return im ? { im, isText: false } : null;
	}
	function selectObject(pi, obj) {
		const old = st.sel && st.sel.pageIdx;
		st.sel = obj.isText ? { pageIdx: pi, txtId: obj.im.id } : { pageIdx: pi, imgId: obj.im.id };
		if (old != null && old !== pi) redrawPage(old);
		redrawPage(pi);
		updateChrome();
	}
	function clearSelection() {
		if (!st.sel) return;
		const spi = st.sel.pageIdx; st.sel = null; redrawPage(spi); updateChrome();
	}
	function grabObject(e, cv, pg, pi, start, obj, extra) {
		const im = obj.im;
		try { cv.setPointerCapture(e.pointerId); } catch {  }
		st.idx = pi;
		st.drawing = { pointerId: e.pointerId, pointerType: e.pointerType, pageId: pg.id, byTouch: e.pointerType === "touch", im, isText: obj.isText, cv, pageIdx: pi, start, orig: { x: im.x, y: im.y, w: im.w, h: im.h }, imgMove: true, ...extra };
	}
	function grabSelection(e, cv, pg, pi, p) {
		if (!st.sel || st.sel.pageIdx !== pi || !pickable() || (e.pointerType === "touch" && penRecently())) return false;
		const isText = !!st.sel.txtId;
		const im = isText ? textsOf(pg).find((t) => t.id === st.sel.txtId) : imagesOf(pg).find((i) => i.id === st.sel.imgId);
		if (!im) return false;
		const tol = e.pointerType === "touch" ? 22 : 16, h = im.h || 60;
		if (nearPoint(p, im.x + im.w, im.y, tol)) {
			e.preventDefault();
			if (isText) { pg.texts = textsOf(pg).filter((t) => t !== im); recordEdit(pi, { texts: [im] }); }
			else { pg.images = imagesOf(pg).filter((i) => i !== im); recordEdit(pi, { images: [im] }); }
			st.sel = null;
			refresh(pi);
			return true;
		}
		const resize = nearPoint(p, im.x + im.w, im.y + h, tol);
		if (!resize && !hitBox([{ x: im.x, y: im.y, w: im.w, h }], p)) return false;
		e.preventDefault();
		grabObject(e, cv, pg, pi, p, { im, isText }, resize ? { imgMove: false, imgResize: true } : { tapEdit: isText });
		return true;
	}
	function armPick(e, cv, pg, pi, p, obj, nav) {
		cancelPick();
		pick = { pointerId: e.pointerId, pointerType: e.pointerType, cx: e.clientX, cy: e.clientY, t: Date.now(), cv, pg, pi, p, obj, nav };
		if (obj) pick.timer = setTimeout(() => holdPick(e), PICK_HOLD_MS);
	}
	function cancelPick() {
		if (pick && pick.timer) clearTimeout(pick.timer);
		pick = null;
	}
	function holdPick(e) {
		const pk = pick; pick = null;
		if (!pk || !st.doc || st.doc.pages[pk.pi] !== pk.pg) return;
		if (!pk.nav) {
			// Angefangenen Strich verwerfen – das Halten war ein Griff, kein Punkt.
			if (!st.drawing || st.drawing.pointerId !== pk.pointerId || !st.drawing.pts) return;
			if (snapTimer) { clearTimeout(snapTimer); snapTimer = null; }
			st.drawing = null;
			clearLiveInk(pk.pi);
		}
		selectObject(pk.pi, pk.obj);
		grabObject(e, pk.cv, pk.pg, pk.pi, pk.p, pk.obj, {});
		if (navigator.vibrate) { try { navigator.vibrate(12); } catch {  } }
	}
	function movePick(e) {
		if (pick && e.pointerId === pick.pointerId && Math.hypot(e.clientX - pick.cx, e.clientY - pick.cy) > PICK_SLOP_PX) cancelPick();
	}
	function endPick(e) {
		if (!pick || !e || e.pointerId !== pick.pointerId) return;
		const pk = pick; cancelPick();
		if (!pk.nav || e.type !== "pointerup" || Date.now() - pk.t > PICK_HOLD_MS) return;
		if (pk.obj && !pageSized(pk.obj.im)) selectObject(pk.pi, pk.obj);
		else clearSelection();
	}

	let snapTimer = null;
	function armHoldSnap(p) {
		if (snapTimer) clearTimeout(snapTimer);
		snapTimer = null;
		if (!st.drawing || st.drawing.snapped || st.drawing.laser || !(st.drawing.tool === "pen" || st.drawing.tool === "marker")) return;
		st.drawing.holdAnchor = p;
		snapTimer = setTimeout(trySnapShape, 550);
	}
	function trySnapShape() {
		snapTimer = null;
		if (!st.drawing || st.drawing.snapped || !st.drawing.pts || st.drawing.pts.length < 8) return;
		const shape = fitShape(st.drawing.pts);
		if (!shape) return;
		st.drawing.snapped = shape;
		if (!clearLiveInk(st.drawing.pageIdx)) redrawPage(st.drawing.pageIdx);
		drawStroke(st.drawing.ctx, { tool: "shape", color: st.drawing.color, size: st.drawing.size, pts: [st.drawing.pts[0]], shape });
		if (navigator.vibrate) { try { navigator.vibrate(12); } catch (err) {  } }
	}

	function fitShape(pts) {
		return fitStrokeShape(pts);
	}
	function onMove(e) {
		movePick(e);
		// Ein per Finger gegriffenes Lasso (onDown: "interact") darf sich auch per Finger
		// bewegen — sonst verwarf "Nur Stift" jede Bewegung und die Auswahl blieb stehen.
		if (!st.drawing || !ownsDrawing(e) || (rejected(e) && !st.drawing.byTouch)) return;
		e.preventDefault();
		if (st.drawing.lasso) {
			const p = pos(e, st.drawing.cv);
			const last = st.drawing.pts[st.drawing.pts.length - 1];
			if (!last || Math.hypot(p[0] - last[0], p[1] - last[1]) >= 2.5) {
				st.drawing.pts.push(p);
				const d = st.drawing;
				// Mit Nass-Ebene: nur sie leeren und den Pfad neu ziehen. Ohne: Pfad direkt auf der
				// Seite – vorher je Zeigerbewegung die ganze Seite neu, jetzt höchstens einmal pro Frame
				// und nur im Rahmen des Pfads.
				if (clearLiveInk(d.pageIdx)) drawLassoPath(d.ctx, d.pts);
				else {
					d.box = grow(d.box || grow(null, { minX: d.pts[0][0], minY: d.pts[0][1], maxX: d.pts[0][0], maxY: d.pts[0][1] }, 4), { minX: p[0], minY: p[1], maxX: p[0], maxY: p[1] }, 4);
					redrawNextFrame(d.pageIdx, d.box, () => { if (st.drawing === d) drawLassoPath(d.ctx, d.pts); });
				}
			}
			return;
		}
		if (st.drawing.lassoMove) {
			const pm = pos(e, st.drawing.cv);
			const dx = pm[0] - st.drawing.start[0], dy = pm[1] - st.drawing.start[1];
			if (dx !== st.drawing.dx || dy !== st.drawing.dy) {
				const b = st.drawing.bounds0, at = (ox, oy) => ({ minX: b.minX + ox, maxX: b.maxX + ox, minY: b.minY + oy, maxY: b.maxY + oy });
				const before = at(st.drawing.dx, st.drawing.dy), after = at(dx, dy);
				if (st.drawing.transform) applyGeometries(st.drawing.strokes, st.drawing.transform.moveBy(dx, dy));
				st.drawing.images.forEach((im, i) => transformLassoItem(im, st.drawing.origImages[i], { kind: "move", dx, dy }, false));
				st.drawing.texts.forEach((tb, i) => transformLassoItem(tb, st.drawing.origTexts[i], { kind: "move", dx, dy }, true));
				st.drawing.dx = dx; st.drawing.dy = dy;
				if (st.lassoSel) st.lassoSel.bounds = after;
				// PERF: pro Frame statt pro Pointer-Event, nur alte und neue Lage der Auswahl.
				redrawNextFrame(st.drawing.pageIdx, st.drawing.images.length || st.drawing.texts.length ? null : lassoRect(before, after));
			}
			return;
		}
		if (st.drawing.lassoRotate) {
			const pm = pos(e, st.drawing.cv);
			const angle = Math.atan2(pm[1] - st.drawing.cy, pm[0] - st.drawing.cx) - st.drawing.startAngle;
			const before = st.lassoSel && st.lassoSel.bounds;
			if (st.drawing.transform) applyGeometries(st.drawing.strokes, st.drawing.transform.rotateBy(st.drawing.cx, st.drawing.cy, angle));
			const op = { kind: "rotate", cx: st.drawing.cx, cy: st.drawing.cy, angle };
			st.drawing.images.forEach((im, i) => transformLassoItem(im, st.drawing.origImages[i], op, false));
			st.drawing.texts.forEach((tb, i) => transformLassoItem(tb, st.drawing.origTexts[i], op, true));
			st.drawing.angle = angle;
			if (st.lassoSel) st.lassoSel.bounds = lassoSelectionBounds(st.drawing.strokes, st.drawing.images, st.drawing.texts);
			redrawNextFrame(st.drawing.pageIdx, before && st.lassoSel && !st.drawing.images.length && !st.drawing.texts.length ? lassoRect(before, st.lassoSel.bounds) : null);
			return;
		}
		if (st.drawing.lassoResize) {
			const p = pos(e, st.drawing.cv);
			const anchor = st.drawing.anchor;
			const startPos = st.drawing.startPos;
			const startDist = st.drawing.startDist;

			// Vektor vom Anker zur Start-Klickposition
			const vx = (startPos[0] - anchor[0]) / startDist;
			const vy = (startPos[1] - anchor[1]) / startDist;

			// Vektor vom Anker zur aktuellen Zeigerposition
			const dx = p[0] - anchor[0];
			const dy = p[1] - anchor[1];

			// Projektion auf die Diagonale: startet bei exakt 1.0 (kein Ruck), wächst/schrumpft kontinuierlich
			const currentDist = dx * vx + dy * vy;

			// Maximaler Faktor, damit die skalierte Box auf der Seite bleibt (Kanten mit Abstand > 0 zum Anker)
			const bb0 = st.drawing.bb;
			let maxFactor = Infinity;
			if (bb0.minX < anchor[0]) maxFactor = Math.min(maxFactor, anchor[0] / (anchor[0] - bb0.minX));
			if (bb0.maxX > anchor[0]) maxFactor = Math.min(maxFactor, (PAGE_W - anchor[0]) / (bb0.maxX - anchor[0]));
			if (bb0.minY < anchor[1]) maxFactor = Math.min(maxFactor, anchor[1] / (anchor[1] - bb0.minY));
			if (bb0.maxY > anchor[1]) maxFactor = Math.min(maxFactor, (pageHeight(st.doc.pages[st.drawing.pageIdx]) - anchor[1]) / (bb0.maxY - anchor[1]));
			// Mindestens 1, falls die Auswahl schon über den Rand ragt (sonst würde sie zwanghaft schrumpfen)
			maxFactor = Math.max(1, maxFactor);

			const factor = Math.max(0.15, Math.min(6.0, maxFactor, currentDist / startDist));

			const before = st.lassoSel && st.lassoSel.bounds;
			if (st.drawing.transform) applyGeometries(st.drawing.strokes, st.drawing.transform.scaleBy(anchor[0], anchor[1], factor));
			const op = { kind: "scale", ax: anchor[0], ay: anchor[1], factor };
			st.drawing.images.forEach((im, i) => transformLassoItem(im, st.drawing.origImages[i], op, false));
			st.drawing.texts.forEach((tb, i) => transformLassoItem(tb, st.drawing.origTexts[i], op, true));
			st.drawing.factor = factor;
			if (st.lassoSel) st.lassoSel.bounds = lassoSelectionBounds(st.drawing.strokes, st.drawing.images, st.drawing.texts);
			redrawNextFrame(st.drawing.pageIdx, before && st.lassoSel && !st.drawing.images.length && !st.drawing.texts.length ? lassoRect(before, st.lassoSel.bounds) : null);
			return;
		}
		if (st.drawing.snapped) {

			const pSnap = pos(e, st.drawing.cv);
			st.drawing.pts.push(pSnap);
			if (st.drawing.snapped.type === "line") { st.drawing.snapped.x2 = pSnap[0]; st.drawing.snapped.y2 = pSnap[1]; }
			if (!clearLiveInk(st.drawing.pageIdx)) redrawPage(st.drawing.pageIdx);
			drawStroke(st.drawing.ctx, { tool: "shape", color: st.drawing.color, size: st.drawing.size, pts: [st.drawing.pts[0]], shape: st.drawing.snapped });
			return;
		}
		if (st.drawing.imgMove || st.drawing.imgResize) {
			const p = pos(e, st.drawing.cv);
			const dx = p[0] - st.drawing.start[0], dy = p[1] - st.drawing.start[1];
			const im = st.drawing.im, o = st.drawing.orig;
			if (st.drawing.imgMove) {
				im.x = Math.min(PAGE_W - 20, Math.max(20 - im.w, o.x + dx));
				im.y = Math.min(pageHeight(st.doc.pages[st.drawing.pageIdx]) - 20, Math.max(20 - im.h, o.y + dy));
			} else if (st.drawing.isText) {
				im.w = Math.max(120, o.w + dx);
			} else {
				const w = Math.max(40, o.w + dx);
				im.w = w; im.h = w * (o.h / o.w);
			}
			st.drawing.moved = true;
			redrawNextFrame(st.drawing.pageIdx); // PERF: pro Frame statt pro Pointer-Event (Stift feuert öfter als der Bildschirm)
			return;
		}
		if (st.drawing.erasing) { eraseAt(e); return; }

		let evs = e.getCoalescedEvents ? e.getCoalescedEvents() : [];
		if (!evs || !evs.length) evs = [e];
		const rect = st.drawing.cv.getBoundingClientRect();
		for (const ce of evs) {
			st.drawing.pts.push(pos(ce, st.drawing.cv, rect));
			const n = st.drawing.pts.length;

			const tail = st.drawing.tool === "marker" ? 2 : 3;
			drawStroke(st.drawing.ctx, { tool: st.drawing.tool, color: st.drawing.color, size: st.drawing.size, pts: st.drawing.pts.slice(Math.max(0, n - tail)) });
		}

		const lastP = st.drawing.pts[st.drawing.pts.length - 1];
		if (!st.drawing.holdAnchor || Math.hypot(lastP[0] - st.drawing.holdAnchor[0], lastP[1] - st.drawing.holdAnchor[1]) > 6) armHoldSnap(lastP);
	}
	// Lasso verschoben, gedreht oder skaliert: Stand bei Gestenbeginn gegen den jetzigen.
	function recordLassoEdit(pi) {
		const d = st.drawing;
		recordEdit(pi, d.before, { strokes: d.strokes, images: d.images, texts: d.texts });
	}
	function onUp(e) {
		if (e && e.pointerType === "pen") {
			activePenPointers.delete(e.pointerId);
			lastPenUpAt = Date.now();
			if (!activePenPointers.size) {

				applyTouchAction();
				setTimeout(applyTouchAction, PEN_GRACE_MS + 30);
			}
		}
		endPick(e);
		// Hebt der Handballen oder ein zweiter Finger ab, läuft der Strich des Stifts weiter.
		if (st.drawing && e && !ownsDrawing(e)) return;
		if (snapTimer) { clearTimeout(snapTimer); snapTimer = null; }
		lastStrokeAt = Date.now();
		setWriting(false);
		hideEraserRing();
		if (!st.drawing) return;
		// Seite per ID: Eine Fremdänderung während der Geste (neue Seite davor) verschiebt Indizes.
		const pi = st.drawing.pageId ? st.doc.pages.findIndex((page) => page.id === st.drawing.pageId) : st.drawing.pageIdx;
		const pg = st.doc.pages[pi];
		if (!pg) { st.drawing = null; return; }
		st.drawing.pageIdx = pi;
		if (st.drawing.lasso) {
			clearLiveInk(pi);
			const poly = st.drawing.pts;
			const hits = selectStrokesByLasso(pg.strokes, poly);
			const imgHits = selectItemsByLasso(pg.images || [], poly, 1);
			const txtHits = selectItemsByLasso(pg.texts || [], poly, 36);
			const total = hits.length + imgHits.length + txtHits.length;
			st.lassoSel = total ? { pageIdx: pi, strokes: hits, images: imgHits, texts: txtHits, bounds: lassoSelectionBounds(hits, imgHits, txtHits) } : null;
			st.drawing = null; redrawPage(pi); updateChrome(); return;
		}
		if (st.drawing.lassoMove) {
			if (st.drawing.dx || st.drawing.dy) {
				recordLassoEdit(pi);
				scheduleSave(pg.id); renderThumb(pi);
			}
			if (st.lassoSel) st.lassoSel.bounds = lassoSelectionBounds(st.drawing.strokes, st.drawing.images, st.drawing.texts);
			st.drawing = null; redrawPage(pi); updateChrome(); return;
		}
		if (st.drawing.lassoRotate) {
			if (Math.abs(st.drawing.angle) > 0.001) {
				recordLassoEdit(pi);
				scheduleSave(pg.id); renderThumb(pi);
			}
			if (st.lassoSel) st.lassoSel.bounds = lassoSelectionBounds(st.drawing.strokes, st.drawing.images, st.drawing.texts);
			st.drawing = null; redrawPage(pi); updateChrome(); return;
		}
		if (st.drawing.lassoResize) {
			if (Math.abs(st.drawing.factor - 1) > 0.001) {
				recordLassoEdit(pi);
				scheduleSave(pg.id); renderThumb(pi);
			}
			if (st.lassoSel) st.lassoSel.bounds = lassoSelectionBounds(st.drawing.strokes, st.drawing.images, st.drawing.texts);
			st.drawing = null; redrawPage(pi); updateChrome(); return;
		}
		if (st.drawing.laser) {
			const laserPage = pi;
			const timer = setTimeout(() => { laserTimers.delete(timer); redrawPage(laserPage); }, 900);
			laserTimers.add(timer); st.drawing = null; return;
		}
		if (st.drawing.imgMove || st.drawing.imgResize) {
			const { im, orig, tapEdit } = st.drawing;
			// Kaum bewegt = Antippen: ein ausgewählter Text öffnet sich zum Bearbeiten.
			if (tapEdit && Math.hypot(im.x - orig.x, im.y - orig.y) < 4) {
				im.x = orig.x; im.y = orig.y;
				st.drawing = null;
				openTextEditor(pi, im.x, im.y, im);
				return;
			}
			if (st.drawing.moved && (im.x !== orig.x || im.y !== orig.y || im.w !== orig.w)) {
				const key = st.drawing.isText ? "texts" : "images";
				recordEdit(pi, { [key]: [{ ...im, ...orig }] }, { [key]: [im] });
				scheduleSave(pg.id); renderThumb(pi);
			}
			st.drawing = null;
			updateChrome();
			return;
		}
		if (st.drawing.erasing) {
			const { start, live } = st.drawing;
			const removed = [...start].filter(([k]) => !live.has(k)).map(([, s]) => s);
			const added = [...live].filter(([k]) => !start.has(k)).map(([, s]) => s);
			st.drawing.eraser.free();
			if (removed.length) {
				recordEdit(pi, { strokes: removed }, { strokes: added });
				scheduleSave(pg.id);
				renderThumb(pi);
			}
		} else {

			// Jeder Strich bekommt eine stabile ID — sie ist der Schlüssel dafür, dass
			// zwei Geräte dieselben Striche als dieselben erkennen und nicht doppeln.
			const stroke = st.drawing.snapped
				? { id: U.uid(), tool: "shape", color: st.drawing.color, size: st.drawing.size, pts: [st.drawing.pts[0], st.drawing.pts[st.drawing.pts.length - 1]], shape: st.drawing.snapped }
				: { id: U.uid(), tool: st.drawing.tool, color: st.drawing.color, size: st.drawing.size, pts: st.drawing.pts };
			strokeBounds(stroke);
			pg.strokes.push(stroke);
			recordEdit(pi, {}, { strokes: [stroke] });
			scheduleSave(pg.id);

			commitStrokeRender(pi, stroke);
			renderThumb(pi);
		}
		st.drawing = null;
		updateChrome();
	}

	// Beim Schließen des Hefts: laufende Timer und Stift-Zustand verwerfen.
	function reset() {
		laserTimers.forEach(clearTimeout); laserTimers.clear();
		activePenPointers.clear();
		if (eraseFrame) { cancelAnimationFrame(eraseFrame); eraseFrame = 0; }
		framePage = -1; dirty = null; fullFrame = false; afterFrame = null;
		if (snapTimer) { clearTimeout(snapTimer); snapTimer = null; }
		cancelPick();
	}
	// Schreibt der Nutzer gerade (Strich läuft, Stift auf dem Glas oder Strich vor < 3,5 s)?
	const isWriting = () => !!(st.drawing || activePenPointers.size > 0 || (Date.now() - lastStrokeAt < 3500));

	return { onDown, onMove, onUp, penRecently, touchNavigates, isWriting, reset };
}

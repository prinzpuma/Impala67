"use strict";

// Stift- und Maus-Eingabe im Heft: Zeichnen, Radieren, Laser, Lasso (Auswählen,
// Verschieben, Skalieren), Bilder/Textfelder direkt antippen bzw. halten und die
// Formerkennung beim Halten.
// Aus heft.js herausgelöst. Gemeinsamer Zustand (Dokument, Werkzeug, Auswahl, laufender
// Strich) ist das Objekt st aus heft.js, Hilfsfunktionen kommen über H; was nur die
// Eingabe braucht (aktive Stifte, Laser-Timer, Doppeltipp, Radierer-Frame) lebt hier.

import { U } from "./util.js";
import { pageHeight } from "./heft-document-core.js";
import { fitStrokeShape, strokeBounds, applyGeometries, packStrokes } from "./heft-geometry.js";
import { snapshotItems } from "./heft-undo.js";
import { CORE } from "./rust-core.js";
import { createHeftPick } from "./heft-pick.js";
import {
	lassoSelectionBounds, selectStrokesByLasso, selectItemsByLasso,
	lassoTouchAction, hitLassoHandle, isLassoBodyHit, getLassoRotateHandle, hitLassoRotateHandle,
	transformLassoItem, itemSnapshot, drawLassoPath,
} from "./heft-lasso.js";

export function createHeftInput(st, H) {
	const { vp, imagesOf, textsOf, redrawPage, updateChrome, dropLasso, recordEdit, refresh, openTextEditor, setWriting, drawStroke, scheduleSave, renderThumb } = H;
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
	const isStylusEraser = (e) => e.pointerType === "pen" && (e.button === 5 || (e.buttons & 32) !== 0);
	const rejected = (e) => e.pointerType === "touch" && (st.onlyPen || penRecently());
	const touchNavigates = () => st.onlyPen && !penRecently();
	// Nur der Zeiger, der die Geste begonnen hat, bewegt oder beendet sie.
	const ownsDrawing = (e) => st.drawing.pointerId == null || e.pointerId === st.drawing.pointerId;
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
	// Ausschnitt eines Lassos: Rahmen samt Eck- und Drehgriff (Radius 7 und Rand) alter und neuer Lage,
	// mindestens so breit wie die dickste Linie der Auswahl. Ohne den Drehgriff blieb dessen Spur stehen.
	const withRotateHandle = (b) => { const r = b && getLassoRotateHandle(b); return r ? { ...b, minY: Math.min(b.minY, r.y) } : b; };
	const lassoRect = (a, b) => {
		const d = st.drawing;
		if (d.inkPad == null) d.inkPad = Math.max(12, ...d.strokes.map(inkMargin));
		return grow(grow(null, withRotateHandle(a), d.inkPad), withRotateHandle(b), d.inkPad);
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
	function applyEraseChanges(pg, changes) {
		if (!changes || !changes.length) return;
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
		pg.strokes = pg.strokes.filter((s) => !gone.has(s)).concat(pieces.filter((p) => !gone.has(p)));
		// PERF: höchstens EIN Redraw pro Frame — der Bildschirm zeichnet seltener,
		// als Pointer-Events eintreffen — und nur dort, wo radiert wurde.
		redrawNextFrame(st.drawing.pageIdx, rect);
	}
	function eraseAt(e) {
		// PERF: erst messen, dann den Ring verschieben — andersherum erzwang jedes
		// Pointer-Event ein zusätzliches synchrones Layout.
		const pg = st.doc.pages[st.drawing.pageIdx];
		let evs = e.getCoalescedEvents?.() || [];
		if (!evs.length) evs = [e];
		const rect = st.drawing.cv.getBoundingClientRect();
		const changes = [];
		for (const ce of evs) {
			const p0 = pos(ce, st.drawing.cv, rect);
			// Der Radierer des Kerns kennt die Striche der Seite seit Gestenbeginn; Mini-Schritte
			// (unter 35 % des Radius) prüft er nicht erneut.
			const step = st.drawing.eraser.eraseAt(p0[0], p0[1]);
			if (step && step.length) changes.push(...step);
		}
		showEraserRing(e);
		applyEraseChanges(pg, changes);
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
		// Klick neben ein offenes Textfeld übernimmt den Text. preventDefault unten verhindert das „blur“, und der
		// Klick malte einen Punkt.
		if (H.textEditorOpen()) { e.preventDefault(); H.closeTextEditor(true); return; }
		// Zweiter Finger, während der erste zeichnet, radiert oder eine Auswahl zieht: Das ist ein Pinch.
		// Das Angefangene verwerfen – sonst zeichneten bzw. radierten beide Finger beim Zoomen weiter.
		if (st.drawing && st.drawing.pointerId !== e.pointerId) {
			const penDraws = st.drawing.pointerType === "pen" && activePenPointers.has(st.drawing.pointerId);
			// Der Stift arbeitet: Handballen und Finger greifen nicht ein. Lag der Handballen auf der Auswahl, die der
			// Stift gerade zog, übernahm er sie – die Verschiebung war dann weder gesichert noch rücknehmbar.
			if (penDraws && e.pointerType !== "pen") return;
			// Setzt der Stift auf, während eine Berührung zeichnet, radiert oder zieht, war sie der Handballen:
			// zurücknehmen. Einfach überschrieben, blieb das Radierte ohne „Rückgängig“ weg.
			const pinch = st.drawing.pointerType === "touch" && e.pointerType === "touch";
			cancelDrawing();
			if (pinch) return;
		}
		// Der erste Finger liegt neben der Seite (oder zeichnet nicht): Auch dann gehört der zweite zum Zoom.
		if (e.pointerType === "touch" && !e.isPrimary) { cancelPick(); return; }
		const cv = e.currentTarget;
		const slot = cv.closest('.heft-page-slot');
		const pi = slot ? Number(slot.dataset.hepage) : st.idx;
		const pg = st.doc.pages[pi];
		if (!pg) return;
		const p = pos(e, cv);
		const activeLassoBox = st.lassoSel && st.lassoSel.pageIdx === pi ? (st.lassoSel.bounds || lassoSelectionBounds(st.lassoSel.strokes, st.lassoSel.images, st.lassoSel.texts)) : null;
		const onLasso = !!activeLassoBox && CORE.heftIsLassoInteractiveHit(p[0], p[1], activeLassoBox, e.pointerType === "touch");
		// Ein Fingertipp außerhalb beendet Auswahl UND Lasso-Modus. Der Nur-Stift-
		// Schalter darf dagegen Verschieben/Skalieren einer Auswahl per Finger zulassen.
		const touchLasso = lassoTouchAction(e.pointerType, st.tool, onLasso);
		// Dürfen Finger zeichnen, ziehen sie auch das Lasso (wie Android und iPad): dann beginnt hier eine neue Auswahl.
		if (touchLasso === "dismiss" && st.onlyPen) {
			// Kurz nach dem Stift ist eine Berührung der Handballen – nicht „Lasso beenden“.
			if (penRecently()) return;
			st.tool = "pen"; st.expanded = true;
			updateChrome();
			return;
		}
		const penErase = isStylusEraser(e);
		if (e.pointerType === "pen" || penErase || st.tool === "eraser") cancelPick();
		if (!penErase && grabSelection(e, cv, pg, pi, p)) return;
		if (rejected(e) && touchLasso !== "interact") {
			// „Nur Stift“: Finger blättert; ein Tipp wählt Bild/Text aus, Halten auch Scans.
			// Ein zweiter Finger (Zoom, Rückgängig) ist kein Tipp.
			if (e.pointerType === "touch" && !penRecently() && pickable()) {
				if (pickPending()) cancelPick();
				else armPick(e, cv, pg, pi, p, objectAt(pg, p), true);
			}
			return;
		}
		st.idx = pi;
		e.preventDefault();
		try { cv.setPointerCapture(e.pointerId); } catch {  }

		const x = liveInkCtx(pi);
		if (!penErase && st.tool === "lasso") {
			const hasLasso = st.lassoSel && st.lassoSel.pageIdx === pi && ((st.lassoSel.strokes?.length || 0) + (st.lassoSel.images?.length || 0) + (st.lassoSel.texts?.length || 0) > 0);
			if (hasLasso) {
				const selStrokes = st.lassoSel.strokes || [];
				const selImages = st.lassoSel.images || [];
				const selTexts = st.lassoSel.texts || [];
				const bb = st.lassoSel.bounds || lassoSelectionBounds(selStrokes, selImages, selTexts);
				const startLassoDrag = (extra) => {
					st.drawing = {
						pointerId: e.pointerId, pointerType: e.pointerType, pageId: pg.id,
						byTouch: e.pointerType === "touch",
						strokes: selStrokes, images: selImages, texts: selTexts,
						before: snapshotItems(selStrokes, selImages, selTexts),
						origImages: selImages.map((im) => itemSnapshot(im, 1)),
						origTexts: selTexts.map((tb) => itemSnapshot(tb, 36)),
						transform: selStrokes.length ? new CORE.HeftTransform(...packStrokes(selStrokes)) : null,
						cv, pageIdx: pi, ...extra,
					};
				};
				if (bb && hitLassoRotateHandle(p, bb, e.pointerType === "touch" ? 24 : 18)) {
					const rot = getLassoRotateHandle(bb);
					startLassoDrag({
						lassoRotate: true, cx: rot.cx, cy: rot.cy,
						startAngle: Math.atan2(p[1] - rot.cy, p[0] - rot.cx), angle: 0,
					});
					return;
				}
				const handle = bb && hitLassoHandle(p, bb, e.pointerType === "touch" ? 22 : 18);
				if (handle) {
					const anchor = handle.anchor;
					startLassoDrag({
						lassoResize: true, anchor, bounds: bb,
						handle: { ...handle, x: p[0], y: p[1] },
						startDist: Math.max(12, Math.hypot(p[0] - anchor[0], p[1] - anchor[1])), factor: 1,
					});
					return;
				}
				if (bb && isLassoBodyHit(p, bb, 12)) {
					startLassoDrag({ lassoMove: true, bounds0: { ...bb }, start: p, dx: 0, dy: 0 });
					return;
				}
			}

			// Neue Auswahl: alte Markierung sofort wegräumen (lag sie auf einer anderen
			// Seite, blieb ihr Rahmen dort sonst als Geist stehen).
			dropLasso();
			st.drawing = { pointerId: e.pointerId, pointerType: e.pointerType, pageId: pg.id, lasso: true, pts: [p], cv, ctx: x, pageIdx: pi };
			return;
		}
		if (!penErase && st.tool === "laser") {

			st.drawing = { pointerId: e.pointerId, pointerType: e.pointerType, pageId: pg.id, laser: true, tool: "pen", color: "#ef4444", size: 7, pts: [p], cv, ctx: x, pageIdx: pi };
			return;
		}
		if (st.sel) { const spi = st.sel.pageIdx, bar = st.sel.shapeId; st.sel = null; redrawPage(spi); if (bar) updateChrome(); }
		if (penErase || st.tool === "eraser") {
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

	// Bilder & Texte direkt auswählen, verschieben, skalieren, löschen: heft-pick.js.
	const { pickable, objectAt, grabSelection, armPick, cancelPick, movePick, endPick, pending: pickPending, moveShape, endShape } =
		createHeftPick(st, H, { penRecently, cancelSnap: () => { if (snapTimer) { clearTimeout(snapTimer); snapTimer = null; } } });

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
		// Weiterziehen formt die erkannte Form um (onMove), gerechnet von hier aus.
		st.drawing.snapped = st.drawing.snapBase = shape;
		st.drawing.snapFrom = st.drawing.pts[st.drawing.pts.length - 1];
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
			const d = st.drawing;
			const p = pos(e, d.cv);
			const pg = st.doc.pages[d.pageIdx];
			if (!pg) return;
			const factor = CORE.heftLassoResizeFactor(d.bounds, d.handle, p[0], p[1], d.startDist, pageHeight(pg));

			const before = st.lassoSel && st.lassoSel.bounds;
			if (d.transform) applyGeometries(d.strokes, d.transform.scaleBy(d.anchor[0], d.anchor[1], factor));
			const op = { kind: "scale", ax: d.anchor[0], ay: d.anchor[1], factor };
			d.images.forEach((im, i) => transformLassoItem(im, d.origImages[i], op, false));
			d.texts.forEach((tb, i) => transformLassoItem(tb, d.origTexts[i], op, true));
			d.factor = factor;
			if (st.lassoSel) st.lassoSel.bounds = lassoSelectionBounds(d.strokes, d.images, d.texts);
			redrawNextFrame(d.pageIdx, before && st.lassoSel && !d.images.length && !d.texts.length ? lassoRect(before, st.lassoSel.bounds) : null);
			return;
		}
		if (st.drawing.snapped) {

			const to = pos(e, st.drawing.cv), from = st.drawing.snapFrom;
			st.drawing.snapped = CORE.heftPullHeldShape(st.drawing.snapBase, from[0], from[1], to[0], to[1], 1 / vp.scale());
			if (!clearLiveInk(st.drawing.pageIdx)) redrawPage(st.drawing.pageIdx);
			drawStroke(st.drawing.ctx, { tool: "shape", color: st.drawing.color, size: st.drawing.size, pts: [st.drawing.pts[0]], shape: st.drawing.snapped });
			return;
		}
		if (st.drawing.shapeDrag) { moveShape(pos(e, st.drawing.cv), redrawNextFrame); return; }
		if (st.drawing.imgMove || st.drawing.imgResize) {
			const d = st.drawing;
			const p = pos(e, d.cv);
			const pg = st.doc.pages[d.pageIdx];
			if (!pg) return;
			const origFrame = { x: Number(d.orig.x) || 0, y: Number(d.orig.y) || 0, w: Number(d.orig.w) || 0, h: Number(d.orig.h) || 60 };
			const next = CORE.heftDragObject(origFrame, d.isText ? "text" : "image", d.imgResize ? "resize" : "move", p[0] - d.start[0], p[1] - d.start[1], pageHeight(pg));
			const im = d.im;
			im.x = next.x; im.y = next.y; im.w = next.w;
			if (!d.isText) im.h = next.h;
			d.moved = true;
			redrawNextFrame(d.pageIdx); // PERF: pro Frame statt pro Pointer-Event (Stift feuert öfter als der Bildschirm)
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
		if (!pg) { freeDrawingResources(st.drawing); st.drawing = null; return; }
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
			freeDrawingResources(st.drawing);
			st.drawing = null; redrawPage(pi); updateChrome(); return;
		}
		if (st.drawing.lassoRotate) {
			if (Math.abs(st.drawing.angle) > 0.001) {
				recordLassoEdit(pi);
				scheduleSave(pg.id); renderThumb(pi);
			}
			if (st.lassoSel) st.lassoSel.bounds = lassoSelectionBounds(st.drawing.strokes, st.drawing.images, st.drawing.texts);
			freeDrawingResources(st.drawing);
			st.drawing = null; redrawPage(pi); updateChrome(); return;
		}
		if (st.drawing.lassoResize) {
			if (Math.abs(st.drawing.factor - 1) > 0.001) {
				recordLassoEdit(pi);
				scheduleSave(pg.id); renderThumb(pi);
			}
			if (st.lassoSel) st.lassoSel.bounds = lassoSelectionBounds(st.drawing.strokes, st.drawing.images, st.drawing.texts);
			freeDrawingResources(st.drawing);
			st.drawing = null; redrawPage(pi); updateChrome(); return;
		}
		if (st.drawing.laser) {
			const laserPage = pi;
			const timer = setTimeout(() => { laserTimers.delete(timer); redrawPage(laserPage); }, 900);
			laserTimers.add(timer); st.drawing = null; return;
		}
		if (st.drawing.shapeDrag) { endShape(pi, pg, e?.type === "pointercancel"); return; }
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
			let tail;
			try {
				tail = st.drawing.eraser.finish?.();
			} finally {
				freeDrawingResources(st.drawing);
			}
			if (tail?.length) applyEraseChanges(pg, tail);
			const { start, live } = st.drawing;
			const removed = [...start].filter(([k]) => !live.has(k)).map(([, s]) => s);
			const added = [...live].filter(([k]) => !start.has(k)).map(([, s]) => s);
			if (removed.length) {
				recordEdit(pi, { strokes: removed }, { strokes: added });
				scheduleSave(pg.id);
				renderThumb(pi);
			}
		} else {

			// Jeder Strich bekommt eine stabile ID — sie ist der Schlüssel dafür, dass
			// zwei Geräte dieselben Striche als dieselben erkennen und nicht doppeln.
			const stroke = st.drawing.snapped
				? { id: U.uid(), tool: "shape", color: st.drawing.color, size: st.drawing.size, pts: CORE.heftShapePts(st.drawing.snapped), shape: st.drawing.snapped }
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

	function freeDrawingResources(d) {
		if (!d) return;
		if (d.eraser) { try { d.eraser.free(); } catch { } d.eraser = null; }
		if (d.transform) { try { d.transform.free(); } catch { } d.transform = null; }
	}
	// Laufende Geste abbrechen und WASM-Helfer freigeben (z. B. vor Rückgängig/Wiederholen).
	function cancelDrawing() {
		if (eraseFrame) { cancelAnimationFrame(eraseFrame); eraseFrame = 0; }
		framePage = -1; dirty = null; fullFrame = false; afterFrame = null;
		if (snapTimer) { clearTimeout(snapTimer); snapTimer = null; }
		cancelPick();
		hideEraserRing();
		setWriting(false);
		const d = st.drawing;
		if (!d) return;
		st.drawing = null;
		try { d.cv?.releasePointerCapture?.(d.pointerId); } catch { }
		freeDrawingResources(d);
		const pi = d.pageId && st.doc ? st.doc.pages.findIndex((page) => page.id === d.pageId) : d.pageIdx;
		const pg = st.doc && pi >= 0 ? st.doc.pages[pi] : null;
		if (d.lassoMove || d.lassoRotate || d.lassoResize) {
			if (d.before) {
				(d.strokes || []).forEach((s, i) => { if (d.before.strokes?.[i]) Object.assign(s, d.before.strokes[i]); });
				(d.images || []).forEach((im, i) => { if (d.before.images?.[i]) Object.assign(im, d.before.images[i]); });
				(d.texts || []).forEach((tb, i) => { if (d.before.texts?.[i]) Object.assign(tb, d.before.texts[i]); });
			}
			if (st.lassoSel) st.lassoSel.bounds = lassoSelectionBounds(st.lassoSel.strokes, st.lassoSel.images, st.lassoSel.texts);
			if (pg) redrawPage(pi);
		} else if ((d.imgMove || d.imgResize) && d.im && d.orig) {
			Object.assign(d.im, d.orig);
			if (pg) redrawPage(pi);
		} else if (d.shapeDrag && pg) {
			const stroke = (pg.strokes || []).find((s) => s.id === d.shapeId);
			if (stroke && d.moved && d.before) Object.assign(stroke, d.before);
			redrawPage(pi);
		} else if (d.erasing && pg) {
			if (d.start) pg.strokes = [...d.start.values()];
			redrawPage(pi);
		} else if (pg && !clearLiveInk(pi)) {
			redrawPage(pi);
		}
	}
	// Beim Schließen des Hefts: laufende Timer und Stift-Zustand verwerfen.
	function reset() {
		laserTimers.forEach(clearTimeout); laserTimers.clear();
		activePenPointers.clear();
		if (eraseFrame) { cancelAnimationFrame(eraseFrame); eraseFrame = 0; }
		framePage = -1; dirty = null; fullFrame = false; afterFrame = null;
		if (snapTimer) { clearTimeout(snapTimer); snapTimer = null; }
		freeDrawingResources(st.drawing);
		st.drawing = null;
		cancelPick();
	}
	// Schreibt der Nutzer gerade (Strich läuft, Stift auf dem Glas oder Strich vor < 3,5 s)?
	const isWriting = () => !!(st.drawing || activePenPointers.size > 0 || (Date.now() - lastStrokeAt < 3500));

	return { onDown, onMove, onUp, cancelDrawing, penRecently, touchNavigates, isWriting, reset };
}

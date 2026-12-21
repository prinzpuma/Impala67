"use strict";

// Bilder, Texte und gezeichnete Formen im Heft direkt auswählen, verschieben, skalieren und löschen (ohne Lasso).
// Aus heft-input.js herausgelöst. Mit „Nur Stift“ wählt ein Fingertipp aus, sonst (Finger
// zeichnet, Maus) das Halten. Eine bestehende Auswahl greift jeder Zeiger: Griff oben rechts
// löscht, unten rechts skaliert, die Fläche verschiebt; Antippen eines ausgewählten Texts
// bearbeitet ihn. Formen (Griffe, Drehen) stehen in heft-shape.js. Zustand (Auswahl, laufende Geste) liegt in st, Hilfen kommen über H.

import { pageHeight } from "./heft-document-core.js";
import { createHeftShape } from "./heft-shape.js";
import { CORE } from "./rust-core.js";

export function createHeftPick(st, H, { penRecently, cancelSnap }) {
	const { vp, imagesOf, textsOf, redrawPage, updateChrome, recordEdit, refresh } = H;
	const shapes = createHeftShape(st, H, { penRecently });
	const PICK_HOLD_MS = 450, PICK_SLOP_PX = 8;
	let pick = null;
	const pickable = () => st.tool !== "lasso" && st.tool !== "laser" && st.tool !== "eraser";
	const frameOf = (it) => ({ x: Number(it.x) || 0, y: Number(it.y) || 0, w: Number(it.w) || 0, h: Number(it.h) || 60 });
	function hitObject(pg, p, tap) {
		const imgs = imagesOf(pg), txts = textsOf(pg);
		const hit = CORE.heftHitObject(
			imgs.map((im) => ({ ...frameOf(im), background: !!im.background })),
			txts.map(frameOf),
			p[0], p[1], pageHeight(pg), tap,
		);
		if (!hit) return null;
		return hit.kind === "text" ? { im: txts[hit.index], isText: true } : { im: imgs[hit.index], isText: false };
	}
	function objectAt(pg, p, tap = false) {
		// Eine getroffene Linie gewinnt: Formen liegen über den Bildern und meist um einen Text herum.
		const shape = shapes.shapeAt(pg, p);
		if (shape) return { shape };
		return hitObject(pg, p, tap);
	}
	function selectObject(pi, obj) {
		const old = st.sel && st.sel.pageIdx;
		st.sel = obj.shape ? { pageIdx: pi, shapeId: obj.shape.id } : obj.isText ? { pageIdx: pi, txtId: obj.im.id } : { pageIdx: pi, imgId: obj.im.id };
		if (old != null && old !== pi) redrawPage(old);
		redrawPage(pi);
		updateChrome();
	}
	function clearSelection() {
		if (!st.sel) return;
		const spi = st.sel.pageIdx; st.sel = null; redrawPage(spi); updateChrome();
	}
	function grabObject(e, cv, pg, pi, start, obj, extra) {
		if (obj.shape) { shapes.grabBody(e, cv, pg, pi, start, obj.shape); return; }
		const im = obj.im;
		try { cv.setPointerCapture(e.pointerId); } catch {  }
		st.idx = pi;
		st.drawing = { pointerId: e.pointerId, pointerType: e.pointerType, pageId: pg.id, byTouch: e.pointerType === "touch", im, isText: obj.isText, cv, pageIdx: pi, start, orig: { x: im.x, y: im.y, w: im.w, h: im.h }, imgMove: true, ...extra };
	}
	function grabSelection(e, cv, pg, pi, p) {
		if (st.sel?.shapeId) return pickable() && shapes.grabShape(e, cv, pg, pi, p);
		if (!st.sel || st.sel.pageIdx !== pi || !pickable() || (e.pointerType === "touch" && penRecently())) return false;
		const isText = !!st.sel.txtId;
		const im = isText ? textsOf(pg).find((t) => t.id === st.sel.txtId) : imagesOf(pg).find((i) => i.id === st.sel.imgId);
		if (!im) return false;
		const grip = CORE.heftObjectGrip(frameOf(im), p[0], p[1], e.pointerType === "touch", true);
		if (!grip) return false;
		if (grip === "delete") {
			e.preventDefault();
			if (isText) { pg.texts = textsOf(pg).filter((t) => t !== im); recordEdit(pi, { texts: [im] }); }
			else { pg.images = imagesOf(pg).filter((i) => i !== im); recordEdit(pi, { images: [im] }); }
			st.sel = null;
			refresh(pi);
			return true;
		}
		e.preventDefault();
		grabObject(e, cv, pg, pi, p, { im, isText }, grip === "resize" ? { imgMove: false, imgResize: true } : { tapEdit: isText });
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
		if (!pk || !st.doc || st.doc.pages[pk.pi] !== pk.pg || (pk.nav && penRecently())) return;
		if (!pk.nav) {
			// Angefangenen Strich verwerfen – das Halten war ein Griff, kein Punkt.
			if (!st.drawing || st.drawing.pointerId !== pk.pointerId || !st.drawing.pts) return;
			cancelSnap();
			st.drawing = null;
			vp.clearLiveInk(pk.pi);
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
		// Seitenfüllende Bilder (Scans, PDF-Seiten) nur per Halten – sonst griffe jeder Tipp die Seite.
		if (pk.obj && (pk.obj.shape || pk.obj.isText || hitObject(pk.pg, pk.p, true)?.im === pk.obj.im)) selectObject(pk.pi, pk.obj);
		else clearSelection();
	}

	return { pickable, objectAt, grabSelection, armPick, cancelPick, movePick, endPick, pending: () => !!pick, moveShape: shapes.moveShape, endShape: shapes.endShape };
}

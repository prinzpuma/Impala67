"use strict";

// Gezeichnete Formen nachträglich bearbeiten (wie GoodNotes): antippen, an den Griffen ziehen,
// verschieben, drehen. Alle Regeln stehen im Kern (core/impala-heft/src/shape_edit.rs) und gelten
// genauso in der Android- und der iPad-App; hier nur Zeiger, Zeichnen und Speichern.
// Auswahl: st.sel = { pageIdx, shapeId } – wie bei Bildern und Textfeldern, der Stift bleibt aktiv.
import { U } from "./util.js";
import { pageHeight } from "./heft-document-core.js";
import { strokeBounds } from "./heft-geometry.js";
import { CORE } from "./rust-core.js";

const HANDLE_RADIUS = 6, BLUE = "#2f6fed";
const BODY = 0; // Griff-Nummer des Kerns: ganze Form

// Neue Form in den Strich übernehmen (Punkte und Grenzen folgen ihr).
export function setShape(stroke, shape) {
	stroke.shape = shape;
	stroke.pts = CORE.heftShapePts(shape);
	stroke.bbox = null;
	strokeBounds(stroke);
}

// Kopie 28 Einheiten versetzt (wie beim Lasso), aber nie ganz von der Seite.
export function duplicateShape(stroke, pg) {
	const copy = { ...stroke, id: U.uid() };
	setShape(copy, CORE.heftDragShape(stroke.shape, BODY, 0, 0, 28, 28, 0, pageHeight(pg)));
	return copy;
}

export const selectedShape = (st) => {
	const pg = st.sel?.shapeId && st.doc ? st.doc.pages[st.sel.pageIdx] : null;
	return pg ? (pg.strokes || []).find((s) => s.id === st.sel.shapeId && s.shape) || null : null;
};

// Griffe der ausgewählten Form. unit: Seiteneinheiten je Bildschirmpixel, damit sie beim Zoomen gleich groß bleiben.
export function drawShapeHandles(x, shape, unit, pageH) {
	const h = CORE.heftShapeHandles(shape, unit, pageH);
	if (!h) return;
	const line = (pts) => { x.beginPath(); pts.forEach((p, i) => (i ? x.lineTo(p[0], p[1]) : x.moveTo(p[0], p[1]))); x.stroke(); };
	const dot = (p, fill, edge) => {
		x.beginPath(); x.arc(p[0], p[1], HANDLE_RADIUS * unit, 0, Math.PI * 2);
		x.fillStyle = fill; x.fill(); x.strokeStyle = edge; x.stroke();
	};
	x.save();
	x.strokeStyle = BLUE; x.lineWidth = 1.5 * unit;
	if (h.frame.length) { x.setLineDash([6 * unit, 4 * unit]); line(h.frame); x.setLineDash([]); }
	if (h.rotate) line([h.rotate[1], h.rotate[0]]);
	x.lineWidth = 2 * unit;
	for (const p of h.points) dot(p, BLUE, "#ffffff");
	if (h.rotate) dot(h.rotate[0], "#ffffff", BLUE);
	x.restore();
}

export function createHeftShape(st, H, { penRecently }) {
	const { vp, redrawPage, updateChrome, recordEdit, scheduleSave, renderThumb } = H;
	const unit = () => 1 / vp.scale();
	// Formen gehören zu Stift und Marker; der Radierer soll sie radieren.
	const writes = () => st.tool === "pen" || st.tool === "marker";
	const shapeStrokes = (pg) => (pg.strokes || []).filter((s) => s.tool === "shape" && s.shape);

	// Oberste Form, deren Linie der Punkt trifft (nicht das Innere).
	function shapeAt(pg, p) {
		const items = writes() ? shapeStrokes(pg) : [];
		const at = items.length ? CORE.heftShapeAt(items.map((s) => ({ shape: s.shape, size: s.size })), p[0], p[1], unit()) : -1;
		return at >= 0 ? items[at] : null;
	}
	// Fläche, die Form und Griffe belegen: so viel zeichnet eine Bewegung neu.
	function reach(stroke, pg) {
		const u = unit(), b = strokeBounds(stroke), h = CORE.heftShapeHandles(stroke.shape, u, pageHeight(pg));
		const pts = h ? [...h.points, ...h.frame, ...(h.rotate || [])] : [];
		const m = (HANDLE_RADIUS + 2) * u + (stroke.size || 3);
		return {
			minX: Math.min(b.minX, ...pts.map((p) => p[0])) - m, minY: Math.min(b.minY, ...pts.map((p) => p[1])) - m,
			maxX: Math.max(b.maxX, ...pts.map((p) => p[0])) + m, maxY: Math.max(b.maxY, ...pts.map((p) => p[1])) + m,
		};
	}
	function startDrag(e, cv, pg, pi, p, stroke, grip) {
		try { cv.setPointerCapture(e.pointerId); } catch {  }
		st.idx = pi;
		st.drawing = {
			pointerId: e.pointerId, pointerType: e.pointerType, pageId: pg.id, byTouch: e.pointerType === "touch",
			shapeDrag: true, shapeId: stroke.id, grip, start: p, orig: stroke.shape, before: { ...stroke },
			cv, pageIdx: pi, rect: reach(stroke, pg), moved: false,
		};
	}
	// Greift der Zeiger die ausgewählte Form?
	function grabShape(e, cv, pg, pi, p) {
		if (st.sel.pageIdx !== pi || !writes() || (e.pointerType === "touch" && penRecently())) return false;
		const stroke = selectedShape(st);
		if (!stroke) return false;
		const grip = CORE.heftShapeGrip(stroke.shape, p[0], p[1], unit(), pageHeight(pg), e.pointerType === "pen");
		if (grip < 0) return false;
		e.preventDefault();
		startDrag(e, cv, pg, pi, p, stroke, grip);
		return true;
	}
	const grabBody = (e, cv, pg, pi, p, stroke) => startDrag(e, cv, pg, pi, p, stroke, BODY);

	function moveShape(p, redrawNextFrame) {
		const d = st.drawing, pg = st.doc.pages[d.pageIdx];
		// Per ID: Speichern und Sync können den Strich mitten in der Geste durch eine Kopie ersetzen.
		const stroke = pg && (pg.strokes || []).find((s) => s.id === d.shapeId);
		if (!stroke) return;
		setShape(stroke, CORE.heftDragShape(d.orig, d.grip, d.start[0], d.start[1], p[0], p[1], unit(), pageHeight(pg)));
		d.moved = true;
		const now = reach(stroke, pg), old = d.rect;
		d.rect = now;
		redrawNextFrame(d.pageIdx, {
			minX: Math.min(old.minX, now.minX), minY: Math.min(old.minY, now.minY),
			maxX: Math.max(old.maxX, now.maxX), maxY: Math.max(old.maxY, now.maxY),
		});
	}
	function sameShape(a, b) {
		if (a === b) return true;
		if (!a || !b || typeof a !== "object" || typeof b !== "object" || a.type !== b.type) return false;
		const keysA = Object.keys(a), keysB = Object.keys(b);
		if (keysA.length !== keysB.length) return false;
		return keysA.every((k) => Object.prototype.hasOwnProperty.call(b, k) && a[k] === b[k]);
	}
	function endShape(pi, pg, cancelled = false) {
		const d = st.drawing;
		st.drawing = null;
		const stroke = (pg.strokes || []).find((s) => s.id === d.shapeId);
		if (stroke && d.moved) {
			if (cancelled || sameShape(stroke.shape, d.orig)) Object.assign(stroke, d.before);
			else {
				recordEdit(pi, { strokes: [d.before] }, { strokes: [stroke] });
				scheduleSave(pg.id); renderThumb(pi);
			}
			redrawPage(pi);
		}
		updateChrome();
	}
	return { shapeAt, grabShape, grabBody, moveShape, endShape };
}

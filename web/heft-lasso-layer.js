"use strict";

// PERF: Lasso-Auswahl ziehen, drehen und skalieren. Beim Beginn der Geste werden die ruhenden und
// die gewählten Striche je einmal in ein eigenes Bild gezeichnet; danach kostet ein Frame nur noch
// zwei drawImage statt aller Striche (eine volle Seite ruckelte sonst mit ein, zwei Bildern je Sekunde).
// Nach dem Loslassen zeichnet redrawPage die Seite wieder aus den Strichen.

import { strokeBounds } from "./heft-geometry.js";
import { drawStroke } from "./heft-stroke-draw.js";

const MIN_STROKES = 150;
const MAX_PIXELS = 16e6;

// Lage der Auswahl gegenüber dem Gestenbeginn (wie HeftTransform im Kern).
function gestureMatrix(d) {
	const m = new DOMMatrix();
	if (d.lassoMove) return m.translateSelf(d.dx, d.dy);
	if (d.lassoRotate) return m.translateSelf(d.cx, d.cy).rotateSelf(d.angle * 180 / Math.PI).translateSelf(-d.cx, -d.cy);
	return m.translateSelf(d.anchor[0], d.anchor[1]).scaleSelf(d.factor).translateSelf(-d.anchor[0], -d.anchor[1]);
}

function newCanvas(w, h) {
	const cv = document.createElement("canvas");
	cv.width = w; cv.height = h;
	return cv;
}

function build(d, list, target, view) {
	const selected = new Set(d.strokes);
	const others = list.filter((s) => !selected.has(s));
	// Ein Sync hat die Striche ausgetauscht: Die Auswahl gehört nicht mehr zu dieser Liste.
	if (list.length - others.length !== selected.size) return null;
	const rest = newCanvas(target.width, target.height), rx = rest.getContext("2d");
	rx.setTransform(view);
	others.forEach((s) => drawStroke(rx, s));

	let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
	for (const s of d.strokes) {
		const b = s.bbox || strokeBounds(s), pad = (s.size || 3) * 1.6 + 2;
		if (!b) continue;
		x0 = Math.min(x0, b.minX - pad); y0 = Math.min(y0, b.minY - pad);
		x1 = Math.max(x1, b.maxX + pad); y1 = Math.max(y1, b.maxY + pad);
	}
	const w = x1 - x0, h = y1 - y0;
	if (!(w > 0 && h > 0)) return null;
	const k = Math.min(view.a, Math.sqrt(MAX_PIXELS / (w * h)));
	const ink = newCanvas(Math.ceil(w * k), Math.ceil(h * k)), ix = ink.getContext("2d");
	ix.setTransform(k, 0, 0, k, -x0 * k, -y0 * k);
	d.strokes.forEach((s) => drawStroke(ix, s));
	return { list, count: list.length, width: target.width, height: target.height, view, rest, ink, x: x0, y: y0, w: ink.width / k, h: ink.height / k, from: gestureMatrix(d).inverse() };
}

const sameView = (a, b) => a.a === b.a && a.d === b.d && a.e === b.e && a.f === b.f;

/** Zeichnet die Striche der Seite während einer Lasso-Geste aus Bildern; false = selbst zeichnen. */
export function drawLassoGesture(x, list, d) {
	if (!d || !(d.lassoMove || d.lassoRotate || d.lassoResize) || !d.strokes.length || list.length < MIN_STROKES) return false;
	const layers = d.layers ||= new Map(), target = x.canvas, view = x.getTransform();
	let l = layers.get(target);
	if (!l || l.list !== list || l.count !== list.length || l.width !== target.width || l.height !== target.height || !sameView(l.view, view)) {
		l = build(d, list, target, view);
		if (!l) return false;
		layers.set(target, l);
	}
	x.save();
	x.setTransform(1, 0, 0, 1, 0, 0);
	x.drawImage(l.rest, 0, 0);
	x.restore();
	x.save();
	const m = gestureMatrix(d).multiply(l.from);
	x.transform(m.a, m.b, m.c, m.d, m.e, m.f);
	x.drawImage(l.ink, l.x, l.y, l.w, l.h);
	x.restore();
	return true;
}

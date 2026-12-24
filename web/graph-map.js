"use strict";

// Zeichnet die Landkarte des Wissensgraphen auf ein Canvas: Inseln, Gebiete, Orte und Wege kommen
// fertig angeordnet aus dem Kern (core/impala-karte). Hier liegen nur Ausschnitt, Gesten und Farben.
// Android (GraphCanvas.kt) und iPad (GraphCanvas.swift) zeichnen dieselbe Karte mit denselben Maßen.

const MAX_ZOOM = 2.6;
const PLACES_FROM = 0.5;   // ab hier sind einzelne Orte beschriftet und antippbar, darunter Gebiete und Inseln
const AREAS_FROM = 0.27;
const TOUCH = 22;
const TAU = Math.PI * 2;

const clamp = (v, lo, hi) => Math.min(Math.max(v, lo), hi);
const fade = (z, from) => clamp((z - from + 0.06) / 0.1, 0, 1);

const PALETTE = {
	sea: "--map-sea", land: "--panel-solid", text: "--text", text2: "--text2", accent: "--accent", onAccent: "--on-accent",
	mastered: "--success", building: "--accent", fragile: "--map-due", discover: "--text2", gap: "--map-gap",
	font: "--font-ui", read: "--font-read",
};

// Geschlossene Linie durch die Punkte, Ecken über die Kantenmitten geglättet
function smooth(path, p) {
	const n = p.length;
	path.moveTo((p[n - 2] + p[0]) / 2, (p[n - 1] + p[1]) / 2);
	for (let i = 0; i < n; i += 2) path.quadraticCurveTo(p[i], p[i + 1], (p[i] + p[(i + 2) % n]) / 2, (p[i + 1] + p[(i + 3) % n]) / 2);
	path.closePath();
}
const smoothPath = (lines) => { const path = new Path2D(); for (const line of lines) smooth(path, line); return path; };

/**
 * `insets()`: von der Bedienung verdeckte Ränder { top, right, bottom, left } in Pixeln.
 * `onTap({ node } | { region } | null)`: angetippter Ort, angetippte Region oder freies Wasser.
 */
export function createGraphMap(canvas, { insets, onTap }) {
	const ctx = canvas.getContext("2d");
	const calm = matchMedia("(prefers-reduced-motion: reduce)");
	const hit = document.createElement("canvas").getContext("2d");
	const still = new AbortController();
	const pointers = new Map();
	let map = null, shapes = [], colors = {}, near = [];
	let view = { x: 0, y: 0, z: 1 }, w = 0, h = 0, dpr = 1;
	let selected = -1, region = -1, filter = null, hover = -1;
	let frame = 0, flight = 0, gesture = null;

	function readColors() {
		const style = getComputedStyle(canvas), probe = document.createElement("i");
		canvas.parentElement.append(probe);
		const read = (name) => { probe.style.color = `var(${name})`; return getComputedStyle(probe).color; };
		colors = Object.fromEntries(Object.entries(PALETTE).map(([key, name]) => [key, name.startsWith("--font") ? style.getPropertyValue(name) : read(name)]));
		colors.fach = Array.from({ length: 9 }, (_, i) => read(`--fach-${i}`));
		probe.remove();
	}

	const draw = () => { if (!frame) frame = requestAnimationFrame(() => { frame = 0; paint(); }); };
	const visible = (x, y, r) => {
		const sx = (x - view.x) * view.z + w / 2, sy = (y - view.y) * view.z + h / 2, m = r * view.z;
		return sx > -m && sy > -m && sx < w + m && sy < h + m;
	};

	// Wie deutlich ein Ort erscheint: Auswahl und Nachbarn, sonst die gewählte Region bzw. der Filter
	function strength(i) {
		const node = map.nodes[i];
		if (selected >= 0) return i === selected || near[selected].has(i) ? 1 : 0.28;
		if (filter && !filter(node, i)) return 0.16;
		if (region >= 0 && node.area !== region && node.island !== region) return 0.35;
		return 1;
	}

	function paint() {
		ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
		ctx.globalAlpha = 1;
		ctx.fillStyle = colors.sea;
		ctx.fillRect(0, 0, w, h);
		if (!map) return;
		const { z } = view, px = 1 / z;
		ctx.setTransform(dpr * z, 0, 0, dpr * z, dpr * (w / 2 - view.x * z), dpr * (h / 2 - view.y * z));
		ctx.lineJoin = ctx.lineCap = "round";
		map.regions.forEach((r, i) => {
			const [x, y, rw, rh] = r.rect;
			if (!visible(x + rw / 2, y + rh / 2, Math.max(rw, rh) / 2 + 160)) return;
			const fach = colors.fach[r.color], shape = shapes[i];
			if (r.parent == null) {
				ctx.strokeStyle = fach;
				ctx.lineWidth = px;
				r.contours.forEach((_, c) => { ctx.globalAlpha = c < r.contours.length / 2 ? 0.34 : 0.16; ctx.stroke(shape.contours[c]); });
				ctx.globalAlpha = 1;
				ctx.fillStyle = colors.land;
				ctx.fill(shape.outline);
				ctx.globalAlpha = i === region ? 1 : 0.6;
				ctx.lineWidth = (i === region ? 2.5 : 1.4) * px;
				ctx.stroke(shape.outline);
				return;
			}
			// Gelerntes Gebiet ist eingefärbt, unbekanntes bleibt ein weißer Fleck
			ctx.fillStyle = ctx.strokeStyle = fach;
			ctx.globalAlpha = 0.05 + 0.3 * r.value;
			if (r.name) ctx.fill(shape.outline);
			ctx.globalAlpha = i === region ? 1 : r.name ? 0.4 : 0;
			ctx.lineWidth = (i === region ? 2.5 : 1) * px;
			if (!r.value) ctx.setLineDash([5 * px, 5 * px]);
			ctx.stroke(shape.outline);
			ctx.setLineDash([]);
		});
		paintEdges(px);
		map.nodes.forEach((node, i) => { if (visible(node.x, node.y, 100)) paintNode(node, i, px); });
		paintNames();
		const next = selected < 0 && map.nodes[map.next];
		if (next) paintPin((next.x - view.x) * z + w / 2, (next.y - next.r - 4 - view.y) * z + h / 2, clamp(z, 0.6, 1.15));
	}

	function paintEdges(px) {
		const { z } = view;
		for (const e of map.edges) {
			const own = selected >= 0 && (e.a === selected || e.b === selected);
			if (e.kind !== "prereq" && !own && (selected >= 0 || map.edges.length > 1500 || z < AREAS_FROM)) continue;
			const [x1, y1, cx, cy, x2, y2] = e.path;
			if (!visible((x1 + x2) / 2, (y1 + y2) / 2, Math.hypot(x2 - x1, y2 - y1) / 2 + 60)) continue;
			ctx.globalAlpha = own ? 0.95 : (e.kind === "prereq" ? 0.42 : 0.2) * Math.min(strength(e.a), strength(e.b));
			ctx.strokeStyle = ctx.fillStyle = own ? colors.accent : colors.text2;
			ctx.lineWidth = Math.max(own ? 2.2 : 1.4, 0.8 * px);
			ctx.setLineDash(e.kind === "bridge" ? [1, 7] : e.kind === "mention" ? [5, 6] : []);
			ctx.beginPath();
			ctx.moveTo(x1, y1);
			ctx.quadraticCurveTo(cx, cy, x2, y2);
			ctx.stroke();
			ctx.setLineDash([]);
			if (e.kind === "bridge" || z < AREAS_FROM) continue;
			const a = Math.atan2(y2 - cy, x2 - cx);
			ctx.beginPath();
			ctx.moveTo(x2, y2);
			ctx.lineTo(x2 - 9 * Math.cos(a - 0.45), y2 - 9 * Math.sin(a - 0.45));
			ctx.lineTo(x2 - 9 * Math.cos(a + 0.45), y2 - 9 * Math.sin(a + 0.45));
			ctx.fill();
		}
	}

	function paintNode(node, i, px) {
		const { x, y, r, kind } = node, { z } = view, alpha = strength(i);
		const page = kind === "note" || kind === "heft";
		const tone = page ? colors.fach[map.regions[node.island].color] : colors[kind];
		ctx.globalAlpha = alpha;
		if (z < AREAS_FROM) {
			ctx.fillStyle = tone;
			ctx.beginPath();
			ctx.arc(x, y, Math.max(r * 0.8, 2.5 * px), 0, TAU);
			ctx.fill();
		} else if (page) {
			// Notiz als Punkt, Heft als Blatt
			ctx.fillStyle = tone;
			ctx.strokeStyle = colors.land;
			ctx.lineWidth = 2.5;
			ctx.beginPath();
			if (kind === "heft") ctx.roundRect(x - r * 0.8, y - r, r * 1.6, r * 2, 4);
			else ctx.arc(x, y, r, 0, TAU);
			ctx.fill();
			ctx.stroke();
		} else paintSkill(node, tone);
		if (i === selected || i === hover) {
			ctx.globalAlpha = i === selected ? 1 : 0.5;
			ctx.strokeStyle = colors.accent;
			ctx.lineWidth = Math.max(2.5, 2 * px);
			ctx.beginPath();
			ctx.arc(x, y, r + 6, 0, TAU);
			ctx.stroke();
		}
				const show = i === selected ? 1 : fade(z, PLACES_FROM);
		if (!show) return;
		const size = 12.5 * clamp(px, 1, 1.35);
		ctx.globalAlpha = alpha * show;
		ctx.font = `${i === selected ? 650 : 500} ${size}px ${colors.font}`;
		ctx.textAlign = "center";
		ctx.textBaseline = "top";
		ctx.lineWidth = 3.5;
		ctx.strokeStyle = colors.land;
		ctx.fillStyle = colors.text;
		node.lines.forEach((line, n) => {
			ctx.strokeText(line, x, y + r + 8 + n * size * 1.22);
			ctx.fillText(line, x, y + r + 8 + n * size * 1.22);
		});
	}

	// Lernstand ohne Farbe lesbar: Ring = Erinnerung, Zahl = fällig, Haken = gelernt, gestrichelt = Lücke
	function paintSkill({ x, y, r, kind, value, due }, tone) {
		ctx.fillStyle = kind === "mastered" ? tone : colors.land;
		ctx.beginPath();
		ctx.arc(x, y, r, 0, TAU);
		ctx.fill();
		const base = ctx.globalAlpha;
		ctx.lineWidth = 3.2;
		ctx.strokeStyle = tone;
		if (kind === "gap") ctx.setLineDash([3, 5.5]);
		else ctx.globalAlpha = base * (kind === "discover" ? 0.55 : 0.25);
		ctx.stroke();
		ctx.setLineDash([]);
		ctx.globalAlpha = base;
		if (kind === "building" || kind === "fragile") {
			ctx.beginPath();
			ctx.arc(x, y, r, -TAU / 4, -TAU / 4 + TAU * value);
			ctx.stroke();
		}
		if (kind === "mastered") {
			ctx.strokeStyle = colors.land;
			ctx.lineWidth = 2.6;
			ctx.beginPath();
			ctx.moveTo(x - r * 0.38, y + r * 0.02);
			ctx.lineTo(x - r * 0.1, y + r * 0.32);
			ctx.lineTo(x + r * 0.42, y - r * 0.3);
			ctx.stroke();
		}
		const sign = due ? String(due) : kind === "gap" ? "?" : "";
		if (!sign) return;
		ctx.fillStyle = tone;
		ctx.font = `700 ${Math.min(13, r * (sign.length > 2 ? 0.72 : 0.95))}px ${colors.font}`;
		ctx.textAlign = "center";
		ctx.textBaseline = "middle";
		ctx.fillText(sign, x, y + 0.5);
	}

	// Stecknadel am nächsten Lernschritt, Spitze bei (x, y)
	function paintPin(x, y, k) {
		ctx.globalAlpha = 1;
		ctx.fillStyle = colors.accent;
		ctx.strokeStyle = colors.land;
		ctx.lineWidth = 2 * k;
		ctx.beginPath();
		ctx.moveTo(x, y);
		ctx.bezierCurveTo(x - 4 * k, y - 8 * k, x - 10 * k, y - 12 * k, x - 10 * k, y - 19 * k);
		ctx.arc(x, y - 19 * k, 10 * k, Math.PI, 0);
		ctx.bezierCurveTo(x + 10 * k, y - 12 * k, x + 4 * k, y - 8 * k, x, y);
		ctx.stroke();
		ctx.fill();
		ctx.fillStyle = colors.onAccent;
		ctx.beginPath();
		ctx.arc(x, y - 19 * k, 3.6 * k, 0, TAU);
		ctx.fill();
	}

	// Namen stehen in fester Bildschirmgröße über Inseln und Gebieten
	function paintNames() {
		const { z } = view;
		ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
		ctx.textAlign = "center";
		map.regions.forEach((r, i) => {
			if (!r.name) return;
			const island = r.parent == null, show = island ? 1 : fade(z, AREAS_FROM);
			const x = (r.label[0] - view.x) * z + w / 2, y = (r.label[1] - view.y) * z + h / 2;
			if (!show || x < -300 || y < -60 || x > w + 300 || y > h + 60) return;
			const quiet = (region >= 0 && region !== i && r.parent !== region && map.regions[region].parent !== i) || selected >= 0;
			ctx.globalAlpha = show * (quiet ? 0.55 : 1);
			let size = island ? 21 * clamp(z / 0.36, 0.6, 1) : 13 * clamp(z * 1.2, 0.85, 1.25);
			// Der Abstand der Inseln ist 180 Einheiten: So berühren sich zwei Namen nie
			const room = island ? (r.rect[2] + 170) * z : r.rect[2] * z + 10, face = island ? "600" : "italic 600";
			ctx.font = `${face} ${size}px ${colors.read}`;
			const width = ctx.measureText(r.name).width;
			let name = r.name;
			if (width > room) {
				size = Math.max(size * room / width, island ? 11 : 10.5);
				ctx.font = `${face} ${size}px ${colors.read}`;
				while (name.length > 3 && ctx.measureText(name + "…").width > room) name = name.slice(0, -1).trimEnd();
				if (name !== r.name) name += "…";
			}
			ctx.textBaseline = island ? "bottom" : "middle";
			ctx.lineWidth = 4;
			ctx.strokeStyle = island ? colors.sea : colors.land;
			if (island) ctx.strokeText(name, x, y - 8);
			ctx.fillStyle = colors.text;
			ctx.fillText(name, x, island ? y - 8 : y);
		});
	}

	// ---- Ausschnitt ---------------------------------------------------------------------------------

	function frameFor([x, y, rw, rh], most = 1.15) {
		const i = insets();
		const vw = Math.max(w - i.left - i.right, 120), vh = Math.max(h - i.top - i.bottom, 120);
		const z = Math.min(vw / rw, vh / rh, most);
		return { x: x + rw / 2 + (i.right - i.left) / 2 / z, y: y + rh / 2 + (i.bottom - i.top) / 2 / z, z };
	}
	// Ganze Karte ohne den leeren Rand des Meers
	const whole = () => frameFor([80, 70, map.size[0] - 160, map.size[1] - 140]);
	const lowest = () => Math.min(whole().z * 0.7, 0.5);

	function flyTo(to, instant = false) {
		cancelAnimationFrame(flight);
		const from = { ...view };
		if (instant || calm.matches) { view = to; draw(); return; }
		const start = performance.now(), span = 420;
		const step = (now) => {
			const t = clamp((now - start) / span, 0, 1), e = 1 - (1 - t) ** 3;
			// Zoom gleichmäßig empfunden (logarithmisch), Mitte passend dazu
			const z = from.z * (to.z / from.z) ** e;
			const k = Math.abs(to.z - from.z) < 1e-3 ? e : (1 / from.z - 1 / z) / (1 / from.z - 1 / to.z);
			view = { x: from.x + (to.x - from.x) * k, y: from.y + (to.y - from.y) * k, z };
			draw();
			if (t < 1) flight = requestAnimationFrame(step);
		};
		flight = requestAnimationFrame(step);
	}

	function limited(v) {
		return { z: v.z, x: clamp(v.x, 0, map.size[0]), y: clamp(v.y, 0, map.size[1]) };
	}

	function zoomAt(sx, sy, factor, animate = false) {
		if (!map) return;
		const z = clamp(view.z * factor, lowest(), MAX_ZOOM);
		const wx = view.x + (sx - w / 2) / view.z, wy = view.y + (sy - h / 2) / view.z;
		const to = limited({ z, x: wx - (sx - w / 2) / z, y: wy - (sy - h / 2) / z });
		if (animate) flyTo(to); else { cancelAnimationFrame(flight); view = to; draw(); }
	}

	// ---- Treffer ------------------------------------------------------------------------------------

	function nodeAt(sx, sy) {
		if (!map || view.z < PLACES_FROM - 0.06) return -1;
		let best = -1, nearest = Infinity;
		map.nodes.forEach((n, i) => {
			const d = Math.hypot((n.x - view.x) * view.z + w / 2 - sx, (n.y - view.y) * view.z + h / 2 - sy);
			if (d < Math.max(n.r * view.z + 6, TOUCH) && d < nearest) { best = i; nearest = d; }
		});
		return best;
	}
	function regionAt(sx, sy) {
		const x = view.x + (sx - w / 2) / view.z, y = view.y + (sy - h / 2) / view.z;
		const areas = view.z >= AREAS_FROM;
		for (let i = map.regions.length - 1; i >= 0; i--) {
			const r = map.regions[i];
			if (r.parent != null && (!areas || !r.name)) continue;
			if (hit.isPointInPath(shapes[i].outline, x, y)) return i;
		}
		return -1;
	}

	function tap(sx, sy) {
		if (!map) return;
		const node = nodeAt(sx, sy);
		if (node >= 0) return onTap({ node });
		const i = regionAt(sx, sy);
		onTap(i >= 0 ? { region: i } : null);
	}

	// ---- Gesten -------------------------------------------------------------------------------------

	const at = (e) => { const b = canvas.getBoundingClientRect(); return { x: e.clientX - b.left, y: e.clientY - b.top }; };
	const spread = () => {
		const [a, b] = [...pointers.values()];
		return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, d: Math.max(Math.hypot(a.x - b.x, a.y - b.y), 1) };
	};
	const listen = (type, fn, options) => canvas.addEventListener(type, fn, { signal: still.signal, ...options });

	listen("pointerdown", (e) => {
		if (!map || e.button > 0) return;
		canvas.setPointerCapture(e.pointerId);
		pointers.set(e.pointerId, at(e));
		cancelAnimationFrame(flight);
		if (pointers.size === 1) gesture = { ...at(e), moved: false };
		else { gesture.moved = true; gesture.pinch = spread(); }
	});
	listen("pointermove", (e) => {
		const p = at(e), last = pointers.get(e.pointerId);
		if (!last) {
			const over = e.pointerType === "mouse" ? nodeAt(p.x, p.y) : -1;
			if (over !== hover) { hover = over; canvas.style.cursor = over >= 0 ? "pointer" : ""; draw(); }
			return;
		}
		if (!gesture.moved && Math.hypot(p.x - gesture.x, p.y - gesture.y) < 6) return;
		gesture.moved = true;
		pointers.set(e.pointerId, p);
		if (pointers.size > 1) {
			const now = spread(), before = gesture.pinch;
			view = limited({ ...view, x: view.x - (now.x - before.x) / view.z, y: view.y - (now.y - before.y) / view.z });
			zoomAt(now.x, now.y, now.d / before.d);
			gesture.pinch = now;
		} else {
			view = limited({ ...view, x: view.x - (p.x - last.x) / view.z, y: view.y - (p.y - last.y) / view.z });
			draw();
		}
	});
	const lift = (e) => {
		if (!pointers.delete(e.pointerId)) return;
		if (pointers.size > 1) gesture.pinch = spread();
		else if (!pointers.size && !gesture.moved && e.type === "pointerup") tap(gesture.x, gesture.y);
	};
	listen("pointerup", lift);
	listen("pointercancel", lift);
	listen("dblclick", (e) => { const p = at(e); if (nodeAt(p.x, p.y) < 0) zoomAt(p.x, p.y, 1.8, true); });
	listen("wheel", (e) => {
		e.preventDefault();
		if (!map) return;
		const p = at(e);
		// Mausrad und Zusammenziehen zoomen, zwei Finger auf dem Trackpad verschieben
		const wheel = e.deltaMode !== 0 || (!e.deltaX && Math.abs(e.deltaY) >= 80);
		if (e.ctrlKey || wheel) zoomAt(p.x, p.y, Math.exp(-clamp(e.deltaY, -120, 120) * (e.ctrlKey ? 0.01 : 0.0022)));
		else { cancelAnimationFrame(flight); view = limited({ ...view, x: view.x + e.deltaX / view.z, y: view.y + e.deltaY / view.z }); draw(); }
	}, { passive: false });

	const resize = new ResizeObserver(() => {
		const first = !w;
		w = canvas.clientWidth;
		h = canvas.clientHeight;
		dpr = Math.min(window.devicePixelRatio || 1, 3);
		canvas.width = Math.round(w * dpr);
		canvas.height = Math.round(h * dpr);
		if (first && map) view = whole();
		cancelAnimationFrame(frame);
		frame = 0;
		paint();
	});
	const theme = new MutationObserver(() => { readColors(); draw(); });
	readColors();
	resize.observe(canvas);
	theme.observe(document.body, { attributes: true, attributeFilter: ["class", "style", "data-dark"] });
	// Die Leseschrift kommt erst beim ersten Gebrauch
	document.fonts?.load("600 21px Literata").then(draw, () => {});
	document.fonts?.load("italic 600 13px Literata").then(draw, () => {});

	return {
		/** Neue Karte zeigen; `keep` behält den Ausschnitt (gleiche Karte nach einer Änderung). */
		show(next, keep = false) {
			const same = keep && map && next;
			map = next;
			selected = region = hover = -1;
			filter = null;
			shapes = (map?.regions || []).map((r) => ({ outline: smoothPath(r.outline), contours: r.contours.map((c) => smoothPath([c])) }));
			near = (map?.nodes || []).map(() => new Set());
			for (const e of map?.edges || []) { near[e.a].add(e.b); near[e.b].add(e.a); }
			if (map && w && !same) view = whole();
			draw();
		},
		select({ node = -1, region: r = -1 } = {}) { selected = node; region = r; draw(); },
		setFilter(fn) { filter = fn; draw(); },
		whole() { if (map) flyTo(whole()); },
		zoom(factor) { const i = insets(); zoomAt((w + i.left - i.right) / 2, (h + i.top - i.bottom) / 2, factor, true); },
		toRegion(i) {
			const [x, y, rw, rh] = map.regions[i].rect, m = map.regions[i].parent == null ? 80 : 30;
			flyTo(limited(frameFor([x - m, y - m, rw + 2 * m, rh + 2 * m], 1.3)));
		},
		toNode(i) {
			const { x, y } = map.nodes[i], pad = insets(), z = Math.max(view.z, 0.95);
			flyTo(limited({ z, x: x + (pad.right - pad.left) / 2 / z, y: y + (pad.bottom - pad.top) / 2 / z }));
		},
		destroy() {
			still.abort();
			resize.disconnect();
			theme.disconnect();
			cancelAnimationFrame(frame);
			cancelAnimationFrame(flight);
		},
	};
}

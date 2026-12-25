"use strict";
// anki-diagram.js — Diagramm der Startseite: jede Karte ein Strich, je länger, desto fester sitzt sie.
// Farbig ist heute dran. Darüberfahren zeigt die Frage, ein Klick öffnet die Karte (app-click-anki.js).
// Gezeichnet wird auf ein <canvas>; bewegt wird nur, bis alle Striche ihre Länge haben.
import { STATE } from "./state.js";
import { U } from "./util.js";

const HINT = "Jeder Strich ist eine Karte. Je länger, desto fester sitzt sie. Farbig ist heute dran.";
const LABEL_H = 22;
const topOf = (c) => (c.deck || "Standard").split("::")[0];
const inTree = (deck, root) => deck === root || deck.startsWith(root + "::");
// 0,08 = neu … 1 = sitzt etwa drei Monate
const firmness = (c) => (c.srs.state === "new" ? 0.08 : Math.min(1, 0.2 + 0.8 * Math.log1p(c.srs.stability || 0) / Math.log1p(90)));

export const diagramHtml = () => '<div class="kk-lines" data-ankilines="1" role="img" aria-label="' + HINT + '" title="' + HINT + '"><canvas></canvas></div>';

let bars = [];
let groups = [];
let view = null;        // { cv, g, w, h, colors, start }
let frame = 0;
let hot = null;         // Karte unter dem Zeiger
let focus = null;       // Stapel unter dem Zeiger
let sum = "";           // Text der Kopfzeile, solange keine Karte gezeigt wird
const known = new Map(); // zuletzt gezeigte Festigkeit: nach dem Lernen wächst der Strich von dort weiter

function layout(cards, tops, due, w, h) {
	const gap = tops.length > 1 ? Math.min(26, (w * 0.3) / (tops.length - 1)) : 0;
	const cell = Math.min(20, (w - gap * (tops.length - 1)) / Math.max(1, cards.length));
	const width = Math.max(1, Math.min(5, cell * 0.5));
	const byTop = new Map(tops.map((d) => [d.name, []]));
	for (const c of cards) byTop.get(topOf(c))?.push([firmness(c), c]);
	const length = (f) => Math.max(width, (f - 0.08) / 0.92 * (h - LABEL_H - 8));
	const intro = !known.size;
	let x = (w - cell * cards.length - gap * (tops.length - 1)) / 2;
	bars = [];
	groups = [];
	for (const d of tops) {
		// Feste Karten in die Mitte, neue an den Rand
		const row = [];
		byTop.get(d.name).sort((a, b) => b[0] - a[0]).forEach((e, i) => (i % 2 ? row.unshift(e) : row.push(e)));
		const from = x;
		for (const [f, c] of row) {
			const before = known.get(c.id);
			const changed = before !== undefined && Math.abs(before - f) > 0.005;
			bars.push({
				c, x: x + cell / 2, width, to: length(f), len: intro ? 0 : length(before ?? f), alpha: intro ? 0 : 1,
				lit: due.has(c.id) || changed, wait: intro ? Math.abs(x - w / 2) / w * 700 : changed ? 250 + Math.random() * 350 : 0,
			});
			known.set(c.id, f);
			x += cell;
		}
		groups.push({ name: d.name, label: d.label, from, to: x, gap });
		x += gap;
	}
}

function paint(now) {
	frame = 0;
	if (!view?.cv.isConnected) return;
	const { g, w, h, colors, start, dpr, font } = view;
	// Tausende Striche je Bild neu zu zeichnen ruckelt: dann gleich in voller Länge.
	const still = bars.length > 3000 || matchMedia("(prefers-reduced-motion: reduce)").matches;
	const mid = (h - LABEL_H) / 2;
	let more = false;
	g.setTransform(dpr, 0, 0, dpr, 0, 0);
	g.clearRect(0, 0, w, h);
	g.lineCap = "round";
	for (const b of bars) {
		const go = still || now - start >= b.wait;
		if (!go) more = true;
		const isHot = hot === b.c.id;
		const len = go ? b.to + (isHot ? 8 : 0) : b.len;
		const alpha = !go ? b.alpha : focus && !inTree(b.c.deck || "Standard", focus) ? 0.18 : 1;
		b.len += (len - b.len) * (still ? 1 : 0.16);
		b.alpha += (alpha - b.alpha) * (still ? 1 : 0.16);
		if (Math.abs(len - b.len) > 0.2 || Math.abs(alpha - b.alpha) > 0.01) more = true;
		const half = Math.max(0, b.len - b.width) / 2;
		g.globalAlpha = b.alpha * (isHot || b.lit ? 1 : 0.32);
		const color = b.lit && !isHot ? colors.accent : colors.text;
		const width = isHot ? b.width + 2 : b.width;
		// Bei sehr vielen Karten sind die Striche nur einen Pixel breit: Runde Enden sieht man dort nicht,
		// ein Rechteck zeichnet aber um ein Vielfaches schneller.
		if (width < 1.5) {
			g.fillStyle = color;
			g.fillRect(b.x - width / 2, mid - half - width / 2, width, 2 * half + width);
			continue;
		}
		g.strokeStyle = color;
		g.lineWidth = width;
		g.beginPath();
		g.moveTo(b.x, mid - half);
		g.lineTo(b.x, mid + half + 0.01);
		g.stroke();
	}
	g.font = "500 12px " + font;
	g.textAlign = "center";
	g.fillStyle = colors.text;
	for (const q of groups) {
		const room = q.to - q.from + q.gap - 6;
		let text = q.label;
		while (text.length > 1 && g.measureText(text).width > room) text = text.slice(0, -2) + "…";
		if (text.length < 2 && q.label.length > 1) continue;
		g.globalAlpha = focus && !inTree(focus, q.name) ? 0.3 : 0.7;
		g.fillText(text, (q.from + q.to) / 2, h - 4);
	}
	g.globalAlpha = 1;
	if (more) frame = requestAnimationFrame(paint);
}
const repaint = () => { if (!frame && view) frame = requestAnimationFrame(paint); };

// Nach jedem Rendern der Startseite: Größe, Farben und Karten neu lesen.
export function mountDiagram(main) {
	cancelAnimationFrame(frame);
	frame = 0;
	const box = main.querySelector(".kk-lines");
	if (!box) { view = null; bars = []; groups = []; hot = focus = null; return; }
	const cv = box.firstElementChild;
	const w = box.clientWidth;
	const h = box.clientHeight;
	if (!w || !h) return;
	const dpr = devicePixelRatio || 1;
	const style = getComputedStyle(box);
	const tops = STATE.cardsOverview().decks.filter((d) => !d.depth && d.total);
	cv.width = Math.round(w * dpr);
	cv.height = Math.round(h * dpr);
	hot = focus = null;
	sum = main.querySelector(".kk-sum")?.textContent || "";
	layout(STATE.activeCards(), tops, new Set(STATE.studySnapshot(null).dueNow.map((c) => c.id)), w, h);
	view = { cv, g: cv.getContext("2d"), w, h, dpr, font: style.fontFamily, start: performance.now(), colors: { text: style.color, accent: style.getPropertyValue("--accent").trim() } };
	wire(main);
	paint(view.start);
}

export function diagramCardAt(e) {
	const box = view?.cv.parentElement;
	if (!box) return null;
	const x = e.clientX - box.getBoundingClientRect().left;
	let best = null;
	let dist = 16;
	for (const b of bars) {
		const d = Math.abs(b.x - x);
		if (d < dist) { dist = d; best = b.c; }
	}
	return best;
}

function plainFront(c) {
	const el = document.createElement("div");
	el.innerHTML = U.md(c.front);
	U.renderMath(el);
	el.querySelectorAll(".katex-mathml").forEach((x) => x.remove());
	return el.textContent.replace(/\s+/g, " ").trim();
}

function onPointer(e) {
	if (!view) return;
	const over = e.type !== "pointerleave" && e.target instanceof Element ? e.target : null;
	const card = over?.closest(".kk-lines") ? diagramCardAt(e) : null;
	const deck = over && !card ? over.closest("[data-kkdeck]")?.dataset.kkdeck || null : null;
	if ((card?.id || null) === hot && deck === focus) return;
	if ((card?.id || null) !== hot) {
		const line = view.cv.closest(".kk-day")?.querySelector(".kk-sum");
		if (line) { line.textContent = card ? plainFront(card) : sum; line.classList.toggle("is-card", !!card); }
	}
	hot = card?.id || null;
	focus = deck;
	repaint();
}

let wired = null;
let resize = null;
let restyle = null;
function wire(main) {
	if (wired === main) return;
	wired = main;
	for (const type of ["pointermove", "pointerdown", "pointerleave"]) main.addEventListener(type, onPointer, { passive: true });
	resize?.disconnect();
	// Neue Breite, Hell/Dunkel oder Dichte: neu zeichnen
	const look = () => ["light", "density-compact"].map((c) => document.body.classList.contains(c)).join() + main.clientWidth;
	let drawn = look();
	const check = () => {
		if (!view?.cv.isConnected || look() === drawn) return;
		drawn = look();
		mountDiagram(main);
	};
	resize = new ResizeObserver(check);
	resize.observe(main);
	restyle?.disconnect();
	restyle = new MutationObserver(check);
	restyle.observe(document.body, { attributes: true, attributeFilter: ["class"] });
}

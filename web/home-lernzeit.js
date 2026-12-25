"use strict";

// Lernzeit-Karte der Startseite: zugeklappt Mini-Uhr, heutige Zeit und Wochenziel; aufgeklappt
// die Tagesuhr (24 Strahlen = Stunden, Farben = Fächer) und die 8-Wochen-Landschaft als
// Tagesauswahl. Zahlen, Sätze und Maße kommen aus dem Kern (core/impala-home/src/study.rs),
// wie bei den nativen Apps; hier wird gezeichnet und bedient.
import { U } from "./util.js";
import { CORE } from "./rust-core.js";
import { LERNZEIT } from "./lernzeit.js";
import { TIER_SVG } from "./lernzeit-tier.js";

const esc = (s) => U.esc(s);
const DAYS = 56, LAST = DAYS - 1, MONTH = 28;
const RANGES = [[1, "Heute"], [7, "7 Tage"], [MONTH, "4 Wochen"]];

// Fachfarben (tokens.css --fach-0 … --fach-8)
const fach = (n) => `var(--fach-${n})`;
export const subjectColor = (name) => fach(CORE.fachColor(String(name || "")));

let days = [], land = [], from = DAYS - MONTH, to = LAST;

// Geschützte Leerzeichen: Eine Dauer bricht nie um.
const dur = (min) => CORE.formatDuration(Math.round(min)).replaceAll(" ", "\u00a0");

const R0 = 50, R1 = 122;
function wedge(r0, r1, h) {
	const at = (r, x) => { const a = x / 12 * Math.PI - Math.PI / 2; return `${(r * Math.cos(a)).toFixed(1)},${(r * Math.sin(a)).toFixed(1)}`; };
	const a = h + .09, b = h + .91;
	return `M${at(r0, a)}A${r0},${r0} 0 0 1 ${at(r0, b)}L${at(r1, b)}A${r1},${r1} 0 0 0 ${at(r1, a)}Z`;
}
function rays({ hours, subjects }) {
	return hours.map(({ minutes, parts }, h) => `<g data-hour="${h}" data-min="${dur(minutes)}"><path class="hv-track" d="${wedge(R0, R1, h)}"/>` +
		parts.map((p) => `<path data-subject="${esc(subjects[p.subject].name)}" style="fill:${fach(subjects[p.subject].color)}" d="${wedge(R0 + p.from * (R1 - R0), R0 + p.to * (R1 - R0), h)}"/>`).join("") + "</g>").join("");
}

const swatch = (s) => `<i class="hv-swatch" style="background:${fach(s.color)}"></i>`;

function dialHtml(sum) {
	const text = sum.headline, top = sum.subjects[0]?.minutes || 1;
	const hourLabel = ([h, x, y]) => `<text x="${x}" y="${y}">${h} Uhr</text>`;
	return `<svg class="hv-dial" viewBox="-160 -148 320 296" role="img" aria-label="${esc(text)}">${rays(sum)}` +
		[[0, 0, -132], [6, 143, 4], [12, 0, 142], [18, -143, 4]].map(hourLabel).join("") +
		`<text class="hv-dial-value" y="3" data-rest="${dur(sum.total)}">${dur(sum.total)}</text><text class="hv-dial-label" y="20" data-rest="gelernt">gelernt</text></svg>` +
		`<div class="hv-time-info"><p class="hv-time-say">${esc(text)}</p>` +
		'<p class="hv-time-how">Jeder Strahl ist eine Stunde des Tages. Je länger er ist, desto mehr hast du in dieser Stunde gelernt.</p>' +
		`<div class="hv-subjects">${sum.subjects.slice(0, 5).map((s) => `<div data-subject="${esc(s.name)}">${swatch(s)}<span>${esc(s.name)}</span><u><b style="width:${(s.minutes / top * 100).toFixed(1)}%;background:${fach(s.color)}"></b></u><em>${dur(s.minutes)}</em></div>`).join("")}</div>` +
		`<div class="hv-facts">${sum.facts.map((f) => `<span><b>${esc(f.value)}</b> ${esc(f.text)}</span>`).join("")}</div></div>`;
}

// ---------- Landschaft: ein Hügel je Tag, x und y in Prozent (Text und Tier liegen als HTML darüber) ----------
const EDGE = 3.5;
const xOf = (i) => EDGE + i * (100 - 2 * EDGE) / LAST;
function landHtml() {
	const y = land.map((d) => (100 - d.height).toFixed(1));
	let d = `M0,${y[0]}L${EDGE},${y[0]}`;
	for (let i = 1; i < DAYS; i++) { const c = ((xOf(i - 1) + xOf(i)) / 2).toFixed(2); d += `C${c},${y[i - 1]} ${c},${y[i]} ${xOf(i).toFixed(2)},${y[i]}`; }
	d += `L100,${y[LAST]}V100H0Z`;
	const half = (xOf(1) - xOf(0)) / 2, x0 = from ? xOf(from) - half : 0, x1 = to === LAST ? 100 : xOf(to) + half;
	const labels = land.map((day, i) => (day.tick ? `<span${i === LAST ? ' class="on"' : ""} style="left:${xOf(i).toFixed(2)}%">${esc(day.tick)}</span>` : "")).join("");
	return `<div class="hv-land" tabindex="0" role="group" aria-label="Letzte 8 Wochen. Pfeiltasten wählen einen Tag."><div class="hv-hills">` +
		`<span class="hv-tier" style="left:${xOf(to).toFixed(2)}%;bottom:${land[to].height.toFixed(1)}%">${TIER_SVG}</span>` +
		`<svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true"><path d="${d}"/></svg>` +
		`<svg class="hv-chosen" style="clip-path:inset(0 ${(100 - x1).toFixed(2)}% 0 ${x0.toFixed(2)}%)" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true"><path d="${d}"/></svg></div>` +
		`<div class="hv-land-axis">${labels}</div></div>`;
}

function bodyHtml(streak) {
	const sum = CORE.studySummary(days, from, to, streak);
	return `<div class="hv-time-tools"><div class="seg" role="group" aria-label="Zeitraum">${RANGES.map(([n, l]) => `<button data-range="${n}" aria-pressed="${to === LAST && to - from + 1 === n}">${l}</button>`).join("")}</div>` +
		'<button class="text-link" data-lz-goal="1" title="Wochenziel umschalten">Ziel ändern</button></div>' +
		`<div class="hv-time-detail">${dialHtml(sum)}</div><p class="hv-land-hint" data-rest="${esc(sum.hint)}">${esc(sum.hint)}</p>${landHtml()}`;
}

export function lernzeitCardHtml({ weekSeconds, goalMin, streak, open }) {
	days = LERNZEIT.studyDays(DAYS);
	land = CORE.studyLandscape(days);
	const month = CORE.studySummary(days, DAYS - MONTH, LAST, 0), weekMin = weekSeconds / 60, pct = Math.min(100, Math.round(weekMin / goalMin * 100));
	const top = month.subjects.slice(0, 4);
	return `<details class="card hv-time" data-key="time" data-fold="time" data-streak="${streak}"${open ? " open" : ""}><summary>` +
		`<svg class="hv-mini-dial" viewBox="-126 -126 252 252" aria-hidden="true">${rays(month)}</svg>` +
		`<span class="hv-time-now"><small>Lernzeit</small><b>${dur(days[LAST].minutes)} heute</b><small>${pct >= 100 ? `Wochenziel geschafft: ${dur(weekMin)}` : `Diese Woche ${dur(weekMin)} von ${dur(goalMin)}`}</small>` +
		`<span class="hv-goalbar" role="progressbar" aria-valuenow="${pct}" aria-valuemin="0" aria-valuemax="100" aria-label="Wochenziel"><i style="width:${pct}%"></i></span></span>` +
		'<em class="hv-more">Aufklappen</em><em class="hv-less">Einklappen</em>' +
		(top.length ? `<span class="hv-top-subjects"><small>Letzte 4 Wochen</small>${top.map((s) => `<span>${swatch(s)}<span>${esc(s.name)}</span><small>${dur(s.minutes)}</small></span>`).join("")}</span>` : "") +
		`</summary><div class="hv-time-body">${bodyHtml(streak)}</div></details>`;
}

// ---------- Bedienung (home-view.js ruft das je neuem Element einmal auf) ----------
export function wireLernzeit(card) {
	const body = card.querySelector(".hv-time-body");
	const choose = (a, b, focus) => {
		from = a; to = b;
		body.innerHTML = bodyHtml(Number(card.dataset.streak) || 0);
		body.querySelector(focus)?.focus({ preventScroll: true });
	};
	const strip = () => body.querySelector(".hv-land");
	const dayAt = (e) => { const r = strip().getBoundingClientRect(); return Math.max(0, Math.min(LAST, Math.round(((e.clientX - r.left) / r.width * 100 - EDGE) / (100 - 2 * EDGE) * LAST))); };
	const point = (i, hint) => {
		const tier = body.querySelector(".hv-tier");
		tier.style.left = xOf(i) + "%"; tier.style.bottom = land[i].height + "%";
		const text = body.querySelector(".hv-land-hint");
		text.textContent = hint || text.dataset.rest;
	};
	const highlight = (target) => {
		const hour = target?.closest?.(".hv-dial [data-hour]"), subject = target?.closest?.(".hv-subjects [data-subject]")?.dataset.subject;
		for (const g of body.querySelectorAll(".hv-dial [data-hour]")) g.classList.toggle("dim", !!hour && g !== hour);
		for (const p of body.querySelectorAll(".hv-dial [data-subject]")) p.classList.toggle("dim", !!subject && p.dataset.subject !== subject);
		const value = body.querySelector(".hv-dial-value"), label = body.querySelector(".hv-dial-label");
		value.textContent = hour ? hour.dataset.min : value.dataset.rest;
		label.textContent = hour ? `${hour.dataset.hour} bis ${Number(hour.dataset.hour) + 1} Uhr` : label.dataset.rest;
	};
	const over = (e) => highlight(e.target);
	body.addEventListener("pointerover", over);
	body.addEventListener("pointerdown", over);
	body.addEventListener("pointermove", (e) => {
		if (!e.target.closest(".hv-land")) return;
		const i = dayAt(e);
		point(i, `${land[i].name}: ${land[i].minutes >= 1 ? dur(land[i].minutes) : "nichts gelernt"}`);
	});
	body.addEventListener("pointerout", (e) => { if (e.target.closest(".hv-land") && !e.relatedTarget?.closest?.(".hv-land")) point(to); });
	body.addEventListener("pointerleave", () => highlight(null));
	body.addEventListener("click", (e) => {
		const n = Number(e.target.closest("[data-range]")?.dataset.range);
		if (n) choose(DAYS - n, LAST, `[data-range="${n}"]`);
		else if (e.target.closest(".hv-land")) { const i = dayAt(e); choose(i, i, ".hv-land"); }
	});
	body.addEventListener("keydown", (e) => {
		const step = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
		if (!step || !e.target.closest(".hv-land")) return;
		e.preventDefault(); e.stopPropagation();
		const i = Math.max(0, Math.min(LAST, to + (from === to ? step : 0)));
		choose(i, i, ".hv-land");
	});
}

"use strict";

// Lernzeit-Karte der Startseite: zugeklappt Mini-Uhr, heutige Zeit und Wochenziel; aufgeklappt
// die Tagesuhr (24 Strahlen = Stunden, Farben = Fächer) und die 8-Wochen-Landschaft als
// Tagesauswahl. Die Lernphasen kommen fertig aus dem Kern (learning_time.rs, study_days).
import { U } from "./util.js";
import { CORE } from "./rust-core.js";
import { LERNZEIT } from "./lernzeit.js";
import { KNOWN_SUBJECTS } from "./fach.js";
import { TIER_SVG } from "./lernzeit-tier.js";

const esc = (s) => U.esc(s);
const DAYS = 56, LAST = DAYS - 1, MONTH = 28;
const LONG = ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"];
const NO_SUBJECT = "Ohne Fach";
const RANGES = [[1, "Heute"], [7, "7 Tage"], [MONTH, "4 Wochen"]];

// Fachfarben (tokens.css --fach-1 … --fach-8): die Studienfächer fest, alle übrigen reihum
const FIXED = { Mathematik: 1, Physik: 2, Elektrotechnik: 3, Maschinenbau: 4, Informatik: 5, Chemie: 6 };
const others = KNOWN_SUBJECTS.filter((s) => !FIXED[s]);
export function subjectColor(name) {
	const i = others.indexOf(name);
	const n = FIXED[name] || (i >= 0 ? (i + 6) % 8 + 1 : 0);
	return n ? `var(--fach-${n})` : "var(--fach-0)";
}

let days = [], from = DAYS - MONTH, to = LAST;

const dur = (min) => CORE.formatDuration(Math.round(min));
const clock = (min) => `${Math.floor(min / 60)}:${String(Math.floor(min % 60)).padStart(2, "0")}`;
const dateOf = (i) => new Date(days[i].day + "T12:00:00");
const shortDate = (i) => dateOf(i).toLocaleDateString("de-DE", { day: "numeric", month: "short" });
const weekday = (i) => (dateOf(i).getDay() + 6) % 7;
const dayName = (i) => (i === LAST ? "Heute" : `${LONG[weekday(i)]}, ${shortDate(i)}`);
const single = () => from === to;
const subjectOf = (phase) => (KNOWN_SUBJECTS.includes(phase.subject) ? phase.subject : NO_SUBJECT);

// Stunden, Fächer und Kennzahlen eines Zeitraums
function summary(a, b) {
	const hours = Array.from({ length: 24 }, () => ({ min: 0, by: {} })), by = {};
	let total = 0, active = 0, longest = null;
	for (let i = a; i <= b; i++) {
		if (days[i].minutes >= 1) active++;
		for (const p of days[i].phases) {
			const s = subjectOf(p), share = p.minutes / (p.end - p.start);
			total += p.minutes;
			by[s] = (by[s] || 0) + p.minutes;
			if (!longest || p.minutes > longest.min) longest = { min: p.minutes, day: i };
			for (let h = Math.floor(p.start / 60); h < 24 && h * 60 < p.end; h++) {
				const min = (Math.min(p.end, h * 60 + 60) - Math.max(p.start, h * 60)) * share;
				hours[h].min += min;
				hours[h].by[s] = (hours[h].by[s] || 0) + min;
			}
		}
	}
	return { hours, total, active, longest, subjects: Object.entries(by).filter(([, m]) => m >= 1).sort((x, y) => y[1] - x[1]) };
}

const R0 = 50, R1 = 122;
function wedge(r0, r1, h) {
	const at = (r, x) => { const a = x / 12 * Math.PI - Math.PI / 2; return `${(r * Math.cos(a)).toFixed(1)},${(r * Math.sin(a)).toFixed(1)}`; };
	const a = h + .09, b = h + .91;
	return `M${at(r0, a)}A${r0},${r0} 0 0 1 ${at(r0, b)}L${at(r1, b)}A${r1},${r1} 0 0 0 ${at(r1, a)}Z`;
}
// Ein einzelner Tag misst sich an der vollen Stunde, ein Zeitraum an seiner stärksten Stunde.
function rays(sum, oneDay) {
	const max = oneDay ? 60 : Math.max(30, ...sum.hours.map((h) => h.min));
	return sum.hours.map((hour, h) => {
		let r = R0, parts = "";
		if (hour.min >= .5) for (const [s] of sum.subjects) {
			if (!hour.by[s]) continue;
			const next = Math.min(R1, r + Math.max(1.5, hour.by[s] / max * (R1 - R0)));
			parts += `<path data-subject="${esc(s)}" style="fill:${subjectColor(s)}" d="${wedge(r, next, h)}"/>`;
			r = next;
		}
		return `<g data-hour="${h}" data-min="${dur(hour.min)}"><path class="hv-track" d="${wedge(R0, R1, h)}"/>${parts}</g>`;
	}).join("");
}

const swatch = (s) => `<i class="hv-swatch" style="background:${subjectColor(s)}"></i>`;

function headline(sum) {
	if (sum.total < 1) return single() ? `${dayName(from)}: nichts gelernt.` : "In dieser Zeit hast du nicht gelernt.";
	if (single()) { const p = days[from].phases; return `${dayName(from)}: gelernt zwischen ${clock(p[0].start)} und ${clock(p.at(-1).end)} Uhr.`; }
	let best = 0, most = -1;
	for (let h = 0; h < 22; h++) {
		const min = sum.hours[h].min + sum.hours[h + 1].min + sum.hours[h + 2].min;
		if (min > most) { most = min; best = h; }
	}
	return `Am meisten lernst du zwischen ${best} und ${best + 3} Uhr.`;
}

function facts(sum, streak) {
	if (sum.total < 1) return "";
	const list = [];
	if (!single()) list.push(`<b>${sum.active}</b> von ${to - from + 1} Tagen gelernt`, `<b>${dur(sum.total / Math.max(1, sum.active))}</b> pro Lerntag`);
	list.push(`<b>${dur(sum.longest.min)}</b> am Stück war am längsten${single() ? "" : ` (${shortDate(sum.longest.day)})`}`);
	if (streak > 1) list.push(`<b>${streak}</b> Tage am Stück`);
	return list.map((x) => `<span>${x}</span>`).join("");
}

function dialHtml(streak) {
	const sum = summary(from, to), text = headline(sum), top = sum.subjects[0]?.[1] || 1;
	const hourLabel = ([h, x, y]) => `<text x="${x}" y="${y}">${h} Uhr</text>`;
	return `<svg class="hv-dial" viewBox="-160 -148 320 296" role="img" aria-label="${esc(text)}">${rays(sum, single())}` +
		[[0, 0, -132], [6, 143, 4], [12, 0, 142], [18, -143, 4]].map(hourLabel).join("") +
		`<text class="hv-dial-value" y="3" data-rest="${dur(sum.total)}">${dur(sum.total)}</text><text class="hv-dial-label" y="20" data-rest="gelernt">gelernt</text></svg>` +
		`<div class="hv-time-info"><p class="hv-time-say">${esc(text)}</p>` +
		'<p class="hv-time-how">Jeder Strahl ist eine Stunde des Tages. Je länger er ist, desto mehr hast du in dieser Stunde gelernt.</p>' +
		`<div class="hv-subjects">${sum.subjects.slice(0, 5).map(([s, m]) => `<div data-subject="${esc(s)}">${swatch(s)}<span>${esc(s)}</span><u><b style="width:${(m / top * 100).toFixed(1)}%;background:${subjectColor(s)}"></b></u><em>${dur(m)}</em></div>`).join("")}</div>` +
		`<div class="hv-facts">${facts(sum, streak)}</div></div>`;
}

// ---------- Landschaft: ein Hügel je Tag, x und y in Prozent (Text und Tier liegen als HTML darüber) ----------
const EDGE = 3.5;
const xOf = (i) => EDGE + i * (100 - 2 * EDGE) / LAST;
let heights = [];
function landHtml() {
	const max = Math.max(60, ...days.map((d) => d.minutes)), at = (i) => days[Math.max(0, Math.min(LAST, i))].minutes;
	// leicht geglättet, damit aus einzelnen Tagen Hügel werden; die genaue Zeit steht im Text
	heights = days.map((_, i) => 12 + Math.pow((at(i - 1) + 2 * at(i) + at(i + 1)) / 4 / max, .7) * 50);
	const y = heights.map((h) => (100 - h).toFixed(1));
	let d = `M0,${y[0]}L${EDGE},${y[0]}`;
	for (let i = 1; i < DAYS; i++) { const c = ((xOf(i - 1) + xOf(i)) / 2).toFixed(2); d += `C${c},${y[i - 1]} ${c},${y[i]} ${xOf(i).toFixed(2)},${y[i]}`; }
	d += `L100,${y[LAST]}V100H0Z`;
	const half = (xOf(1) - xOf(0)) / 2, x0 = from ? xOf(from) - half : 0, x1 = to === LAST ? 100 : xOf(to) + half;
	const labels = days.map((_, i) => (weekday(i) === 0 && i < DAYS - 3 ? `<span style="left:${xOf(i).toFixed(2)}%">${shortDate(i)}</span>` : "")).join("");
	return `<div class="hv-land" tabindex="0" role="group" aria-label="Letzte 8 Wochen. Pfeiltasten wählen einen Tag."><div class="hv-hills">` +
		`<span class="hv-tier" style="left:${xOf(to).toFixed(2)}%;bottom:${heights[to].toFixed(1)}%">${TIER_SVG}</span>` +
		`<svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true"><path d="${d}"/></svg>` +
		`<svg class="hv-chosen" style="clip-path:inset(0 ${(100 - x1).toFixed(2)}% 0 ${x0.toFixed(2)}%)" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true"><path d="${d}"/></svg></div>` +
		`<div class="hv-land-axis">${labels}<span class="on" style="left:${xOf(LAST)}%">Heute</span></div></div>`;
}
const restHint = () => (single() ? `${dayName(from)} ist ausgewählt.` : "Tippe auf einen Tag, dann zeigt die Uhr nur diesen Tag.");

const bodyHtml = (streak) =>
	`<div class="hv-time-tools"><div class="seg" role="group" aria-label="Zeitraum">${RANGES.map(([n, l]) => `<button data-range="${n}" aria-pressed="${to === LAST && to - from + 1 === n}">${l}</button>`).join("")}</div>` +
	'<button class="text-link" data-lz-goal="1" title="Wochenziel umschalten">Ziel ändern</button></div>' +
	`<div class="hv-time-detail">${dialHtml(streak)}</div><p class="hv-land-hint">${esc(restHint())}</p>${landHtml()}`;

export function lernzeitCardHtml({ weekSeconds, goalMin, streak, open }) {
	days = LERNZEIT.studyDays(DAYS);
	const month = summary(DAYS - MONTH, LAST), weekMin = weekSeconds / 60, pct = Math.min(100, Math.round(weekMin / goalMin * 100));
	const top = month.subjects.slice(0, 4);
	return `<details class="card hv-time" data-key="time" data-fold="time" data-streak="${streak}"${open ? " open" : ""}><summary>` +
		`<svg class="hv-mini-dial" viewBox="-126 -126 252 252" aria-hidden="true">${rays(month, false)}</svg>` +
		`<span class="hv-time-now"><small>Lernzeit</small><b>${dur(days[LAST].minutes)} heute</b><small>${pct >= 100 ? `Wochenziel geschafft: ${dur(weekMin)}` : `Diese Woche ${dur(weekMin)} von ${dur(goalMin)}`}</small>` +
		`<span class="hv-goalbar" role="progressbar" aria-valuenow="${pct}" aria-valuemin="0" aria-valuemax="100" aria-label="Wochenziel"><i style="width:${pct}%"></i></span></span>` +
		'<em class="hv-more">Aufklappen</em><em class="hv-less">Einklappen</em>' +
		(top.length ? `<span class="hv-top-subjects"><small>Letzte 4 Wochen</small>${top.map(([s, m]) => `<span>${swatch(s)}<span>${esc(s)}</span><small>${dur(m)}</small></span>`).join("")}</span>` : "") +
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
	const land = () => body.querySelector(".hv-land");
	const dayAt = (e) => { const r = land().getBoundingClientRect(); return Math.max(0, Math.min(LAST, Math.round(((e.clientX - r.left) / r.width * 100 - EDGE) / (100 - 2 * EDGE) * LAST))); };
	const point = (i, hint) => {
		const tier = body.querySelector(".hv-tier");
		tier.style.left = xOf(i) + "%"; tier.style.bottom = heights[i] + "%";
		body.querySelector(".hv-land-hint").textContent = hint;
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
		point(i, `${dayName(i)}: ${days[i].minutes >= 1 ? dur(days[i].minutes) : "nichts gelernt"}`);
	});
	body.addEventListener("pointerout", (e) => { if (e.target.closest(".hv-land") && !e.relatedTarget?.closest?.(".hv-land")) point(to, restHint()); });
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
		const i = Math.max(0, Math.min(LAST, to + (single() ? step : 0)));
		choose(i, i, ".hv-land");
	});
}

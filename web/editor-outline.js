"use strict";

// editor-outline.js — Dezente Strich-Gliederung am rechten Seitenrand (ab 2 Überschriften)
// sowie weiche Scroll-Kante (.is-scrolled) für .page-scroll und .page-chrome.

import { U } from "./util.js";

let outlineEl = null;
let scrollEl = null;
let editorEl = null;
let resizeObs = null;
let entries = [];
let shownKey = ""; // Überschriften, die gerade im Umriss stehen
let activeIdx = -1;
let scrollRaf = 0;
let refreshTimer = 0;

function ensureHost() {
	if (outlineEl && outlineEl.isConnected) return outlineEl;
	outlineEl = document.getElementById("pageOutline");
	if (!outlineEl) {
		outlineEl = document.createElement("nav");
		outlineEl.id = "pageOutline";
		outlineEl.className = "page-outline";
		outlineEl.setAttribute("aria-label", "Gliederung");
		outlineEl.hidden = true;
		outlineEl.addEventListener("click", (e) => {
			const btn = e.target.closest("[data-outline-idx]");
			if (!btn) return;
			const entry = entries[Number(btn.dataset.outlineIdx)];
			if (entry && entry.el && entry.el.isConnected) {
				entry.el.scrollIntoView({ behavior: "smooth", block: "start" });
			}
		});
		document.body.appendChild(outlineEl);
	}
	return outlineEl;
}

function positionOutline() {
	if (!outlineEl || outlineEl.hidden || !scrollEl || !scrollEl.isConnected) return;
	const rect = scrollEl.getBoundingClientRect();
	// Genug freier Rand neben der 720px-Textspalte nötig, damit die Striche nie über Text liegen
	if (rect.width < 790) {
		outlineEl.hidden = true;
		return;
	}
	const rightOffset = Math.max(12, Math.round(window.innerWidth - rect.right + 14));
	outlineEl.style.right = rightOffset + "px";
}

function updateScrollState() {
	if (!scrollEl || !scrollEl.isConnected) return;
	const scrolled = scrollEl.scrollTop > 6;
	scrollEl.classList.toggle("is-scrolled", scrolled);
	const chrome = scrollEl.previousElementSibling;
	if (chrome && chrome.classList.contains("page-chrome")) {
		chrome.classList.toggle("is-scrolled", scrolled);
	}
	if (!entries.length || !outlineEl || outlineEl.hidden) return;
	const topRef = scrollEl.getBoundingClientRect().top + 96;
	let idx = 0;
	for (let i = 0; i < entries.length; i++) {
		const el = entries[i].el;
		if (!el || !el.isConnected) continue;
		if (el.getBoundingClientRect().top <= topRef) idx = i;
		else break;
	}
	if (idx !== activeIdx) {
		activeIdx = idx;
		outlineEl.querySelectorAll(".page-outline-bar").forEach((n, i) => n.classList.toggle("active", i === idx));
		outlineEl.querySelectorAll(".page-outline-item").forEach((n, i) => n.classList.toggle("active", i === idx));
	}
}

function onScroll() {
	if (scrollRaf) return;
	scrollRaf = requestAnimationFrame(() => {
		scrollRaf = 0;
		updateScrollState();
	});
}

export function refreshOutline() {
	const host = ensureHost();
	if (!editorEl || !editorEl.isConnected || !scrollEl || !scrollEl.isConnected) {
		host.hidden = true;
		entries = [];
		return;
	}
	const nodes = editorEl.querySelectorAll('.blk[data-btype="h1"], .blk[data-btype="h2"], .blk[data-btype="h3"]');
	const next = [];
	nodes.forEach((blk) => {
		const textEl = blk.querySelector("[data-btext]") || blk;
		const text = (textEl.textContent || "").trim();
		if (!text) return;
		const type = blk.dataset.btype || "h1";
		next.push({ el: blk, lvl: Number(type.slice(1)) || 1, text });
	});
	entries = next;
	// Tippen ändert die Überschriften fast nie: gleiche Liste stehen lassen (Neuaufbau erzwingt ein Layout).
	const key = JSON.stringify(next.map((e) => [e.lvl, e.text]));
	if (key === shownKey && !host.hidden && !document.body.classList.contains("split-open")) {
		positionOutline();
		updateScrollState();
		return;
	}
	shownKey = "";
	activeIdx = -1;
	if (entries.length < 2 || document.body.classList.contains("split-open") || scrollEl.getBoundingClientRect().width < 790) {
		host.hidden = true;
		updateScrollState();
		return;
	}
	host.hidden = false;
	const bars = entries.map((e, i) => `<span class="page-outline-bar" data-lvl="${e.lvl}" data-outline-idx="${i}"></span>`).join("");
	const items = entries.map((e, i) =>
		`<button type="button" class="page-outline-item" data-lvl="${e.lvl}" data-outline-idx="${i}" title="${U.esc(e.text)}">${U.esc(e.text)}</button>`
	).join("");
	host.innerHTML =
		`<div class="page-outline-bars" aria-hidden="true">${bars}</div>` +
		`<div class="page-outline-pop"><div class="page-outline-list">${items}</div></div>`;
	shownKey = key;
	positionOutline();
	updateScrollState();
}

export function scheduleOutlineRefresh() {
	if (refreshTimer) clearTimeout(refreshTimer);
	refreshTimer = setTimeout(() => {
		refreshTimer = 0;
		refreshOutline();
	}, 180);
}

export function attachOutline(editorHost) {
	if (typeof document === "undefined") return;
	const nextScroll = editorHost ? editorHost.closest(".page-scroll") : null;
	if (scrollEl && scrollEl !== nextScroll) {
		scrollEl.removeEventListener("scroll", onScroll);
		if (resizeObs) resizeObs.disconnect();
	}
	editorEl = editorHost || null;
	scrollEl = nextScroll || null;
	if (scrollEl) {
		scrollEl.addEventListener("scroll", onScroll, { passive: true });
		if (typeof ResizeObserver === "function") {
			resizeObs = resizeObs || new ResizeObserver(() => refreshOutline());
			resizeObs.disconnect();
			resizeObs.observe(scrollEl);
		}
	}
	refreshOutline();
}

export function hideOutline() {
	if (refreshTimer) { clearTimeout(refreshTimer); refreshTimer = 0; }
	if (outlineEl) outlineEl.hidden = true;
	entries = [];
	activeIdx = -1;
}

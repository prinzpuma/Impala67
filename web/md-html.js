"use strict";
// Freies Markdown (Chat, Karten, Verlauf, Tagesartikel) → sicheres HTML (über U.md/U.hasMathDelimiters).
// Parser und HTML stehen im Rust-Kern (core/impala-markdown/src/html.rs), mit denselben Regeln wie im
// Editor und in den nativen Apps. Der Kern maskiert allen Text selbst; Formeln setzt danach
// U.renderMath, Code färbt U.highlightCode, Bilder (img:<id>) löst render.js auf.
import { CORE } from "./rust-core.js";
import { PERF_PROFILER } from "./performance-profiler.js";

// Beim Streamen landet jeder Zwischenstand einer Antwort als eigener Eintrag im Cache. Ein Treffer
// rutscht deshalb ans Ende: Gelesene Blasen bleiben drin, Zwischenstände fliegen zuerst raus.
const mdCache = new Map();
export function md(text) {
	const src = String(text ?? "");
	const hit = mdCache.get(src);
	if (hit !== undefined) {
		mdCache.delete(src);
		mdCache.set(src, hit);
		return hit;
	}
	const finish = PERF_PROFILER.start("markdown.parse", { chars: src.length }, 16);
	const html = CORE.mdHtml(src);
	finish();
	if (mdCache.size > 300) mdCache.delete(mdCache.keys().next().value);
	mdCache.set(src, html);
	return html;
}

export function hasMathDelimiters(el) {
	if (!el) return false;
	if (el.tagName === "CODE" || el.tagName === "PRE") return false;
	const txt = el.textContent || "";
	if (!txt.trim()) return false;
	// Präzise Formel-Erkennung: $$...$$, \(...\), \[...\] oder $...$ (vermeidet $10, 10$ & Code-Fehlauslösungen)
	// Ein Zeichen reicht ($x$) — sonst blieben Karten mit nur einer Variablen roh.
	const mathRegex = /\$\$[\s\S]+?\$\$|\\\([\s\S]+?\\\)|\\\[[\s\S]+?\\\]|(?:\$[^$\s](?:[^$]*?[^$\s])?\$)/;
	return mathRegex.test(txt);
}

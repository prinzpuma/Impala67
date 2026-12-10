"use strict";
// Formeln (KaTeX), Code-Färbung (highlight.js) und Diagramme (Mermaid) in gerendertem HTML,
// über U.ensureKatex/U.renderMath/U.highlightCode/U.ensureMermaid/U.renderMermaid.
import { icon } from "./icons.js";
import { OPTIONAL_MODULE_URLS, MERMAID_VERSION } from "./optional-modules.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { loadScript, loadStyle } from "./asset-loader.js";
import { hasMathDelimiters } from "./md-html.js";
import { toast } from "./overlay.js";

// Eine race-sichere Ladequelle für alle KaTeX-Nutzer. Direkte Renderer
// brauchen katex.render(), Markdown-Bereiche zusätzlich renderMathInElement().
// Beides wird gemeinsam bereitgestellt, damit kein Bereich mehr vom zufälligen
// Ladezeitpunkt eines anderen abhängt.
let katexReady = null;
let katexToastShown = false;
export async function ensureKatex() {
	if (typeof window === "undefined") return false;
	if (!katexReady) {
		katexReady = PERF_PROFILER.run("katex.load", async () => {
			await loadStyle(OPTIONAL_MODULE_URLS.katexCss);
			await loadScript(OPTIONAL_MODULE_URLS.katex, "katex");
			await loadScript(OPTIONAL_MODULE_URLS.katexAutoRender, "renderMathInElement");
			return !!(window.katex && window.renderMathInElement);
		}, {}, 0);
	}
	try {
		return await katexReady;
	} catch {
		// Nach einem vorübergehenden Netz-/Cachefehler darf ein späterer Render neu versuchen.
		katexReady = null;
		if (!katexToastShown) {
			katexToastShown = true;
			toast("Formel-Engine (KaTeX) konnte nicht geladen werden.", "error");
		}
		return false;
	}
}

// LaTeX live rendern: $...$ / $$...$$ / \(...\) / \[...\] in einem DOM-Element.
// throwOnError:false, damit unfertige Formeln während des Streamens nicht crashen.
export async function renderMath(el) {
	if (!el) return;
	if (!hasMathDelimiters(el)) return;
	if (!(await ensureKatex())) return;
	// Eltern der Formeltexte merken ihren Quelltext (siehe morphNode in dom-morph.js).
	const parents = new Set();
	const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
	for (let n = walker.nextNode(); n; n = walker.nextNode()) {
		if (n.parentElement && /\$|\\\(|\\\[/.test(n.nodeValue)) parents.add(n.parentElement);
	}
	for (const parent of parents) parent.__srcHtml = parent.innerHTML;
	try {
		renderMathInElement(el, {
			delimiters: [
				{ left: "$$", right: "$$", display: true },
				{ left: "\\[", right: "\\]", display: true },
				{ left: "$", right: "$", display: false },
				{ left: "\\(", right: "\\)", display: false },
			],
			throwOnError: false,
		});
	} catch { /* unvollständige Formel während des Streamens — ignorieren */ }
}

// Code-Blöcke einfärben (highlight.js per CDN) — Mermaid-Blöcke werden übersprungen
let hlToastShown = false;
export async function highlightCode(el) {
	if (!el) return;
	renderMermaid(el);
	// Kopier-Knopf an jedem Codeblock (idempotent; funktioniert auch ohne hljs)
	el.querySelectorAll("pre").forEach((pre) => {
		const code = pre.querySelector("code");
		if (!code || code.classList.contains("language-mermaid") || pre.querySelector(".code-copy")) return;
		const btn = document.createElement("button");
		btn.type = "button"; btn.className = "code-copy"; btn.dataset.codecopy = "1";
		btn.title = "Code kopieren";
		btn.innerHTML = icon("copy");
		pre.__srcHtml = pre.innerHTML; // vor Knopf und Färbung (siehe morphNode)
		pre.appendChild(btn);
	});
	const hasCode = !!el.querySelector("pre code:not(.language-mermaid)");
	if (!hasCode) return;
	if (!window.hljs) {
		try {
			await PERF_PROFILER.run("highlight.load", async () => {
				await loadStyle(OPTIONAL_MODULE_URLS.highlightCss);
				await loadScript(OPTIONAL_MODULE_URLS.highlight, "hljs");
			}, {}, 0);
		} catch {
			if (!hlToastShown) {
				hlToastShown = true;
				toast("Code-Highlighting (highlight.js) konnte nicht geladen werden.", "error");
			}
			return;
		}
	}
	if (!window.hljs) return;
	const finish = PERF_PROFILER.start("highlight.render", {}, 16);
	let highlighted = 0, failed = 0, lastError = null;
	el.querySelectorAll("pre code").forEach((block) => {
		if (block.classList.contains("language-mermaid")) return;
		// PERF-WURZEL: Bisher wurde bei JEDEM Streaming-Frame JEDER Codeblock des gesamten
		// Verlaufs neu eingefärbt — in langen Chats der teuerste Einzelposten. Die Textlänge
		// dient als Marke: der wachsende letzte Block wird weiter aktualisiert, längst
		// abgeschlossene Blöcke bleiben unangetastet.
		const len = String((block.textContent || "").length);
		if (block.dataset.hlLen === len) return;
		block.dataset.hlLen = len;
		// hljs verweigert ein zweites Einfärben, solange diese Marke steht — beim wachsenden
		// Block wäre die Färbung sonst nach dem ersten Frame für immer eingefroren.
		delete block.dataset.highlighted;
		try { hljs.highlightElement(block); highlighted++; } catch (err) { failed++; lastError = err; }
	});
	finish({ blocks: highlighted, failed });
	if (lastError) PERF_PROFILER.error("highlight-error", lastError, { failed });
}

// Mermaid einmal laden und initialisieren (Chat-Antworten und Editor-Diagramme).
// Liefert false, wenn die Engine nicht geladen werden kann (offline beim ersten Mal).
let mermaidTheme = null;
export async function ensureMermaid() {
	if (!window.mermaid) {
		try {
			await PERF_PROFILER.run("mermaid.load", () => loadScript(OPTIONAL_MODULE_URLS.mermaid, "mermaid"), { runtime: MERMAID_VERSION }, 0);
		} catch {
			return false;
		}
	}
	if (!window.mermaid) return false;
	// Theme folgt dem App-Design (hell/dunkel); neu initialisieren nur bei Wechsel.
	const theme = document.body.classList.contains("light") ? "default" : "dark";
	if (mermaidTheme !== theme) {
		mermaidTheme = theme;
		try { mermaid.initialize({ startOnLoad: false, theme, securityLevel: "strict", fontFamily: "inherit" }); } catch { /* ignorieren */ }
	}
	return true;
}

// Mermaid-Diagramme rendern: ```mermaid-Codeblöcke → SVG (Theme wie die App).
// Fehlertolerant: während des KI-Streamens unvollständige Diagramme bleiben
// als Codeblock stehen und werden erst gerendert, wenn die Syntax gültig ist.
export async function renderMermaid(el) {
	if (!el) return;
	const blocks = el.querySelectorAll("pre code.language-mermaid");
	if (!blocks.length) return;
	if (!window.mermaid) {
		blocks.forEach((b) => {
			const pre = b.closest("pre");
			if (pre && !pre.querySelector(".mermaid-status")) {
				const status = document.createElement("div");
				status.className = "mermaid-status";
				status.textContent = "Diagramm-Engine wird geladen…";
				pre.insertBefore(status, b);
			}
		});
		if (!(await ensureMermaid())) {
			blocks.forEach((b) => {
				const pre = b.closest("pre");
				if (pre) {
					const st = pre.querySelector(".mermaid-status");
					if (st) st.textContent = "Internetverbindung erforderlich, um Diagramm-Engine zum ersten Mal zu laden.";
				}
			});
			return;
		}
	} else if (!(await ensureMermaid())) return;
	blocks.forEach(async (block) => {
		const pre = block.closest("pre");
		if (!pre || pre.dataset.mermaidDone) return;
		const src = block.textContent || "";
		if (!src.trim()) return;
		pre.dataset.mermaidDone = "1";
		const st = pre.querySelector(".mermaid-status");
		if (st) st.remove();
		try {
			const id = "mmd" + Math.random().toString(36).slice(2, 10);
			if (!(await mermaid.parse(src, { suppressErrors: true }))) { delete pre.dataset.mermaidDone; return; }
			const { svg } = await PERF_PROFILER.run("mermaid.render", () => mermaid.render(id, src), { chars: src.length, runtime: MERMAID_VERSION }, 50);
			const wrap = document.createElement("div");
			wrap.className = "mermaid-diagram";
			wrap.innerHTML = svg;
			pre.replaceWith(wrap);
		} catch {
			// Ungültige/unfertige Syntax — Codeblock unverändert lassen, später erneut versuchen.
			// Fehler nach erfolgreichem parse stehen als fehlgeschlagenes mermaid.render im Profiler.
			delete pre.dataset.mermaidDone;
		}
	});
}

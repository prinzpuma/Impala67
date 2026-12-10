"use strict";
// Markdown → sicheres HTML (über U.md/U.sanitize/U.colorize/U.hasMathDelimiters).
import { escapeHtml as esc } from "./html-escape.js";
import { PERF_PROFILER } from "./performance-profiler.js";

// Farb-Syntax: {red}Text{/} → farbiger Text, {bg-yellow}Text{/} → Hintergrundfarbe.
// Bleibt reiner Text im Markdown — Diffs, Sync, Verlauf und KI-Tools funktionieren unverändert.
// Übrig gebliebene {/} (z.B. bei Verschachtelung) werden am Ende entfernt.
// FIX (Audit): Inhalt innerhalb der Farb-Marker escapen, bevor er als HTML-Span landet
// (sonst XSS, falls marked/DOMPurify offline/fehlend sind). Klassennamen bleiben [a-z]+.
export function colorize(s) {
	const str = String(s ?? "");
	if (!str || !str.includes("{")) return str;
	return str
		.replace(/\{bg-([a-z]+)\}([\s\S]+?)\{\/\}/g, (_, c, t) => '<span class="hl-' + c + '">' + esc(t) + '</span>')
		.replace(/\{([a-z]+)\}([\s\S]+?)\{\/\}/g, (_, c, t) => '<span class="c-' + c + '">' + esc(t) + '</span>')
		.replace(/\{\/\}/g, "");
}

// ==markiert== → escapetes <mark>…</mark>, danach Farb-Syntax.
function markHighlights(text) {
	const str = String(text ?? "");
	if (!str) return "";
	if (!str.includes("==") && !str.includes("{")) return str;
	if (!str.includes("==")) return colorize(str);
	return colorize(str.replace(/==([^=\n]+)==/g, (_, t) => "<mark>" + esc(t) + "</mark>"));
}

// 🧮 FIX (18. Juli, spät v2): LaTeX bulletproof. Formeln ($…$, $$…$$, \(…\),
// \[…\]) werden VOR dem Markdown-Parser durch Platzhalter ersetzt und nach dem
// Parsen unverändert wieder eingesetzt. Vorher zerpflückte marked die Formeln:
// & wurde zu "&amp;" (sichtbar als "amp;" in Matrizen), \\ und \{ verloren
// Backslashes, mehrzeilige $$…$$-Blöcke wurden in <p>/<li> zerteilt — KaTeX
// fand die Delimiter dann nicht mehr. Code-Blöcke und Inline-Code bleiben
// unangetastet (erste Regex-Alternative, dort wird nicht maskiert).
const MATH_MASK_RE = /(```[\s\S]*?(?:```|$)|`[^`\n]*`)|(\$\$[\s\S]+?\$\$|\\\[[\s\S]+?\\\]|\\\([\s\S]+?\\\)|\$[^$\n]+?\$)/g;
// Platzhalter-Marker als sichtbare \u-Escapes (Private-Use-Zeichen direkt im Quelltext
// verschlucken Editoren, Copy/Paste oder Formatierer still).
const MATH_L = String.fromCharCode(0xe000);
const MATH_R = String.fromCharCode(0xe001);
const CODE_L = String.fromCharCode(0xe002);
const CODE_R = String.fromCharCode(0xe003);
const CODE_RESTORE_RE = new RegExp(CODE_L + "([0-9]+)" + CODE_R, "g");
const MATH_UNMASK_RE = new RegExp(MATH_L + "([0-9]+)" + MATH_R, "g");

// Code wird ebenfalls weggesichert, aber schon VOR marked wieder eingesetzt: Er braucht den
// Parser (```-Blöcke), darf aber keine ==Markierung== oder {Farbe} bekommen. Vorher wurde
// aus `if (a == b && c == d)` in KI-Antworten ein <mark>-Balken.
function maskMath(src) {
	const stash = [], code = [];
	const text = String(src ?? "").replace(MATH_MASK_RE, (m, c) => {
		if (c) { code.push(c); return CODE_L + (code.length - 1) + CODE_R; }
		stash.push(m);
		return MATH_L + (stash.length - 1) + MATH_R;
	});
	return { text, stash, code };
}

function restoreCode(text, code) {
	if (!code.length) return text;
	return text.replace(CODE_RESTORE_RE, (_, i) => code[+i] ?? "");
}

// escape=false liefert die Formel als Rohtext zurück (für Text-Fallbacks),
// sonst HTML-escaped — KaTeX liest den escapeten Text später korrekt als
// Klartext aus dem DOM (&amp; → &).
function unmaskMath(html, stash, escape) {
	return String(html).replace(MATH_UNMASK_RE, (_, i) => (escape === false ? stash[+i] || "" : esc(stash[+i] || "")));
}

// HTML gegen XSS bereinigen: DOMPurify (per CDN, liegt im Service-Worker-Precache).
// Offline-Fallback (Audit 21. Juli): DOM-basierte Allowlist statt Regex — Regex-Filter
// sind gegen die Browser-„Reparatur“ von kaputtem Markup prinzipiell umgehbar. Derselbe
// Parser, der das HTML später rendert, entscheidet hier: gefährliche Container fliegen
// samt Inhalt, unbekannte Tags werden zu Text entpackt, Attribute nur per Allowlist +
// URL-Schema-Prüfung (https/mailto/relativ/#, data: nur für Bilder in src).
const DROP_TAGS = new Set(["script", "style", "iframe", "object", "embed", "form", "link", "meta", "base", "noscript", "template"]);
const SAFE_TAGS = new Set(["a", "abbr", "b", "blockquote", "br", "code", "del", "details", "div", "em", "h1", "h2", "h3", "h4", "h5", "h6", "hr", "i", "img", "ins", "kbd", "li", "mark", "ol", "p", "pre", "s", "small", "span", "strong", "sub", "summary", "sup", "table", "tbody", "td", "th", "thead", "tr", "u", "ul"]);
const SAFE_ATTRS = new Set(["alt", "class", "colspan", "href", "rowspan", "src", "title"]);
// Wie DOMPurifys Standardliste, plus „img:“: lokale Bilder aus IndexedDB (![…](img:<id>),
// hydrateImages in render.js löst sie auf). Ohne Eintrag strich DOMPurify das src — Bilder in
// Karteikarten, Seitenverlauf und KI-Änderungsvorschau blieben leer. Das Schema ist weder
// navigier- noch ausführbar.
const PURIFY_OPTS = { ALLOWED_URI_REGEXP: /^(?:(?:(?:f|ht)tps?|mailto|tel|callto|sms|cid|xmpp|matrix|img):|[^a-z]|[a-z+.\-]+(?:[^a-z+.\-:]|$))/i };
let purifyMissingReported = false;

export function sanitize(html) {
	if (window.DOMPurify) return DOMPurify.sanitize(html, PURIFY_OPTS);
	// DOMPurify fehlt (offline, CDN- oder SRI-Fehler): einmal pro Sitzung im Profiler melden.
	if (!purifyMissingReported) {
		purifyMissingReported = true;
		PERF_PROFILER.error("dompurify-missing", new Error("DOMPurify nicht geladen, nutze eingebauten Filter"));
	}
	const body = new DOMParser().parseFromString(String(html ?? ""), "text/html").body;
	for (const el of [...body.querySelectorAll("*")]) {
		if (DROP_TAGS.has(el.localName)) { el.remove(); continue; }
		if (!SAFE_TAGS.has(el.localName)) { el.replaceWith(...el.childNodes); continue; }
		for (const a of [...el.attributes]) {
			const urlOk = !/^(href|src)$/.test(a.name) || /^(https?:|mailto:|#|\.{0,2}\/|data:image\/)/i.test(a.value.trim())
				|| (a.name === "src" && /^img:/i.test(a.value.trim()));
			if (!SAFE_ATTRS.has(a.name) || !urlOk) el.removeAttribute(a.name);
		}
	}
	return body.innerHTML;
}

// Markdown → HTML. marked kommt per CDN; offline gibt es einen sicheren Fallback.
// Unterstützt zusätzlich ==markiert== → <mark> und die Farb-Syntax (colorize).
const mdCache = new Map();
export function md(text) {
	const src = String(text ?? "");
	// PERF-WURZEL: Beim Streamen landet JEDER Zwischenstand einer Antwort als eigener
	// Eintrag im Cache und verdrängte der Reihe nach die fertig gerenderten Verlaufsblasen —
	// nach einer langen Antwort musste praktisch der ganze Verlauf neu geparst werden.
	// Ein Treffer rutscht jetzt ans Ende: dauerhaft gelesene Blasen bleiben drin,
	// Zwischenstände (einmal gelesen, nie wieder) fliegen zuerst raus.
	if (mdCache.has(src)) {
		const hit = mdCache.get(src);
		mdCache.delete(src);
		mdCache.set(src, hit);
		return hit;
	}
	// 🧮 Formeln maskieren → Markdown parsen → Formeln 1:1 wieder einsetzen.
	const masked = maskMath(src);
	const raw = restoreCode(markHighlights(masked.text), masked.code);
	if (!window.marked) {
		// FIX: Offline-Fallback NICHT cachen — sonst blieb der rohe <pre>-Text für
		// immer im Cache, auch nachdem marked (CDN) später doch noch geladen wurde.
		return "<pre>" + esc(unmaskMath(raw, masked.stash, false)) + "</pre>";
	}
	// `breaks: true` erzeugt <br>-Knoten innerhalb mehrzeiliger $$…$$-Blöcke.
	// KaTeX Auto-Render kann Delimiter nicht über solche DOM-Grenzen hinweg
	// erkennen; ohne erzwungene Soft-Breaks bleibt der LaTeX-Block zusammen.
	const finish = PERF_PROFILER.start("markdown.parse", { chars: raw.length }, 16);
	let parsed;
	try {
		parsed = marked.parse(raw, { breaks: false });
		finish();
	} catch (err) {
		// Parserfehler melden und wie offline als Rohtext zeigen (nicht cachen).
		finish({ failed: true, errorName: err?.name || "Error", errorMessage: err?.message || String(err) });
		return "<pre>" + esc(unmaskMath(raw, masked.stash, false)) + "</pre>";
	}
	const html = unmaskMath(sanitize(parsed), masked.stash);
	// Kleiner Cache: erspart erneutes Parsen bei jedem Voll-Render derselben Inhalte.
	// PERF (Audit 21. Juli): nur den ältesten Eintrag verdrängen statt clear() — das
	// Komplett-Leeren erzwang periodisch ein Neu-Parsen ALLER sichtbaren Inhalte in
	// einem Frame (spürbarer Ruckler in langen Chats).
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

"use strict";

import { STATE } from "./state.js";
import { U } from "./util.js";
import { CORE } from "./rust-core.js";

// Editierbare Felder eines Blocks. Inline-Markdown (fett, Links, Formeln) gibt es nur in den
// drei ersten; Code ist reiner Text.
export const INLINE_FIELD_SEL = "[data-btext],[data-bcell],[data-bsummary]";
export const FIELD_SEL = INLINE_FIELD_SEL + ",[data-bcode]";

// Der Editor-Host, wenn kein Element bekannt ist (es gibt genau einen Block-Editor).
const editorHost = () => (typeof document !== "undefined" ? (document.getElementById("blockEditor") || document.querySelector(".block-editor")) : null);

// Genau EIN Seitenscroller (.page-scroll); niemals #blockEditor oder einen Vorfahr bewegen.
export function scrollRootOf(el) {
	const host = (el && el.closest && el.closest(".block-editor")) || editorHost();
	return host && (host.closest(".page-scroll") || host);
}

export function inlineMathParts(markdown) {
	const md = String(markdown || "");
	if (md.startsWith("\\(") && md.endsWith("\\)")) return { formula: md.slice(2, -2), open: "\\(", close: "\\)" };
	if (md.startsWith("$") && md.endsWith("$")) return { formula: md.slice(1, -1), open: "$", close: "$" };
	return { formula: md, open: "$", close: "$" };
}

// ---------- Inline: Markdown → Rich-HTML → Markdown (verlustfreier Roundtrip) ----------
const LT = String.fromCharCode(60);
const esc = (t) => U.esc(String(t ?? ""));

// Nur harmlose Link-Ziele werden klickbar. [x](javascript:…) aus Import oder KI-Text bleibt
// sichtbarer Markdown-Text: window.open hätte das Skript sonst unter der App-Herkunft
// ausgeführt (Zugriff auf alle lokalen Daten). Dieselbe Regel prüft der Kern (is_safe_href).
export const isSafeHref = (href) => /^(https?:|mailto:|tel:|#|\/|\.{1,2}\/)/i.test(String(href || "").trim());

// Reiner Text: Umbrüche (auch als <br> geschrieben) werden zu <br>; \$ wird ein kleiner Chip, der
// seinen Backslash behält (vorher zeigte der Editor „$“ und speicherte ihn ohne Backslash).
const textHtml = (t) => esc(t).split("\\$").join(LT + 'span class="md-esc" contenteditable="false" data-md="\\$">$' + LT + "/span>")
	.replace(/&lt;br\s*\/?&gt;/gi, LT + "br>").replace(/\n/g, LT + "br>");
// Ohne diese Zeichen gibt es kein Inline-Markdown: kein Weg über den Kern nötig.
const MD_CHARS = /[*~=`{$\\[<]/;

// Läufe aus dem Kern (gepacktes Format, siehe impala-wasm/src/markdown.rs mdInlineRuns).
const SEP = "\u0003";
function unpackRuns(packed) {
	const parts = packed.split("\u0001");
	const runs = new Array(parts.length);
	for (let i = 0; i < parts.length; i++) {
		const f = parts[i].split("\u0002");
		runs[i] = { start: +f[0], end: +f[1], kind: f[2], bits: +f[3], color: f[4], bg: f[5], link: f[6] };
	}
	return runs;
}

// Fertiges HTML je Text, gültig solange der Titel-Index (Wiki-Links) derselbe ist. Der Editor baut bei
// jedem Rendern alle Blöcke neu; aus dem Speicher kostet ein unveränderter Block nur einen Map-Zugriff.
const HTML_CACHE_MAX = 4000;
let htmlCache = new Map(), cacheTitles = null;
function cachedHtml(text) {
	const titles = STATE.pagesByTitle();
	if (cacheTitles !== titles) { htmlCache = new Map(); cacheTitles = titles; }
	return htmlCache.get(text);
}
function remember(text, html) {
	if (htmlCache.size >= HTML_CACHE_MAX) htmlCache.delete(htmlCache.keys().next().value);
	htmlCache.set(text, html);
	return html;
}
// Seite rendern: alle noch unbekannten Texte in EINEM Kern-Aufruf (je Block einer kostete das Vielfache).
const pendingRuns = new Map();
export function prefetchInline(texts) {
	const todo = [...new Set(texts)].filter((t) => t && MD_CHARS.test(t) && !t.includes(SEP) && cachedHtml(t) == null && !pendingRuns.has(t));
	if (todo.length < 2) return;
	CORE.mdInlineRuns(todo.join(SEP)).split(SEP).forEach((packed, i) => pendingRuns.set(todo[i], packed));
}
function inlineRuns(text) {
	const packed = pendingRuns.get(text);
	if (packed != null) pendingRuns.delete(text);
	return unpackRuns(packed ?? CORE.mdInlineRuns(text));
}

const EMPTY_LAYERS = [];
// Ebenen eines Laufs; bei gleichzeitigem Öffnen (***) in dieser Reihenfolge.
function layersOf(r) {
	const b = r.bits;
	if (!b && !r.link && !r.color && !r.bg) return EMPTY_LAYERS;
	const l = [];
	if (r.link) l.push("a:" + r.link);
	if (r.color) l.push("c:" + r.color);
	if (r.bg) l.push("bg:" + r.bg);
	if (b & 1) l.push("strong");
	if (b & 2) l.push("em");
	if (b & 4) l.push("s");
	if (b & 8) l.push("u");
	if (b & 16) l.push("code");
	return l;
}
// „==…==“ ist im Kern Hintergrund gelb – vom {bg-yellow} über den öffnenden Marker unterschieden.
function tagPair(layer, marker, titles) {
	if (layer.startsWith("a:")) {
		const href = layer.slice(2);
		if (href.startsWith("wiki:")) {
			const title = href.slice(5);
			return [LT + 'a href="#' + esc(titles.get(title).id) + '" data-md="' + esc("[[" + title + "]]") + '">', LT + "/a>"];
		}
		return [LT + 'a href="' + esc(href) + '">', LT + "/a>"];
	}
	if (layer.startsWith("c:")) return [LT + 'span class="c-' + layer.slice(2) + '">', LT + "/span>"];
	if (layer.startsWith("bg:")) return marker === "==" ? [LT + "mark>", LT + "/mark>"] : [LT + 'span class="hl-' + layer.slice(3) + '">', LT + "/span>"];
	return [LT + layer + ">", LT + "/" + layer + ">"];
}

// Rendert den Inline-Markdown eines Textblocks als echten Rich-Text. Die Regel (was fett, ein
// Link, eine Formel … ist) kommt aus dem Kern (CORE.mdInlineRuns, wie in den nativen Apps); hier
// wird nur HTML daraus. Verschachtelung und Grenzen folgen den Markern, damit inlineMarkdown den
// Text exakt zurückgibt. Inline-Formeln werden nicht-editierbare Chips mit data-md (KaTeX-DOM
// darf nie Teil des editierbaren Textflusses werden); data-key enthält die Formel, damit U.morph
// den Chip nur bei geänderter Formel ersetzt. Wiki-Links: nur ein exakter, aktiver Seitentitel
// wird verlinkt, sonst bleibt [[Titel]] normaler, bearbeitbarer Text.
export function inlineHtml(text) {
	text = String(text ?? "");
	if (!MD_CHARS.test(text) || text.includes(SEP)) return textHtml(text); // \u0003 trennt Texte im Kern-Aufruf
	return cachedHtml(text) ?? remember(text, runsHtml(text, inlineRuns(text)));
}
function runsHtml(text, runs) {
	if (runs.length === 1 && runs[0].kind === "t" && !runs[0].bits && !runs[0].color && !runs[0].bg && !runs[0].link) return textHtml(text);
	const titles = STATE.pagesByTitle();
	for (let i = 0; i < runs.length; i++) {
		const r = runs[i];
		if (!r.link || !r.link.startsWith("wiki:") || titles.get(r.link.slice(5))) continue;
		r.link = "";
		if (runs[i - 1]?.kind === "m") runs[i - 1].kind = "t";
		if (runs[i + 1]?.kind === "m") runs[i + 1].kind = "t";
	}
	let html = "";
	const stack = []; // offene Ebenen { layer, close }
	// Stapel auf `want` bringen: was nicht mehr passt (samt allem darüber) schließen, Fehlendes öffnen.
	const sync = (want, marker, openMissing) => {
		let k = 0;
		while (k < stack.length && want.includes(stack[k].layer)) k++;
		while (stack.length > k) html += stack.pop().close;
		if (!openMissing || !want.length) return;
		for (let j = 0; j < want.length; j++) {
			const layer = want[j];
			let found = false;
			for (let s = 0; s < stack.length; s++) if (stack[s].layer === layer) { found = true; break; }
			if (!found) { const [open, close] = tagPair(layer, marker, titles); stack.push({ layer, close }); html += open; }
		}
	};
	for (let i = 0; i < runs.length; i++) {
		const r = runs[i];
		if (r.kind === "f") {
			const f = text.slice(r.start, r.end);
			const md = text.slice(runs[i - 1].start, runs[i - 1].end) + f + text.slice(runs[i + 1].start, runs[i + 1].end);
			sync(layersOf(r), "", true);
			html += LT + 'span class="blk-imath" contenteditable="false" data-key="im:' + esc(f) + '" data-md="' + esc(md) + '" title="Formel bearbeiten">' + esc(f) + LT + "/span>";
			i++; // schließender Formel-Marker gehört zum Chip
			continue;
		}
		if (r.kind === "m") {
			if (runs[i + 1]?.kind === "f") continue; // öffnender Formel-Marker gehört zum Chip
			const mine = layersOf(r), before = stack.length;
			sync(mine, "", false); // schließt, was dieser Marker beendet
			const next = runs[i + 1];
			const inner = next ? layersOf(next) : EMPTY_LAYERS;
			const opens = next && inner.length > mine.length && mine.every((l) => inner.includes(l));
			if (opens) sync(inner, text.slice(r.start, r.end), true);
			else if (stack.length === before) html += textHtml(text.slice(r.start, r.end)); // weder auf noch zu (z. B. „{red}{/}“)
			continue;
		}
		sync(layersOf(r), "", true);
		const slice = text.slice(r.start, r.end);
		html += (r.bits & 16) ? esc(slice) : textHtml(slice);
	}
	while (stack.length) html += stack.pop().close;
	return html;
}

// DOM eines editierbaren Feldes → Inline-Markdown (exakte Umkehrung von inlineHtml).
// Hinweis: \x60 = Backtick — als Hex-Escape geschrieben, damit diese Datei
// beim Spiegeln als Markdown-Codeblock nie kaputt-formatiert werden kann.
export function inlineMarkdown(node) {
	if (!node) return "";
	if (node.nodeType === 3 || (typeof Node !== "undefined" && node.nodeType === Node.TEXT_NODE)) return node.nodeValue || "";
	if (node.nodeType !== 1 && (typeof Node !== "undefined" && node.nodeType !== Node.ELEMENT_NODE)) return "";
	const t = (node.tagName || "").toLowerCase();
	if (node.dataset && node.dataset.md && t !== "a") return node.dataset.md; // Formel-Chip
	const inner = childrenMarkdown(node);
	// Wiki-Link: Sein Text ist bearbeitbar. Was darin getippt oder gelöscht wurde, gilt; ein anderer Titel
	// bleibt [[…]] und wird beim nächsten Zeichnen Link oder Text.
	if (t === "a" && node.dataset?.md) {
		const title = inner.replace(INVISIBLES_RE, "");
		return title ? "[[" + title + "]]" : "";
	}
	if (t === "br") return "\n";
	// Leere Formatierung (z. B. beim Teilen am Feldende abgeschnittenes <strong></strong>) ist kein
	// Text: Sonst stünde im nächsten Block „****“.
	if (!inner.replace(INVISIBLES_RE, "") && /^(strong|b|em|i|s|del|strike|u|ins|code|mark)$/.test(t)) return "";
	if (t === "strong" || t === "b") return "**" + inner + "**";
	if (t === "em" || t === "i") return "*" + inner + "*";
	if (t === "s" || t === "del" || t === "strike") return "~~" + inner + "~~";
	if (t === "u" || t === "ins") return "<u>" + inner + "</u>";
	if (t === "code") return "\x60" + inner + "\x60";
	if (t === "mark") return "==" + inner + "==";
	if (t === "a") return "[" + inner + "](" + (node.getAttribute("href") || "") + ")";
	if (t === "span") {
		const cls = node.className || "";
		let m = cls.match(/(?:^|\s)c-([a-z]+)/);
		if (m) return "{" + m[1] + "}" + inner + "{/}";
		m = cls.match(/(?:^|\s)hl-([a-z]+)/);
		if (m) return "{bg-" + m[1] + "}" + inner + "{/}";
		return inner;
	}
	return inner;
}

const isLineBox = (node) => /^(div|p)$/i.test(node.tagName || "");
// Beim Einfügen mehrerer Zeilen macht der Browser aus der ersten Text, aus jeder weiteren ein <div>:
// Der Umbruch gehört deshalb VOR das <div>. Ein <br> an dessen Ende bzw. direkt davor ist nur Füllung.
function childrenMarkdown(node) {
	let out = "", any = false, afterBox = false, afterBr = false;
	for (const ch of node.childNodes || []) {
		const md = inlineMarkdown(ch);
		if (isLineBox(ch)) {
			if (any && !afterBr) out += "\n";
			out += md.replace(/\n$/, "");
			any = afterBox = true; afterBr = false;
			continue;
		}
		if (!md) continue;
		if (afterBox) out += "\n";
		out += md;
		any = true; afterBox = false; afterBr = (ch.tagName || "").toLowerCase() === "br";
	}
	return out;
}

// Unsichtbare Steuerzeichen (Zero-Width-Space, -Joiner, BOM) entfernen — bewusst
// über Zeichencodes statt unsichtbarer Literale, damit nichts wegkanonisiert wird.
export const INVISIBLES_RE = new RegExp("[" + String.fromCharCode(8203) + String.fromCharCode(8204) + String.fromCharCode(65279) + "]", "g");

export function mdFromEditable(el) {
	if (!el) return "";
	return childrenMarkdown(el).replace(INVISIBLES_RE, "").replace(/\n+$/, "");
}

// Feldinhalt am Caret in zwei Markdown-Hälften teilen. Der Schnitt läuft über
// DOM-Ranges (sichtbare Koordinaten) — Formatierung, Chips und Links bleiben
// auf beiden Seiten korrekt, egal wie stark Markdown- und Sichttext abweichen.
export function splitFieldAtCaret(field, fallbackText) {
	if (typeof window !== "undefined" && typeof document !== "undefined") {
		const sel = window.getSelection();
		if (sel && sel.rangeCount && field && field.contains && field.contains(sel.anchorNode)) {
			const r = sel.getRangeAt(0);
			const vorR = document.createRange();
			vorR.selectNodeContents(field);
			vorR.setEnd(r.startContainer, r.startOffset);
			const nachR = document.createRange();
			nachR.selectNodeContents(field);
			nachR.setStart(r.endContainer, r.endOffset);
			const zuMd = (frag) => {
				const t = document.createElement("div");
				t.appendChild(frag);
				return mdFromEditable(t);
			};
			return { vor: zuMd(vorR.cloneContents()), nach: zuMd(nachR.cloneContents()) };
		}
	}
	const t = String(fallbackText || "");
	return { vor: t, nach: "" };
}

// Doppelte Render-Versuche vermeiden, solange die gemeinsam geladene KaTeX-Engine
// noch unterwegs ist. WeakSet räumt entfernte Formel-Elemente automatisch auf.
const mathHydrating = new WeakSet();

// Gemeinsamer Direkt-Renderer für Formelblöcke und Inline-Chips. Wichtig: Ein
// Element gilt erst nach erfolgreichem Laden UND Rendern als hydriert.
export async function hydrateKatex(el, formula, displayMode) {
	if (!el || el.dataset?.hydrated || mathHydrating.has(el) || !formula) return;
	mathHydrating.add(el);
	try {
		if (!(await U.ensureKatex())) return;
		// Während des Ladens kann die Seite gewechselt oder die Formel ersetzt worden sein.
		const host = el.closest ? (el.closest(".block-editor") || editorHost()) : null;
		if (!el.isConnected || !host || !host.contains(el)) return;
		const k = typeof katex !== "undefined" ? katex : (typeof window !== "undefined" ? window.katex : null);
		if (k) {
			k.render(formula, el, { throwOnError: false, displayMode: !!displayMode });
			el.dataset.hydrated = "1";
			el.dataset.owned = "1";
		}
	} catch { /* Roh-LaTeX bleibt sichtbar; ein späterer Render darf erneut versuchen */ }
	finally { mathHydrating.delete(el); }
}

// Formel-Chips nach dem Rendern mit KaTeX hübsch machen (data-md bleibt Quelle).
export function hydrateInlineMath(root) {
	const container = root || editorHost();
	if (!container || !container.querySelectorAll) return;
	container.querySelectorAll(".blk-imath").forEach((el) => {
		// data-md enthält "$…$" oder "\\(…\\)" — Delimiter entfernen und direkt rendern
		// (renderMathInElement findet im Chip-Text keine Delimiter mehr).
		hydrateKatex(el, inlineMathParts(el.dataset.md).formula, false);
	});
}

// ---------- Fokus / Caret ----------
// Sichtbare Zeichen zählen wie setCaret: Formel-Chips (contenteditable="false")
// zählen nicht. Range.toString() zählte das KaTeX-Innenleben mit — nach Tab,
// Umwandeln oder Strg+Z stand der Caret dann um diese Länge zu weit rechts.
export function visibleLength(node) {
	if (!node) return 0;
	let n = 0;
	for (const ch of node.childNodes || []) {
		if (ch.nodeType === 3 || (typeof Node !== "undefined" && ch.nodeType === Node.TEXT_NODE)) n += (ch.nodeValue || "").length;
		else if ((ch.nodeType === 1 || (typeof Node !== "undefined" && ch.nodeType === Node.ELEMENT_NODE)) && ch.getAttribute?.("contenteditable") !== "false") n += visibleLength(ch);
	}
	return n;
}

// Zahl der Chips (Formeln) in node. Direkt vor und direkt hinter einem Chip ist der Offset gleich; erst mit
// ihr ist die Stelle eindeutig (setCaret).
export const chipCount = (node) => node?.querySelectorAll?.('[contenteditable="false"]').length || 0;

// Liegt vor (dir < 0) bzw. hinter (dir > 0) dem Caret im Feld ein nicht editierbarer Chip
// (Formel) oder ein Zeilenumbruch? caretInfo().offset zählt ihn nicht mit – „Offset 0“ heißt dann nicht Blockanfang.
export function chipBeside(field, dir) {
	const sel = typeof window !== "undefined" ? window.getSelection() : null;
	if (!sel?.rangeCount || !field?.contains?.(sel.anchorNode)) return false;
	const r = sel.getRangeAt(0);
	const part = document.createRange();
	part.selectNodeContents(field);
	if (dir < 0) part.setEnd(r.startContainer, r.startOffset);
	else part.setStart(r.endContainer, r.endOffset);
	const rest = part.cloneContents();
	if (rest.querySelector?.('[contenteditable="false"]')) return true;
	// Zeilenumbrüche zählt der Offset auch nicht mit. Dahinter ist ein einzelnes <br> nur Füllung.
	return (rest.querySelectorAll?.("br").length || 0) > (dir < 0 ? 0 : 1);
}

export function caretInfo(hostEl) {
	if (typeof window === "undefined") return null;
	const sel = window.getSelection();
	const host = hostEl || editorHost();
	if (!sel || !sel.rangeCount || !host) return null;
	const el = sel.anchorNode && (sel.anchorNode.nodeType === 1 ? sel.anchorNode : sel.anchorNode.parentElement);
	const field = el && el.closest && el.closest(FIELD_SEL);
	if (!field || !host.contains(field)) return null;
	const range = sel.getRangeAt(0).cloneRange();
	range.selectNodeContents(field);
	range.setEnd(sel.anchorNode, sel.anchorOffset);
	const before = range.cloneContents();
	return {
		bid: field.dataset.btext || field.dataset.bsummary || field.dataset.bcode || (field.dataset.bcell || "").split(":")[0],
		cell: field.dataset.bcell || null,
		kind: field.dataset.bsummary ? "summary" : field.dataset.bcode ? "code" : field.dataset.bcell ? "cell" : "text",
		offset: visibleLength(before),
		chips: chipCount(before),
	};
}

// Rechteck (z. B. Caret oder Block) mit Abstand pad in den sichtbaren Bereich des Seitenscrollers holen.
export function scrollRectIntoView(root, rect, pad) {
	if (!root || !rect) return;
	const rr = root.getBoundingClientRect();
	if (rect.top < rr.top + pad) root.scrollTop -= rr.top + pad - rect.top;
	else if (rect.bottom > rr.bottom - pad) root.scrollTop += rect.bottom - (rr.bottom - pad);
}

// Rechteck des Carets; ein leerer, eingeklappter Range hat keins – dann das umgebende Element.
function caretRect(sel) {
	let cr = sel.getRangeAt(0).getBoundingClientRect();
	if (!cr || (!cr.width && !cr.height)) {
		const el = sel.anchorNode && (sel.anchorNode.nodeType === 1 ? sel.anchorNode : sel.anchorNode.parentElement);
		cr = el && el.getBoundingClientRect ? el.getBoundingClientRect() : null;
	}
	return cr;
}

export function keepCaretVisible(field) {
	if (typeof window === "undefined") return;
	const sel = window.getSelection();
	if (!sel || !sel.rangeCount) return;
	scrollRectIntoView(scrollRootOf(field || sel.anchorNode?.parentElement), caretRect(sel), 18);
}

// ---------- ↑/↓ über Sichtzeilen (wie Notion) ----------
// Ein umbrechender Absatz hat mehrere Sichtzeilen. ↑ in der ERSTEN bzw. ↓ in der LETZTEN Zeile
// wechselt sofort in den Nachbarblock – vorher erst ab Offset 0 bzw. Feldende, also oft erst
// beim zweiten Druck, und der Caret landete immer am Zeilenanfang/-ende statt in derselben Spalte.
const px = (v) => parseFloat(v) || 0;
function contentBox(field) {
	const fr = field.getBoundingClientRect();
	const cs = getComputedStyle(field);
	const lh = px(cs.lineHeight) || px(cs.fontSize) * 1.5 || 20;
	return {
		left: fr.left, right: fr.right, lh,
		top: fr.top + px(cs.paddingTop) + px(cs.borderTopWidth),
		bottom: fr.bottom - px(cs.paddingBottom) - px(cs.borderBottomWidth),
	};
}

export function caretOnEdgeLine(field, d) {
	if (typeof window === "undefined" || !field) return false;
	const sel = window.getSelection();
	if (!sel || !sel.rangeCount || !sel.isCollapsed || !field.contains(sel.anchorNode)) return false;
	const cr = caretRect(sel);
	if (!cr) return false;
	const box = contentBox(field);
	// Toleranz: halbe Zeilenhöhe (Caret ist niedriger als die Zeilenbox, Formel-Chips höher).
	const tol = box.lh * 0.6;
	return d < 0 ? cr.top - box.top < tol : box.bottom - cr.bottom < tol;
}

// Waagrechte Caret-Position (für den Sprung in dieselbe Spalte des Nachbarblocks).
export function caretX() {
	if (typeof window === "undefined") return null;
	const sel = window.getSelection();
	if (!sel || !sel.rangeCount) return null;
	const cr = caretRect(sel);
	return cr ? cr.left : null;
}

// Caret in die letzte (d<0) bzw. erste (d>0) Sichtzeile von field an Spalte x setzen. false, wenn
// der Punkt nicht sichtbar ist oder auf einem Chip/Overlay liegt – dann setzt der Aufrufer den
// Caret wie bisher an Ende bzw. Anfang.
export function setCaretAtX(field, x, d) {
	if (typeof document === "undefined" || !field || x == null) return false;
	const box = contentBox(field);
	const y = d < 0 ? box.bottom - box.lh / 2 : box.top + box.lh / 2;
	if (y < 0 || y > window.innerHeight) return false;
	const cx = Math.max(box.left + 1, Math.min(box.right - 1, x));
	let node = null, offset = 0;
	if (document.caretPositionFromPoint) {
		const p = document.caretPositionFromPoint(cx, y);
		if (p) { node = p.offsetNode; offset = p.offset; }
	} else if (document.caretRangeFromPoint) {
		const r = document.caretRangeFromPoint(cx, y);
		if (r) { node = r.startContainer; offset = r.startOffset; }
	}
	if (!node || !field.contains(node)) return false;
	const el = node.nodeType === 1 ? node : node.parentElement;
	const chip = el && el.closest && el.closest('[contenteditable="false"]');
	if (chip && field.contains(chip)) return false;
	field.focus({ preventScroll: true });
	window.getSelection().collapse(node, offset);
	keepCaretVisible(field);
	return true;
}

// Steht der Caret am Ende einer gerade gerenderten Formatierung (**fett**, *kursiv*, `code` …),
// hinter sie setzen: Sonst schreibt der Browser alles Weitere mit in <strong>/<em>/<code>.
// Folgt kein Text, trägt ein Nullbreiten-Leerzeichen den Caret (mdFromEditable entfernt es).
const INLINE_TAGS = new Set(["STRONG", "B", "EM", "I", "S", "DEL", "STRIKE", "U", "INS", "CODE", "MARK", "A", "SPAN"]);
export function caretAfterInline(field) {
	if (typeof window === "undefined" || typeof document === "undefined") return;
	const sel = window.getSelection();
	if (!sel || !sel.rangeCount || !sel.isCollapsed) return;
	const node = sel.anchorNode;
	if (!node || node.nodeType !== 3 || sel.anchorOffset !== node.nodeValue.length || !field.contains(node)) return;
	let outer = null;
	for (let el = node, p = node.parentElement; p && p !== field; el = p, p = p.parentElement) {
		if (!INLINE_TAGS.has(p.tagName) || p.lastChild !== el || p.getAttribute("contenteditable") === "false") break;
		outer = p;
	}
	if (outer) caretBehind(outer);
}

function caretBehind(el) {
	const sel = window.getSelection();
	let next = el.nextSibling;
	if (!next || next.nodeType !== 3) {
		next = document.createTextNode(String.fromCharCode(8203));
		el.after(next);
		sel.collapse(next, 1);
	} else sel.collapse(next, 0);
}

// Rücktaste: Sonst löschte der erste Druck nur das Trägerzeichen aus caretBehind, und sichtbar geschah nichts.
export function skipCaretCarrier() {
	const sel = window.getSelection();
	const n = sel?.isCollapsed && sel.anchorOffset === 1 ? sel.anchorNode : null;
	if (n?.nodeType === 3 && n.nodeValue.charCodeAt(0) === 8203) sel.collapse(n, 0);
}

// Caret an Zeichen-Offset in einem contenteditable-Feld setzen.
// Markdown-Position im Text → [sichtbare Caret-Position, Formeln davor] für setCaret. Formatzeichen (**, `, Links)
// zählen sichtbar nicht mit; vorher landete der Caret nach „/befehl“ oder einem Link hinter
// fettem Text zu weit rechts. Ein Platzhalterzeichen markiert die Stelle im gerenderten Text.
const CARET_MARK = "\uE000";
export function visibleOffset(text, md) {
	if (md == null || typeof document === "undefined") return [md, 0];
	const probe = document.createElement("div");
	probe.innerHTML = inlineHtml(text.slice(0, md) + CARET_MARK + text.slice(md));
	const walk = document.createTreeWalker(probe, NodeFilter.SHOW_TEXT);
	let pos = 0;
	for (let n = walk.nextNode(); n; n = walk.nextNode()) {
		if (n.parentElement?.closest('[contenteditable="false"]')) continue;
		const k = n.nodeValue.indexOf(CARET_MARK);
		if (k >= 0) {
			const before = document.createRange();
			before.selectNodeContents(probe);
			before.setEnd(n, k);
			return [pos + k, chipCount(before.cloneContents())];
		}
		pos += n.nodeValue.length;
	}
	return [md, 0];
}

// `chips`: so viele Formeln stehen vor der Stelle. Ohne die Angabe landete der Caret nach „$x^2$“ davor, und
// der weitere Text stand vor der Formel.
export function setCaret(field, offset, chips = 0) {
	if (!field) return;
	// Der Browser darf beim Fokus nie irgendeinen Vorfahren scrollen. Ein
	// scrollIntoView() ist hier absichtlich verboten: selbst mit „nearest“ kann
	// Chromium bei einem frisch aufgebauten contenteditable den äußeren
	// Dokument-Scroller versetzen.
	if (typeof field.focus === "function") field.focus({ preventScroll: true });
	if (typeof window === "undefined" || typeof document === "undefined") return;
	const sel = window.getSelection();
	if (!sel) return;
	if (offset == null) { offset = Infinity; chips = chipCount(field); }
	let remaining = offset, gesetzt = false;
	const nodeFilter = typeof NodeFilter !== "undefined" ? NodeFilter : { SHOW_TEXT: 4, FILTER_REJECT: 2, FILTER_ACCEPT: 1 };
	const walker = document.createTreeWalker(field, nodeFilter.SHOW_TEXT, {
		acceptNode: (n) => {
			const p = n.parentElement;
			if (p && p.closest && p.closest('[contenteditable="false"]')) return nodeFilter.FILTER_REJECT;
			return nodeFilter.FILTER_ACCEPT;
		},
	});
	let node = null, last = null;
	while ((node = walker.nextNode())) {
		last = node;
		const len = node.nodeValue.length;
		if (remaining <= len) {
			sel.collapse(node, remaining);
			gesetzt = true;
			break;
		}
		remaining -= len;
	}
	if (!gesetzt) {
		if (last) sel.collapse(last, last.nodeValue.length);
		else sel.collapse(field, field.childNodes.length);
	}
	const chip = chips && field.querySelectorAll('[contenteditable="false"]')[chips - 1];
	if (chip && sel.anchorNode && chip.compareDocumentPosition(sel.anchorNode) & Node.DOCUMENT_POSITION_PRECEDING) caretBehind(chip);
	keepCaretVisible(field);
}

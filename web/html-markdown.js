"use strict";
// Formatierte Zwischenablage (Webseite, KI-Chat, Word, Tabelle) → Markdown für den Editor.
// Liefert "" , wenn nichts Formatiertes darin steckt oder Text verloren ginge: Dann gilt der Klartext.

const SKIP = "script,style,meta,title,link,button,svg,noscript,template,select,textarea,[hidden],[aria-hidden=true],sup.reference,.mw-editsection";
const BLOCK_TAGS = new Set("address article aside blockquote body dd details div dl dt fieldset figure footer form h1 h2 h3 h4 h5 h6 header hr li main nav ol p pre section table ul".split(" "));
// Ohne eines davon ist es bloßer Text in <div>/<span> (z. B. aus einem Code-Editor).
const RICH = "h1,h2,h3,h4,h5,h6,ul,ol,table,pre,code,blockquote,b,strong,i,em,s,del,mark,a[href],math,.katex,[data-md],[id^=docs-internal-guid],p[class*=MsoList]";
const FORMULA = ".katex-display,.katex,.mwe-math-element,mjx-container,math";
const SUPER = { 0: "⁰", 1: "¹", 2: "²", 3: "³", 4: "⁴", 5: "⁵", 6: "⁶", 7: "⁷", 8: "⁸", 9: "⁹", "+": "⁺", "-": "⁻", "−": "⁻", n: "ⁿ" };
const SUB = { 0: "₀", 1: "₁", 2: "₂", 3: "₃", 4: "₄", 5: "₅", 6: "₆", 7: "₇", 8: "₈", 9: "₉", "+": "₊", "-": "₋", "−": "₋" };

const tagOf = (n) => (n.nodeType === 1 ? n.tagName.toLowerCase() : "");
const letters = (s) => (String(s).match(/[\p{L}\p{N}]/gu) || []).length;

// LaTeX-Quelltext einer Formel (KaTeX, MathJax, Wikipedia); "" ohne Quelltext.
function texOf(el) {
	const tex = el.querySelector('annotation[encoding="application/x-tex"]')?.textContent || el.getAttribute("alttext") || "";
	const wiki = tex.trim().match(/^\{\\displaystyle([\s\S]*)\}$/);
	return (wiki ? wiki[1] : tex).replace(/\s+/g, " ").trim();
}

function formatOf(el, tag, fmt) {
	// Google Docs formatiert nur über style und steckt alles in <b style="font-weight:normal">. Sonst zählt style
	// nicht: Der Browser schreibt dort auch die Schriftstärke der Überschrift hinein, aus der ein Wort stammt.
	const docs = el.closest("[id^=docs-internal-guid]") ? el.style : null;
	if (docs?.fontWeight ? Number(docs.fontWeight) >= 600 : /^(b|strong)$/.test(tag)) fmt = { ...fmt, bold: true };
	if (/^(i|em)$/.test(tag) || docs?.fontStyle === "italic") fmt = { ...fmt, italic: true };
	if (/^(s|del|strike)$/.test(tag)) fmt = { ...fmt, strike: true };
	if (tag === "code" || tag === "kbd" || tag === "samp") fmt = { ...fmt, code: true };
	if (tag === "mark") fmt = { ...fmt, mark: true };
	const href = tag === "a" ? el.getAttribute("href") || "" : "";
	// Der Kern liest paarige Klammern in der Adresse; einzelne beendeten den Link.
	const paired = href.split("(").length === href.split(")").length;
	if (/^(https?:|mailto:)\S+$/i.test(href)) fmt = { ...fmt, link: paired ? href : href.replace(/\(/g, "%28").replace(/\)/g, "%29") };
	return fmt;
}

// Text samt Format einsammeln; `block` wird für Blockelemente gerufen.
function collect(node, fmt, runs, block) {
	for (const ch of node.childNodes) {
		if (ch.nodeType === 3) {
			const text = ch.nodeValue.replace(/[\s\u00a0]+/g, " ");
			if (text) runs.push({ text, fmt });
			continue;
		}
		const tag = tagOf(ch);
		if (!tag) continue;
		if (ch.dataset?.md) { runs.push({ text: ch.dataset.md, fmt: {} }); continue; }
		if (ch.matches(FORMULA)) {
			const tex = texOf(ch);
			if (tex && ch.matches(".katex-display,[display=true],[display=block]") && block) block(ch, "$$\n" + tex + "\n$$");
			else if (tex) runs.push({ text: "$" + tex + "$", fmt: {} });
			else collect(ch, fmt, runs, block);
			continue;
		}
		if (ch.matches(SKIP)) continue;
		if (tag === "br") { runs.push({ text: "\n", fmt: {} }); continue; }
		if (block && BLOCK_TAGS.has(tag)) { block(ch); continue; }
		if (tag === "sup" || tag === "sub") {
			const map = tag === "sup" ? SUPER : SUB, text = ch.textContent.trim();
			if (text && [...text].every((c) => map[c])) { runs.push({ text: [...text].map((c) => map[c]).join(""), fmt }); continue; }
		}
		collect(ch, formatOf(ch, tag, fmt), runs, block);
		if (!block && BLOCK_TAGS.has(tag)) runs.push({ text: "\n", fmt: {} });
	}
}

function wrap(text, fmt) {
	const [, lead, body, tail] = text.match(/^(\s*)([\s\S]*?)(\s*)$/);
	if (!body) return text;
	let out = body;
	if (fmt.code) out = out.includes("`") ? out : "`" + out + "`";
	else {
		const stars = out.includes("*") ? "" : (fmt.bold ? "**" : "") + (fmt.italic ? "*" : "");
		out = stars + out + stars;
		if (fmt.strike) out = "~~" + out + "~~";
		if (fmt.mark && !out.includes("=")) out = "==" + out + "==";
		if (fmt.link && !/[[\]]/.test(body)) out = "[" + out + "](" + fmt.link + ")";
	}
	return lead + out + tail;
}

function inlineText(runs) {
	const merged = [];
	for (const r of runs) {
		const last = merged[merged.length - 1];
		if (last && r.text.trim() && JSON.stringify(last.fmt) === JSON.stringify(r.fmt)) last.text += r.text;
		else if (last && !r.text.trim() && r.text !== "\n") last.text += r.text;
		else merged.push({ ...r });
	}
	return merged.map((r) => wrap(r.text, r.fmt)).join("")
		.replace(/ {2,}/g, " ").replace(/ *\n */g, "\n").replace(/\n{2,}/g, "\n").trim();
}
const lineOf = (node) => {
	const runs = [];
	collect(node, {}, runs, null);
	return inlineText(runs);
};

function codeBlock(pre) {
	const code = pre.querySelector("code") || pre;
	const lang = (code.className + " " + pre.className).match(/lang(?:uage)?-([\w+#-]+)/)?.[1] || "";
	for (const br of code.querySelectorAll("br")) br.replaceWith("\n");
	const text = code.textContent.replace(/\n+$/, "");
	const fence = "`".repeat(Math.max(3, ...[...text.matchAll(/^`+/gm)].map((m) => m[0].length + 1)));
	return fence + lang + "\n" + text + "\n" + fence;
}

function tableBlock(table) {
	const rows = [...table.rows].map((tr) => [...tr.cells].map((td) => lineOf(td).replace(/\|/g, "\\|").replace(/\n/g, "<br>"))).filter((r) => r.length);
	if (!rows.length) return "";
	const width = Math.max(...rows.map((r) => r.length));
	const line = (cells) => "| " + Array.from({ length: width }, (_, i) => cells[i] || "").join(" | ") + " |";
	return [line(rows[0]), "|" + " --- |".repeat(width), ...rows.slice(1).map(line)].join("\n");
}

function listItems(list, depth) {
	const lines = [];
	for (const li of list.children) {
		const tag = tagOf(li);
		if (tag === "ul" || tag === "ol") { lines.push(...listItems(li, depth + 1)); continue; } // Google Docs, Word
		if (tag !== "li") continue;
		const runs = [], nested = [];
		const inner = (el) => collect(el, {}, runs, (ch, formula) => {
			const t = tagOf(ch);
			if (formula) runs.push({ text: " " + formula.replace(/\n/g, "").replace(/\$\$/g, "$") + " ", fmt: {} });
			else if (t === "ul" || t === "ol") nested.push(...listItems(ch, depth + 1));
			else if (t === "pre") runs.push({ text: "\n" + ch.textContent.trim(), fmt: {} });
			else { if (runs.length) runs.push({ text: "\n", fmt: {} }); inner(ch); }
		});
		inner(li);
		const box = li.querySelector(":scope > input[type=checkbox], :scope > label > input[type=checkbox], :scope > p > input[type=checkbox]");
		const pad = "  ".repeat(depth);
		const mark = box ? (box.checked ? "- [x] " : "- [ ] ") : tagOf(list) === "ol" ? "1. " : "- ";
		lines.push(pad + mark + inlineText(runs).replace(/\n/g, "\n" + pad + "  "), ...nested);
	}
	return lines;
}

// Blöcke eines Elements; Listen stehen als ein Block.
function blocksOf(root) {
	const out = [];
	const runs = [];
	const flush = () => {
		const text = inlineText(runs.splice(0));
		if (text) out.push(text);
	};
	collect(root, {}, runs, function block(el, formula) {
		flush();
		const tag = tagOf(el), level = tag.match(/^h([1-6])$/)?.[1];
		const list = /MsoListParagraph/.test(el.className) && (el.getAttribute("style") || "").match(/level(\d)/);
		if (formula) out.push(formula);
		else if (level) { const t = lineOf(el).replace(/\n/g, " ").replace(/\*\*/g, ""); if (t) out.push("#".repeat(Math.min(3, level)) + " " + t); }
		else if (tag === "hr") out.push("---");
		else if (tag === "pre") out.push(codeBlock(el));
		else if (tag === "table") out.push(tableBlock(el));
		else if (tag === "ul" || tag === "ol") out.push(listItems(el, 0).join("\n"));
		else if (tag === "blockquote") out.push(blocksOf(el).join("\n\n").replace(/^/gm, "> "));
		else if (list) {
			// Word: Das Aufzählungszeichen steht als eigener Text davor.
			const sign = [...el.querySelectorAll("[style*='mso-list']")].map((s) => { const t = s.textContent.trim(); s.remove(); return t; }).join("");
			const line = "  ".repeat(list[1] - 1) + (/^\d/.test(sign) ? "1. " : "- ") + lineOf(el);
			if (out.inList) out[out.length - 1] += "\n" + line;
			else out.push(line);
			out.inList = true;
			return;
		} else out.push(...blocksOf(el));
		out.inList = false;
	});
	flush();
	return out.filter(Boolean);
}

export function htmlToMarkdown(html) {
	if (!html || typeof DOMParser === "undefined") return "";
	const body = new DOMParser().parseFromString(html, "text/html").body;
	// Code-Editoren (VS Code) kopieren Zeilen mit festem Leerraum: Der Klartext trifft es genau.
	if (!body.querySelector(RICH) || body.querySelector("div[style*='white-space: pre;'],div[style*='white-space:pre;']")) return "";
	const md = blocksOf(body).join("\n\n");
	// Sicherheitsnetz: Fehlt merklich Text (Formeln und Knöpfe zählen nicht), lieber der Klartext.
	for (const el of body.querySelectorAll(SKIP + "," + FORMULA)) el.remove();
	return letters(md) >= letters(body.textContent) * 0.8 ? md : "";
}

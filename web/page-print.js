"use strict";
// Notiz drucken / als PDF speichern: Druckfenster mit dem Dokument aus dem Rust-Kern (`pagePrintHtml`,
// gleich in Android und iPad). Es schließt sich nach dem Drucken selbst und hat sichtbare Knöpfe
// (ohne sie hing man dort ohne Ausweg fest).
import { U } from "./util.js";
import { S } from "./state.js";
import { CORE } from "./rust-core.js";
import { DB } from "./db.js";
import { OPTIONAL_MODULE_URLS, OPTIONAL_MODULE_INTEGRITY } from "./optional-modules.js";

const verified = (url) => ` integrity="${OPTIONAL_MODULE_INTEGRITY[url]}" crossorigin="anonymous"`;
const { katexCss, mermaid } = OPTIONAL_MODULE_URLS;
const MATH_HEAD = `<link rel="stylesheet" href="${katexCss}"${verified(katexCss)}>`;
const DIAGRAM_HEAD = `<script src="${mermaid}"${verified(mermaid)}></script>`;

const BAR = `<style>.pdf-bar{position:fixed;top:10px;right:10px;display:flex;gap:8px}.pdf-bar button{font:13px -apple-system,"Segoe UI",sans-serif;padding:7px 12px;border:1px solid #ccc;border-radius:8px;background:#fff;color:#111;cursor:pointer}@media print{.pdf-bar{display:none}}</style>`
	+ `<div class="pdf-bar"><button onclick="window.print()">Drucken / PDF</button><button onclick="window.close()">Schließen</button></div>`;

function write(w, html) {
	w.document.open();
	w.document.write(html);
	w.document.close();
}

// Gespeicherte Bilder (`data-media`) mit Blob-Adressen versehen; fehlende meldet das Dokument selbst.
async function withMedia(html, urls) {
	const attr = / data-media="([^"]+)"/g;
	const sources = new Map();
	for (const [, id] of html.matchAll(attr)) {
		if (sources.has(id)) continue;
		const rec = await DB.getBlob(id);
		const buf = rec && (rec.buf || rec.data);
		sources.set(id, buf?.byteLength ? URL.createObjectURL(new Blob([buf], { type: rec.meta?.type || "application/octet-stream" })) : "");
	}
	urls.push(...[...sources.values()].filter(Boolean));
	return html.replace(attr, (_all, id) => ` src="${sources.get(id)}"`);
}

export async function printPage(pg) {
	const w = window.open("", "_blank");
	if (!w) { U.toast("Popup blockiert — bitte für diese Seite erlauben.", "error"); return; }
	write(w, '<!DOCTYPE html><html><body style="font:15px system-ui;padding:32px">PDF wird vorbereitet …</body></html>');
	const urls = [];
	try {
		const doc = CORE.pagePrintHtml(String(pg.icon || ""), pg.title || "", pg.content || "", MATH_HEAD, DIAGRAM_HEAD, (id) => S.pages[id]?.title);
		if (doc.includes(MATH_HEAD) && !(await U.ensureKatex())) throw new Error("KaTeX konnte nicht geladen werden.");
		write(w, (await withMedia(doc, urls)).replace("<body>", () => "<body>" + BAR));
		// KaTeX der App mitbenutzen; das Dokument setzt die Formeln, sobald es geladen ist.
		w.katex = window.katex;
		w.onafterprint = () => { try { w.close(); } catch { /* egal */ } };
		if (w.document.readyState !== "complete") await new Promise((done) => w.addEventListener("load", done, { once: true }));
		await w.printReady;
		w.focus();
		w.print();
	} catch (error) {
		try { w.close(); } catch { /* egal */ }
		U.toast("PDF konnte nicht vorbereitet werden: " + (error?.message || error), "error");
	} finally {
		urls.forEach((url) => URL.revokeObjectURL(url));
	}
}

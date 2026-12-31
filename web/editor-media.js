"use strict";

// Medien, Dateien, PDFs, Diagramme, Paste und Nachladen (Hydration) für den Block-Editor.
// Zustand von Host, Seite und Blockliste kommt über den übergebenen Getter/Setter-Kontext.

import { U } from "./util.js";
import { BUS } from "./event-bus.js";
import { DB } from "./db.js";
import { HEFT } from "./heft.js";
import { PDFS } from "./pdfs.js";
import { diagramLang, renderDiagram } from "./diagram.js";
import { LISTY, TEXTY, mimeFromName } from "./editor-markdown.js";
import { inlineHtml, splitFieldAtCaret, hydrateKatex, hydrateInlineMath, caretInfo, setCaret, caretAfterInline, visibleOffset, FIELD_SEL } from "./editor-inline.js";
import { htmlToMarkdown } from "./html-markdown.js";
import { codeHtml, fileViewHtml, fileErrorHtml, markShortColumns } from "./editor-html.js";

const LEGACY_BLOB_RE = /^blob:([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$/i;
const PASTE_MD_RE = /\n\s*\n|^(#{1,3}\s|[-*+]\s|\d+[.)]\s|>|\||\$\$|\\\[)/m;
const PDF_EXT_RE = /\.pdf$/i;
const PDF_QUOTE_RE = /^📄\s*(\*\*.*?\*\*|[^\n]+?\.pdf)\s*·/i;
const PDF_QUOTE_HINT_RE = /\.pdf\b|Seiten\b|\b(?:KB|MB)\b/i;

export function createEditorMedia(ctx) {
	const {
		getHost,
		getPageId,
		getBlocks,
		findBlock,
		findContext,
		fieldOf,
		focusBlock,
		mutate,
		command,
		render,
		parse,
		reportTyping,
		syncFieldToModel,
		settleTyping,
		uid,
	} = ctx;

	const esc = (t) => U.esc(String(t ?? ""));
	let previewTimer = 0;
	const diagramEdit = new Set(); // Diagramm-Blöcke mit offenem Code (nur Anzeige, nie gespeichert)

	function isPdfDuplicateBlock(b, pg) {
		if (!pg?.pdfId) return false;
		if (b.type === "file") {
			const s = String(b.src || "");
			if (s.includes(pg.pdfId)) return true;
			// Nur derselbe Name wie die Seite: Ein Teilstring (oder leerer Name „.pdf“) entfernte sonst
			// andere Dateien dieser Seite aus dem Modell, und das nächste Speichern löschte sie.
			const name = b.name ? b.name.replace(PDF_EXT_RE, "").trim().toLowerCase() : "";
			if (name && pg.title && pg.title.trim().toLowerCase() === name) return true;
		}
		if (b.type === "quote") {
			const txt = String(b.text || "").trim();
			if (PDF_QUOTE_RE.test(txt)) return true;
			if (txt.startsWith("📄") && txt.includes("·") && PDF_QUOTE_HINT_RE.test(txt)) return true;
		}
		return false;
	}

	async function hydrateImage(img) {
		const src = img.dataset.imgsrc;
		if (!src) return;
		img.dataset.hydrated = "1";
		const legacyId = LEGACY_BLOB_RE.exec(src)?.[1];
		if (!src.startsWith("img:") && !legacyId) {
			img.src = src;
			return;
		}
		// blob:<uuid> = Alt-Verweis aus der früheren "notion"-DB, DB.blobUrl liest ihn weiter.
		try {
			const alt = img._missingAlt ?? img.alt;
			const u = await DB.blobUrl(legacyId || src, "image/png");
			img._missingAlt = u ? null : alt;
			if (u) { img.src = u; img.alt = alt; }
			else img.alt = "Bild fehlt";
		} catch {
			img.alt = "Bild fehlt";
		}
	}

	async function hydrateFileBlock(fig) {
		if (fig.dataset.hydrated) return;
		fig.dataset.hydrated = "1";
		// data-owned: Der Teilbaum gehört ab jetzt dem Medien-Player; ein laufendes Video läuft
		// während Hintergrund-Renders weiter.
		fig.dataset.owned = "1";
		const src = fig.dataset.filesrc || "";
		const bid = fig.dataset.fileblk || "";
		const name = findBlock(bid)?.name || "";
		let url = src;
		let mime = mimeFromName(name) || mimeFromName(src);
		let isPdf = mime === "application/pdf" || (name && PDF_EXT_RE.test(name)) || (src && PDF_EXT_RE.test(src));
		if (src.startsWith("file:") || (!src.includes("/") && !src.startsWith("http"))) {
			try {
				const rec = await DB.getBlob(src);
				if (!rec) { fig._missing = true; fig.innerHTML = fileErrorHtml(`Datei fehlt: ${esc(name || src)}`); return; }
				mime = rec.meta?.type || mime;
				if (mime === "application/pdf" || (rec.meta && PDF_EXT_RE.test(rec.meta.name))) isPdf = true;
				if (!isPdf) {
					const u = await DB.blobUrl(src, mime);
					if (!u) { fig.innerHTML = fileErrorHtml(`Datei fehlt: ${esc(name || src)}`); return; }
					url = u;
				}
			} catch {
				fig.innerHTML = fileErrorHtml("Datei konnte nicht geladen werden");
				return;
			}
		}
		if (isPdf) mime = "application/pdf";
		fig.innerHTML = fileViewHtml(url, mime || "", name, bid, src);
		if (mime === "application/pdf") {
			const viewer = fig.querySelector(".pdf-viewer");
			if (viewer) PDFS.mountViewer(viewer, src, { title: name });
		}
	}

	// Der Sync lädt Dateien erst nach der Notiz: „fehlt“ gilt nur, bis er fertig ist.
	BUS.on("ui:files-arrived", () => {
		const host = getHost();
		if (!host?.isConnected) return;
		for (const el of host.querySelectorAll("[data-hydrated]")) {
			if (el._missingAlt == null && !el._missing) continue;
			delete el._missing;
			delete el.dataset.hydrated;
		}
		hydrate();
	});

	function hydrate() {
		const host = getHost();
		host.querySelectorAll("img[data-imgsrc]:not([data-hydrated])").forEach(hydrateImage);
		host.querySelectorAll(".blk-file[data-filesrc]:not([data-hydrated])").forEach(hydrateFileBlock);
		try { HEFT.hydrateEmbeds(host); } catch { /* optional */ }
		host.querySelectorAll(".blk-diagram[data-dgsrc]:not([data-hydrated])").forEach((el) => {
			el.dataset.hydrated = "1";
			renderDiagram(el, el.dataset.dglang, el.dataset.dgsrc);
		});
		host.querySelectorAll(".blk-mathview").forEach((el) => {
			hydrateKatex(el, String(el.dataset.mathsrc || el.textContent || ""), true);
		});
		hydrateInlineMath(host);
		host.querySelectorAll(".blk-table").forEach(markShortColumns);
	}

	function editDiagram(bid) {
		const b = findBlock(bid);
		if (!b) return;
		diagramEdit.add(bid);
		render();
		focusBlock(bid, String(b.text || "").length, "code");
	}

	function previewDiagram(bid) {
		const b = findBlock(bid);
		if (!b || !diagramLang(b.language)) return;
		clearTimeout(previewTimer);
		previewTimer = setTimeout(() => {
			const view = getHost()?.querySelector(`[data-bdiagram="${bid}"]`);
			if (view) renderDiagram(view, b.language, b.text);
		}, 350);
	}

	function rehighlight(bid) {
		const b = findBlock(bid);
		const el = fieldOf(bid, "code");
		if (b && el && document.activeElement !== el) el.innerHTML = codeHtml(b.text, b.language);
	}

	function handleCodeFocusout(code) {
		const bid = code.dataset.bcode;
		if (diagramLang(findBlock(bid)?.language)) {
			setTimeout(() => {
				if (code.closest(".blk-dgwrap")?.contains(document.activeElement)) return;
				diagramEdit.delete(bid);
				render();
			}, 0);
		} else {
			setTimeout(() => rehighlight(bid), 0);
		}
	}

	function pickFile(bid, accept) {
		const input = document.createElement("input");
		input.type = "file";
		if (accept) input.accept = accept;
		input.multiple = true;
		input.onchange = () => insertFiles(input.files, bid);
		input.click();
	}

	// EINE Funktion für ALLE Uploads: Bilder → Bildblock, alles andere → Dateiblock. Liefert die
	// neue ID, damit sich mehrere Dateien der Reihe nach anhängen.
	// Mehrere Dateien gehören zur Seite, auf der das Einfügen begann (Seitenwechsel beendet es).
	async function insertFiles(files, after) {
		const pid = getPageId();
		for (const file of [...(files || [])]) if (getPageId() === pid) after = await insertFileBlock(file, after);
	}

	async function insertFileBlock(file, afterBid) {
		const pid = getPageId();
		const isImg = (file.type || mimeFromName(file.name)).startsWith("image/");
		const isPdf = file.type === "application/pdf" || PDF_EXT_RE.test(file.name);
		const mime = file.type || (isPdf ? "application/pdf" : mimeFromName(file.name));
		const buf = await U.readAsBuffer(file);
		const blobId = (isImg ? "img:" : "file:") + uid();
		await DB.putBlob(blobId, buf, { type: mime, name: file.name });
		if (isPdf) {
			try {
				const { text, numPages } = await PDFS.extractText(buf.slice(0));
				if (text) await DB.putBlob(`pdftext:${blobId}`, new TextEncoder().encode(text).buffer, { name: `${file.name}.txt`, type: "text/plain", pages: numPages });
			} catch (e) {
				console.warn("PDF-Textextraktion fehlgeschlagen:", e);
			}
		}
		// Während des Einlesens (große PDFs) die Seite gewechselt: nicht in die falsche Seite schreiben.
		if (getPageId() !== pid) {
			U.toast(`„${file.name}“ nicht eingefügt – Seite wurde gewechselt`, "error");
			return null;
		}
		const nb = isImg
			? { id: uid(), type: "image", src: blobId, alt: file.name.replace(/\.[a-z0-9]+$/i, "") }
			: { id: uid(), type: "file", src: blobId, name: file.name };
		if (!afterBid || !command({ op: "insert", id: afterBid, block: nb }, false)) mutate(() => { getBlocks().push(nb); });
		return nb.id;
	}

	function downloadFile(bid) {
		const b = findBlock(bid);
		if (b && String(b.src || "").startsWith("file:")) {
			DB.getBlob(b.src).then((rec) => {
				if (rec) U.downloadBlob(b.name || "Datei", new Blob([rec.buf || rec.data], { type: rec.meta?.type || "" }));
				else U.toast("Datei nicht gefunden", "error");
			});
		} else if (b?.src) {
			window.open(b.src, "_blank", "noopener");
		}
	}

	// Formatierten Text ohne Absätze in die Zeile einfügen.
	function pasteInline(field, block, md) {
		const { vor, nach } = splitFieldAtCaret(field, block.text);
		const next = vor + md + nach;
		mutate(() => { block.text = next; });
		field.innerHTML = inlineHtml(next);
		hydrateInlineMath(field);
		setCaret(field, ...visibleOffset(next, vor.length + md.length));
		caretAfterInline(field);
	}

	async function handlePaste(e) {
		const field = e.target.closest?.(FIELD_SEL);
		// Alle eingefügten Dateien der Reihe nach (vorher nur die erste).
		const files = [...(e.clipboardData?.items || [])].filter((item) => item.kind === "file").map((item) => item.getAsFile()).filter(Boolean);
		if (files.length && !(field && U.isRichTextPaste(e.clipboardData))) {
			e.preventDefault();
			await insertFiles(files, caretInfo()?.bid);
			return;
		}
		if (!field) return;
		e.preventDefault();
		const plain = e.clipboardData.getData("text/plain") || "";
		// Nur in Textblöcken: Code, Tabellenzellen und Titel bekommen Klartext.
		const rich = field.dataset.btext ? htmlToMarkdown(e.clipboardData.getData("text/html")) : "";
		const text = rich || plain;
		if (!text) return;
		const c = field.dataset.btext && findContext(field.dataset.btext);
		if (c && rich) {
			// Eine einzelne Überschrift oder ein Listenpunkt mitten im Satz bleibt Text in der Zeile.
			const [only, more] = parse(rich);
			if (!more && !rich.includes("\n") && TEXTY[only?.type] && (only.type === "p" || String(c.block.text || "").trim())) {
				pasteInline(field, c.block, only.text);
				return;
			}
		}
		if (c && (rich || (PASTE_MD_RE.test(text) && text.includes("\n")))) {
			const pasted = parse(text);
			const teile = splitFieldAtCaret(field, c.block.text);
			const last = pasted[pasted.length - 1];
			if (teile.nach) {
				pasted.push(LISTY[c.block.type]
					? { id: uid(), type: c.block.type, indent: c.block.indent || 0, text: teile.nach, ...(c.block.type === "todo" ? { checked: false } : {}) }
					: { id: uid(), type: "p", text: teile.nach });
			}
			field.innerHTML = inlineHtml(teile.vor);
			hydrateInlineMath(field);
			mutate(() => {
				c.block.text = teile.vor;
				c.list.splice(c.index + 1, 0, ...pasted);
				// Ein leerer Absatz macht dem Eingefügten Platz, ein leerer Listenpunkt nur einer Liste.
				if (!teile.vor.trim() && (c.block.type === "p" || (LISTY[c.block.type] && LISTY[pasted[0]?.type]))) c.list.splice(c.index, 1);
			});
			if (last) focusBlock(last.id, null);
			return;
		}
		// Einfügen ist ein eigener Schritt, nicht Teil des Tippens davor oder danach. Gemeldet wird es
		// im input-Handler; insertText hält den Caret korrekt.
		settleTyping();
		document.execCommand("insertText", false, text);
		reportTyping(syncFieldToModel(field));
		settleTyping();
	}

	return {
		diagramEdit,
		isPdfDuplicateBlock,
		hydrate,
		editDiagram,
		previewDiagram,
		handleCodeFocusout,
		pickFile,
		insertFiles,
		downloadFile,
		handlePaste,
	};
}

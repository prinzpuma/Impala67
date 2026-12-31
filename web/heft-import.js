"use strict";

import { S } from "./state.js";
import { U } from "./util.js";
import { UI } from "./ui.js";
import { PDFS } from "./pdfs.js";
import { insertAt } from "./heft-pages-core.js";
import { PAGE_W, PAGE_H, emptyHeftPage, backgroundFit, pageHeight } from "./heft-document-core.js";
import { SCAN_OUT_MAX_EDGE, SCAN_JPEG_QUALITY } from "./heft-scan-pixels.js";
import { cleanOcrText } from "./scan-ocr.js";

// heft-import.js — Datei-, Bild- und PDF-Import sowie Dialoge für Hefte

const PDF_PAGE_MAX_EDGE = 2400;
const PDF_JPEG_QUALITY = 0.82;

export function filePick({ accept = "image/*", multiple = false, capture = false } = {}, cb) {
	const inp = Object.assign(document.createElement("input"), { type: "file", accept, multiple });
	if (capture) inp.setAttribute("capture", "environment"); // öffnet auf Tablets/Handys direkt die Kamera
	inp.onchange = () => {
		const files = Array.from(inp.files || []);
		if (files.length) cb(multiple ? files : files[0]);
	};
	inp.click();
}

export const pickImage = (capture, cb) => filePick({ capture }, cb);

export const niceBytes = (bytes) =>
	bytes < 1024 * 1024
		? Math.max(1, Math.round(bytes / 1024)) + " KB"
		: (bytes / 1024 / 1024).toLocaleString("de-DE", { maximumFractionDigits: 1 }) + " MB";

// Import-/Export-Dialog der Hefte (UI.dialog). body und actions sind fertiges HTML.
export function transferOverlay(title, subtitle, body, actions) {
	const o = U.el("overlay");
	if (!o) return null;
	UI.openDialog(o, { title, hint: subtitle, size: "", cls: "heft-transfer", focus: false, body: body + '<div class="modal-actions">' + actions + "</div>" });
	return o;
}

export function closeTransferOverlay() {
	U.closeOverlay();
}

export function fileToImageData(f, maxDim, mime = "image/jpeg", quality = 0.86) {
	return new Promise((resolve, reject) => {
		const r = new FileReader();
		r.onerror = () => reject(new Error("Datei lesen fehlgeschlagen"));
		r.onload = () => {
			const img = new Image();
			img.onload = () => {
				let w = img.naturalWidth, h = img.naturalHeight;
				const k = Math.min(1, maxDim / Math.max(w, h));
				w = Math.max(1, Math.round(w * k));
				h = Math.max(1, Math.round(h * k));
				const c = document.createElement("canvas");
				c.width = w;
				c.height = h;
				const x = c.getContext("2d");
				x.fillStyle = "#fff";
				x.fillRect(0, 0, w, h);
				x.drawImage(img, 0, 0, w, h);
				resolve({ src: mime === "image/png" ? c.toDataURL("image/png") : c.toDataURL(mime, quality), w, h });
			};
			img.onerror = () => reject(new Error("Bild dekodieren fehlgeschlagen"));
			img.src = r.result;
		};
		r.readAsDataURL(f);
	});
}

// Neue Heftseite mit dem Bild als Seitenhintergrund (PDF-Seite, Scan, Bild): Die Seite übernimmt
// das Format des Bildes (Querformat, Letter …), das Bild füllt sie (kein Element, liegt fest).
export function imagePage(im, paper, {
	blobRef = (src) => src,
	newPage = (p) => emptyHeftPage(U.uid(), p)
} = {}) {
	const pg = newPage(paper || "blank");
	const fit = backgroundFit(im.w, im.h);
	if (fit.height !== PAGE_H) pg.h = fit.height;
	pg.bg = {
		id: U.uid(),
		ref: im.ref || blobRef(im.src),
		x: fit.x,
		y: fit.y,
		w: fit.w,
		h: fit.h,
		...(im.scan ? { scan: true } : {}),
		...(im.ocr ? { ocr: im.ocr } : {})
	};
	return pg;
}

export async function insertImageFile(f, {
	getPage,
	getIdx,
	blobRef = (src) => src,
	recordEdit,
	onInserted,
	toast = U.toast
} = {}) {
	try {
		// Seite erst nach dem Einlesen holen: Ein Sync dazwischen ersetzt das Dokument.
		const im = await fileToImageData(f, 1400);
		const pg = typeof getPage === "function" ? getPage() : getPage;
		if (!pg) return null;
		const pageW = PAGE_W, pageH = pageHeight(pg);
		const pageIdx = typeof getIdx === "function" ? getIdx() : getIdx;
		const k = Math.min((pageW * 0.7) / im.w, (pageH * 0.7) / im.h, 1);
		const ref = im.ref || blobRef(im.src);
		const img = {
			id: U.uid(),
			ref,
			x: (pageW - im.w * k) / 2,
			y: (pageH - im.h * k) / 2,
			w: im.w * k,
			h: im.h * k
		};
		(pg.images || (pg.images = [])).push(img);
		if (recordEdit) recordEdit(pageIdx, {}, { images: [img] });
		if (onInserted) onInserted({ img, pageIdx });
		return img;
	} catch (e) {
		console.warn("Heft: Bild einfügen fehlgeschlagen", e);
		if (toast) toast("Bild konnte nicht eingefügt werden", "error");
		return null;
	}
}

export async function importPdf(f, at, targetDoc, {
	blobRef,
	newPage,
	pdfs = PDFS,
	toast = U.toast
} = {}) {
	try {
		await pdfs.ensureLoaded();
	} catch (e) {
		// Abbrechen statt weiterlaufen: Sonst meldete der Dialog „Import abgeschlossen“ ohne eine Seite.
		throw new Error("PDF-Engine konnte nicht geladen werden: " + ((e && e.message) || e));
	}
	const pdf = await pdfs.openDocument(await f.arrayBuffer());
	try {
		for (let i = 1; i <= pdf.numPages; i++) {
			const p = await pdf.getPage(i);
			// Gleiche Auflösung und Qualität wie der Scanner: früher Faktor 3 bei Qualität 0.92,
			// eine Scan-PDF wurde dadurch im Heft rund viermal so groß wie das Original.
			const base = p.getViewport({ scale: 1 });
			const vp = p.getViewport({ scale: Math.min(4, PDF_PAGE_MAX_EDGE / Math.max(base.width, base.height)) });
			const c = document.createElement("canvas");
			c.width = Math.round(vp.width);
			c.height = Math.round(vp.height);
			const cx = c.getContext("2d");
			cx.fillStyle = "#fff";
			cx.fillRect(0, 0, c.width, c.height);
			// intent "print": ohne requestAnimationFrame rendern, sonst hängt der Import in einem
			// Hintergrund-Tab (MCP, zweites Fenster) – dort feuert rAF nicht.
			await p.render({ canvasContext: cx, viewport: vp, intent: "print" }).promise;

			// Eingebetteten Text direkt übernehmen: die Seite braucht dann keine Texterkennung (Tesseract).
			const text = cleanOcrText((await p.getTextContent()).items.map((it) => it.str + (it.hasEOL ? "\n" : " ")).join(""));
			const ocr = text.length >= 20 ? text : undefined;
			const pg = imagePage(
				{ src: c.toDataURL("image/jpeg", PDF_JPEG_QUALITY), w: c.width, h: c.height, ocr },
				"blank",
				{ blobRef, newPage }
			);
			if (ocr) pg.ocrText = ocr;
			// Fläche (bis 16 MB je Seite) und Seitendaten sofort freigeben: Safari begrenzt den Speicher
			// aller Canvases, bei langen PDFs sammelten sie sich sonst bis zur nächsten Aufräumrunde.
			c.width = c.height = 0;
			p.cleanup?.();
			targetDoc.pages.splice(at, 0, pg);
			at++;
		}
	} finally {
		Promise.resolve(pdf.destroy?.()).catch(() => {});
	}
	return at;
}

const isBlankPage = (pg) => !pg.bg && !(pg.strokes || []).length && !(pg.texts || []).length && !(pg.images || []).length;

export async function importFilesIntoHeft(targetId, files, position, onStatus, {
	getActiveDoc = () => null,
	getActivePid = () => null,
	getActiveIdx = () => 0,
	loadDoc,
	persistDoc,
	rebuildScroll,
	go,
	recordOps,
	blobRef,
	newPage,
	pdfs = PDFS,
	toast = U.toast
} = {}) {
	const activeOf = (v) => (typeof v === "function" ? v() : v);
	const openDoc = async () => {
		const active = targetId === activeOf(getActivePid) ? activeOf(getActiveDoc) : null;
		const doc = active || (loadDoc ? await loadDoc(targetId) : null);
		if (!doc) throw new Error("Ziel-Heft konnte nicht geöffnet werden.");
		return doc;
	};
	const before = await openDoc();
	const current = targetId === activeOf(getActivePid) ? activeOf(getActiveIdx) : Math.max(0, before.pages.length - 1);
	// Zahl = fester Einfügeindex (MCP), sonst relativ zur aktuellen Seite ("start", "after", …).
	let at = Number.isInteger(position)
		? Math.max(0, Math.min(position, before.pages.length))
		: insertAt(position, current, before.pages.length);
	const nextId = before.pages[at]?.id;
	const fresh = { pages: [] };
	for (const f of files) {
		if (onStatus) onStatus("Importiere " + f.name + " …");
		const isPdf = f.type === "application/pdf" || /\.pdf$/i.test(f.name);
		if (isPdf) {
			await importPdf(f, fresh.pages.length, fresh, { blobRef, newPage, pdfs, toast });
		} else if (f.type.startsWith("image/") || /\.(png|jpe?g|webp|gif)$/i.test(f.name)) {
			const im = await fileToImageData(f, 1600);
			fresh.pages.push(imagePage(im, "blank", { blobRef, newPage }));
		}
	}
	// Erst jetzt einsetzen, in den AKTUELLEN Stand: Ein großes PDF braucht Minuten. Kam währenddessen
	// ein Sync an, hätte das Speichern des alten Stands dessen Striche und Seiten wieder gelöscht.
	const targetDoc = await openDoc();
	const nextIdx = nextId ? targetDoc.pages.findIndex((pg) => pg.id === nextId) : targetDoc.pages.length;
	at = nextIdx >= 0 ? nextIdx : Math.min(at, targetDoc.pages.length);
	// Neues Heft (nur eine leere Seite): die Vorlagen ersetzen diese Seite statt sie stehen zu lassen.
	const replaceBlank = fresh.pages.length && targetDoc.pages.length === 1 && isBlankPage(targetDoc.pages[0]);
	if (replaceBlank) at = 0;
	// Rückgängig nimmt den Import zurück, nicht den letzten Strich davor.
	if (recordOps && fresh.pages.length && targetId === activeOf(getActivePid) && activeOf(getActiveDoc) === targetDoc) {
		const blank = replaceBlank ? targetDoc.pages[0] : null;
		recordOps(blank ? [blank] : [], [
			...fresh.pages.map((pg, k) => ({ t: "pg+", at: at + k, page: { id: pg.id } })),
			...(blank ? [{ t: "pg-", p: blank.id }] : []),
		]);
	}
	targetDoc.pages.splice(at, replaceBlank ? 1 : 0, ...fresh.pages);
	at += fresh.pages.length;
	if (persistDoc) await persistDoc(targetId, targetDoc);
	if (targetId === activeOf(getActivePid) && activeOf(getActiveDoc) === targetDoc) {
		if (rebuildScroll) rebuildScroll();
		if (go) go(Math.max(0, at - 1));
	}
	return at;
}

export function openImportDialog(files, initialHeftId, {
	importFiles,
	getActivePid = () => null,
	pages = (S && S.pages) || {},
	pdfs = PDFS,
	toast = U.toast,
	transferOverlay: makeOverlay = transferOverlay,
	closeTransferOverlay: hideOverlay = closeTransferOverlay,
	...importOpts
} = {}) {
	files = Array.from(files || []).filter(Boolean);
	if (!files.length) return null;
	const resolvedInitialId = initialHeftId !== undefined
		? initialHeftId
		: (typeof getActivePid === "function" ? getActivePid() : getActivePid);
	const onlyPdfs = files.every((f) => f.type === "application/pdf" || /\.pdf$/i.test(f.name));
	const hefts = Object.values(pages || {}).filter((pg) => pg && !pg.trashed && pg.kind === "heft");
	const destinations =
		(onlyPdfs ? '<option value="notes">Als neue Notiz-Seite(n)</option>' : "") +
		hefts
			.map((pg) => '<option value="heft:' + U.esc(pg.id) + '"' + (pg.id === resolvedInitialId ? ' selected' : '') + '>' + U.esc(pg.title || "Heft") + '</option>')
			.join("");
	const rows = files
		.map((f) => '<div class="heft-transfer-file"><span>' + (f.type === "application/pdf" || /\.pdf$/i.test(f.name) ? "PDF" : "IMG") + '</span><div><b>' + U.esc(f.name) + '</b><small>' + niceBytes(f.size || 0) + '</small></div></div>')
		.join("");
	const body =
		'<div class="heft-transfer-files">' + rows + '</div><label class="field"><span>Ort</span><select id="heftImportTarget">' + destinations + '</select></label>' +
		'<label class="field" id="heftImportPositionWrap"><span>Einfügen</span><select id="heftImportPosition"><option value="after">Nach der aktuellen Seite</option><option value="before">Vor der aktuellen Seite</option><option value="start">Am Anfang</option><option value="end">Am Ende</option></select></label>' +
		'<p class="hint">PDF-Seiten werden als unveränderliche Heftseiten eingefügt. Als Notiz entsteht pro PDF eine eigene Seite mit durchsuchbarem Inhalt.</p>';
	const o = makeOverlay(
		"In Impala67 importieren",
		files.length + (files.length === 1 ? " Datei" : " Dateien") + " ausgewählt",
		body,
		'<button type="button" data-hetransfercancel="1">Abbrechen</button><button type="button" class="primary" data-hetransferimport="1">Importieren</button>'
	);
	if (!o) return null;
	const target = o.querySelector("#heftImportTarget");
	const positionWrap = o.querySelector("#heftImportPositionWrap");
	const syncTarget = () => { if (positionWrap) positionWrap.hidden = target.value === "notes"; };
	if (target) {
		target.addEventListener("change", syncTarget);
		syncTarget();
	}
	const cancelBtn = o.querySelector("[data-hetransfercancel]");
	if (cancelBtn) cancelBtn.addEventListener("click", hideOverlay);
	const closeBtn = o.querySelector("#btnCloseOverlay");
	if (closeBtn) closeBtn.addEventListener("click", hideOverlay);

	const importBtn = o.querySelector("[data-hetransferimport]");
	if (importBtn) {
		importBtn.addEventListener("click", async (e) => {
			const button = e.currentTarget, label = button.textContent;
			button.disabled = true;
			button.textContent = "Importiere …";
			try {
				if (target && target.value === "notes") {
					for (const file of files) await pdfs.ingest(file, (message) => { button.textContent = message; });
				} else {
					const targetId = target ? target.value.replace(/^heft:/, "") : "";
					const position = o.querySelector("#heftImportPosition") ? o.querySelector("#heftImportPosition").value : "after";
					if (importFiles) {
						await importFiles(targetId, files, position, (message) => { button.textContent = message; });
					} else {
						await importFilesIntoHeft(targetId, files, position, (message) => { button.textContent = message; }, {
							getActivePid,
							toast,
							pdfs,
							...importOpts
						});
					}
				}
				hideOverlay();
				if (toast) toast("Import abgeschlossen", "success");
			} catch (error) {
				button.disabled = false;
				button.textContent = label;
				if (toast) toast("Import fehlgeschlagen: " + ((error && error.message) || error), "error");
			}
		});
	}
	return o;
}

export function importFiles({
	pickFiles = filePick,
	openDialog = openImportDialog,
	getPid = () => null
} = {}) {
	pickFiles({ accept: "image/*,application/pdf", multiple: true }, (files) => {
		const initialId = typeof getPid === "function" ? getPid() : getPid;
		if (openDialog) openDialog(files, initialId);
	});
}

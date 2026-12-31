"use strict";

// Heft: Bedienung – Klicks in Leiste und Menüs, Tastatur, Textfeld-Editor, Seiten anlegen/löschen,
// Lasso duplizieren/löschen, Import, Scanner und Export.

import { S } from "./state.js";
import { U } from "./util.js";
import { PDFS } from "./pdfs.js";
import { canDeletePages } from "./heft-pages-core.js";
import { emptyHeftPage, pageImages, pageHeight, PAGE_W } from "./heft-document-core.js";
import { blobRef, encodeDoc, writeSnapshot } from "./heft-storage.js";
import {
	duplicateLassoStrokes, deleteLassoStrokes,
	copyLassoSelection, cutLassoSelection, pasteLassoClipboard, recolorLassoSelection,
} from "./heft-lasso.js";
import { selectedShape, duplicateShape } from "./heft-shape.js";
import { saveToolPrefs as persistToolPrefs } from "./heft-tools.js";
import { exportName, pdfBlob as exportPdfBlob, imageFiles as exportImageFiles, exportPdf as runExportPdf, deliverExport, openExportDialog as renderExportDialog } from "./heft-export.js";
import { filePick, pickImage, transferOverlay, closeTransferOverlay, fileToImageData, imagePage as createImagePage, insertImageFile as runInsertImageFile, importFilesIntoHeft as runImportFilesIntoHeft, openImportDialog as renderImportDialog, importFiles as runImportFiles } from "./heft-import.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { BUS } from "./event-bus.js";
import { toggleSidebar } from "./sidebar-toggle.js";

export function createHeftActions(st, fx) {
	let inlineEd = null;
	function saveToolPrefs() { persistToolPrefs({ color: st.color, size: st.size, onlyPen: st.onlyPen, eraserSize: st.eraserSize, eraserMode: st.eraserMode, pens: st.pens, penSlot: st.penSlot }); }
	let holdTool = null, holdTimer = 0, suppressEraserClick = false;
	const newPage = (paper) => emptyHeftPage(U.uid(), paper);

	function openTextEditor(pi, px, py, txt) {
		closeTextEditor(true);
		const slot = st.host && st.host.querySelectorAll(".heft-page-slot")[pi];
		const cvEl = slot && slot.querySelector("canvas");
		const pg = st.doc && st.doc.pages[pi];
		if (!cvEl || !pg) return;
		// Layout-Breite ohne Zoom: Das Feld liegt im Seiten-Slot, den .heft-pages schon skaliert.
		const k = cvEl.offsetWidth / PAGE_W;
		const fs = txt && txt.size ? txt.size : 30;
		const w = txt ? txt.w : Math.max(240, Math.min(420, PAGE_W - px - 40));
		const ta = document.createElement("textarea");
		ta.className = "heft-text-editor";
		ta.value = txt ? txt.text : "";
		ta.style.left = ((txt ? txt.x : px) * k + cvEl.offsetLeft) + "px";
		ta.style.top = ((txt ? txt.y : py) * k + cvEl.offsetTop) + "px";
		ta.style.width = Math.max(80, w * k) + "px";
		ta.style.font = "500 " + (fs * k) + "px ui-rounded, 'Segoe Print', sans-serif";
		ta.style.lineHeight = String(fx.TEXT_LH);
		ta.style.color = txt ? (txt.color || "#1c1c1e") : st.color;
		slot.appendChild(ta);
		inlineEd = { ta, pageId: pg.id, txt, x: px, y: py };
		if (txt) { st.editingTxtId = txt.id; fx.redrawPage(pi); }
		const fit = () => { ta.style.height = "auto"; ta.style.height = ta.scrollHeight + "px"; };
		fit();
		ta.addEventListener("input", fit);
		ta.addEventListener("pointerdown", (ev) => ev.stopPropagation());
		ta.addEventListener("keydown", (ev) => {
			ev.stopPropagation();
			if (ev.key === "Escape") { ev.preventDefault(); closeTextEditor(false); }
			else if (ev.key === "Enter" && !ev.shiftKey) { ev.preventDefault(); closeTextEditor(true); }
		});
		const openedAt = Date.now();
		ta.addEventListener("blur", () => {
			// Touch-Schutz: Viewport-Resize beim Hochfahren der Bildschirmtastatur (iPad/Android)
			// löst kurzfristig ein blur-Event aus; erst nach Initialisierungsphase schließen.
			if (Date.now() - openedAt < 350) return;
			closeTextEditor(true);
		});
		ta.focus({ preventScroll: true });
		// Liegt das Feld außerhalb des Bilds, fährt die Ansicht hin.
		const vp = fx.viewport(), left = slot.offsetLeft + ta.offsetLeft, top = slot.offsetTop + ta.offsetTop;
		if (!vp) return;
		const vw = vp.width / fx.view.k, vh = vp.height / fx.view.k;
		const seenX = left >= fx.view.x && left + 60 <= fx.view.x + vw, seenY = top >= fx.view.y && top + 60 <= fx.view.y + vh;
		if (!seenX || !seenY) fx.animateTo(seenX ? fx.view.x : left - vw * 0.1, seenY ? fx.view.y : top - vh * 0.3, fx.view.k, 250);
	}
	const textEditorOpen = () => !!inlineEd;
	// Lasso, Laser und Radierer greifen keine Bilder und Textfelder: Neues wäre ausgewählt, aber nicht zu bewegen.
	function toPickTool() { if (["lasso", "laser", "eraser"].includes(st.tool)) { st.tool = "pen"; st.lassoSel = null; } }
	function closeTextEditor(commit) {
		if (!inlineEd) return;
		const { ta, pageId, txt, x: px, y: py } = inlineEd;
		inlineEd = null;
		const val = String(ta.value || "");
		ta.remove();
		// Seite per ID: Ein Sync während des Tippens kann davor Seiten eingefügt oder gelöscht haben.
		const pi = st.doc ? st.doc.pages.findIndex((page) => page.id === pageId) : -1;
		const pg = pi >= 0 ? st.doc.pages[pi] : null;
		st.editingTxtId = null;
		if (!pg) return;
		const body = val.replace(/\s+$/, "");
		// Per ID: Ein Import während des Tippens kann das Dokument neu aufgebaut haben.
		const cur = txt ? fx.textsOf(pg).find((t2) => t2.id === txt.id) : null;
		if (commit && cur && body.trim() && body !== cur.text) {
			const prev = { ...cur };
			cur.text = body; fx.recordEdit(pi, { texts: [prev] }, { texts: [cur] }); fx.scheduleSave(pageId);
		} else if (commit && cur && !body.trim()) {
			pg.texts = fx.textsOf(pg).filter((t2) => t2.id !== cur.id);
			fx.recordEdit(pi, { texts: [cur] });
			if (st.sel && st.sel.txtId === cur.id) st.sel = null;
			fx.scheduleSave(pageId);
		} else if (commit && !txt && body.trim()) {
			const t = { id: U.uid(), text: body, x: px, y: py, w: Math.max(240, Math.min(420, PAGE_W - px - 40)), h: 60, size: 30, color: st.color };
			fx.textsOf(pg).push(t);
			fx.recordEdit(pi, {}, { texts: [t] });
			toPickTool();
			st.sel = { pageIdx: pi, txtId: t.id, tapAt: 0 };
			fx.scheduleSave(pageId);
		}
		fx.redrawPage(pi); fx.renderThumb(pi); fx.updateChrome();
	}
	// Die ausgewählte Form als Auswahl für die gemeinsame Leiste (Kopieren, Duplizieren, Farbe, Löschen).
	const shapeSelection = () => { const s = selectedShape(st); return s && { pageIdx: st.sel.pageIdx, strokes: [s] }; };
	const activeSelection = () => shapeSelection() || st.lassoSel;
	function clearShape() {
		const spi = st.sel.pageIdx;
		st.sel = null; st.lassoRecolorOpen = false; fx.redrawPage(spi); fx.updateChrome();
	}
	function copyLasso() {
		const clip = copyLassoSelection(activeSelection(), st.doc);
		if (!clip) return;
		st.clipboard = clip;
		st.lassoRecolorOpen = false;
		fx.updateChrome();
	}
	function cutLasso() {
		const shape = shapeSelection();
		const target = shape || st.lassoSel;
		if (!target) return;
		const { pageIdx, clipboard } = cutLassoSelection(target, st.doc, fx.recordEdit);
		if (clipboard) st.clipboard = clipboard;
		st.lassoRecolorOpen = false;
		if (shape) { st.sel = null; st.tool = "lasso"; }
		else st.lassoSel = null;
		if (pageIdx == null) { fx.updateChrome(); return; }
		fx.refresh(pageIdx);
	}
	function pasteLasso() {
		if (!st.clipboard || !st.doc) return;
		const next = pasteLassoClipboard(st.clipboard, st.doc, st.idx, fx.recordEdit);
		if (!next) return;
		st.tool = "lasso";
		st.sel = null;
		st.lassoRecolorOpen = false;
		st.lassoSel = next;
		fx.refresh(next.pageIdx);
	}
	function recolorLasso(color) {
		const pi = recolorLassoSelection(activeSelection(), st.doc, color, fx.recordEdit);
		st.lassoRecolorOpen = false;
		if (pi == null) { fx.updateChrome(); return; }
		fx.refresh(pi);
	}
	function duplicateLassoSelection() {
		const shape = shapeSelection();
		if (shape) {
			const pg = st.doc.pages[shape.pageIdx], copy = duplicateShape(shape.strokes[0], pg);
			pg.strokes.push(copy);
			fx.recordEdit(shape.pageIdx, {}, { strokes: [copy] });
			st.sel = { pageIdx: shape.pageIdx, shapeId: copy.id };
			fx.refresh(shape.pageIdx);
			return;
		}
		const next = duplicateLassoStrokes(st.lassoSel, st.doc, fx.recordEdit);
		if (!next) return;
		st.lassoSel = next;
		fx.scheduleSave(st.doc.pages[next.pageIdx]?.id); fx.redrawPage(st.lassoSel.pageIdx); fx.renderThumb(st.lassoSel.pageIdx); fx.updateChrome();
	}

	function deleteLassoSelection() {
		const shape = shapeSelection();
		st.lassoRecolorOpen = false;
		if (shape) {
			deleteLassoStrokes(shape, st.doc, fx.recordEdit);
			st.sel = null; fx.refresh(shape.pageIdx);
			return;
		}
		const lpi = deleteLassoStrokes(st.lassoSel, st.doc, fx.recordEdit);
		if (lpi == null) { st.lassoSel = null; fx.updateChrome(); return; }
		st.lassoSel = null;
		fx.refresh(lpi);
	}
	function insertIndex() {
		if (!st.doc) return 0;
		return st.insertPos === "before" ? st.idx : st.insertPos === "last" ? st.doc.pages.length : st.idx + 1;
	}
	function go(i) {
		if (!st.doc) return;
		st.idx = Math.max(0, Math.min(st.doc.pages.length - 1, i));

		if (fx.cancelDrawing) fx.cancelDrawing();
		else st.drawing = null;
		const slot = st.host && st.host.querySelectorAll(".heft-page-slot")[st.idx];
		const vpGo = fx.viewport();
		if (slot && vpGo) fx.animateTo(fx.view.x, slot.offsetTop + slot.offsetHeight / 2 - (vpGo.height / fx.view.k) / 2, fx.view.k, 320);
		fx.updateChrome();
		fx.rememberPos();
	}
	function addPageAt(paper, pageObj) {
		const at = insertIndex();
		const pg = pageObj || newPage(paper || (fx.page() ? fx.page().paper : "lined"));
		fx.recordOps([], [{ t: "pg+", at, page: { id: pg.id } }]);
		st.doc.pages.splice(at, 0, pg);
		st.sel = null;
		fx.scheduleSave(); fx.rebuildScroll(); go(at);
	}
	// Bestätigung über den In-App-Dialog: natives confirm() kann Chrome lautlos mit false
	// beantworten (unterdrückte Dialoge, App-Fenster) — der Klick tat dann scheinbar nichts.
	const confirmDelete = (msg) => U.confirm(msg, { title: "Löschen", ok: "Löschen", danger: true });
	async function deletePageAt(i) {
		if (!st.doc || st.doc.pages.length <= 1 || !st.doc.pages[i]) return;
		const pg = st.doc.pages[i];
		const hasContent = (pg.strokes && pg.strokes.length) || pageImages(pg).length || (pg.texts && pg.texts.length);
		if (hasContent && !(await confirmDelete("Diese Heftseite wirklich löschen?"))) return;
		if (st.doc.pages[i] !== pg) return; // während des Dialogs geändert (z. B. Sync)
		const beforePages = st.doc.pages.map((p) => (p === pg ? p : { id: p.id }));
		fx.recordOps(beforePages, [{ t: "pg-", p: pg.id }]);
		st.doc.pages.splice(i, 1);
		st.sel = null; st.lassoSel = null;
		fx.scheduleSave(); fx.rebuildScroll(); go(Math.min(i, st.doc.pages.length - 1));
	}
	async function deleteSelectedPages() {
		if (!st.doc || !st.exportSel || !canDeletePages(st.doc.pages.length, st.exportSel.size)) return;
		const chosen = [...st.exportSel].sort((a, b) => b - a);
		const chosenIds = chosen.map((i) => st.doc.pages[i] && st.doc.pages[i].id);
		if (!(await confirmDelete(chosen.length + (chosen.length === 1 ? " ausgewählte Seite" : " ausgewählte Seiten") + " wirklich löschen?"))) return;
		// Während des Dialogs kann der Sync das Dokument ersetzt haben — dann nicht blind per Index löschen.
		if (!st.doc || chosen.some((i, k) => !st.doc.pages[i] || st.doc.pages[i].id !== chosenIds[k])) { if (U.toast) U.toast("Heft wurde inzwischen geändert — bitte Auswahl prüfen", "error"); return; }
		try { await writeSnapshot(st.pid, encodeDoc(st.doc), st.doc.pages.length); } catch (e) { console.warn("Heft: Sicherung vor Löschen fehlgeschlagen", e); }
		const chosenSet = new Set(chosenIds);
		const beforePages = st.doc.pages.map((p) => (chosenSet.has(p.id) ? p : { id: p.id }));
		fx.recordOps(beforePages, chosenIds.map((id) => ({ t: "pg-", p: id })));
		const currentId = fx.page() && fx.page().id;
		for (let i = st.doc.pages.length - 1; i >= 0; i--) if (chosenSet.has(st.doc.pages[i].id)) st.doc.pages.splice(i, 1);
		st.idx = st.doc.pages.findIndex((pg) => pg.id === currentId);
		if (st.idx < 0) st.idx = Math.min(chosen[chosen.length - 1] || 0, st.doc.pages.length - 1);
		if (st.exportSel) st.exportSel = new Set(); // Popup kann während des Dialogs geschlossen worden sein
		st.sel = null; st.lassoSel = null;
		fx.scheduleSave(); fx.rebuildScroll(); fx.refreshPagesPop(); go(st.idx);
		if (U.toast) U.toast(chosen.length + " Seite(n) gelöscht · über Verlauf wiederherstellbar", "success");
	}

	// Import-, Datei- und Bildverarbeitung (ausgelagert in heft-import.js)
	const imagePage = (im, paper) => createImagePage(im, paper, { blobRef, newPage });

	async function importFilesIntoHeft(targetId, files, position, onStatus) {
		return runImportFilesIntoHeft(targetId, files, position, onStatus, {
			getActiveDoc: () => st.doc,
			getActivePid: () => st.pid,
			getActiveIdx: () => st.idx,
			loadDoc: fx.load,
			persistDoc: fx.persistDoc,
			rebuildScroll: fx.rebuildScroll,
			go,
			recordOps: fx.recordOps,
			blobRef,
			newPage,
			pdfs: PDFS,
			toast: U.toast
		});
	}

	function openImportDialog(files, initialHeftId = st.pid) {
		return renderImportDialog(files, initialHeftId, {
			importFiles: (targetId, fls, pos, onStatus) => importFilesIntoHeft(targetId, fls, pos, onStatus),
			getActivePid: () => st.pid,
			pages: S.pages,
			pdfs: PDFS,
			toast: U.toast,
			transferOverlay,
			closeTransferOverlay
		});
	}

	async function insertImageFile(f) {
		return runInsertImageFile(f, {
			getPage: fx.page,
			getIdx: () => st.idx,
			blobRef,
			recordEdit: fx.recordEdit,
			onInserted: ({ img, pageIdx }) => {
				toPickTool();
				st.sel = { pageIdx, imgId: img.id };
				fx.refresh(pageIdx); fx.updateChrome();
			},
			toast: U.toast
		});
	}

	function importFiles() {
		return runImportFiles({
			pickFiles: filePick,
			openDialog: openImportDialog,
			getPid: () => st.pid
		});
	}

	// Scanner-Oberfläche lebt in heft-scanner-ui.js; das Heft liefert nur das Einfügen.
	// PERF: Scanner samt Bildverarbeitung (~85 KB) erst beim ersten Öffnen laden, nicht bei jedem Start.
	let scanner = null;
	async function openScanner() {
		scanner ||= (await import("./heft-scanner-ui.js")).createScanner({ insertPages: insertScannedPages, pickFiles: filePick, fileToImageData });
		scanner.open();
	}
	function insertScannedPages(images) {
		if (!st.doc || !images.length) { if (U.toast) U.toast("Keine fertigen Scans zum Einfügen", "error"); return; }
		const start = insertIndex();
		const pages = images.map((im) => imagePage(im, "blank")); // Scan als Seitenhintergrund
		fx.recordOps([], pages.map((pg, k) => ({ t: "pg+", at: start + k, page: { id: pg.id } })));
		st.doc.pages.splice(start, 0, ...pages);
		fx.scheduleSave(); fx.rebuildScroll(); go(start + pages.length - 1);
		if (U.toast) U.toast(images.length + " Scan(s) als Heftseiten eingefügt");
		BUS.emit("heft:start-background-scan");
	}

	// Export: Bilder erst Seite für Seite dekodieren. Vorher lagen die Scans des GANZEN Hefts gleichzeitig
	// dekodiert im Speicher (380 PDF-Seiten: mehrere GB) – auch für den Export einer einzigen Seite.
	const exportDeps = {
		loadDoc: (id) => (id === st.pid && st.doc ? st.doc : fx.load(id, { create: false })),
		renderCanvas: async (pg, w) => {
			const imgOf = fx.scratchImages();
			await fx.decodeImages([pg], imgOf);
			return fx.renderPageCanvas(pg, w, -1, imgOf);
		},
	};
	async function pdfBlob(pageId, indices, onStatus) {
		return PERF_PROFILER.run("heft.export-pdf", () => exportPdfBlob(pageId, indices, onStatus, exportDeps), { pages: indices?.length }, 100);
	}
	async function exportPdf(pageId, indices) {
		return runExportPdf(pageId, indices, exportDeps);
	}
	async function imageFiles(pageId, indices, baseName, onStatus) {
		return PERF_PROFILER.run("heft.export-images", () => exportImageFiles(pageId, indices, baseName, onStatus, exportDeps), { pages: indices?.length }, 100);
	}
	function openExportDialog() {
		if (!st.pid || !st.exportSel || !st.exportSel.size) return;
		const pageId = st.pid, indices = [...st.exportSel].sort((a, b) => a - b);
		fx.closePop();
		return renderExportDialog({
			pageId,
			indices,
			defaultName: exportName(pageId),
			title: (S.pages[pageId] && S.pages[pageId].title) || "Heft",
			createPdfBlob: (pId, idxs, onStatus) => pdfBlob(pId, idxs, onStatus),
			createImageFiles: (pId, idxs, name, onStatus) => imageFiles(pId, idxs, name, onStatus),
			deliver: deliverExport,
			transferOverlay,
			closeTransferOverlay,
			toast: U.toast,
		});
	}
	function onHostClick(e) {
		const b = e.target.closest("button, .heft-pop-thumb");
		if (!b || !st.doc) return;
		const d = b.dataset;
		if (d.hesidebar) { toggleSidebar(); return; }
		if (d.henavback) { BUS.emit("tabs:nav-back"); return; }
		if (d.henavforward) { BUS.emit("tabs:nav-forward"); return; }
		if (d.helassocopy) { copyLasso(); return; }
		if (d.helassocut) { cutLasso(); return; }
		if (d.helassopaste) { pasteLasso(); return; }
		if (d.helassorecolor) { st.lassoRecolorOpen = !st.lassoRecolorOpen; fx.updateChrome(); return; }
		if (d.helassocolor) { recolorLasso(d.helassocolor); return; }
		if (d.helassodup) { duplicateLassoSelection(); return; }
		if (d.helassodel) { deleteLassoSelection(); return; }
		if (d.helassoclear) { if (st.sel?.shapeId) { clearShape(); return; } fx.dropLasso(); fx.updateChrome(); return; }
		// Der Klick nach dem Halten des Radierers schaltet nicht noch einmal um.
		if (suppressEraserClick && d.hetool === "eraser") { suppressEraserClick = false; return; }
		if (d.hepagesmenu) { fx.togglePop("pages", b); return; }
		if (d.heplusmenu) { fx.togglePop("plus", b); return; }
		if (d.heimgmenu) { fx.togglePop("img", b); return; }
		if (d.heexpstart) { st.exportSel = new Set(); fx.refreshPagesPop(); return; }
		if (d.heselectall) { const all = st.exportSel && st.exportSel.size === st.doc.pages.length; st.exportSel = new Set(all ? [] : st.doc.pages.map((_, i) => i)); fx.refreshPagesPop(); return; }
		if (d.heexpcancel) { st.exportSel = null; fx.refreshPagesPop(); return; }
		if (d.hepagesclose) { fx.closePop(); return; }
		if (d.hepagesdelete) { deleteSelectedPages().catch((e2) => U.toast && U.toast("Seiten konnten nicht gelöscht werden: " + ((e2 && e2.message) || e2), "error")); return; }
		if (d.heexportopen) { openExportDialog(); return; }
		if (d.heverlauf) { fx.openVerlaufPop(); return; }
		if (d.hepagesback) { fx.backToPagesGrid(); return; }
		if (d.heverrestore != null) {
			const s = st.pop && st.pop.__verSnaps && st.pop.__verSnaps[Number(d.heverrestore)];
			if (!s) return;
			const p = st.pid;
			U.confirm("Diesen Stand wiederherstellen? Der aktuelle Stand wird vorher im Verlauf gesichert.", { title: "Wiederherstellen", ok: "Wiederherstellen" }).then((ok) => {
				if (!ok) return;
				fx.closePop();
				return fx.restoreSnapshot(p, s.key);
			}).catch((e2) => {
				console.warn("Heft: Wiederherstellen fehlgeschlagen", e2);
				if (U.toast) U.toast("Wiederherstellen fehlgeschlagen: " + ((e2 && e2.message) || e2), "error");
			});
			return;
		}
		if (d.hedelpage != null) { e.stopPropagation(); deletePageAt(Number(d.hedelpage)).catch((e2) => U.toast && U.toast("Seite konnte nicht gelöscht werden: " + ((e2 && e2.message) || e2), "error")); return; }
		if (d.hepagedrag != null) return;
		if (d.hethumb != null) {
			const ti = Number(d.hethumb);
			if (Date.now() < st.suppressPageClickUntil) return;
			if (st.exportSel) { st.exportSel.has(ti) ? st.exportSel.delete(ti) : st.exportSel.add(ti); fx.refreshPagesPop(); }
			else go(ti);
			return;
		}
		if (d.hepos) {
			st.insertPos = d.hepos;
			if (st.pop) st.pop.querySelectorAll(".heft-seg").forEach((s) => s.classList.toggle("active", s.dataset.hepos === st.insertPos));
			return;
		}
		if (d.headdtpl) { fx.closePop(); addPageAt(d.headdtpl); return; }
		if (d.headdend) { addPageAtEnd(); return; }
		if (d.heimport) { fx.closePop(); importFiles(); return; }
		if (d.hescan) { fx.closePop(); openScanner(); return; }
		if (d.hetextadd) { fx.closePop(); openTextEditor(st.idx, 80, Math.min(fx.contentBottom(fx.page()) + 30, pageHeight(fx.page()) - 160), null); return; }
		if (d.heimgadd) { fx.closePop(); pickImage(false, insertImageFile); return; }
		if (d.heimgcam) { fx.closePop(); pickImage(true, insertImageFile); return; }
		if (d.hepen != null) {
			// Stift-Favorit wählen; erneuter Tipp auf den aktiven öffnet Farbe und Dicke.
			const i = Number(d.hepen);
			if (st.tool === "pen" && st.penSlot === i) st.expanded = !st.expanded;
			else { st.tool = "pen"; st.penSlot = i; ({ color: st.color, size: st.size } = st.pens[i]); st.expanded = false; }
			if (st.sel) { const spi = st.sel.pageIdx; st.sel = null; fx.redrawPage(spi); }
		}
		else if (d.hetool) {
			if (d.hetool === "eraser") {
				if (st.tool === "eraser") st.expanded = !st.expanded;
				else { st.tool = "eraser"; st.expanded = true; }
			} else if (d.hetool === "pen" || d.hetool === "marker") {
				// Wie die Stift-Favoriten – erster Tipp wählt, zweiter öffnet die Optionen.
				st.expanded = st.tool === d.hetool && !st.expanded;
				st.tool = d.hetool;
			} else {
				st.tool = d.hetool; st.expanded = false;
			}
			if (st.sel) { const spi = st.sel.pageIdx; st.sel = null; fx.redrawPage(spi); }
		}
		else if (d.hecolor) {
			st.color = d.hecolor;
			if (st.tool === "eraser") { st.tool = "pen"; st.expanded = true; }
			if (st.tool === "pen") st.pens[st.penSlot] = { color: st.color, size: st.size };
		}
		else if (d.hesize) {
			st.size = parseFloat(d.hesize);
			if (st.tool === "pen") st.pens[st.penSlot] = { color: st.color, size: st.size };
		}
		else if (d.heerasersize) st.eraserSize = parseFloat(d.heerasersize);
		else if (d.heerasermode) st.eraserMode = d.heerasermode === "stroke" ? "stroke" : "precise";
		else if (d.heundo) { fx.undo(); return; }
		else if (d.heredo) { fx.redo(); return; }
		else if (d.hecollapse) { st.chromeMin = true; fx.updateChrome(); return; }
		else if (d.heexpand) { st.chromeMin = false; fx.updateChrome(); return; }
		else if (d.heonlypen) { st.onlyPen = !st.onlyPen; fx.applyTouchAction(); }
		else if (d.hesetpaper) {
			const pg = fx.page(); if (!pg) return;
			if (pg.paper !== d.hesetpaper) fx.recordOps([{ ...pg, strokes: [], images: [], texts: [] }], [{ t: "pgp", p: pg.id, paper: d.hesetpaper }]);
			pg.paper = d.hesetpaper;
			fx.closePop();
			fx.redrawPage(st.idx); fx.scheduleSave(pg.id); fx.renderThumb(st.idx);
		}
		else if (d.hechat) {

			document.body.classList.remove("panel-collapsed");
			BUS.emit("ui:render-tabs");
			return;
		}
		else return;
		saveToolPrefs();
		fx.updateChrome();
	}
	function onKey(e) {
		const t = e.target;
		if (t && (t.isContentEditable || t.tagName === "INPUT" || t.tagName === "TEXTAREA")) return;

		if ((e.metaKey || e.ctrlKey) && (e.key === "z" || e.key === "Z" || e.key === "y")) {
			e.preventDefault();
			if (e.key === "y" || e.shiftKey) fx.redo(); else fx.undo();
			return;
		}
		if (e.key === "Escape") {
			if (scanner?.handleEscape()) e.preventDefault();
			else if (st.pop) { e.preventDefault(); fx.closePop(); }
			else if (st.sel?.shapeId) { e.preventDefault(); clearShape(); }
			return;
		}
		if ((e.key === "Delete" || e.key === "Backspace") && (st.lassoSel || st.sel?.shapeId) && st.doc) {
			e.preventDefault();
			deleteLassoSelection();
			return;
		}
		if ((e.key === "Delete" || e.key === "Backspace") && st.sel && st.doc) {

			const pg = st.doc.pages[st.sel.pageIdx];
			const im = pg && st.sel.imgId ? fx.imagesOf(pg).find((i2) => i2.id === st.sel.imgId) : null;
			const tx = pg && st.sel.txtId ? fx.textsOf(pg).find((t2) => t2.id === st.sel.txtId) : null;
			if (im || tx) {
				e.preventDefault();
				if (im) { pg.images = pg.images.filter((i2) => i2 !== im); fx.recordEdit(st.sel.pageIdx, { images: [im] }); }
				else { pg.texts = fx.textsOf(pg).filter((t2) => t2 !== tx); fx.recordEdit(st.sel.pageIdx, { texts: [tx] }); }
				const spi = st.sel.pageIdx; st.sel = null;
				fx.refresh(spi);
			}
			return;
		}
	}

	function onHostPointerDown(e) {
		const eraser = e.target.closest && e.target.closest('[data-hetool="eraser"]');
		// Neue Berührung: ein liegengebliebener Klick-Schutz vom letzten Halten gilt nicht mehr.
		suppressEraserClick = false;
		if (!eraser || e.button > 0) return;
		clearTimeout(holdTimer);
		holdTimer = setTimeout(() => {
			holdTool = st.tool; st.tool = "eraser"; st.expanded = false; suppressEraserClick = true; fx.updateChrome();
		}, 380);
	}
	function resetActions() {
		scanner?.close();
		clearTimeout(holdTimer); holdTool = null; suppressEraserClick = false;
	}
	function onHostPointerUp() {
		clearTimeout(holdTimer);
		if (!holdTool) return;
		st.tool = holdTool; holdTool = null; fx.updateChrome();
	}
	function addPageAtEnd() {
		const prevPos = st.insertPos;
		st.insertPos = "last";
		addPageAt(st.doc && st.doc.pages.length ? st.doc.pages[st.doc.pages.length - 1].paper : "lined");
		st.insertPos = prevPos;
	}

	return { openTextEditor, closeTextEditor, textEditorOpen, go, importFilesIntoHeft, openImportDialog, pdfBlob, exportPdf, onHostClick, onKey, onHostPointerDown, resetActions, onHostPointerUp, addPageAtEnd };
}

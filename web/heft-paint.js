"use strict";

// Heft: Seiten zeichnen (Papier, Bilder, Striche, Textfelder, Auswahl), Basis-Seite im Worker,
// Vorschau-Canvas und Bilddekodierung für Export und Miniaturen.

import { STATE } from "./state.js";
import { DB } from "./db.js";
import { pageImages, pageHeight, PAGE_W } from "./heft-document-core.js";
import { imgSrc } from "./heft-storage.js";
import { hitBox, strokeBounds } from "./heft-geometry.js";
import { drawLassoSelection } from "./heft-lasso.js";
import { drawShapeHandles, selectedShape } from "./heft-shape.js";
import { drawStroke } from "./heft-stroke-draw.js";
import { drawLassoGesture } from "./heft-lasso-layer.js";
import { createInkRenderer } from "./heft-ink-render.js";

export function createHeftPaint(st, fx) {
	const imgCache = {};

	function contentBottom(pg) {
		let y = 40;
		(pg.strokes || []).forEach((s) => (s.pts || []).forEach((p) => { if (p[1] > y) y = p[1]; }));
		pageImages(pg).forEach((im) => { if (im.y + im.h > y) y = im.y + im.h; });
		(pg.texts || []).forEach((t) => { if (t.y + (t.h || 60) > y) y = t.y + (t.h || 60); });
		return y;
	}
	// Seitenzahl: offenes Heft aus der Arbeitskopie (auch Ungespeichertes), sonst aus dem Kern.
	const pagesOf = (p) => (p === st.pid && st.doc ? st.doc.pages.length : STATE.heftMeta(p)?.pages) || 1;

	function paintPaper(x, w, h, kind) {
		x.fillStyle = "#fbfaf7";
		x.fillRect(0, 0, w, h);
		if (kind === "blank") return;
		// Linien, Raster und Punkte nehmen die Akzentfarbe (settings.js setzt --accent am body)
		const ink = getComputedStyle(document.body).getPropertyValue("--accent").trim() || "#6b8cae";
		// PERF: Alle Punkte bzw. Linien in EINEM Pfad — vorher ein fill()/stroke() je Punkt
		// (Punktpapier: ~1.700 Zeichenaufrufe bei jedem Neuzeichnen und jeder Zoom-Kachel).
		x.save();
		x.beginPath();
		if (kind === "dots") {
			x.fillStyle = ink; x.globalAlpha = 0.35;
			for (let y = 40; y < h; y += 28) for (let gx = 40; gx < w; gx += 28) { x.moveTo(gx + 1.2, y); x.arc(gx, y, 1.2, 0, Math.PI * 2); }
			x.fill();
		} else {
			x.strokeStyle = ink; x.globalAlpha = 0.22;
			x.lineWidth = 1;
			const x0 = kind === "lined" ? 90 : 0, x1 = kind === "lined" ? w - 50 : w;
			for (let y = kind === "lined" ? 96 : 28; y < h - (kind === "lined" ? 40 : 0); y += 28) { x.moveTo(x0, y); x.lineTo(x1, y); }
			if (kind === "grid") for (let gx = 28; gx < w; gx += 28) { x.moveTo(gx, 0); x.lineTo(gx, h); }
			x.stroke();
			if (kind === "lined") { x.globalAlpha = 0.4; x.beginPath(); x.moveTo(90, 40); x.lineTo(90, h - 40); x.stroke(); }
		}
		x.restore();
	}
	const textsOf = (pg) => (pg.texts || (pg.texts = []));
	const TEXT_LH = 1.4, TEXT_PAD = 10;
	function wrapTextLines(x, t) {
		x.font = "500 " + (t.size || 30) + "px ui-rounded, 'Segoe Print', sans-serif";
		const maxW = Math.max(60, (t.w || 400) - TEXT_PAD * 2);
		const lines = [];
		for (const raw of String(t.text || "").split("\n")) {
			let line = "";
			for (const word of raw.split(/\s+/)) {
				const probe = line ? line + " " + word : word;
				if (line && x.measureText(probe).width > maxW) { lines.push(line); line = word; }
				else line = probe;
				// Eine lange Adresse ohne Leerzeichen liefe sonst über den Rand.
				while (line.length > 1 && x.measureText(line).width > maxW) {
					let n = line.length - 1;
					while (n > 1 && x.measureText(line.slice(0, n)).width > maxW) n--;
					lines.push(line.slice(0, n));
					line = line.slice(n);
				}
			}
			lines.push(line);
		}
		return lines;
	}
	function drawTextBox(x, t) {
		x.save();
		const lines = wrapTextLines(x, t);
		const lh = (t.size || 30) * TEXT_LH;
		t.h = Math.round(lines.length * lh + TEXT_PAD * 2);
		x.fillStyle = t.color || "#1c1c1e";
		x.textBaseline = "top";
		lines.forEach((line, i) => x.fillText(line, t.x + TEXT_PAD, t.y + TEXT_PAD + i * lh));
		x.restore();
	}

	const hitText = (pg, p) => hitBox(textsOf(pg), p);

	// cache: imgCache gehört dem geöffneten Heft (unmount leert ihn). Vorschauen und Exporte
	// anderer Hefte bekommen einen eigenen, kurzlebigen Cache (scratchImages) — sonst sammelten
	// sich dort dekodierte Scans aller je angezeigten Hefte bis zum nächsten Schließen an.
	// Das offene Heft hält nur Bilder von Seiten, deren Fläche gerade gezeichnet ist (die gibt
	// heft-viewport.js einige Bildschirmhöhen weiter wieder frei). Vorher blieb jedes einmal gezeigte
	// Bild bis zum Schließen dekodiert: 380 PDF-Seiten durchgeblättert = 2,8 GB.
	let trimTimer = 0;
	function trimImages() {
		trimTimer = 0;
		if (!st.doc) return;
		const keep = new Set();
		st.doc.pages.forEach((pg, i) => { if (st.canvases[i]?.width > 1) for (const im of pageImages(pg)) keep.add(im.id); });
		for (const id in imgCache) {
			const el = imgCache[id];
			// Noch ladende Bilder zeichnen sich erst in onload; das stößt das Aufräumen erneut an.
			if (keep.has(id) || !el.complete) continue;
			el.onload = null; el.src = "";
			delete imgCache[id];
		}
	}
	const scheduleTrim = () => { trimTimer ||= setTimeout(trimImages, 300); };

	// Bild, dessen Daten nur in der Datenbank liegen (aus einem anderen Heft eingefügt, alter Stand
	// wiederhergestellt): nachladen und seine Seiten neu zeichnen. Vorher blieb es bis zum nächsten Öffnen leer.
	// Was sich nicht laden lässt, bleibt gemerkt und wird nicht endlos versucht.
	const loadingRefs = new Set();
	function loadMissing(ref) {
		if (!ref || loadingRefs.has(ref) || !STATE.hasHeftBlob(ref)) return;
		loadingRefs.add(ref);
		STATE.hydrateHeftBlobs([ref]).then(() => {
			if (!STATE.heftBlob(ref)) return;
			loadingRefs.delete(ref);
			if (!st.host || !st.doc) return;
			st.doc.pages.forEach((pg, i) => { if (pageImages(pg).some((im) => im.ref === ref)) { redrawPage(i); fx.renderThumb(i); } });
		}).catch((e) => console.warn("Heft: Bilddaten nachladen fehlgeschlagen", e));
	}

	function imgEl(im, cache = imgCache) {
		let c = cache[im.id];
		if (!c) {
			const src = imgSrc(im);
			// Bilddaten noch nicht da (Fremd-Event vor seinem heftBlob): nicht merken — sonst bliebe
			// das leere Bild bis zum Schließen im Cache, obwohl die Daten kurz danach eintreffen.
			if (!src) { if (cache === imgCache) loadMissing(im.ref); return new Image(); }
			c = new Image();
			if (cache === imgCache) c.onload = () => {
				scheduleTrim();
				if (st.pid) fx.dropThumbs(st.pid);

				if (st.host && st.doc) {
					const pageIndex = st.doc.pages.findIndex((pg) => pageImages(pg).some((item) => item.id === im.id));
					if (pageIndex !== -1) { redrawPage(pageIndex); fx.renderThumb(pageIndex); }
				}
			};
			c.src = src;
			cache[im.id] = c;
		}
		return c;
	}

	function drawSelection(x, im) {
		x.save();
		x.strokeStyle = "#2f6fed"; x.lineWidth = 1.5; x.setLineDash([6, 4]);
		x.strokeRect(im.x, im.y, im.w, im.h);
		x.setLineDash([]);

		x.fillStyle = "#2f6fed";
		x.beginPath(); x.arc(im.x + im.w, im.y + im.h, 7, 0, Math.PI * 2); x.fill();

		x.fillStyle = "#e0483e";
		x.beginPath(); x.arc(im.x + im.w, im.y, 9, 0, Math.PI * 2); x.fill();
		x.strokeStyle = "#fff"; x.lineWidth = 2;
		x.beginPath();
		x.moveTo(im.x + im.w - 4, im.y - 4); x.lineTo(im.x + im.w + 4, im.y + 4);
		x.moveTo(im.x + im.w + 4, im.y - 4); x.lineTo(im.x + im.w - 4, im.y + 4);
		x.stroke();
		x.restore();
	}
	// Eine Seite in drei Lagen: Papier + Bilder, Striche, darüber Text und Auswahl. Die
	// Striche einer dichten Basis-Seite rastert redrawBasePageAsync im Worker.
	function renderPageUnder(x, pg, imgOf = imgEl) {
		paintPaper(x, PAGE_W, pageHeight(pg), pg.paper);
		pageImages(pg).forEach((im) => {
			const el = imgOf(im);
			if (el instanceof ImageBitmap ? el.width : el.complete && el.naturalWidth) x.drawImage(el, im.x, im.y, im.w, im.h);
		});
	}
	function renderPageOver(x, pg, pi) {
		(pg.texts || []).forEach((t) => { if (t.id !== st.editingTxtId) drawTextBox(x, t); });
		if (st.lassoSel && st.lassoSel.pageIdx === pi) drawLassoSelection(x, st.lassoSel.strokes, st.lassoSel.bounds);
		if (st.sel && st.doc && st.sel.pageIdx === pi && st.doc.pages[pi] === pg) {
			const im = st.sel.imgId ? fx.imagesOf(pg).find((i2) => i2.id === st.sel.imgId) : null;
			if (im) drawSelection(x, im);
			const tx = st.sel.txtId ? textsOf(pg).find((t2) => t2.id === st.sel.txtId) : null;
			if (tx) drawSelection(x, tx);
			// Griffe nur auf der Seite selbst, nicht in Miniaturen und Export.
			const shape = x.canvas === st.canvases[pi] || x.canvas === st.detailCanvases[pi] ? selectedShape(st) : null;
			if (shape) drawShapeHandles(x, shape.shape, 1 / fx.vp.scale(), pageHeight(pg));
		}
	}
	const outside = (b, r) => b && (b.maxX < r.x || b.minX > r.x + r.w || b.maxY < r.y || b.minY > r.y + r.h);
	function renderPageTo(x, pg, pi, tileRect = null, imgOf = imgEl) {
		renderPageUnder(x, pg, imgOf);
		const live = st.drawing && st.drawing.pageIdx === pi && (x.canvas === st.canvases[pi] || x.canvas === st.detailCanvases[pi]);
		if (!live || !drawLassoGesture(x, pg.strokes || [], st.drawing)) (pg.strokes || []).forEach((s) => {
			if (tileRect && outside(s.bbox || strokeBounds(s), tileRect)) return;
			drawStroke(x, s);
		});
		renderPageOver(x, pg, pi);
	}

	// pageIndex: welche Seite gezeigt wird (Default 0). Rückgabe null bei Fehler,
	// sonst { pageIndex, pageCount } — vorher fix Seite 0, ohne Rückmeldung welche
	// Seite es war (Konflikt-Popup zeigte dadurch bei Hefts immer "Seite 1").
	async function renderBlobPreview(blobKey, cv, pageIndex = 0) {
		try {
			const rec = await DB.getBlob(blobKey);
			if (!rec || !rec.buf) return null;
			const d = JSON.parse(new TextDecoder().decode(rec.buf));
			if (!d || !Array.isArray(d.pages) || !d.pages.length) return null;
			const pi = Math.max(0, Math.min(d.pages.length - 1, pageIndex));
			const pg = d.pages[pi];
			if (!Array.isArray(pg.strokes)) pg.strokes = [];
			// Eigener Cache, vorab dekodiert: Scans und PDF-Seiten fehlten sonst in der Vorschau.
			const imgOf = scratchImages();
			await decodeImages([pg], imgOf);
			paintInto(cv, pg, -1, imgOf);
			return { pageIndex: pi, pageCount: d.pages.length };
		} catch (e) {
			console.warn("Heft-Konflikt-Vorschau fehlgeschlagen:", e);
			return null;
		}
	}

	// (findDivergentPage ist mit v8 entfallen: Heft-Konflikte kann es nicht mehr
	// geben, weil zwei Geräte ihre Striche zusammenführen statt sich zu überschreiben.)

	// Jede Zeichenflaeche merkt sich, mit welchem Massstab sie gefuellt wurde: die
	// Basis-Seite immer mit fit (unabhaengig vom Zoom), die Detail-Kachel mit fit * k.
	function applyTransform(x) {
		const cv = x.canvas, dpr = cv.__heftDpr || 1, s = cv.__heftScale || fx.vp.scale();
		x.setTransform(dpr * s, 0, 0, dpr * s, 0, 0);
	}
	function redrawPage(i) {
		if (!st.doc || !st.doc.pages[i]) return;
		redrawBasePage(i);
		fx.renderDetailTile(i);
	}
	// Jede Zeichnung der Basis-Seite zählt __heftJob hoch: ein Worker-Bild, das danach
	// ankommt, ist veraltet und wird verworfen (Radieren, Auswahl, Neuaufbau zeichnen synchron).
	function redrawBasePage(i) {
		if (!st.doc || !st.doc.pages[i]) return;
		const cv = st.canvases[i];
		if (cv && cv.width >= 2 && cv.height >= 2) {
			cv.__heftJob = (cv.__heftJob || 0) + 1; cv.__heftPending = false;
			const x = cv.getContext('2d');
			x.setTransform(1, 0, 0, 1, 0, 0);
			x.clearRect(0, 0, cv.width, cv.height);
			applyTransform(x);
			renderPageTo(x, st.doc.pages[i], i);
		}
	}
	// PERF: Eine Seite oder Detail-Kachel, die beim Scrollen, Öffnen oder nach dem Zoomen neu
	// gefüllt wird, bekommt sofort Papier und Bilder; die Striche einer dichten Seite rastert
	// der Worker (heft-ink-render.js), sie erscheinen einen Augenblick später, ohne dass
	// Scrollen oder Stift hängen. Striche, die in der Zwischenzeit dazukommen
	// (commitStrokeRender), liegen schon auf der Fläche und bleiben unter dem durchsichtigen
	// Worker-Bild sichtbar. m: Transform der Fläche (wie setTransform), cull: Seitenausschnitt.
	// Eine Detail-Kachel (cull gesetzt) bleibt bis dahin durchsichtig: sie liegt über der
	// Basis-Seite, die ihre Striche schon zeigt – nur Papier darüber liesse sie kurz verschwinden.
	// Rückgabe false = zu wenig Striche oder kein Worker; der Aufrufer zeichnet selbst.
	function paintLayerAsync(cv, pg, i, m, cull, stillCurrent, retry) {
		const strokes = cull ? (pg.strokes || []).filter((s) => !outside(s.bbox || strokeBounds(s), cull)) : pg.strokes;
		const w = cv.width, h = cv.height;
		const job = ink.render(strokes, w, h, m);
		if (!job) return false;
		const token = cv.__heftJob = (cv.__heftJob || 0) + 1, sent = pg.strokes, n0 = sent ? sent.length : 0;
		cv.__heftPending = true;
		const x = cv.getContext('2d');
		const setM = () => x.setTransform(m[0], m[1], m[2], m[3], m[4], m[5]);
		x.setTransform(1, 0, 0, 1, 0, 0);
		x.clearRect(0, 0, w, h);
		if (!cull) { setM(); renderPageUnder(x, pg); }
		job.then((bitmap) => {
			if (cv.__heftJob === token) cv.__heftPending = false;
			if (cv.__heftJob !== token || cv.width !== w || cv.height !== h || !stillCurrent()) { bitmap?.close(); return; }
			// Dokument inzwischen neu geladen (gleiche Fläche, neue Seitenobjekte): neu anstoßen,
			// sonst bliebe die Fläche bis zur nächsten Größenänderung ohne Striche.
			if (!st.doc || st.doc.pages[i] !== pg) { bitmap?.close(); if (st.doc && st.doc.pages[i]) retry(); return; }
			if (!bitmap) {
				cv.__heftJob++;
				x.setTransform(1, 0, 0, 1, 0, 0);
				x.clearRect(0, 0, w, h);
				setM();
				renderPageTo(x, pg, i, cull);
				return;
			}
			if (cull) { setM(); renderPageUnder(x, pg); }
			x.setTransform(1, 0, 0, 1, 0, 0);
			x.drawImage(bitmap, 0, 0);
			bitmap.close();
			setM();
			// Die Kachel wurde eben mit Papier übermalt: inzwischen fertige Striche nachziehen.
			if (cull && pg.strokes === sent) for (let k = n0; k < sent.length; k++) if (!outside(strokeBounds(sent[k]), cull)) drawStroke(x, sent[k]);
			renderPageOver(x, pg, i);
		});
		return true;
	}
	function redrawBasePageAsync(i) {
		const pg = st.doc && st.doc.pages[i], cv = st.canvases[i];
		if (!pg || !cv || cv.width < 2 || cv.height < 2) return;
		const f = (cv.__heftDpr || 1) * (cv.__heftScale || fx.vp.scale());
		if (!paintLayerAsync(cv, pg, i, [f, 0, 0, f, 0, 0], null, () => st.canvases[i] === cv, () => redrawBasePageAsync(i))) redrawBasePage(i);
	}

	const ink = createInkRenderer();

	// Seite in ein vorhandenes Canvas einpassen (Breite vorgegeben, Höhe folgt dem Seitenformat)
	function paintInto(cv, pg, pi, imgOf) {
		const k = cv.width / PAGE_W;
		cv.height = Math.round(pageHeight(pg) * k); // setzt die Höhe UND leert das Canvas
		const x = cv.getContext("2d");
		x.setTransform(k, 0, 0, k, 0, 0);
		renderPageTo(x, pg, pi, null, imgOf);
	}
	// ---- Heft-Export (Seiten-Menü + Teilen-Menü): Seiten als PDF oder PNG ----
	// Bilder vorab dekodieren, sonst fehlen Scans und PDF-Seiten auf frisch erzeugten
	// Canvases (Export, Vorschauen auf Startseite/Einbettungen, Seitenbild für die KI).
	// Immer ein eigener Cache: Der des offenen Hefts gibt Bilder zwischen Dekodieren und Zeichnen frei.
	const scratchImages = () => { const cache = {}; return (im) => imgEl(im, cache); };
	async function decodeImages(pages, imgOf) {
		const images = pages.flatMap(pageImages);
		const missing = images.filter((im) => im.ref && !imgSrc(im)).map((im) => im.ref);
		if (missing.length) await STATE.hydrateHeftBlobs(missing);
		await Promise.all(images.map((im) => {
			const el = imgOf(im);
			return el.decode && el.src ? el.decode().catch(() => {}) : null;
		}));
	}
	function renderPageCanvas(pg, w, pageIdx = -1, imgOf = imgEl) {
		const c = document.createElement("canvas");
		c.width = w;
		paintInto(c, pg, pageIdx, imgOf);
		return c;
	}

	return { imgCache, contentBottom, pagesOf, textsOf, TEXT_LH, hitText, imgEl, renderPageTo, renderBlobPreview, applyTransform, redrawPage, redrawBasePage, paintLayerAsync, redrawBasePageAsync, paintInto, scratchImages, decodeImages, renderPageCanvas };
}

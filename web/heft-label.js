"use strict";

import { STATE } from "./state.js";
import { PAGE_W, PAGE_H, pageHeight } from "./heft-document-core.js";

// web/heft-label.js — Heftseite als Bild mit Koordinatenraster für KI-Assistenten (MCP impala_heft_page_image).

export const HEFT_LABEL = (() => {
	const GRID = 100;

	// Schreibstriche (ohne Form, Radierer, Laser).
	const filterInkStrokes = (strokes) => strokes.filter((s) => s && Array.isArray(s.pts) && s.pts.length && !["shape", "eraser", "laser"].includes(s.tool));
	// page ist 1-basiert (wie write_to_heft/view_heft_page); altes page_index (0-basiert) bleibt als Rückfall.
	function resolvePageIdx(page, page_index) {
		if (page != null) {
			const n = Number(page);
			if (!Number.isInteger(n) || n < 1) throw new Error(`page muss >= 1 sein (erhalten: ${page})`);
			return n - 1;
		}
		if (page_index != null) {
			const n = Number(page_index);
			if (!Number.isInteger(n) || n < 0) throw new Error(`page_index muss >= 0 sein (erhalten: ${page_index})`);
			return n;
		}
		return 0;
	}

	function getPage(pageId, pageIdx) {
		const doc = STATE.heftDoc(pageId);
		const pg = doc?.pages?.[pageIdx];
		if (!pg) throw new Error(`Heftseite nicht gefunden: ${pageId}, Seite ${pageIdx + 1}`);
		return { doc, pg, strokes: filterInkStrokes(pg.strokes || []) };
	}

	// base: fertig gezeichnete Seite der App (Hintergrund/PDF-Vorlage, Bilder, Textboxen, Striche).
	// Dann kommt nur das Raster darüber; ohne base werden die Striche selbst gezeichnet.
	function renderPage(strokes, pageH = PAGE_H, base = null) {
		const canvas = document.createElement("canvas");
		canvas.width = PAGE_W;
		canvas.height = pageH;
		const ctx = canvas.getContext("2d");
		ctx.fillStyle = "#ffffff";
		ctx.fillRect(0, 0, PAGE_W, pageH);
		if (base) ctx.drawImage(base, 0, 0, PAGE_W, pageH);
		ctx.globalAlpha = base ? 0.55 : 1;
		// Koordinatenraster, damit die KI Rahmen in Seitenkoordinaten angeben kann
		ctx.strokeStyle = "#dfe5ef";
		ctx.fillStyle = "#8a94a6";
		ctx.lineWidth = 1;
		ctx.font = "13px sans-serif";
		for (let x = GRID; x < PAGE_W; x += GRID) {
			ctx.beginPath(); ctx.moveTo(x, 0); ctx.lineTo(x, pageH); ctx.stroke();
			ctx.fillText(String(x), x + 3, 13);
		}
		for (let y = GRID; y < pageH; y += GRID) {
			ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(PAGE_W, y); ctx.stroke();
			ctx.fillText(String(y), 3, y - 3);
		}
		ctx.globalAlpha = 1;
		if (base) return canvas.toDataURL("image/png");
		ctx.strokeStyle = "#111111";
		ctx.fillStyle = "#111111";
		ctx.lineWidth = 2.5;
		ctx.lineCap = "round";
		ctx.lineJoin = "round";
		for (const s of strokes) {
			const pts = s.pts;
			if (pts.length === 1) {
				ctx.beginPath(); ctx.arc(pts[0][0], pts[0][1], 1.5, 0, Math.PI * 2); ctx.fill();
				continue;
			}
			ctx.beginPath();
			ctx.moveTo(pts[0][0], pts[0][1]);
			for (let i = 1; i < pts.length; i++) ctx.lineTo(pts[i][0], pts[i][1]);
			ctx.stroke();
		}
		return canvas.toDataURL("image/png");
	}

	// Seite so, wie die App sie zeigt (mit Hintergrund). null, wenn das nicht klappt.
	async function appRender(pageId, pageIdx) {
		try {
			const { HEFT } = await import("./heft.js");
			const url = await HEFT.pageAsDataUrl(pageId, pageIdx, PAGE_W);
			if (!url || url.length < 32) return null;
			const img = new Image();
			img.src = url;
			await img.decode();
			return img;
		} catch (e) {
			console.warn("heft-label: Seitenbild ohne Hintergrund", e);
			return null;
		}
	}

	async function pageImage({ page_id, page, page_index }) {
		const pageIdx = resolvePageIdx(page, page_index);
		const { doc, pg, strokes } = getPage(page_id, pageIdx);
		const base = await appRender(page_id, pageIdx);
		return {
			pageId: page_id,
			page: pageIdx + 1,
			pageCount: doc.pages.length,
			size: { width: PAGE_W, height: pageHeight(pg) },
			inkStrokes: strokes.length,
			// Erkannter Seitentext (Handschrift von iPad/Android, Scan-Bilder)
			ocrText: pg.ocrText || "",
			background: !!pg.bg,
			image: renderPage(strokes, pageHeight(pg), base),
		};
	}

	return { pageImage };
})();

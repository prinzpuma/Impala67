// heft-scan-worker.js — Module-Worker für Scan-Pipeline und Blatt-Erkennung (Rust-Kern per WASM).
// Anfragen tragen ein Feld `type`:
//  - "process" (Standard, auch ohne Feld): { id, bitmap, sw, sh, quad, mode, rot }
//    → Quelle begrenzen → entzerren + Filter + Drehen + Qualität (WASM) → JPEG.
//  - "detect": { id, bitmap, w, h } → Blatt-Ecken für Originalgröße w×h.
//  - "live":   { id, bitmap } (ca. 300 px breit) → Helligkeit/Kontrast/Schärfe + Ecken.
import {
	SCAN_JPEG_QUALITY, SCAN_SOURCE_MAX, readPixels, prepareSource, writePixels,
	fullQuadPixels, detectQuadPixels, liveCheckPixels, processScanPixels,
} from "./heft-scan-pixels.js";

// Kern erst bei Bedarf laden (top-level await), sonst ginge die erste Nachricht verloren.
const coreReady = import("./rust-core.js");
coreReady.catch(() => { /* Fehler meldet der nächste Aufruf */ });

const mk = (w, h) => new OffscreenCanvas(w, h);

async function detectInWorker(bitmap, w, h) {
	if (!w || !h) return fullQuadPixels(w, h);
	try {
		const { CORE } = await coreReady;
		return detectQuadPixels(CORE, bitmap, w, h, mk);
	} catch (e) {
		console.warn("Heft: Dokumenterkennung fehlgeschlagen", e);
		return fullQuadPixels(w, h);
	}
}

async function processJob({ bitmap, sw, sh, quad, mode, rot }) {
	const src = prepareSource(bitmap, sw, sh, quad, SCAN_SOURCE_MAX, mk);
	if (bitmap.close) bitmap.close();
	const { CORE } = await coreReady;
	const { pixels, quality } = processScanPixels(CORE, src.pixels, src.quad, mode, rot || 0);
	const blob = await writePixels(pixels, mk).convertToBlob({ type: "image/jpeg", quality: SCAN_JPEG_QUALITY });
	return { blob, w: pixels.width, h: pixels.height, quality };
}

self.onmessage = async (e) => {
	const msg = e.data || {};
	const { id, bitmap, type = "process" } = msg;
	try {
		if (type === "detect") {
			const quad = await detectInWorker(bitmap, msg.w, msg.h);
			if (bitmap.close) bitmap.close();
			self.postMessage({ id, quad });
		} else if (type === "live") {
			const sw = bitmap.width, sh = bitmap.height;
			const pix = readPixels(bitmap, sw, sh, mk);
			if (bitmap.close) bitmap.close();
			const { CORE } = await coreReady;
			const res = liveCheckPixels(CORE, pix);
			self.postMessage({ id, ...res, sw, sh });
		} else {
			const res = await processJob(msg);
			self.postMessage({ id, ...res });
		}
	} catch (err) {
		if (bitmap && bitmap.close) bitmap.close();
		self.postMessage({ id, error: String((err && err.message) || err) });
	}
};

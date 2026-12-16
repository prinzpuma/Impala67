// heft-scan-pixels.js — dünne Canvas- und WASM-Brücke des Dokument-Scanners, ohne DOM.
// Die eigentliche Bildverarbeitung (Erkennung, Entzerrung, Beleuchtung/Filter, Drehung, Qualität)
// liegt vollständig im Rust-Kern (core/impala-scan, per WASM über rust-core.js) – dieselbe Pipeline
// wie in der Android- und iPad-App.

// Scan-Ausgabe: sparsam, aber gut lesbar. Gemessen an einer A4-Seite (Okt. 2026):
// 2200 px / JPEG 0.95 ≈ 610 KB, 1800 px / 0.78 ≈ 230 KB — Texterkennung unverändert
// (100 % Wörter). Gilt für den eigenen Scanner UND den Google-Scanner der APK.
export const SCAN_JPEG_QUALITY = 0.78;
export const SCAN_OUT_MAX_EDGE = 1800;
// Quelle vor dem Entzerren höchstens so groß: genug für 12-MP-Fotos (4032 px), damit
// auch stark zugeschnittene Ausschnitte ihre Schärfe aus dem vollen Kamerafoto bekommen.
export const SCAN_SOURCE_MAX = 4096;
// Ziel-Obergrenze für den per GPU zugeschnittenen Ausschnitt vor der Übergabe ans WASM:
// Die GPU verkleinert große 12-MP-Fotos hochwertig vorab (kein 48-MB-Transfer ins WASM);
// 2160 px hält den linearen WASM-Speicher unter ~30 MB (wichtig für iPadOS Safari) und bleibt < 100 ms.
const WARP_INPUT_MAX_EDGE = 2160;
// Maximale Kante für die Blatterkennung (wie `REFINE_MAX` im Rust-Kern); GPU verkleinert vorab.
export const DETECT_INPUT_MAX = 1200;

// ---------- Geometrie (kleine Hilfen für UI-Overlays) ----------

export function fullQuadPixels(w, h) {
	return [[0, 0], [w - 1, 0], [w - 1, h - 1], [0, h - 1]];
}

export function quadArea(q) {
	let a = 0;
	for (let i = 0; i < 4; i++) {
		const [x1, y1] = q[i], [x2, y2] = q[(i + 1) % 4];
		a += x1 * y2 - x2 * y1;
	}
	return Math.abs(a) * 0.5;
}

export function isConvex(q) {
	let sign = 0;
	for (let i = 0; i < 4; i++) {
		const [ax, ay] = q[i], [bx, by] = q[(i + 1) % 4], [cx, cy] = q[(i + 2) % 4];
		const cr = (bx - ax) * (cy - by) - (by - ay) * (cx - bx);
		if (Math.abs(cr) < 1e-3) return false;
		if (!sign) sign = cr > 0 ? 1 : -1;
		else if ((cr > 0 ? 1 : -1) !== sign) return false;
	}
	return true;
}

// ---------- Canvas-Brücke (nur Lesen/Schreiben der Pixel) ----------

// Liest ein Bild (Canvas, ImageBitmap, Image) in exakt w×h Pixel. Ein Canvas in passender
// Größe wird direkt ausgelesen, sonst skaliert es über ein Hilfs-Canvas. Das Hilfs-Canvas
// bewusst OHNE willReadFrequently: so skaliert die GPU, und nur das kleine Ergebnis wird
// einmal zurückgelesen. Mit dem Flag skalierte der Browser 12-MP-Fotos in Software (~1 s).
export function readPixels(drawable, w, h, mk) {
	if (typeof drawable.getContext === "function" && drawable.width === w && drawable.height === h) {
		const d = drawable.getContext("2d", { willReadFrequently: true }).getImageData(0, 0, w, h);
		return { data: d.data, width: w, height: h };
	}
	const cv = mk(w, h), ctx = cv.getContext("2d");
	ctx.imageSmoothingQuality = "high";
	ctx.drawImage(drawable, 0, 0, w, h);
	return { data: ctx.getImageData(0, 0, w, h).data, width: w, height: h };
}

export function writePixels(pix, mk) {
	const cv = mk(pix.width, pix.height);
	const ctx = cv.getContext("2d");
	const id = ctx.createImageData(pix.width, pix.height);
	id.data.set(pix.data);
	ctx.putImageData(id, 0, 0);
	return cv;
}

// Ausschnitt um das Viereck direkt per GPU zuschneiden und auf WARP_INPUT_MAX_EDGE begrenzen,
// bevor die Pixel ins WASM kopiert werden. Spart bei 12-MP-Fotos ~70 % WASM-Speicher (Safari!)
// und vermeidet das Kopieren von 48 MB Rohdaten über die JS↔WASM-Grenze.
export function prepareSource(drawable, sw, sh, quad, maxSide, mk) {
	const xs = quad.map((p) => p[0]), ys = quad.map((p) => p[1]);
	const bx0 = Math.max(0, Math.floor(Math.min(...xs)) - 2);
	const by0 = Math.max(0, Math.floor(Math.min(...ys)) - 2);
	const bx1 = Math.min(sw, Math.ceil(Math.max(...xs)) + 2);
	const by1 = Math.min(sh, Math.ceil(Math.max(...ys)) + 2);
	const bw = Math.max(2, bx1 - bx0);
	const bh = Math.max(2, by1 - by0);
	const cap = Math.min(maxSide, WARP_INPUT_MAX_EDGE);
	const s = Math.min(1, cap / Math.max(bw, bh, 1));
	const iw = Math.max(2, Math.round(bw * s));
	const ih = Math.max(2, Math.round(bh * s));
	const cv = mk(iw, ih), ctx = cv.getContext("2d");
	ctx.imageSmoothingQuality = "high";
	ctx.drawImage(drawable, bx0, by0, bw, bh, 0, 0, iw, ih);
	const pixels = { data: ctx.getImageData(0, 0, iw, ih).data, width: iw, height: ih };
	const kx = iw / bw, ky = ih / bh;
	return { pixels, quad: quad.map((p) => [(p[0] - bx0) * kx, (p[1] - by0) * ky]) };
}

// ---------- Rust-Kern-Aufrufe (WASM) ----------

const asBytes = (pix) => new Uint8Array(pix.data.buffer, pix.data.byteOffset, pix.data.byteLength);

export function detectQuadPixels(core, drawable, w, h, mk) {
	const s = Math.min(1, DETECT_INPUT_MAX / Math.max(w, h, 1));
	const dw = Math.max(2, Math.round(w * s));
	const dh = Math.max(2, Math.round(h * s));
	const pix = readPixels(drawable, dw, dh, mk);
	const flat = core.scanDetect(asBytes(pix), dw, dh);
	const kx = w / dw, ky = h / dh;
	return [
		[flat[0] * kx, flat[1] * ky],
		[flat[2] * kx, flat[3] * ky],
		[flat[4] * kx, flat[5] * ky],
		[flat[6] * kx, flat[7] * ky],
	];
}

export function liveCheckPixels(core, pix) {
	return JSON.parse(core.scanLive(asBytes(pix), pix.width, pix.height));
}

export function processScanPixels(core, pix, quad, mode, rot) {
	const flat = new Float64Array([
		quad[0][0], quad[0][1], quad[1][0], quad[1][1],
		quad[2][0], quad[2][1], quad[3][0], quad[3][1],
	]);
	const res = core.scanProcess(asBytes(pix), pix.width, pix.height, flat, mode, rot || 0);
	try {
		const raw = res.takeData();
		const quality = JSON.parse(res.qualityJson);
		return {
			pixels: { data: new Uint8ClampedArray(raw.buffer, raw.byteOffset, raw.byteLength), width: res.width, height: res.height },
			quality,
		};
	} finally {
		res.free();
	}
}

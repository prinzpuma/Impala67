"use strict";
// Gemeinsame Hilfsfunktionen für die Scanner-Oberfläche: Geometrie/Stabilisierung,
// Bild-/Stream-Freigabe, Aufnahme-Kacheln und JPEG-Konvertierung für den PDF-Export.
import { SCANCORE } from "./heft-scan.js";

const { loadImg, quadArea } = SCANCORE;

const QUALITY_NOTES = [
	["soft", "Weich"],
	["tooDark", "Dunkel"],
	["glare", "Spiegelung"],
	["flat", "Kontrast"],
];
const MED_BUF = new Float64Array(5);

export const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);
export const cloneQuad = (q) => [
	[q[0][0], q[0][1]],
	[q[1][0], q[1][1]],
	[q[2][0], q[2][1]],
	[q[3][0], q[3][1]],
];
export const isAutoCrop = (quad, w, h) => quadArea(quad) < w * h * 0.96;

export function fitStageScale(el, contentW, contentH) {
	const stageW = el.clientWidth || window.innerWidth;
	const stageH = el.clientHeight || Math.max(180, window.innerHeight - 170);
	return Math.max(0.02, Math.min((stageW - 24) / contentW, (stageH - 24) / contentH));
}

function medianOf(len) {
	for (let i = 1; i < len; i++) {
		const v = MED_BUF[i];
		let j = i - 1;
		while (j >= 0 && MED_BUF[j] > v) { MED_BUF[j + 1] = MED_BUF[j]; j--; }
		MED_BUF[j + 1] = v;
	}
	return MED_BUF[(len / 2) | 0];
}
function quadDelta(a, flat) {
	let sum = 0;
	for (let i = 0; i < 4; i++) sum += Math.hypot(a[i][0] - flat[i * 2], a[i][1] - flat[i * 2 + 1]);
	return sum * 0.25;
}
export function stabilizeLiveInfo(info, owner) {
	if (!info.found || !info.quad || info.quad.length !== 4) { owner.liveHistory.length = 0; return info; }
	const hist = owner.liveHistory;
	const maxDim = Math.max(info.sw, info.sh);
	if (hist.length && quadDelta(info.quad, hist[hist.length - 1]) > maxDim * 0.14) hist.length = 0;

	const slot = hist.length >= 5 ? hist.shift() : new Float64Array(8);
	for (let i = 0; i < 4; i++) { slot[i * 2] = info.quad[i][0]; slot[i * 2 + 1] = info.quad[i][1]; }
	hist.push(slot);

	const len = hist.length, quad = owner.liveQuad;
	for (let i = 0; i < 4; i++) {
		for (let k = 0; k < len; k++) MED_BUF[k] = hist[k][i * 2];
		quad[i][0] = medianOf(len);
		for (let k = 0; k < len; k++) MED_BUF[k] = hist[k][i * 2 + 1];
		quad[i][1] = medianOf(len);
	}
	let spread = 0;
	for (let k = 0; k < len; k++) {
		const d = quadDelta(quad, hist[k]);
		if (d > spread) spread = d;
	}
	info.quad = quad;
	info.jitter = spread;
	info.stable = len >= 3 && spread < maxDim * 0.035;
	return info;
}

export function releaseImg(img, src) {
	if (img && img !== src && typeof img.close === "function") { try { img.close(); } catch {} }
}
export function stopStream(stream) {
	try { stream?.getTracks().forEach((t) => t.stop()); } catch {}
}
// ---- Thumbnails: ObjectURLs nur für fertige Scans, beim Ersetzen, Löschen und Schließen freigegeben.
export function revokeThumb(sh) {
	if (sh.thumbUrl) { try { URL.revokeObjectURL(sh.thumbUrl); } catch {} sh.thumbUrl = ""; }
}
export function setThumb(sh, out) {
	revokeThumb(sh);
	sh.thumbUrl = URL.createObjectURL(out.blob);
}

export function qualityNote(q) {
	if (!q) return "";
	for (let i = 0; i < QUALITY_NOTES.length; i++) {
		if (q[QUALITY_NOTES[i][0]]) return QUALITY_NOTES[i][1];
	}
	return "";
}
export function setToggleBtn(btn, on) {
	btn.classList.toggle("active", on);
	btn.setAttribute("aria-pressed", String(on));
}
export function setButtonText(btn, iconHtml, text) {
	if (!btn) return;
	const last = btn.lastChild;
	if (last && last.nodeType === 3) last.nodeValue = text;
	else btn.innerHTML = iconHtml + text;
}
function createMediaEl(kind, thumbUrl, n) {
	if (kind === "img") {
		const img = document.createElement("img");
		img.src = thumbUrl;
		img.alt = "Seite " + n;
		return img;
	}
	const el = document.createElement(kind === "fail" ? "b" : "i");
	el.className = kind === "fail" ? "heft-scan-failmark" : "heft-scan-spin";
	el.setAttribute("aria-hidden", "true");
	if (kind === "fail") el.textContent = "!";
	return el;
}
export function createShotTile() {
	const el = document.createElement("div");
	el.className = "heft-scan-tile";
	const editBtn = document.createElement("button");
	editBtn.type = "button";
	editBtn.className = "heft-scan-shot";
	const media = createMediaEl("spin", "", 1);
	const numEl = document.createElement("span");
	editBtn.append(media, numEl);
	const delBtn = document.createElement("button");
	delBtn.type = "button";
	delBtn.className = "heft-scan-x";
	delBtn.textContent = "×";
	el.append(editBtn, delBtn);
	return { el, editBtn, delBtn, media, mediaKind: "spin", numEl, noteEl: null, idx: -1, thumbUrl: "", note: "", cls: "heft-scan-shot" };
}
export function updateShotTile(t, sh, i, fresh) {
	t.el.classList.toggle("is-new", fresh);
	const n = i + 1;
	const hasThumb = !!sh.thumbUrl;
	const note = sh.failed ? "Fehler" : hasThumb ? (!sh.autoCrop ? "Vollbild" : qualityNote(sh.out && sh.out.quality)) : "";
	const kind = hasThumb ? "img" : sh.failed ? "fail" : "spin";
	const cls = "heft-scan-shot" + (hasThumb || sh.failed ? "" : " pending") + (sh.failed ? " failed" : "");

	if (t.cls !== cls) { t.cls = cls; t.editBtn.className = cls; }
	if (t.mediaKind !== kind) {
		const next = createMediaEl(kind, sh.thumbUrl, n);
		t.media.replaceWith(next);
		t.media = next;
		t.mediaKind = kind;
		t.thumbUrl = hasThumb ? sh.thumbUrl : "";
	} else if (kind === "img" && t.thumbUrl !== sh.thumbUrl) {
		t.thumbUrl = sh.thumbUrl;
		t.media.src = sh.thumbUrl;
	}
	if (t.idx !== i) {
		t.idx = i;
		const s = String(i), editLbl = "Seite " + n + " bearbeiten", delLbl = "Seite " + n + " löschen";
		t.editBtn.dataset.hescanedit = s;
		t.editBtn.title = editLbl;
		t.editBtn.setAttribute("aria-label", editLbl);
		t.delBtn.dataset.hescandelshot = s;
		t.delBtn.title = delLbl;
		t.delBtn.setAttribute("aria-label", delLbl);
		t.numEl.textContent = String(n);
		if (t.mediaKind === "img") t.media.alt = "Seite " + n;
	}
	if (t.note !== note) {
		t.note = note;
		if (note) {
			if (!t.noteEl) { t.noteEl = document.createElement("small"); t.editBtn.appendChild(t.noteEl); }
			t.noteEl.textContent = note;
		} else if (t.noteEl) {
			t.noteEl.remove();
			t.noteEl = null;
		}
	}
}

// Das PDF nimmt nur JPEG (DCTDecode). Andere Formate werden auf Weiß nach JPEG gewandelt.
export async function toJpegDataUrl(blob) {
	const img = await loadImg(blob);
	const c = document.createElement("canvas");
	try {
		const w = img.naturalWidth || img.width, h = img.naturalHeight || img.height;
		c.width = w; c.height = h;
		const x = c.getContext("2d", { alpha: false });
		x.fillStyle = "#fff"; x.fillRect(0, 0, w, h);
		x.drawImage(img, 0, 0, w, h);
		return c.toDataURL("image/jpeg", 0.92);
	} finally {
		c.width = c.height = 0;
		releaseImg(img, blob);
	}
}

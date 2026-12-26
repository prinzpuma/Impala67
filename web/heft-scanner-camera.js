"use strict";
// Kamerasteuerung des Heft-Scanners: Stream-Aufbau, Fokus/Belichtung/Taschenlampe,
// Live-Erkennung mit Rahmenführung und Auslöser/Auto-Scan sowie Einzelbild-Aufnahme.
import { U } from "./util.js";
import { SCANCORE } from "./heft-scan.js";
import { setToggleBtn, stabilizeLiveInfo, stopStream } from "./heft-scanner-helpers.js";

const { liveCheck } = SCANCORE;

// Kappe für das Videobild, falls ImageCapture fehlt (sonst volle Sensorauflösung per takePhoto).
const CAPTURE_MAX_DIM = 4096;
const RETRYABLE_MEDIA_ERRORS = new Set(["OverconstrainedError", "ConstraintNotSatisfiedError", "NotFoundError"]);
const STREAM_ATTEMPTS = [
	{ facingMode: { ideal: "environment" }, width: { ideal: 3840 }, height: { ideal: 2160 } },
	{ facingMode: { ideal: "environment" }, width: { ideal: 1920 }, height: { ideal: 1440 } },
	true,
];

let rotateHintEl = null;
function coveredByRotateHint() {
	if (!rotateHintEl || !rotateHintEl.isConnected) rotateHintEl = document.getElementById("rotateHint");
	return !!rotateHintEl && getComputedStyle(rotateHintEl).display !== "none";
}

function setStageNocam(owner, msg, extraHtml = "") {
	owner.wrap.classList.add("nocam");
	owner.dom.stage.innerHTML =
		'<div class="heft-scan-nocam"><p>' + msg + '</p>' +
		'<button type="button" data-hescanpick="1">Fotos auswählen…</button>' + extraHtml + '</div>';
}

// Erst hohe Auflösung wünschen, dann auf kleinere Profile und zuletzt auf beliebige Kamera zurückfallen.
async function acquireStream() {
	let lastError = null;
	for (const video of STREAM_ATTEMPTS) {
		try {
			return await navigator.mediaDevices.getUserMedia({ video, audio: false });
		} catch (err) {
			lastError = err;
			if (!RETRYABLE_MEDIA_ERRORS.has(err?.name)) throw err;
		}
	}
	throw lastError;
}

async function setupTrack(owner, track) {
	let caps = null;
	try { caps = track.getCapabilities ? track.getCapabilities() : null; } catch { caps = null; }
	const advanced = {};
	if (Array.isArray(caps?.focusMode) && caps.focusMode.includes("continuous")) advanced.focusMode = "continuous";
	if (Array.isArray(caps?.exposureMode) && caps.exposureMode.includes("continuous")) advanced.exposureMode = "continuous";
	if (advanced.focusMode || advanced.exposureMode) {
		try { await track.applyConstraints({ advanced: [advanced] }); }
		catch (constraintError) { console.info("Heft: Kamera-Automatik bleibt auf Gerätestandard", constraintError); }
	}
	if (caps?.torch) owner.dom.torchBtn.hidden = false;
}

export async function toggleTorch(owner, b) {
	if (!owner.track) return;
	const on = !owner.torch;
	try {
		await owner.track.applyConstraints({ advanced: [{ torch: on }] });
		owner.torch = on;
		setToggleBtn(b, on);
	} catch (e) {
		console.warn("Heft: Taschenlampe nicht verfügbar", e);
		U.toast?.("Taschenlampe ist auf diesem Gerät nicht verfügbar", "error");
	}
}

// Auslöser nur während des Bildgreifens und ohne Kamera gesperrt — nie durch Aufbereitung oder Export.
export function refreshShutter(owner) {
	owner.dom.shutter.disabled = owner.busy || !owner.stream;
}

export function flashShot(owner) {
	const flash = owner.dom.flash;
	if (flash?.isConnected) { flash.classList.remove("go"); void flash.offsetWidth; flash.classList.add("go"); }
	navigator.vibrate?.(15);
}

export function toggleAutoCapture(owner, b) {
	owner.autoCapture = !owner.autoCapture;
	// Nicht neu scharf schalten: Liegt das eben aufgenommene Blatt noch da, käme es sonst doppelt.
	// autoArmed ist beim Öffnen an und wird nach jeder Aufnahme erst durch einen Blattwechsel wieder gesetzt.
	owner.liveStable = 0;
	setToggleBtn(b, owner.autoCapture);
	b.title = owner.autoCapture ? "Auto-Scan an: löst aus, sobald ein Blatt ruhig erkannt ist" : "Automatisch auslösen, sobald ein Blatt ruhig erkannt ist";
}

// Volle Sensorauflösung per ImageCapture; sonst (oder bei Fehler) das Videobild als Canvas.
export async function grabFrame(owner, video) {
	if (owner.track && "ImageCapture" in window) {
		try { return await new window.ImageCapture(owner.track).takePhoto(); }
		catch (e) { console.info("Heft: ImageCapture nicht nutzbar, nehme Videobild", e); }
	}
	const k = Math.min(1, CAPTURE_MAX_DIM / Math.max(video.videoWidth, video.videoHeight));
	const c = document.createElement("canvas");
	c.width = Math.max(2, Math.round(video.videoWidth * k));
	c.height = Math.max(2, Math.round(video.videoHeight * k));
	const x = c.getContext("2d", { alpha: false });
	x.imageSmoothingEnabled = true; x.imageSmoothingQuality = "high";
	x.drawImage(video, 0, 0, c.width, c.height);
	return c;
}

function setQualityText(owner, msg) {
	if (owner.lastQualityMsg === msg) return;
	owner.lastQualityMsg = msg;
	owner.dom.quality.textContent = msg;
}
function setShutterReady(owner, progress) {
	if (owner.lastProgress === progress) return;
	owner.lastProgress = progress;
	const shut = owner.dom.shutter;
	shut.classList.toggle("ready", progress > 0);
	shut.style.setProperty("--scan-progress", String(progress));
}
function setLiveGuide(owner, info, video) {
	const { stage, guideSvg, guidePoly } = owner.dom;
	if (!video || !guidePoly.isConnected) return false;

	// Alle Layout-Reads gebündelt vor den DOM-Writes
	const sr = stage.getBoundingClientRect(), vr = video.getBoundingClientRect();
	const invW = 100 / Math.max(1, sr.width), invH = 100 / Math.max(1, sr.height);
	const left = (vr.left - sr.left) * invW, top = (vr.top - sr.top) * invH;
	const sx = (vr.width * invW) / info.sw, sy = (vr.height * invH) / info.sh;
	const q = info.quad;
	const pts =
		(left + q[0][0] * sx).toFixed(1) + "," + (top + q[0][1] * sy).toFixed(1) + " " +
		(left + q[1][0] * sx).toFixed(1) + "," + (top + q[1][1] * sy).toFixed(1) + " " +
		(left + q[2][0] * sx).toFixed(1) + "," + (top + q[2][1] * sy).toFixed(1) + " " +
		(left + q[3][0] * sx).toFixed(1) + "," + (top + q[3][1] * sy).toFixed(1);

	const lightOK = info.mean >= 62 && info.mean <= 235;
	const sharpOK = info.sharp >= 8;
	const contrastOK = info.contrast >= 16;
	const framingOK = info.area >= 0.12 && info.area <= 0.90 && info.margin >= 2;
	const stableReady = info.found && lightOK && sharpOK && contrastOK && framingOK && info.stable;
	const msg = stableReady ? "Blatt erkannt · bereit"
		: !info.found ? "Blatt vollständig ins Bild legen"
		: !framingOK ? "Blattrand vollständig sichtbar halten"
		: !sharpOK ? "Kamera ruhiger halten"
		: !lightOK ? (info.mean < 62 ? "Mehr Licht nötig" : "Zu hell / Spiegelung vermeiden")
		: !contrastOK ? "Kontrast zu gering"
		: "Dokument wird stabilisiert…";

	if (owner.lastPts !== pts) { owner.lastPts = pts; guidePoly.setAttribute("points", pts); }
	if (owner.lastGuideReady !== stableReady) {
		owner.lastGuideReady = stableReady;
		guideSvg.classList.toggle("ready", stableReady);
		guideSvg.classList.toggle("warn", !stableReady);
	}
	setQualityText(owner, msg);
	return stableReady;
}

export function stopLiveQuality(owner) {
	if (owner?.liveTimer) { clearInterval(owner.liveTimer); owner.liveTimer = 0; }
}

function startLiveQuality(video, owner, { isCurrent, onAutoCapture }) {
	if (!owner || !isCurrent(owner)) return;
	stopLiveQuality(owner);
	// Die Erkennung läuft im Worker. Während eine Prüfung läuft, wird der 340-ms-Takt
	// übersprungen; Ergebnisse nach Schließen/Wechsel des Scanners werden verworfen.
	const check = async () => {
		if (!isCurrent(owner) || owner.busy || owner.liveBusy || !video.videoWidth || !video.isConnected || coveredByRotateHint()) return;
		owner.liveBusy = true;
		try {
			const frame = await liveCheck(video);
			if (!isCurrent(owner) || owner.busy) return;
			const info = stabilizeLiveInfo(frame, owner);
			const ready = setLiveGuide(owner, info, video);
			if (!ready) {
				owner.liveStable = 0;
				setShutterReady(owner, 0);
				owner.liveMissing = info.found ? 0 : owner.liveMissing + 1;
				if (owner.liveMissing >= 3) owner.autoArmed = true;
				return;
			}
			owner.liveMissing = 0;
			owner.liveStable++;
			// Ring um den Auslöser: grün = bereit; mit Auto füllt er sich bis zur Aufnahme.
			setShutterReady(owner, owner.autoCapture && owner.autoArmed ? Math.min(1, owner.liveStable / 5) : 1);
			// Nach einer Aufnahme wartet Auto-Scan, bis das Blatt kurz aus dem Bild war.
			if (owner.autoCapture && !owner.autoArmed) setQualityText(owner, "Aufgenommen · nächstes Blatt hinlegen");
			// Während der Nachbearbeitung nie selbst auslösen.
			if (owner.autoCapture && owner.autoArmed && !owner.edit && owner.liveStable >= 5 && Date.now() > owner.autoCooldown) {
				owner.autoArmed = false;
				owner.liveStable = 0;
				owner.autoCooldown = Date.now() + 1800;
				onAutoCapture();
			}
		} catch (e) { console.warn("Heft: Live-Scan-Prüfung fehlgeschlagen", e); }
		finally { owner.liveBusy = false; }
	};
	check();
	owner.liveTimer = setInterval(check, 340);
}

function showCameraStopped(owner, isCurrent) {
	if (!owner || !isCurrent(owner) || !owner.wrap.isConnected) return;
	stopLiveQuality(owner);
	stopStream(owner.stream);
	owner.stream = null;
	owner.track = null;
	owner.torch = false;
	setStageNocam(owner, "Kameraverbindung wurde unterbrochen.", "<small>Bereits aufgenommene Scans bleiben erhalten.</small>");
	owner.dom.torchBtn.hidden = true;
	refreshShutter(owner);
	U.toast?.("Kamera wurde beendet — du kannst Fotos auswählen.", "error");
}

export async function connectCamera(ui, { isCurrent, onAutoCapture }) {
	const { wrap, dom } = ui;
	try {
		if (!navigator.mediaDevices?.getUserMedia) throw new Error("getUserMedia fehlt");

		const stream = await acquireStream();
		if (!isCurrent(ui) || !wrap.isConnected) { stopStream(stream); return; }
		ui.stream = stream;
		const video = dom.video;
		video.srcObject = stream;
		video.muted = true;
		video.setAttribute("playsinline", "");
		refreshShutter(ui);

		try { await video.play(); } catch (e2) { console.warn("Heft: Video-play blockiert", e2); }
		startLiveQuality(video, ui, { isCurrent, onAutoCapture });
		const track = stream.getVideoTracks?.()[0] || null;
		if (track) {
			ui.track = track;
			await setupTrack(ui, track);
			track.addEventListener("ended", () => showCameraStopped(ui, isCurrent), { once: true });
		}
		video.addEventListener("error", () => showCameraStopped(ui, isCurrent), { once: true });
	} catch (e) {
		console.warn("Heft: Kamera nicht verfügbar", e);
		if (isCurrent(ui)) {
			setStageNocam(ui, "Keine Kamera verfügbar oder Zugriff abgelehnt.");
			refreshShutter(ui);
		}
	}
}

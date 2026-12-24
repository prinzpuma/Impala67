"use strict";
// Scanner-Oberfläche des Hefts: Kamera mit Live-Prüfung und Auto-Scan, Aufnahmeleiste mit
// Hintergrund-Warteschlange, Nachbearbeitung (Ecken, Filter, Drehen) und Abschluss als PDF oder Heftseiten.
// Bildverarbeitung: heft-scan.js (SCANCORE, läuft im Web-Worker).
import { U } from "./util.js";
import { confirmStack } from "./ui.js";
import { SCANCORE } from "./heft-scan.js";
import { buildPdf, dataUrlBytes } from "./heft-export.js";
import { icon, lead } from "./icons.js";

const { SCAN_MODES, loadImg, quadArea, isConvex, detectQuadAsync, liveCheck, processShot, blobToDataUrl } = SCANCORE;

// Kappe für das Videobild, falls ImageCapture fehlt (sonst volle Sensorauflösung per takePhoto).
const CAPTURE_MAX_DIM = 4096;
const TAU = Math.PI * 2;
const SCAN_MODE_SET = new Set(SCAN_MODES.map((m) => m[0]));
const RETRYABLE_MEDIA_ERRORS = new Set(["OverconstrainedError", "ConstraintNotSatisfiedError", "NotFoundError"]);
const STREAM_ATTEMPTS = [
	{ facingMode: { ideal: "environment" }, width: { ideal: 3840 }, height: { ideal: 2160 } },
	{ facingMode: { ideal: "environment" }, width: { ideal: 1920 }, height: { ideal: 1440 } },
	true,
];
const QUALITY_NOTES = [
	["soft", "Weich"],
	["tooDark", "Dunkel"],
	["glare", "Spiegelung"],
	["flat", "Kontrast"],
];
const MED_BUF = new Float64Array(5);

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);
const cloneQuad = (q) => [
	[q[0][0], q[0][1]],
	[q[1][0], q[1][1]],
	[q[2][0], q[2][1]],
	[q[3][0], q[3][1]],
];
const isAutoCrop = (quad, w, h) => quadArea(quad) < w * h * 0.96;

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
function releaseImg(img, src) {
	if (img && img !== src && typeof img.close === "function") { try { img.close(); } catch {} }
}
function stopStream(stream) {
	try { stream?.getTracks().forEach((t) => t.stop()); } catch {}
}
function qualityNote(q) {
	if (!q) return "";
	for (let i = 0; i < QUALITY_NOTES.length; i++) {
		if (q[QUALITY_NOTES[i][0]]) return QUALITY_NOTES[i][1];
	}
	return "";
}
function setToggleBtn(btn, on) {
	btn.classList.toggle("active", on);
	btn.setAttribute("aria-pressed", String(on));
}
function setButtonText(btn, iconHtml, text) {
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
function createShotTile() {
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
function updateShotTile(t, sh, i, fresh) {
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
async function toJpegDataUrl(blob) {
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

// host: insertPages([{ src, w, h, scan }]), pickFiles(opts, cb), fileToImageData(file, maxDim, mime)
export function createScanner(host) {
	let scanUI = null;
	let editCommitT = 0;
	let rotateHintEl = null;

	const curEdit = () => scanUI?.edit || null;
	const coveredByRotateHint = () => {
		if (!rotateHintEl || !rotateHintEl.isConnected) rotateHintEl = document.getElementById("rotateHint");
		return !!rotateHintEl && getComputedStyle(rotateHintEl).display !== "none";
	};

	const CLICK_ACTIONS = Object.assign(Object.create(null), {
		hescanclose: () => requestClose(),
		hescanshot: () => scanCapture(),
		hescanpdf: () => scanFinishPdf(),
		hescanheft: () => scanFinishHeft(),
		hescanautocap: (owner, b) => toggleAutoCapture(owner, b),
		hescantorch: (owner, b) => toggleTorch(owner, b),
		hescanfilter: (owner, _b, val) => setGlobalMode(owner, val),
		hescanpick: () => scanPickFiles(),
		hescandelshot: (owner, _b, val) => removeShot(owner, owner.shots[Number(val)]),
		hescanedit: (_owner, _b, val) => openEdit(Number(val)),
		hescaneditback: () => closeEdit(),
		hescancompare: (_owner, b) => {
			const ed = curEdit();
			if (!ed) return;
			ed.compare = !ed.compare;
			setButtonText(b, lead("columns"), ed.compare ? "Nur Scan" : "Vorher/Nachher");
			b.setAttribute("aria-pressed", String(ed.compare));
			if (!ed.cornerMode && ed.sh.out) drawEditResult(ed.sh);
		},
		hescancorners: () => {
			const ed = curEdit();
			if (ed?.img) { ed.cornerMode = true; layoutEdit(); }
			else U.toast?.("Rohbild wird geladen…");
		},
		hescanmode: (_owner, _b, val) => {
			const ed = curEdit();
			if (!ed) return;
			ed.mode = val;
			for (const m of ed.dom.modeBtns) m.classList.toggle("active", m.dataset.hescanmode === val);
			queueEditReprocess();
		},
		hescanrot: () => {
			const ed = curEdit();
			if (!ed) return;
			ed.rot = (ed.rot + 1) % 4;
			setButtonText(ed.dom.rotBtn, lead("rotate"), "Drehen" + (ed.rot ? " (" + (ed.rot * 90) + "°)" : ""));
			queueEditReprocess();
		},
		hescandel: (owner) => {
			const ed = curEdit();
			if (!ed) return;
			const sh = ed.sh;
			closeEdit();
			removeShot(owner, sh);
		},
		hescandone: () => finishEdit(),
	});

	async function openScanner() {
		if (scanUI) return;

		const filters = SCAN_MODES.map((m) =>
			'<button type="button" data-hescanfilter="' + m[0] + '" aria-pressed="' + (m[0] === "color" ? "true" : "false") + '"' + (m[0] === "color" ? ' class="active"' : "") + ">" + m[1] + "</button>").join("");
		const wrap = document.createElement("div");
		wrap.className = "heft-scan";
		// Aufbau fürs Querformat (Normalfall): links die Aufnahmen, Mitte die Kamera, rechts die Bedienleiste
		// mit Auslöser. Hochformat (Tablet) ordnet dieselben Teile per CSS untereinander an.
		wrap.innerHTML =
			'<div class="heft-scan-shots" aria-label="Aufnahmen"></div>' +
			'<div class="heft-scan-stage"><video autoplay playsinline muted></video>' +
				'<svg class="heft-scan-guide" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true"><polygon points="7,7 93,7 93,93 7,93"></polygon></svg>' +
				'<div class="heft-scan-quality" data-hescanquality="1" role="status" aria-live="polite">Kamera wird geprüft…</div>' +
				'<div class="heft-scan-flash" aria-hidden="true"></div></div>' +
			'<div class="heft-scan-rail">' +
				'<div class="heft-scan-top"><b>Scannen<small data-hescancount="1">Noch keine Seite</small></b><button type="button" data-hescanclose="1" title="Schließen" aria-label="Schließen">' + icon("x") + '</button></div>' +
				'<div class="heft-scan-modes" role="group" aria-label="Filter für neue und vorhandene Seiten">' + filters + '</div>' +
				'<div class="heft-scan-tools">' +
					'<button type="button" data-hescanautocap="1" aria-pressed="false" title="Automatisch auslösen, sobald ein Blatt ruhig erkannt ist">' + lead("zap") + 'Auto</button>' +
					'<button type="button" data-hescantorch="1" aria-pressed="false" title="Taschenlampe" hidden>' + lead("flashlight") + 'Licht</button>' +
					'<button type="button" data-hescanpick="1" title="Fotos oder Bilder auswählen">' + lead("image") + 'Fotos</button>' +
				'</div>' +
				'<button type="button" class="heft-scan-shutter" data-hescanshot="1" title="Seite aufnehmen" aria-label="Seite aufnehmen" disabled></button>' +
				'<div class="heft-scan-actions">' +
					'<button type="button" data-hescanpdf="1" title="Als PDF speichern" disabled>' + lead("file") + 'PDF</button>' +
					'<button type="button" class="primary" data-hescanheft="1" disabled>' + lead("notebook") + 'Ins Heft</button>' +
				'</div>' +
			'</div>' +
			'<div class="heft-scan-busy" hidden><span>Seiten werden vorbereitet…</span></div>';
		document.body.appendChild(wrap);

		const busyEl = wrap.querySelector(".heft-scan-busy");
		const guideSvg = wrap.querySelector(".heft-scan-guide");
		const dom = {
			strip: wrap.querySelector(".heft-scan-shots"),
			stage: wrap.querySelector(".heft-scan-stage"),
			video: wrap.querySelector("video"),
			guideSvg,
			guidePoly: guideSvg.querySelector("polygon"),
			quality: wrap.querySelector("[data-hescanquality]"),
			flash: wrap.querySelector(".heft-scan-flash"),
			count: wrap.querySelector("[data-hescancount]"),
			filterBtns: wrap.querySelectorAll("[data-hescanfilter]"),
			torchBtn: wrap.querySelector("[data-hescantorch]"),
			shutter: wrap.querySelector(".heft-scan-shutter"),
			pdfBtn: wrap.querySelector("[data-hescanpdf]"),
			heftBtn: wrap.querySelector("[data-hescanheft]"),
			busyEl,
			busySpan: busyEl.querySelector("span"),
		};
		const ui = {
			wrap, dom, stream: null, track: null, torch: false, shots: [], stripCount: 0, edit: null,
			mode: "color", busy: false, exporting: false, pending: 0, queue: Promise.resolve(),
			liveTimer: 0, liveBusy: false, liveStable: 0, liveMissing: 0, liveHistory: [],
			liveQuad: [[0, 0], [0, 0], [0, 0], [0, 0]],
			autoCapture: false, autoArmed: true, autoCooldown: 0,
			lastPts: "", lastQualityMsg: "Kamera wird geprüft…", lastGuideReady: null, lastProgress: -1,
			lastTotal: 0, lastReady: 0, lastEnabled: false,
		};
		scanUI = ui;
		wrap.addEventListener("click", onScanClick);
		ui.onResize = () => onScannerResize(ui);
		addEventListener("resize", ui.onResize);
		try {
			if (!navigator.mediaDevices?.getUserMedia) throw new Error("getUserMedia fehlt");

			const stream = await acquireStream();
			if (scanUI !== ui || !wrap.isConnected) { stopStream(stream); return; }
			ui.stream = stream;
			const video = dom.video;
			video.srcObject = stream;
			video.muted = true;
			video.setAttribute("playsinline", "");
			refreshShutter(ui);

			try { await video.play(); } catch (e2) { console.warn("Heft: Video-play blockiert", e2); }
			startLiveQuality(video, ui);
			const track = stream.getVideoTracks?.()[0] || null;
			if (track) {
				ui.track = track;
				await setupTrack(ui, track);
				track.addEventListener("ended", () => showCameraStopped(ui), { once: true });
			}
			video.addEventListener("error", () => showCameraStopped(ui), { once: true });
		} catch (e) {
			console.warn("Heft: Kamera nicht verfügbar", e);
			if (scanUI === ui) {
				setStageNocam(ui, "Keine Kamera verfügbar oder Zugriff abgelehnt.");
				refreshShutter(ui);
			}
		}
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

	async function toggleTorch(owner, b) {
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
	function refreshShutter(owner) {
		owner.dom.shutter.disabled = owner.busy || !owner.stream;
	}

	function showCameraStopped(owner) {
		if (!owner || scanUI !== owner || !owner.wrap.isConnected) return;
		stopLiveQuality();
		stopStream(owner.stream);
		owner.stream = null;
		owner.track = null;
		owner.torch = false;
		setStageNocam(owner, "Kameraverbindung wurde unterbrochen.", "<small>Bereits aufgenommene Scans bleiben erhalten.</small>");
		owner.dom.torchBtn.hidden = true;
		refreshShutter(owner);
		U.toast?.("Kamera wurde beendet — du kannst Fotos auswählen.", "error");
	}

	function closeScanner() {
		const owner = scanUI;
		if (!owner) return;
		closeEdit();
		stopLiveQuality();
		removeEventListener("resize", owner.onResize);
		clearTimeout(owner.resizeT);
		stopStream(owner.stream);
		owner.shots.forEach(revokeThumb);
		try { owner.wrap.remove(); } catch {}
		scanUI = null;
	}

	// Schließen mit Aufnahmen, die noch nicht eingefügt oder gespeichert sind: erst nachfragen.
	// Rückfrage über dem Scanner (UI.confirmStack), weil #overlay (U.confirm) darunter liegt.
	async function requestClose() {
		const owner = scanUI;
		if (!owner) return;
		const n = owner.shots.length;
		if (!n) { closeScanner(); return; }
		if (owner.asking) return;
		owner.asking = true;
		const discard = await confirmStack({
			title: "Scans verwerfen?", hint: (n === 1 ? "1 Scan ist" : n + " Scans sind") + " noch nicht gespeichert.",
			ok: "Verwerfen", cancel: "Weiter scannen", danger: true, alert: true,
		});
		owner.asking = false;
		if (discard && scanUI === owner) closeScanner();
	}

	// Drehen oder Fenstergröße ändern: Kamerabild und Rahmen wechseln die Lage. Erkennung neu
	// beginnen und Auto-Scan kurz pausieren, damit kein Bild mitten in der Drehung ausgelöst wird;
	// eine offene Nachbearbeitung danach neu einpassen.
	function onScannerResize(owner) {
		if (scanUI !== owner) return;
		owner.liveHistory.length = 0;
		owner.liveStable = 0;
		owner.autoCooldown = Math.max(owner.autoCooldown, Date.now() + 1200);
		if (owner.edit) owner.edit.rect = null;
		clearTimeout(owner.resizeT);
		owner.resizeT = setTimeout(() => {
			const ed = curEdit();
			if (scanUI !== owner || !ed) return;
			if (ed.cornerMode) layoutEdit();
			else if (ed.sh.out) drawEditResult(ed.sh);
		}, 150);
	}

	function stabilizeLiveInfo(info, owner) {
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
	function setQualityText(owner, msg) {
		if (owner.lastQualityMsg === msg) return;
		owner.lastQualityMsg = msg;
		owner.dom.quality.textContent = msg;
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
	function startLiveQuality(video, owner) {
		if (!owner || scanUI !== owner) return;
		stopLiveQuality();
		// Die Erkennung läuft im Worker. Während eine Prüfung läuft, wird der 340-ms-Takt
		// übersprungen; Ergebnisse nach Schließen/Wechsel des Scanners werden verworfen.
		const check = async () => {
			if (scanUI !== owner || owner.busy || owner.liveBusy || !video.videoWidth || !video.isConnected || coveredByRotateHint()) return;
			owner.liveBusy = true;
			try {
				const frame = await liveCheck(video);
				if (scanUI !== owner || owner.busy) return;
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
					scanCapture(true);
				}
			} catch (e) { console.warn("Heft: Live-Scan-Prüfung fehlgeschlagen", e); }
			finally { owner.liveBusy = false; }
		};
		check();
		owner.liveTimer = setInterval(check, 340);
	}
	function setShutterReady(owner, progress) {
		if (owner.lastProgress === progress) return;
		owner.lastProgress = progress;
		const shut = owner.dom.shutter;
		shut.classList.toggle("ready", progress > 0);
		shut.style.setProperty("--scan-progress", String(progress));
	}
	function stopLiveQuality() {
		if (scanUI?.liveTimer) { clearInterval(scanUI.liveTimer); scanUI.liveTimer = 0; }
	}
	// Overlay nur noch für Abschluss und Export; die Aufbereitung läuft im Hintergrund.
	function setScanBusy(on, label) {
		if (!scanUI) return;
		scanUI.dom.busyEl.hidden = !on;
		if (label) scanUI.dom.busySpan.textContent = label;
	}
	function flashShot(owner) {
		const flash = owner.dom.flash;
		if (flash?.isConnected) { flash.classList.remove("go"); void flash.offsetWidth; flash.classList.add("go"); }
		navigator.vibrate?.(15);
	}

	function onScanClick(e) {
		const b = e.target.closest("button");
		const owner = scanUI;
		if (!b || !owner) return;
		const d = b.dataset;
		for (const k in d) {
			const fn = CLICK_ACTIONS[k];
			if (fn) { fn(owner, b, d[k]); return; }
		}
	}
	function toggleAutoCapture(owner, b) {
		owner.autoCapture = !owner.autoCapture;
		// Nicht neu scharf schalten: Liegt das eben aufgenommene Blatt noch da, käme es sonst doppelt.
		// autoArmed ist beim Öffnen an und wird nach jeder Aufnahme erst durch einen Blattwechsel wieder gesetzt.
		owner.liveStable = 0;
		setToggleBtn(b, owner.autoCapture);
		b.title = owner.autoCapture ? "Auto-Scan an: löst aus, sobald ein Blatt ruhig erkannt ist" : "Automatisch auslösen, sobald ein Blatt ruhig erkannt ist";
	}

	async function scanCapture(isAuto = false) {
		const owner = scanUI;
		if (!owner || owner.busy) return;

		if (!isAuto) { owner.autoArmed = false; owner.liveStable = 0; owner.autoCooldown = Date.now() + 1800; }
		const video = owner.dom.video;
		if (!video || !video.isConnected) return;

		owner.busy = true;
		refreshShutter(owner);
		let src = null;
		try {
			if (!video.videoWidth) { try { await video.play(); } catch {} }
			if (scanUI !== owner) return;
			if (!video.videoWidth) { U.toast?.("Kamera startet noch — kurz warten und erneut tippen", "error"); return; }
			src = await grabFrame(owner, video);
		} catch (e) {
			console.warn("Heft: Aufnahme fehlgeschlagen", e);
			U.toast?.("Scan fehlgeschlagen", "error");
		} finally {
			if (scanUI === owner) { owner.busy = false; refreshShutter(owner); }
		}
		if (!src || scanUI !== owner) return;
		flashShot(owner);
		queueShot(owner, src);
	}
	// Volle Sensorauflösung per ImageCapture; sonst (oder bei Fehler) das Videobild als Canvas.
	async function grabFrame(owner, video) {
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

	// ---- Warteschlange: Seiten werden nacheinander aufbereitet, die Oberfläche bleibt bedienbar.
	function enqueue(owner, task) {
		owner.pending++;
		owner.queue = owner.queue.then(async () => {
			try { if (scanUI === owner) await task(); }
			catch (e) { console.warn("Heft: Scan-Warteschlange", e); }
			finally {
				owner.pending--;
				if (scanUI === owner) renderShots();
			}
		});
		renderShots();
		return owner.queue;
	}
	async function waitQueueIdle(owner) {
		while (scanUI === owner && owner.pending > 0) await owner.queue;
	}
	const isLive = (owner, sh) => scanUI === owner && owner.shots.includes(sh);

	// Seite aufbereiten. rev verwirft Ergebnisse, die von einer neueren Aufbereitung überholt wurden.
	function queueProcess(owner, sh, snapshot, onDone) {
		const rev = ++sh.rev;
		enqueue(owner, async () => {
			if (!isLive(owner, sh)) return;
			try {
				if (!sh.quad) await detectShot(sh);
				const out = snapshot ? await processShot(sh, snapshot) : await processShot(sh);
				if (!isLive(owner, sh) || sh.rev !== rev) return;
				sh.out = out;
				sh.failed = false;
				setThumb(sh, out);
				onDone?.();
			} catch (e) {
				console.warn("Heft: Scan-Aufbereitung fehlgeschlagen", e);
				if (isLive(owner, sh) && sh.rev === rev) {
					sh.failed = true;
					U.toast?.("Eine Seite konnte nicht aufbereitet werden", "error");
				}
			}
		});
	}
	// Ausgangsbild lesen, Größe und Eckenvorschlag ermitteln (nur beim ersten Durchlauf einer Seite).
	async function detectShot(sh) {
		const img = await loadImg(sh.src);
		try {
			const w = img.naturalWidth || img.width, h = img.naturalHeight || img.height;
			// Erkennung im Worker, damit das Hinzufügen einer Aufnahme die Bedienung nicht blockiert
			const quad = await detectQuadAsync(img, w, h);
			sh.w = w; sh.h = h; sh.quad = quad;
			sh.autoCrop = isAutoCrop(quad, w, h);
		} finally { releaseImg(img, sh.src); }
	}
	function queueShot(owner, src) {
		const sh = { src, w: 0, h: 0, quad: null, autoCrop: true, mode: owner.mode, rot: 0, out: null, thumbUrl: "", rev: 0, failed: false, tile: null };
		owner.shots.push(sh);
		queueProcess(owner, sh, null);
	}
	function setGlobalMode(owner, mode) {
		if (!SCAN_MODE_SET.has(mode)) return;
		owner.mode = mode;
		for (const b of owner.dom.filterBtns) setToggleBtn(b, b.dataset.hescanfilter === mode);
		for (const sh of owner.shots) {
			if (sh.mode === mode) continue;
			sh.mode = mode;
			queueProcess(owner, sh, null);
		}
	}
	function removeShot(owner, sh) {
		const idx = sh ? owner.shots.indexOf(sh) : -1;
		if (idx < 0) return;
		owner.shots.splice(idx, 1);
		sh.rev++; // laufende Aufbereitung dieser Seite verwerfen
		revokeThumb(sh);
		sh.tile?.el.remove();
		sh.tile = null;
		renderShots();
		U.toast?.("Seite " + (idx + 1) + " gelöscht");
	}

	// ---- Thumbnails: ObjectURLs nur für fertige Scans, beim Ersetzen, Löschen und Schließen freigegeben.
	function revokeThumb(sh) {
		if (sh.thumbUrl) { try { URL.revokeObjectURL(sh.thumbUrl); } catch {} sh.thumbUrl = ""; }
	}
	function setThumb(sh, out) {
		revokeThumb(sh);
		sh.thumbUrl = URL.createObjectURL(out.blob);
	}
	function renderShots() {
		const owner = scanUI;
		if (!owner) return;
		const { strip, count, pdfBtn, heftBtn } = owner.dom;
		const shots = owner.shots, total = shots.length;
		const before = owner.stripCount;
		const grew = total > before;
		owner.stripCount = total;

		let readyCount = 0;
		let frag = null;
		for (let i = 0; i < total; i++) {
			const sh = shots[i];
			if (sh.out) readyCount++;
			let t = sh.tile;
			if (!t) {
				t = sh.tile = createShotTile();
				(frag || (frag = document.createDocumentFragment())).appendChild(t.el);
			}
			updateShotTile(t, sh, i, grew && i >= before);
		}
		if (frag) strip.appendChild(frag);
		if (grew) { strip.scrollLeft = strip.scrollWidth; strip.scrollTop = strip.scrollHeight; }

		if (owner.lastTotal !== total) {
			owner.lastTotal = total;
			count.textContent = !total ? "Noch keine Seite" : total === 1 ? "1 Seite" : total + " Seiten";
		}
		const enabled = readyCount > 0 || owner.pending > 0;
		if (owner.lastEnabled !== enabled) {
			owner.lastEnabled = enabled;
			pdfBtn.disabled = heftBtn.disabled = !enabled;
		}
		if (owner.lastReady !== readyCount) {
			owner.lastReady = readyCount;
			setButtonText(heftBtn, lead("notebook"), "Ins Heft" + (readyCount ? " (" + readyCount + ")" : ""));
		}
	}
	function scanPickFiles() {
		const owner = scanUI;
		if (!owner) return;
		host.pickFiles({ multiple: true, capture: true }, async (files) => {
			for (const f of files) {
				if (scanUI !== owner) return;
				try {
					const im = await host.fileToImageData(f, 2400, "image/png");
					if (scanUI !== owner) return;
					queueShot(owner, im.src);
				} catch (e) {
					console.warn("Heft: Scan-Foto fehlgeschlagen", e);
					U.toast?.("Foto konnte nicht gelesen werden", "error");
				}
			}
		});
	}

	// ---- Nachbearbeitung
	function fitStageScale(el, contentW, contentH) {
		const stageW = el.clientWidth || window.innerWidth;
		const stageH = el.clientHeight || Math.max(180, window.innerHeight - 170);
		return Math.max(0.02, Math.min((stageW - 24) / contentW, (stageH - 24) / contentH));
	}
	function queueCornerReprocess() {
		clearTimeout(editCommitT);
		editCommitT = setTimeout(() => { editCommitT = 0; queueEditReprocess(); }, 160);
	}
	function syncShotWithEdit(sh, ed) {
		sh.quad = cloneQuad(ed.quad);
		sh.mode = ed.mode;
		sh.rot = ed.rot;
		sh.autoCrop = isAutoCrop(sh.quad, sh.w, sh.h);
		return { quad: cloneQuad(sh.quad), mode: sh.mode, rot: sh.rot, commit: false };
	}
	function queueEditReprocess() {
		const owner = scanUI, ed = curEdit();
		if (!owner || !ed) return;
		const sh = ed.sh;
		const snapshot = syncShotWithEdit(sh, ed);
		ed.dirty = false;
		queueProcess(owner, sh, snapshot, () => {
			if (curEdit() === ed && !ed.cornerMode && sh.out) drawEditResult(sh);
		});
	}

	function paintEditResult(ed, bmp) {
		const { stage, cv, ctx: x } = ed.dom;
		const k = fitStageScale(stage, bmp.width, bmp.height);
		cv.width = Math.max(1, Math.round(bmp.width * k));
		cv.height = Math.max(1, Math.round(bmp.height * k));
		x.clearRect(0, 0, cv.width, cv.height);
		if (ed.compare && ed.img) {
			const half = cv.width / 2;
			x.drawImage(ed.img, 0, 0, half, cv.height);
			x.drawImage(bmp, half, 0, half, cv.height);
			x.fillStyle = "rgba(3,5,10,.7)";
			x.fillRect(0, 0, cv.width, 21);
			x.strokeStyle = "rgba(255,255,255,.8)"; x.lineWidth = 2;
			x.beginPath(); x.moveTo(half, 0); x.lineTo(half, cv.height); x.stroke();
			x.fillStyle = "#fff"; x.font = "600 11px -apple-system,sans-serif"; x.textAlign = "center";
			x.fillText("VORHER", half / 2, 14); x.fillText("AUFBEREITET", half + half / 2, 14);
		} else {
			x.drawImage(bmp, 0, 0, cv.width, cv.height);
		}
		x.fillStyle = "rgba(3,5,10,0.55)";
		x.fillRect(0, cv.height - 22, cv.width, 22);
		x.fillStyle = "rgba(255,255,255,0.88)";
		x.font = "11px -apple-system,sans-serif";
		x.textAlign = "center";
		x.fillText(ed.compare ? "Links Rohfoto · rechts entzerrter und aufbereiteter Scan" : "Aufbereitet · Ecken anpassen für manuellen Zuschnitt", cv.width / 2, cv.height - 7);
	}
	function drawEditResult(sh) {
		const ed = curEdit();
		if (!ed || ed.sh !== sh || !sh.out) return;
		const blob = sh.out.blob;
		if (ed.outBmp && ed.outBlob === blob) {
			paintEditResult(ed, ed.outBmp);
			return;
		}
		const seq = ++ed.drawSeq;
		createImageBitmap(blob).then((bmp) => {
			if (curEdit() !== ed || seq !== ed.drawSeq) { bmp.close(); return; }
			releaseImg(ed.outBmp);
			ed.outBlob = blob;
			ed.outBmp = bmp;
			if (!ed.cornerMode) paintEditResult(ed, bmp);
		}).catch((e) => console.warn("Heft: Vorschau laden fehlgeschlagen", e));
	}
	function openEdit(i) {
		const owner = scanUI;
		const sh = owner?.shots[i];
		if (!sh) return;
		if (!sh.quad) { U.toast?.("Seite wird noch aufbereitet…"); return; }
		closeEdit();
		const ed = document.createElement("div");
		ed.className = "heft-scan-edit";
		ed.innerHTML =
			'<div class="heft-scan-top"><b>Scan ' + (i + 1) + ' bearbeiten</b><button type="button" data-hescaneditback="1" title="Zurück" aria-label="Zurück">' + icon("x") + '</button></div>' +
			'<div class="heft-scan-editstage"><canvas></canvas></div>' +
			'<div class="heft-scan-modes">' + SCAN_MODES.map((m) =>
				'<button type="button" data-hescanmode="' + m[0] + '" class="' + (sh.mode === m[0] ? "active" : "") + '">' + m[1] + '</button>').join("") + '</div>' +
			'<div class="heft-scan-editbar">' +
				'<button type="button" data-hescancompare="1" aria-pressed="false">' + lead("columns") + 'Vorher/Nachher</button>' +
				'<button type="button" data-hescancorners="1">' + lead("expand") + 'Ecken anpassen</button>' +
				'<button type="button" data-hescanrot="1">' + lead("rotate") + 'Drehen' + (sh.rot ? " (" + (sh.rot * 90) + "°)" : "") + '</button>' +
				'<button type="button" data-hescandel="1">' + lead("trash") + 'Löschen</button>' +
				'<button type="button" class="heft-scan-apply" data-hescandone="1">' + lead("check") + 'Fertig</button>' +
			'</div>';
		owner.wrap.appendChild(ed);

		const cv = ed.querySelector("canvas");
		const state = {
			sh, el: ed,
			dom: { stage: ed.querySelector(".heft-scan-editstage"), cv, ctx: cv.getContext("2d"), rotBtn: ed.querySelector("[data-hescanrot]"), modeBtns: ed.querySelectorAll("[data-hescanmode]") },
			quad: cloneQuad(sh.quad), mode: sh.mode || "color", rot: sh.rot || 0,
			img: null, outBlob: null, outBmp: null, drawSeq: 0,
			drag: -1, k: 1, rect: null, raf: 0, cornerMode: false, compare: false, dirty: false,
		};
		owner.edit = state;
		cv.addEventListener("pointerdown", onEditDown);
		cv.addEventListener("pointermove", onEditMove);
		cv.addEventListener("pointerup", onEditUp);
		cv.addEventListener("pointercancel", onEditUp);

		if (sh.out) drawEditResult(sh);
		loadImg(sh.src).then((img) => {
			if (curEdit() !== state) { releaseImg(img, sh.src); return; }
			state.img = img;
			if (sh.out) drawEditResult(sh);
			else layoutEdit();
		}).catch((e) => console.warn("Heft: Rohbild laden fehlgeschlagen", e));
	}
	function closeEdit() {
		clearTimeout(editCommitT); editCommitT = 0;
		const ed = curEdit();
		if (!ed) return;
		if (ed.raf) { cancelAnimationFrame(ed.raf); ed.raf = 0; }
		releaseImg(ed.outBmp);
		releaseImg(ed.img, ed.sh.src);
		ed.dom.cv.width = ed.dom.cv.height = 0;
		ed.el.remove();
		scanUI.edit = null;
	}
	function layoutEdit() {
		const ed = curEdit();
		if (!ed || !ed.img) return;
		const { stage, cv } = ed.dom;
		ed.rect = null;
		ed.k = fitStageScale(stage, ed.sh.w, ed.sh.h);
		cv.width = Math.max(1, Math.round(ed.sh.w * ed.k));
		cv.height = Math.max(1, Math.round(ed.sh.h * ed.k));
		drawEdit();
	}
	function drawEdit() {
		const ed = curEdit();
		if (!ed || !ed.img) return;
		const { cv, ctx: x } = ed.dom;
		const k = ed.k, q = ed.quad;
		x.clearRect(0, 0, cv.width, cv.height);
		x.drawImage(ed.img, 0, 0, cv.width, cv.height);

		x.save();
		x.fillStyle = "rgba(3,5,10,0.55)";
		x.beginPath();
		x.rect(0, 0, cv.width, cv.height);
		x.moveTo(q[0][0] * k, q[0][1] * k);
		for (let i = 3; i >= 1; i--) x.lineTo(q[i][0] * k, q[i][1] * k);
		x.closePath();
		x.fill("evenodd");
		x.restore();

		x.strokeStyle = "#6fc3ff"; x.lineWidth = 2;
		x.beginPath();
		x.moveTo(q[0][0] * k, q[0][1] * k);
		for (let i = 1; i < 4; i++) x.lineTo(q[i][0] * k, q[i][1] * k);
		x.closePath();
		x.stroke();

		x.fillStyle = "rgba(111,195,255,0.25)";
		x.beginPath();
		for (let i = 0; i < 4; i++) { const px = q[i][0] * k, py = q[i][1] * k; x.moveTo(px + 10, py); x.arc(px, py, 10, 0, TAU); }
		x.fill();
		x.fillStyle = "#6fc3ff";
		x.beginPath();
		for (let i = 0; i < 4; i++) { const px = q[i][0] * k, py = q[i][1] * k; x.moveTo(px + 5, py); x.arc(px, py, 5, 0, TAU); }
		x.fill();
	}
	function onEditDown(e) {
		const ed = curEdit();
		if (!ed || !ed.img) return;

		if (!ed.cornerMode) {
			ed.cornerMode = true;
			layoutEdit();
			return;
		}
		e.preventDefault();
		const cv = ed.dom.cv;
		cv.setPointerCapture(e.pointerId);
		const r = ed.rect = cv.getBoundingClientRect();
		const k = ed.k || 1;
		const px = ((e.clientX - r.left) * (cv.width / Math.max(1, r.width))) / k;
		const py = ((e.clientY - r.top) * (cv.height / Math.max(1, r.height))) / k;
		const rr = 34 / k;
		let best = -1, bd = rr * rr;
		for (let i = 0; i < 4; i++) {
			const dx = ed.quad[i][0] - px, dy = ed.quad[i][1] - py, d2 = dx * dx + dy * dy;
			if (d2 <= bd) { bd = d2; best = i; }
		}
		ed.drag = best;
	}
	function onEditMove(e) {
		const ed = curEdit();
		if (!ed || ed.drag < 0) return;
		e.preventDefault();
		const cv = ed.dom.cv;
		const r = ed.rect || (ed.rect = cv.getBoundingClientRect());
		const k = ed.k || 1;
		const pt = ed.quad[ed.drag];
		pt[0] = clamp(((e.clientX - r.left) * (cv.width / Math.max(1, r.width))) / k, 0, ed.sh.w);
		pt[1] = clamp(((e.clientY - r.top) * (cv.height / Math.max(1, r.height))) / k, 0, ed.sh.h);
		if (!ed.raf) {
			ed.raf = requestAnimationFrame(() => {
				ed.raf = 0;
				if (curEdit() === ed && ed.cornerMode) drawEdit();
			});
		}
	}
	function onEditUp() {
		const ed = curEdit();
		if (!ed) return;
		ed.rect = null;
		const was = ed.drag;
		ed.drag = -1;
		if (was < 0) return;
		if (ed.raf) { cancelAnimationFrame(ed.raf); ed.raf = 0; drawEdit(); }
		const sh = ed.sh;

		if (quadArea(ed.quad) < sh.w * sh.h * 0.015 || !isConvex(ed.quad)) {
			ed.quad = cloneQuad(sh.quad);
			drawEdit();
			U.toast?.("Ecken dürfen sich nicht kreuzen und müssen ausreichend Abstand haben.", "error");
			return;
		}
		ed.dirty = true;
		queueCornerReprocess();
	}
	function finishEdit() {
		const owner = scanUI, ed = curEdit();
		if (!owner || !ed) return;
		clearTimeout(editCommitT); editCommitT = 0;
		const sh = ed.sh;
		// Nur neu aufbereiten, wenn sich etwas geändert hat oder die Seite fehlgeschlagen ist.
		if (owner.shots.includes(sh) && (ed.dirty || sh.failed)) queueProcess(owner, sh, syncShotWithEdit(sh, ed));
		closeEdit();
		renderShots();
	}

	// ---- Abschluss: auf die Warteschlange warten, dann fertige Scans als Data-URLs liefern.
	async function collectReadyPages(owner, jpeg) {
		if (owner.exporting) return null;
		owner.exporting = true;
		setScanBusy(true, "Seiten werden vorbereitet…");
		try {
			await waitQueueIdle(owner);
			if (scanUI !== owner) return null;
			const ready = owner.shots.filter((sh) => sh.out);
			if (!ready.length) { U.toast?.("Keine fertigen Scans zum Export", "error"); return null; }
			const pages = [];
			for (const sh of ready) {
				if (scanUI !== owner) return null;
				const { blob, w, h } = sh.out;
				const dataUrl = jpeg && blob.type !== "image/jpeg" ? await toJpegDataUrl(blob) : await blobToDataUrl(blob);
				pages.push({ dataUrl, w, h });
			}
			return pages;
		} catch (e) {
			console.warn("Heft: Seiten vorbereiten fehlgeschlagen", e);
			U.toast?.("Seiten konnten nicht vorbereitet werden", "error");
			return null;
		} finally {
			if (scanUI === owner) setScanBusy(false);
			owner.exporting = false;
		}
	}
	async function scanFinishPdf() {
		const owner = scanUI;
		if (!owner) return;
		const pages = await collectReadyPages(owner, true);
		if (!pages || scanUI !== owner) return;
		try {
			const bytes = buildPdf(pages.map((p) => ({ bytes: dataUrlBytes(p.dataUrl), w: p.w, h: p.h })));
			U.downloadBlob("scan-" + new Date().toISOString().slice(0, 10) + ".pdf", new Blob([bytes], { type: "application/pdf" }));
			U.toast?.("PDF mit " + pages.length + " Seite(n) gespeichert");
		} catch (e) {
			console.warn("Heft: PDF erzeugen fehlgeschlagen", e);
			U.toast?.("PDF konnte nicht erzeugt werden", "error");
		}
	}
	async function scanFinishHeft() {
		const owner = scanUI;
		if (!owner) return;
		const pages = await collectReadyPages(owner, false);
		if (!pages || scanUI !== owner) return;
		closeScanner();
		host.insertPages(pages.map((p) => ({ src: p.dataUrl, w: p.w, h: p.h, scan: true })));
	}

	// Escape schließt zuerst die Nachbearbeitung, dann den Scanner. true = behandelt.
	function handleEscape() {
		if (scanUI?.edit) { closeEdit(); return true; }
		if (scanUI) { requestClose(); return true; }
		return false;
	}

	return { open: openScanner, close: closeScanner, handleEscape };
}

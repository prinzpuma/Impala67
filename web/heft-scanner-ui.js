"use strict";
// Scanner-Oberfläche des Hefts: Shell, Aufnahmeleiste mit Hintergrund-Warteschlange
// und Abschluss als PDF oder Heftseiten.
// Bildverarbeitung: heft-scan.js (SCANCORE, läuft im Web-Worker).
import { U } from "./util.js";
import { confirmStack } from "./ui.js";
import { SCANCORE } from "./heft-scan.js";
import { buildPdf, dataUrlBytes } from "./heft-export.js";
import { icon, lead } from "./icons.js";
import {
	createShotTile, isAutoCrop, releaseImg, revokeThumb, setButtonText,
	setThumb, setToggleBtn, stopStream, toJpegDataUrl, updateShotTile,
} from "./heft-scanner-helpers.js";
import {
	connectCamera, flashShot, grabFrame, refreshShutter,
	stopLiveQuality, toggleAutoCapture, toggleTorch,
} from "./heft-scanner-camera.js";
import { createEditController } from "./heft-scanner-edit.js";

const { SCAN_MODES, loadImg, detectQuadAsync, processShot, blobToDataUrl } = SCANCORE;
const SCAN_MODE_SET = new Set(SCAN_MODES.map((m) => m[0]));

// host: insertPages([{ src, w, h, scan }]), pickFiles(opts, cb), fileToImageData(file, maxDim, mime)
export function createScanner(host) {
	let scanUI = null;

	const editCtrl = createEditController({
		getOwner: () => scanUI,
		queueProcess,
		renderShots,
		removeShot,
	});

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
		hescanedit: (_owner, _b, val) => editCtrl.openEdit(Number(val)),
		hescaneditback: () => editCtrl.closeEdit(),
		hescancompare: (_owner, b) => editCtrl.toggleCompare(b),
		hescancorners: () => editCtrl.enterCornerMode(),
		hescanmode: (_owner, _b, val) => editCtrl.setMode(val),
		hescanrot: () => editCtrl.rotate(),
		hescandel: (owner) => editCtrl.deleteCurrent(owner),
		hescandone: () => editCtrl.finishEdit(),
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
		await connectCamera(ui, {
			isCurrent: (o) => scanUI === o,
			onAutoCapture: () => scanCapture(true),
		});
	}

	function closeScanner() {
		const owner = scanUI;
		if (!owner) return;
		editCtrl.closeEdit();
		stopLiveQuality(owner);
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
			const ed = editCtrl.curEdit();
			if (scanUI !== owner || !ed) return;
			if (ed.cornerMode) editCtrl.layoutEdit();
			else if (ed.sh.out) editCtrl.drawEditResult(ed.sh);
		}, 150);
	}

	// Overlay nur noch für Abschluss und Export; die Aufbereitung läuft im Hintergrund.
	function setScanBusy(on, label) {
		if (!scanUI) return;
		scanUI.dom.busyEl.hidden = !on;
		if (label) scanUI.dom.busySpan.textContent = label;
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
		if (scanUI?.edit) { editCtrl.closeEdit(); return true; }
		if (scanUI) { requestClose(); return true; }
		return false;
	}

	return { open: openScanner, close: closeScanner, handleEscape };
}

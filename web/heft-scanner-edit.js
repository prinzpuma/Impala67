"use strict";
// Nachbearbeitung einzelner Scans: Vorschau (optional Vorher/Nachher),
// manuelles Ziehen der vier Blattecken, Filterwahl, Drehen und Löschen.
import { U } from "./util.js";
import { SCANCORE } from "./heft-scan.js";
import { icon, lead } from "./icons.js";
import { clamp, cloneQuad, fitStageScale, isAutoCrop, releaseImg, setButtonText } from "./heft-scanner-helpers.js";

const { SCAN_MODES, loadImg, quadArea, isConvex } = SCANCORE;
const TAU = Math.PI * 2;

export function createEditController({ getOwner, queueProcess, renderShots, removeShot }) {
	let editCommitT = 0;

	const curEdit = () => getOwner()?.edit || null;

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
		const owner = getOwner(), ed = curEdit();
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
		const owner = getOwner();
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
		getOwner().edit = null;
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
		const owner = getOwner(), ed = curEdit();
		if (!owner || !ed) return;
		clearTimeout(editCommitT); editCommitT = 0;
		const sh = ed.sh;
		// Nur neu aufbereiten, wenn sich etwas geändert hat oder die Seite fehlgeschlagen ist.
		if (owner.shots.includes(sh) && (ed.dirty || sh.failed)) queueProcess(owner, sh, syncShotWithEdit(sh, ed));
		closeEdit();
		renderShots();
	}

	function toggleCompare(b) {
		const ed = curEdit();
		if (!ed) return;
		ed.compare = !ed.compare;
		setButtonText(b, lead("columns"), ed.compare ? "Nur Scan" : "Vorher/Nachher");
		b.setAttribute("aria-pressed", String(ed.compare));
		if (!ed.cornerMode && ed.sh.out) drawEditResult(ed.sh);
	}
	function enterCornerMode() {
		const ed = curEdit();
		if (ed?.img) { ed.cornerMode = true; layoutEdit(); }
		else U.toast?.("Rohbild wird geladen…");
	}
	function setMode(val) {
		const ed = curEdit();
		if (!ed) return;
		ed.mode = val;
		for (const m of ed.dom.modeBtns) m.classList.toggle("active", m.dataset.hescanmode === val);
		queueEditReprocess();
	}
	function rotate() {
		const ed = curEdit();
		if (!ed) return;
		ed.rot = (ed.rot + 1) % 4;
		setButtonText(ed.dom.rotBtn, lead("rotate"), "Drehen" + (ed.rot ? " (" + (ed.rot * 90) + "°)" : ""));
		queueEditReprocess();
	}
	function deleteCurrent(owner) {
		const ed = curEdit();
		if (!ed) return;
		const sh = ed.sh;
		closeEdit();
		removeShot(owner, sh);
	}

	return { curEdit, openEdit, closeEdit, layoutEdit, drawEditResult, finishEdit, toggleCompare, enterCornerMode, setMode, rotate, deleteCurrent };
}

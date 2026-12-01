"use strict";

import { STATE } from "./state.js";
import { HEFT } from "./heft.js";
import { RAG } from "./rag.js";
import { PAGE_W, PAGE_H, ocrOp } from "./heft-document-core.js";
import { SCAN_OCR } from "./scan-ocr.js";
import { BUS } from "./event-bus.js";
import { PERF_PROFILER } from "./performance-profiler.js";

// heft-indexer.js — Text gescannter Heftbilder für Suche und KI, akkuschonend im Hintergrund.
//
// Gescannte Bilder ohne ocr-Feld (Scan-Flag, Seitenhintergrund oder ältere Vollseiten-Scans) werden
// nacheinander in Idle-Phasen per Tesseract (scan-ocr.js) gelesen; das Ergebnis steht am Bild (ocr)
// und fließt über ocrOp in den Seitentext. Handschrift erkennt die PWA nicht selbst (das eigene
// Modell wurde entfernt); deren Text kommt von iPad (Apple) und Android (Google) per Sync.
// Pausiert, solange der Nutzer schreibt oder die App im Hintergrund ist.

export const HEFT_INDEXER = (() => {
	const SRC = "pwa";
	const SCAN_PAUSE_MS = 5000;
	let scanRunning = false;
	let scanTimer = null;
	let busy = false;
	// In dieser Sitzung schon geprüfte Bilder
	const checked = new Set();
	const scanKey = (pageId, pg, im) => `${pageId}:${pg.id}:img:${im.id}`;

	// Performance-Modus (Einstellungen): Scan-Texterkennung aus; der nächste Start ohne Modus holt alles nach.
	const isEnabled = () => {
		try { return localStorage.getItem("impala67Motion") !== "reduced"; } catch { return true; }
	};

	// Seiten mit neuem Text gehen erst ins RAG, wenn für sie kein Bild mehr offen ist: Sonst ändert jedes
	// weitere Scan-Bild die Seite mitten im Embedding, und das RAG verwirft die Indexierung jedes Mal.
	const ragPending = new Set();
	function flushRag(openPageIds = new Set()) {
		for (const pageId of ragPending) {
			if (openPageIds.has(pageId)) continue;
			ragPending.delete(pageId);
			try { RAG.queuePage(pageId); } catch {}
		}
	}

	const runWhenIdle = (fn) => {
		if (typeof window !== "undefined" && typeof window.requestIdleCallback === "function") {
			return window.requestIdleCallback(fn, { timeout: 10000 });
		}
		return setTimeout(fn, 0);
	};

	// Absturzschutz: Stirbt die App mitten in einer Erkennung (Speicher voll auf schwachen Tablets), käme
	// dasselbe Bild bei jedem Start sofort wieder dran. Die laufende Aufgabe steht darum in localStorage;
	// steht sie beim nächsten Start noch da, zählt das als Absturz. Nach zwei Abstürzen bleibt das Bild liegen.
	const INFLIGHT_KEY = "impala67_heft_index_inflight";
	const CRASHES_KEY = "impala67_heft_index_crashes";
	const MAX_CRASHES = 2;
	const crashes = (() => {
		let saved = {};
		try { saved = JSON.parse(localStorage.getItem(CRASHES_KEY) || "{}") || {}; } catch {}
		try {
			const inflight = localStorage.getItem(INFLIGHT_KEY);
			if (inflight) {
				saved[inflight] = (saved[inflight] || 0) + 1;
				localStorage.setItem(CRASHES_KEY, JSON.stringify(saved));
				localStorage.removeItem(INFLIGHT_KEY);
				PERF_PROFILER.error("heft-index-crash", new Error("App brach während der Scan-Texterkennung ab"), { key: inflight, crashes: saved[inflight] });
			}
		} catch {}
		return saved;
	})();
	const crashedTooOften = (key) => (crashes[key] || 0) >= MAX_CRASHES;
	const markInflight = (key) => { try { localStorage.setItem(INFLIGHT_KEY, key); } catch {} };
	const clearInflight = () => { try { localStorage.removeItem(INFLIGHT_KEY); } catch {} };
	// Normales Schließen ist kein Absturz
	if (typeof window !== "undefined") window.addEventListener("pagehide", clearInflight);

	// Ein Bild ist eine offene Scan-Aufgabe, wenn es noch kein ocr-Feld hat und entweder
	// als Scan markiert ist oder als älterer Vollseiten-Scan gilt.
	const EDGE_PX = 1;
	const fillsPage = (im) => (im.x <= EDGE_PX && PAGE_W - (im.x + im.w) <= EDGE_PX) || (im.y <= EDGE_PX && PAGE_H - (im.y + im.h) <= EDGE_PX);
	function isPendingScan(pg, im) {
		if (!im || !im.ref || im.ocr !== undefined) return false;
		// Seitenhintergrund (Scan, PDF-Seite ohne Text, Arbeitsblatt): immer lesen.
		if (im === pg.bg || im.scan === true) return true;
		// Ältere Scans ohne Flag: einziges Bild einer strichlosen Seite, das die Seite ausfüllt.
		return !(Array.isArray(pg.strokes) ? pg.strokes.length : pg.strokes) && pg.images.length === 1 && fillsPage(im);
	}

	function findPendingScans() {
		const jobs = [];
		for (const { pageId, pages } of STATE.heftIndexSummary()) {
			for (let idx = 0; idx < pages.length; idx++) {
				const pg = pages[idx];
				if (!pg) continue;
				for (const im of pg.bg ? [pg.bg, ...(pg.images || [])] : pg.images || []) {
					const key = scanKey(pageId, pg, im);
					if (!checked.has(key) && !crashedTooOften(key) && isPendingScan(pg, im)) {
						jobs.push({ key, pageId, pageIdx: idx, pageKey: pg.id, imageId: im.id });
					}
				}
			}
		}
		return jobs;
	}

	// Aktuelle Fassung einer Heftseite: aus dem offenen Heft (auch Ungespeichertes), sonst aus dem Kern.
	function pageOf(job) {
		return PERF_PROFILER.measure("heft-index.page", () => {
			const open = HEFT.openDoc && HEFT.openDoc(job.pageId);
			if (open) return open.pages.find((pg) => pg.id === job.pageKey) || null;
			const pg = STATE.heftPage(job.pageId, job.pageIdx);
			return pg && pg.id === job.pageKey ? pg : (STATE.heftDoc(job.pageId)?.pages || []).find((p) => p.id === job.pageKey) || null;
		}, {}, 16);
	}

	async function blobData(ref) {
		if (!STATE.heftBlob(ref)) await STATE.hydrateHeftBlobs([ref]);
		return STATE.heftBlob(ref) || "";
	}

	// Strich-Anteil des Seitentexts: Er steht vorn, die Texte schon gelesener Bilder folgen in Reihenfolge.
	function strokeTextOf(pg) {
		if (!pg.strokes?.length) return "";
		const text = String(pg.ocrText || "").trim();
		const images = (pg.bg ? [pg.bg, ...(pg.images || [])] : pg.images || []).map((im) => String(im?.ocr || "").trim()).filter(Boolean).join("\n");
		return images && text.endsWith(images) ? text.slice(0, -images.length).trim() : text;
	}

	// Ein Scan-Bild lesen. Der Strich-Text der Seite (von iPad/Android) bleibt erhalten.
	// Fehler (offline, CDN nicht erreichbar) lassen das Bild offen: nächster Start versucht es erneut.
	async function indexScanImage(job) {
		const { pageId } = job;
		const pg = pageOf(job);
		const isBg = pg?.bg?.id === job.imageId;
		const im = isBg ? pg.bg : (pg?.images || []).find((x) => x.id === job.imageId);
		if (!pg || !im) return;
		try {
			const src = await blobData(im.ref);
			if (!src) return;
			const { text } = await SCAN_OCR.recognize(src);
			// Neue Fassung nur als Kopie: Seite und Bild gehören dem Kern bzw. dem Heft-Editor.
			const image = { ...im, ocr: text };
			const updatedPage = isBg ? { ...pg, bg: image } : { ...pg, images: pg.images.map((x) => (x.id === im.id ? image : x)) };
			const ops = [isBg ? { t: "pgb", p: pg.id, bg: image } : { t: "i=", p: pg.id, o: image }];
			// Seitentext = Strich-Text + Bildtexte (compose_page_text). Den Strich-Text eines anderen
			// Geräts aus dem bisherigen Seitentext übernehmen und mit dessen Quelle neu zusammensetzen.
			const op = ocrOp(updatedPage, strokeTextOf(pg), pg.strokes?.length ? (pg.ocrSrc || SRC) : SRC);
			if (op) ops.push(op);
			await STATE.dispatch("heftOps", { pageId, ops });
			ragPending.add(pageId);
		} catch (err) {
			console.info("[heft-indexer] Scan-Erkennung übersprungen (offline?):", err);
		}
	}

	// Alle Striche weg (radiert, rückgängig): ihr Text darf nicht weiter in der Suche stehen.
	// Übrig bleibt nur der Text der Scan-Bilder.
	function clearStrokeText(pageId, pg) {
		const op = ocrOp(pg, "", SRC);
		if (!op) return;
		STATE.dispatch("heftOps", { pageId, ops: [op] }).catch((e) => console.warn("[heft-indexer] Text leeren:", e));
		ragPending.add(pageId);
		flushRag();
	}

	async function processNextBatch() {
		if (busy || !scanRunning) return;
		if (!isEnabled()) { scanRunning = false; return; }

		// Schreibt der Nutzer gerade oder ist die App im Hintergrund: später fortsetzen.
		if ((HEFT.isWriting && HEFT.isWriting()) || (typeof document !== "undefined" && document.hidden)) {
			clearTimeout(scanTimer);
			scanTimer = setTimeout(() => runWhenIdle(processNextBatch), SCAN_PAUSE_MS);
			return;
		}

		const pending = PERF_PROFILER.measure("heft-index.find", findPendingScans, {}, 16);
		flushRag(new Set(pending.map((job) => job.pageId)));
		if (!pending.length) { scanRunning = false; return; }

		const job = pending[0];
		checked.add(job.key);
		busy = true;
		markInflight(job.key);
		try {
			await indexScanImage(job);
		} catch (err) {
			console.warn("[heft-indexer] Bild konnte nicht gelesen werden:", err);
		} finally {
			clearInflight();
			busy = false;
		}

		// Nach jedem Bild an den Browser abgeben (5 s Schonpause, schont Akku & CPU)
		clearTimeout(scanTimer);
		scanTimer = setTimeout(() => runWhenIdle(processNextBatch), SCAN_PAUSE_MS);
	}

	function startBackgroundScan() {
		// Läuft schon: die Schleife holt neue Bilder bei jedem Durchlauf selbst ab.
		if (scanRunning || !isEnabled()) return;
		scanRunning = true;
		clearTimeout(scanTimer);
		// Startet verzögert, damit der erste Renderzyklus frei bleibt
		scanTimer = setTimeout(() => runWhenIdle(processNextBatch), SCAN_PAUSE_MS);
	}

	return { startBackgroundScan, clearStrokeText };
})();

BUS.on("heft:strokes-cleared", (p) => { if (p && p.pageId && p.page) HEFT_INDEXER.clearStrokeText(p.pageId, p.page); });
BUS.on("heft:start-background-scan", () => HEFT_INDEXER.startBackgroundScan());

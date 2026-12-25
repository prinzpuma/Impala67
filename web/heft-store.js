"use strict";

// Heft: Laden, Speichern (Unterschied als heftOps ins Log), Fremdänderungen übernehmen und
// Wiederherstellen. Arbeitet auf dem Zustand st aus heft.js, andere Teile über fx.

import { STATE } from "./state.js";
import { U } from "./util.js";
import { documentShadow, diffDocument, diffChangedPages, applyOpsToShadow } from "./heft-document-core.js";
import { persistReferencedBlobs, maybeSnapshot, restoreSnapshot as runRestoreSnapshot } from "./heft-storage.js";
import { lassoSelectionBounds } from "./heft-lasso.js";
import { openLazyDoc, touchedPages } from "./heft-lazy-pages.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { BUS } from "./event-bus.js";

export function createHeftStore(st, fx) {
	const docs = {};
	// ---- Veröffentlichen: Unterschied zum letzten Stand als Operationsliste ----
	// published[pageId] ist bewusst KEINE Kopie des Dokuments, sondern ein
	// Schatten aus IDs und billigen Signaturen. Eine echte Kopie wäre bei Heften
	// mit eingebetteten Bildern teuer — zum Erkennen von "neu / geändert / weg"
	// reicht die Signatur völlig.
	// Der Schatten folgt dem LOG, nicht dem Dokument: Jedes heftOps-Event (eigenes wie
	// fremdes, egal ob per Cloudflare, Drive oder zweitem Tab) wird auf ihn angewandt.
	// Vorher wurde er nach jedem Fremd-Event aus dem Dokument neu berechnet — gerade
	// gezeichnete, noch nicht gespeicherte Striche galten dann als veröffentlicht und
	// landeten nie im Log (nach dem Neuladen waren sie weg).
	const published = {};
	// Events, die die Arbeitskopie selbst erzeugt hat (Speichern, Wiederherstellen, Anlegen): Die
	// Kopie hat sie schon, nur der Schatten rückt vor. Alles andere am geöffneten Heft (anderes
	// Gerät, zweiter Tab, Handschrift-Index, KI) ist fremd und wird in die Kopie übernommen.
	const EDITOR = "heft-editor";
	let foreignQueue = [];
	BUS.on("state:heft-changed", ({ pageId, event, origin }) => {
		if (!pageId || !event) return;
		if (origin === EDITOR) { if (published[pageId]) advanceShadow(pageId, event); return; }
		if (pageId !== st.pid) {
			// Nicht geöffnetes Heft: Kopie und Schatten verwerfen, der nächste load() holt den neuen Stand.
			delete docs[pageId]; delete published[pageId]; fx.dropThumbs(pageId);
			return;
		}
		if (!published[pageId]) return;
		foreignQueue.push(event);
		scheduleAdopt();
	});
	function advanceShadow(pageId, event) {
		if (event.type === "heftOps") applyOpsToShadow(published[pageId], event.payload?.ops);
		else if (event.type === "heftSnap") { const shadow = STATE.heftShadow(pageId); if (shadow) published[pageId] = shadow; }
	}
	// Fremde Events übernehmen: Was hier noch nicht gespeichert ist (Unterschied Kopie ↔ Schatten
	// VOR den fremden Events), legt der Kern als Vorschau auf seinen neuen Stand – mit denselben
	// Regeln wie der Reducer. Fremde Striche gelten so nie als eigene Neuerung (kein Echo-Upload),
	// eigene, noch nicht gespeicherte bleiben Änderung für den nächsten Save. Während einer Geste
	// wartet die Übernahme, damit der laufende Strich nicht an einer verworfenen Kopie hängt; das Ende der
	// Geste (heft.js, pointerup/-cancel) stößt sie wieder an.
	let adoptT = 0;
	function scheduleAdopt() {
		if (adoptT || !foreignQueue.length || st.drawing) return;
		adoptT = setTimeout(() => { adoptT = 0; adoptForeign(); }, 0);
	}
	function adoptForeign() {
		if (!foreignQueue.length || st.drawing) return;
		const events = foreignQueue; foreignQueue = [];
		if (!st.pid || !st.doc || !published[st.pid]) return;
		PERF_PROFILER.measure("heft.remote-apply", () => {
			if (unsaved || running) {
				const pending = diffChangedPages(published[st.pid], st.doc, touchedPages(st.doc)).ops;
				for (const event of events) if (event?.payload?.pageId === st.pid) advanceShadow(st.pid, event);
				const d = STATE.heftPreview(st.pid, pending);
				if (d) showDoc(d);
				return;
			}
			// Nichts Ungespeichertes: Die Kopie entspricht dem Log. Bleiben die Seiten dieselben, nur die
			// berührten Seiten neu holen (ein Strich vom anderen Gerät kostet dann eine Seite, nicht das Heft).
			for (const event of events) if (event?.payload?.pageId === st.pid) advanceShadow(st.pid, event);
			const ids = STATE.heftPageIds(st.pid);
			const sameLayout = !!ids && ids.length === st.doc.pages.length && ids.every((id, i) => id === st.doc.pages[i].id);
			if (sameLayout && events.every((event) => event?.type === "heftOps")) {
				const hit = new Set(events.flatMap((event) => (event.payload?.ops || []).map((op) => op?.p)).filter(Boolean));
				const pages = st.doc.pages.map((pg) => (hit.has(pg.id) ? STATE.heftPageById(st.pid, pg.id) || pg : pg));
				showDoc({ ...st.doc, pages }, hit);
				return;
			}
			const d = openLazyDoc(st.pid);
			if (d) showDoc(d);
		}, { events: events.length }, 16);
	}

	// Das Dokument kommt aus dem Kern: eine Arbeitskopie je geladenem Heft (docs[p]), samt Schatten
	// des Log-Stands (published[p]). Kopien anderer als des geöffneten Hefts verfallen beim nächsten
	// Heft-Event (siehe oben) bzw. beim Öffnen eines anderen Hefts.
	// create: false für reine Vorschauen (Export, Seitenbild für die KI). Nur wer das Heft öffnet oder
	// beschreibt, legt bei einem noch leeren Heft die erste Seite an.
	async function load(p, { create = true } = {}) {
		if (p === st.pid && st.doc) return st.doc;
		if (docs[p]) return docs[p];
		// Gerade geschlossen und noch am Speichern: erst fertig schreiben lassen. Sonst käme der Stand davor
		// zurück, und das nächste Speichern löschte die eben geschriebenen Striche wieder.
		if (running) { await running; return load(p, { create }); }
		// Ein bekanntes Heft ohne Bilder braucht keine Bilddaten — nur ein noch unbekanntes lädt alle.
		const meta = STATE.heftMeta(p);
		const refs = meta ? STATE.heftImageRefs(p) : [];
		if (refs.length || !meta) {
			await PERF_PROFILER.run("heft.hydrate-images", () => STATE.hydrateHeftBlobs(refs.length ? refs : null), { images: refs.length }, 16);
		}
		let d = PERF_PROFILER.measure("heft.fetch", () => openLazyDoc(p), { pages: meta?.pages }, 16);
		if (!d || !d.pages.length) {
			// Eine Vorschau (create: false) legt keine Seite an: Kam ein Heft per Sync an, bevor seine
			// Seiten da waren, hätte es sonst eine überzählige leere Seite VOR den echten.
			if (!create) return null;
			await STATE.dispatch("heftOps", { pageId: p, ops: [{ t: "pg+", at: 0, page: { id: U.uid(), paper: "lined" } }] }, { origin: EDITOR });
			d = openLazyDoc(p);
		}
		if (!d) return null;
		// Wer das Heft öffnet, übernimmt ältere PDF-Seiten und Scans (seitenfüllendes Bild) als Hintergrund.
		const adopt = create && STATE.heftAdoptBackgroundOps(p);
		if (adopt) {
			await STATE.dispatch("heftOps", { pageId: p, ops: adopt }, { origin: EDITOR });
			d = openLazyDoc(p);
		}
		docs[p] = d;
		// Schatten des Log-Stands direkt im Kern (die frisch geholte Kopie ist genau dieser Stand).
		published[p] = PERF_PROFILER.measure("heft.shadow", () => STATE.heftShadow(p) || documentShadow(d), { pages: d?.pages?.length }, 16);
		return d;
	}

	// Neue Bilddaten (heftBlob) oder ein gelöschtes Heft: Ansicht nachziehen. Neue Striche kommen
	// über state:heft-changed und adoptForeign() in die Arbeitskopie.
	// Nur Heft-Events (und gelöschte Seiten) betreffen Hefte. Vorher zeichnete jede Fremd-
	// änderung – auch an einer getippten Notiz – das offene Heft neu und hob die Auswahl auf.
	function onRemoteApplied(types) {
		if (!types || !types.has("heftBlob")) return;
		fx.dropAllThumbs();
		if (st.pid && st.host && st.doc && !foreignQueue.length) showDoc(st.doc);
	}
	// Ein (neues) Dokument anzeigen: Auswahl und Lasso per ID auf die neuen Objekte umhängen,
	// sichtbare Seiten neu zeichnen. Undo-Einträge lösen ihre Seiten und Striche über IDs auf.
	// changed: IDs der neu geholten Seiten (sonst alle sichtbaren neu zeichnen).
	function showDoc(d, changed = null) {
		if (!d || !d.pages.length || !st.host) return;
		fx.dropThumbs(st.pid);
		const structural = !st.doc || d.pages.length !== st.canvases.length || d.pages.some((pg, i) => pg.id !== st.doc.pages[i]?.id);
		// Die Seitenauswahl hält Positionen: auf dieselben Seiten umrechnen, sonst träfe „Löschen“ nach einem Sync andere.
		if (structural && st.exportSel && st.doc) {
			const picked = new Set([...st.exportSel].map((i) => st.doc.pages[i]?.id));
			st.exportSel = new Set(d.pages.flatMap((pg, i) => (picked.has(pg.id) ? [i] : [])));
		}
		st.doc = d; docs[st.pid] = d;
		st.idx = Math.max(0, Math.min(st.idx, d.pages.length - 1));
		// Auswahl nur aufheben, wenn ihr Bild/Textfeld weg ist (sie hält nur IDs).
		relinkSelection(d);
		// Ein offenes Textfeld hängt an der alten Ansicht: Text übernehmen statt ihn still zu verlieren.
		if (structural) { fx.rebuildScroll(); fx.closeTextEditor(true); }
		else {
			// FIX (25. Juli, "Striche erscheinen erst nach dem Neuladen"): renderVisiblePages()
			// zeichnet eine Seite nur dann neu, wenn sich die CANVAS-GRÖSSE geändert hat. Nach einer
			// Übernahme bleibt die Größe gleich, der INHALT ist neu: alle sichtbaren Seiten neu zeichnen.
			fx.renderVisiblePages(true);
			fx.visiblePageIndices().filter((i) => !changed || changed.has(d.pages[i]?.id)).forEach(fx.redrawPage);
		}
		fx.updateChrome();
	}
	STATE.onRemoteApplied(onRemoteApplied);
	// Speichern und Sync legen geänderte Striche als KOPIEN ins Dokument (Events sind
	// unveränderlich). Auswahl und laufendes Ziehen hielten danach die alten Objekte:
	// das zweite Verschieben/Skalieren bewegte Striche, die gar nicht mehr auf der Seite
	// lagen. Darum hier per ID auf den aktuellen Stand umhängen.
	function relinkSelection(d) {
		const selPage = st.sel && d.pages[st.sel.pageIdx];
		const selId = st.sel && (st.sel.imgId || st.sel.txtId || st.sel.shapeId);
		if (st.sel && !(selPage && (st.sel.shapeId ? (selPage.strokes || []).filter((s) => s.shape) : [...(selPage.images || []), ...(selPage.texts || [])]).some((o) => o.id === selId))) st.sel = null;
		relinkLasso(d);
	}
	function relinkLasso(d) {
		const liveOf = (pi, key) => new Map((d.pages[pi]?.[key] || []).map((o) => [o.id, o]));
		if (st.lassoSel) {
			const liveS = liveOf(st.lassoSel.pageIdx, "strokes");
			const liveI = liveOf(st.lassoSel.pageIdx, "images");
			const liveT = liveOf(st.lassoSel.pageIdx, "texts");
			const strokes = (st.lassoSel.strokes || []).map((s) => liveS.get(s.id)).filter(Boolean);
			const images = (st.lassoSel.images || []).map((im) => liveI.get(im.id)).filter(Boolean);
			const texts = (st.lassoSel.texts || []).map((tb) => liveT.get(tb.id)).filter(Boolean);
			st.lassoSel = strokes.length + images.length + texts.length
				? { pageIdx: st.lassoSel.pageIdx, strokes, images, texts, bounds: lassoSelectionBounds(strokes, images, texts) }
				: null;
		}
		if (st.drawing && (st.drawing.lassoMove || st.drawing.lassoResize || st.drawing.lassoRotate)) {
			const liveS = liveOf(st.drawing.pageIdx, "strokes");
			const liveI = liveOf(st.drawing.pageIdx, "images");
			const liveT = liveOf(st.drawing.pageIdx, "texts");
			st.drawing.strokes = (st.drawing.strokes || []).map((s) => liveS.get(s.id) || s);
			st.drawing.images = (st.drawing.images || []).map((im) => liveI.get(im.id) || im);
			st.drawing.texts = (st.drawing.texts || []).map((tb) => liveT.get(tb.id) || tb);
		}
	}
	// unsaved: die Arbeitskopie hat Änderungen, die noch nicht im Log stehen (jede Bearbeitung plant
	// ein Speichern ein); running: ein Speichern läuft gerade. Beides entscheidet, wie Fremdänderungen
	// übernommen werden (adoptForeign).
	let unsaved = false, running = null, editSeq = 0, saveT = 0, saveFails = 0;
	// PERF: Geänderte Seiten seit dem letzten Speichern (null = alles vergleichen). Die heißen Pfade
	// (Strich, Radieren, Lasso, Bild verschieben) nennen ihre Seite; dann geht nur sie in den Diff,
	// nicht das ganze Heft. Jeder andere Aufruf ohne Seite vergleicht wie bisher alles.
	let dirtyPages = new Set();
	function scheduleSave(pageId) {
		unsaved = true; editSeq++;
		if (pageId && dirtyPages) dirtyPages.add(pageId); else dirtyPages = null;
		clearTimeout(saveT); saveT = setTimeout(saveNow, 350);
	}
	const refresh = (i) => { scheduleSave(st.doc?.pages[i]?.id); fx.redrawPage(i); fx.renderThumb(i); fx.updateChrome(); };

	// Immer nur ein Speichern zur Zeit: Der Schatten rückt erst nach dem Schreiben vor. Ein zweites, das
	// währenddessen verglich, übersah einen eben zurückgenommenen oder radierten Strich – er war nach dem
	// Neuladen wieder da. Ohne laufendes Speichern startet job sofort (nötig beim Verlassen der Seite).
	function enqueue(job) {
		const result = running ? running.then(job) : job();
		const done = result.catch(() => {}).then(() => { if (running === done) running = null; });
		running = done;
		return result;
	}

	// Speichern = Unterschied ermitteln und als Operationsliste ins Log schicken.
	// Kein Blob, kein Hash, keine Datei — der Sync trägt das Event wie jedes andere.
	// Messpunkte: Diff und Schatten laufen synchron über das ganze Heft — Verdacht für
	// die Hänger kurz nach dem Absetzen des Stifts (Trace: touchend bis 1,4 s).
	async function persistDoc(savePid, saveDoc, changed) {
		const pages = saveDoc?.pages?.length;
		const { ops } = PERF_PROFILER.measure("heft.save-diff", () => diffChangedPages(published[savePid] || STATE.heftShadow(savePid), saveDoc, touchedPages(saveDoc, changed)), { pages, changed: changed ? changed.size : pages }, 16);
		if (!ops.length) return;
		await PERF_PROFILER.run("heft.save-blobs", () => persistReferencedBlobs(saveDoc), {}, 16);
		fx.dropThumbs(savePid);
		// Der Reducer meldet das Event über state:heft-changed — damit rückt auch der Schatten vor.
		await PERF_PROFILER.run("heft.save-dispatch", () => STATE.dispatch("heftOps", { pageId: savePid, ops }, { origin: EDITOR }), { ops: ops.length }, 16);
		if (savePid === st.pid && saveDoc === st.doc) relinkLasso(st.doc);
		// Alle Striche einer Seite weg (Radieren, Rückgängig, Lasso): ihr erkannter Text (von iPad/Android)
		// darf nicht weiter in der Suche stehen – heft-indexer.js leert ihn.
		const strokePages = new Set(ops.filter((op) => op.t === "s+" || op.t === "s-" || op.t === "s=").map((op) => op.p));
		for (const pg of saveDoc.pages) if (strokePages.has(pg.id) && !pg.strokes?.length) BUS.emit("heft:strokes-cleared", { pageId: savePid, page: pg });
		await PERF_PROFILER.run("heft.snapshot", () => maybeSnapshot(savePid, pages), {}, 30);
	}

	// Neues Heft öffnen: Arbeitskopien anderer Hefte freigeben (nur das geöffnete bleibt im Speicher).
	function startStore(pageId) {
		dirtyPages = null; foreignQueue = []; unsaved = false; saveFails = 0;
		for (const key of Object.keys(docs)) if (key !== pageId) { delete docs[key]; delete published[key]; }
	}
	// Beim Aushängen: geplantes Speichern sofort ausführen oder verwerfen.
	function flushSave(discard) {
		if (!saveT) return;
		if (discard) { clearTimeout(saveT); saveT = 0; }
		else saveIfDirty();
	}
	// PERF: Beim Schließen und Ausblenden ohne offene Änderung nicht das ganze Heft vergleichen.
	const saveIfDirty = () => { if (unsaved) saveNow().catch(() => {}); };
	// Ein offenes Textfeld steht bis zum Schließen nur im Eingabefeld: beim Verlassen der App mitspeichern.
	const saveOnLeave = () => { if (st.pid) fx.closeTextEditor(true); saveIfDirty(); };
	async function saveNow() {
		clearTimeout(saveT);
		if (!st.pid || !st.doc) return running;
		const pid = st.pid, doc = st.doc;
		return enqueue(() => writeDoc(pid, doc));
	}
	async function writeDoc(savePid, doc) {
		// Nach dem Warten kann das Heft schon geschlossen sein: dann die Kopie von damals ganz vergleichen.
		const open = savePid === st.pid && !!st.doc;
		if (!open && !STATE.heftMeta(savePid)) return; // inzwischen gelöscht
		const saveDoc = open ? st.doc : doc, seq = editSeq;
		const changed = open && dirtyPages && dirtyPages.size ? dirtyPages : null;
		if (open) dirtyPages = new Set();
		try {
			await PERF_PROFILER.run("heft.save", () => persistDoc(savePid, saveDoc, changed), { pages: saveDoc.pages?.length }, 30);
			saveFails = 0;
			if (open && savePid === st.pid && seq === editSeq) unsaved = false;
		} catch (e) {
			dirtyPages = null;
			console.warn("Heft: Speichern fehlgeschlagen", e);
			// Begrenzt nachholen: Sonst stünden die Striche bis zur nächsten Änderung nur auf dem Bildschirm.
			if (savePid === st.pid && ++saveFails <= 3) { clearTimeout(saveT); saveT = setTimeout(saveNow, 3000 * saveFails); }
		}
	}

	if (typeof document !== "undefined") {
		document.addEventListener("visibilitychange", () => {
			if (document.hidden) saveOnLeave();
		});
	}
	if (typeof window !== "undefined") {
		window.addEventListener("pagehide", saveOnLeave);
		window.addEventListener("freeze", saveOnLeave);
	}

	async function restoreSnapshot(p, key) {
		return runRestoreSnapshot(p, key, {
			getCurrentDoc: async (id) => (st.pid === id && st.doc ? st.doc : load(id)),
			restoreDoc,
			toast: U.toast,
		});
	}
	// Gemeinsamer Wiederherstellungspfad für Verlauf und KI-Undo. Er aktualisiert nicht
	// nur das Event-Log, sondern auch die laufenden Canvas-Referenzen des geöffneten Hefts.
	async function restoreDoc(p, restored) {
		// Erst ungespeicherte Änderungen ins Log: Der Diff läuft gegen das lebende Dokument. Eine
		// noch nicht gespeicherte Radierung fehlte darin schon, erzeugte also kein „s-“ – der
		// Strich blieb im Log und tauchte nach dem Neuladen wieder auf.
		await (st.pid === p ? saveNow() : running);
		const target = { v: 2, rev: 0, pages: JSON.parse(JSON.stringify(restored?.pages || [])) };
		const current = STATE.heftDoc(p) || { v: 2, rev: 0, pages: [] };
		const { ops } = diffDocument(documentShadow(current), target);
		if (ops.length) await STATE.dispatch("heftOps", { pageId: p, ops }, { origin: EDITOR });
		const d = STATE.heftDoc(p) || target;
		docs[p] = d;
		published[p] = STATE.heftShadow(p) || documentShadow(d);
		if (st.pid === p) {
			st.doc = d; st.idx = Math.min(st.idx, d.pages.length - 1); st.sel = null; st.lassoSel = null; fx.history.clear();
			fx.rebuildScroll(); fx.updateChrome();
		}
		return { ok: true };
	}

	return { scheduleAdopt, load, relinkSelection, scheduleSave, refresh, persistDoc: (pid, doc) => enqueue(() => persistDoc(pid, doc, null)), startStore, flushSave, saveNow, pendingSave: () => running, restoreSnapshot, restoreDoc };
}

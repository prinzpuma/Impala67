"use strict";

// Heft: Werkzeugleiste (Ablage verschieben, Rückzug beim Schreiben), Menüs, Seitenübersicht mit
// Miniaturen, Auswahl, Verschieben und Verlauf sowie die Lasso-Leiste.

import { U } from "./util.js";
import { movePage, canDeletePages } from "./heft-pages-core.js";
import { pageImages, pageHeight, PAGE_W } from "./heft-document-core.js";
import { imgSrc, pruneSnapshots } from "./heft-storage.js";
import { updateLassoBarUI } from "./heft-lasso.js";
import { selectedShape } from "./heft-shape.js";
import { TRAY_DOCK_PX, trayCss, toolbarHtml as buildToolbarHtml, plusPopHtml as buildPlusPopHtml, imgPopHtml } from "./heft-toolbar-ui.js";
import { pagesGridHtml, pagesHistoryHtml, selectionSub, selectAllLabel } from "./heft-pages-ui.js";
import { canGoBack, canGoForward } from "./nav-history.js";
import { lead } from "./icons.js";

export function createHeftChrome(st, fx) {
	let trayPos = null;
	let trayDrag = null;
	// Rückzug der Werkzeugleiste beim Schreiben — EINE Wahrheit.
	// FIX (26. Juli, "Toolbar wird immer schlagartig transparent"): Die Klasse
	// "heft-writing" wurde direkt an zwei Stellen ans DOM gehängt (onDown/onUp),
	// während updateChrome() die className aus dem frisch gerenderten HTML
	// überschreibt — dort steht sie nie drin. Jeder Render mitten im Strich (Seiten-
	// zähler, Werkzeug-Hold, Thumbnail) riss die Leiste also auf volle Deckkraft und
	// der nächste Strich riss sie wieder weg: das schlagartige Flackern. Jetzt hält ein
	// Flag den Zustand, applyWriting() ist die einzige Stelle, die ihn ans DOM bringt,
	// und das Zurückkommen ist kurz verzögert, damit Strich-für-Strich-Schreiben nicht
	// dauernd blinkt.
	let writing = false, writingOffT = 0;
	function applyWriting() {
		const el = st.host && st.host.querySelector(".heft-chrome");
		if (el) el.classList.toggle("heft-writing", writing);
	}
	function setWriting(on) {
		clearTimeout(writingOffT); writingOffT = 0;
		if (on) { if (!writing) { writing = true; applyWriting(); } return; }
		if (!writing) return;
		writingOffT = setTimeout(() => { writingOffT = 0; writing = false; applyWriting(); }, 700);
	}
	let popScrim = null, thumbIO = null;
	const thumbBitmaps = new Map(); // Seitenübersicht: verkleinerte Scans (siehe thumbBitmap)
	let pageSelectGesture = null, pageDragFrom = -1;


	async function openVerlaufPop() {
		if (!st.pop || !st.pid || st.pop.dataset.kind === "verlauf") return;
		const owner = st.pop;
		owner.dataset.kind = "verlauf";
		setPagesView(pagesHistoryHtml(st.doc.pages.length, null));
		let snaps = [];
		try { snaps = await pruneSnapshots(st.pid); } catch (e) { console.warn("Heft: Verlauf laden fehlgeschlagen", e); }
		if (st.pop !== owner || owner.dataset.kind !== "verlauf") return; // Pop geschlossen oder zurück zum Raster
		owner.__verSnaps = snaps;
		setPagesView(pagesHistoryHtml(st.doc.pages.length, snaps));
		placePagesPop();
		const cvs = owner.querySelectorAll(".heft-pop-thumb canvas");
		// Nacheinander: Jede Vorschau dekodiert ihre Scans in voller Größe.
		for (let i = 0; i < snaps.length && cvs[i]?.isConnected; i++) await fx.renderBlobPreview(snaps[i].key, cvs[i]);
	}

	const toolbarHtml = () => buildToolbarHtml({
		tool: st.tool,
		expanded: st.expanded,
		chromeMin: st.chromeMin,
		color: st.color,
		size: st.size,
		eraserSize: st.eraserSize,
		eraserMode: st.eraserMode,
		onlyPen: st.onlyPen,
		pens: st.pens,
		penSlot: st.penSlot,
		popKind: st.pop ? st.pop.dataset.kind : "",
		canBack: canGoBack(),
		canForward: canGoForward(),
		trayPos,
		hostHeight: st.host ? st.host.clientHeight : 0,
	});
	// Jede Seite in ihrem Format: Breite fest, Höhe als Verhältnis (--heft-ratio, CSS).
	const pagesHtml = () => '<div class="heft-pages">' + st.doc.pages.map((pg, i) =>
		'<div class="heft-page-slot" data-hepage="' + i + '" style="--heft-ratio:' + pageHeight(pg) / PAGE_W + '">' +
			'<canvas class="heft-canvas"></canvas>' +
			'<span class="heft-page-label">Seite ' + (i + 1) + '</span>' +
		'</div>').join('') + addPageGhostHtml() + '</div>';
	const viewHtml = () => '<div class="heft-scroll">' + pagesHtml() + '</div>' + toolbarHtml();

	function onTrayPointerDown(e) {
		const grip = e.target.closest("[data-hetraydrag]");
		const tray = e.target.closest("[data-hetray]");
		if (!grip || !tray || !st.host) return;
		e.preventDefault(); e.stopPropagation();
		const r = tray.getBoundingClientRect(), hr = st.host.getBoundingClientRect();
		trayDrag = { tray, grip, pid: e.pointerId, ox: e.clientX - r.left, oy: e.clientY - r.top };
		trayPos = { x: r.left - hr.left, y: r.top - hr.top, side: trayPos && trayPos.side || null };
		tray.style.cssText = trayCss(trayPos, st.host.clientHeight);
		tray.classList.add("is-dragging");
		try { grip.setPointerCapture(e.pointerId); } catch {  }
	}
	function onTrayPointerMove(e) {
		if (!trayDrag || !st.host || e.pointerId !== trayDrag.pid) return;
		e.preventDefault();
		const { tray, grip } = trayDrag;
		const hr = st.host.getBoundingClientRect();
		const px = e.clientX - hr.left;
		const side = px < TRAY_DOCK_PX ? "left" : px > hr.width - TRAY_DOCK_PX ? "right" : null;
		if (side !== trayPos.side) {
			// Ausrichtung wechselt → Griff bleibt unter dem Finger.
			tray.classList.toggle("is-vertical", !!side);
			const r = tray.getBoundingClientRect(), g = grip.getBoundingClientRect();
			trayDrag.ox = g.left - r.left + g.width / 2;
			trayDrag.oy = g.top - r.top + g.height / 2;
		}
		const tr = tray.getBoundingClientRect();
		const x = Math.min(Math.max(8, px - trayDrag.ox), Math.max(8, hr.width - tr.width - 8));
		const y = Math.min(Math.max(8, e.clientY - hr.top - trayDrag.oy), Math.max(8, hr.height - tr.height - 8));
		trayPos = { x, y, side };
		tray.style.cssText = trayCss(trayPos, st.host.clientHeight);
	}
	function onTrayPointerUp(e) {
		if (!trayDrag || e.pointerId !== trayDrag.pid) return;
		try { e.target.releasePointerCapture(e.pointerId); } catch {  }
		trayDrag.tray.classList.remove("is-dragging");
		trayDrag = null;
	}

	function closePop() {
		document.removeEventListener("pointerdown", onDocPointerDown, true);
		if (st.pop) { st.pop.remove(); st.pop = null; }
		if (thumbIO) { thumbIO.disconnect(); thumbIO = null; }
		dropThumbBitmaps();
		if (popScrim) { popScrim.remove(); popScrim = null; }
		st.exportSel = null;
	}
	function onDocPointerDown(e) {
		if (!st.pop) return;
		if (st.pop.contains(e.target)) return;
		// #overlay: Bestätigungsdialoge (U.confirm) liegen über dem Popup und gehören noch dazu.
		if (e.target.closest && e.target.closest("[data-hepagesmenu],[data-heplusmenu],[data-heimgmenu],#overlay")) return;
		closePop();
	}
	// Seitenübersicht und Verlauf mittig im Heft halten (nach jedem Inhaltswechsel neu messen).
	function placePagesPop() {
		if (!st.pop || !st.host) return;
		const hr = st.host.getBoundingClientRect();
		st.pop.style.top = Math.max(12, Math.round((hr.height - st.pop.offsetHeight) / 2)) + "px";
		st.pop.style.left = Math.max(8, Math.round((hr.width - st.pop.offsetWidth) / 2)) + "px";
	}
	function openPop(anchor, html, kind, cls) {
		closePop();
		st.pop = document.createElement("div");
		st.pop.className = "heft-pop" + (cls ? " " + cls : "");
		st.pop.dataset.kind = kind;
		st.pop.innerHTML = html;
		st.host.appendChild(st.pop);

		const hr = st.host.getBoundingClientRect(), ar = anchor.getBoundingClientRect();
		if (kind === "pages") {
			// Seitenübersicht: mittig im Heft über abgedunkeltem Hintergrund, nicht an die Werkzeugleiste angedockt.
			popScrim = document.createElement("div");
			popScrim.className = "heft-pop-scrim";
			popScrim.addEventListener("pointerdown", closePop);
			st.host.appendChild(popScrim);
			placePagesPop();
			wirePagesPop();
		} else {
			st.pop.style.top = Math.round(ar.bottom - hr.top + 6) + "px";
			let left = Math.round(ar.left - hr.left);
			if (left + st.pop.offsetWidth > hr.width - 8) left = Math.round(hr.width - st.pop.offsetWidth - 8);
			st.pop.style.left = Math.max(8, left) + "px";
		}
		// Menüs öffnen per Klick: dessen pointerdown ist schon vorbei, kann das Menü also nicht gleich schließen.
		document.addEventListener("pointerdown", onDocPointerDown, true);
	}
	function togglePop(kind, anchor) {
		if (st.pop && st.pop.dataset.kind === kind) { closePop(); return; }
		if (kind === "pages") { openPop(anchor, pagesPopHtml(), "pages", "heft-pop-pages"); showCurrentThumb(); paintPopThumbs(); }
		else if (kind === "plus") openPop(anchor, plusPopHtml(), "plus", "heft-pop-plus");
		else if (kind === "img") openPop(anchor, imgPopHtml(), "img", "heft-pop-img");
	}
	const pagesPopHtml = () => pagesGridHtml({ total: st.doc.pages.length, idx: st.idx, exportSel: st.exportSel });
	const plusPopHtml = () => buildPlusPopHtml({ insertPos: st.insertPos, curPaper: fx.page() ? fx.page().paper : "lined" });

	// Miniaturen erst zeichnen, wenn sie in Sichtweite scrollen: alle auf einmal hielt bei
	// großen Heften (175 Seiten) den Hauptthread ~10 s fest, bevor die Übersicht reagierte.
	function paintPopThumbs() {
		if (thumbIO) { thumbIO.disconnect(); thumbIO = null; }
		const grid = st.pop && st.doc && st.pop.dataset.kind === "pages" && st.pop.querySelector(".heft-pop-grid");
		if (!grid) return;
		thumbIO = new IntersectionObserver((entries, io) => {
			for (const e of entries) if (e.isIntersecting) { io.unobserve(e.target); paintThumbEl(e.target); }
		}, { root: grid, rootMargin: "600px 0px" });
		grid.querySelectorAll("[data-hethumb]").forEach((t) => thumbIO.observe(t));
	}
	// Übersicht bei der offenen Seite beginnen, nicht immer bei Seite 1.
	function showCurrentThumb() {
		const grid = st.pop?.querySelector(".heft-pop-grid"), thumb = grid?.querySelector(".heft-pop-thumb.active");
		if (!thumb) return;
		const g = grid.getBoundingClientRect(), t = thumb.getBoundingClientRect();
		grid.scrollTop += t.top - g.top - (g.height - t.height) / 2;
	}
	// Kopf und Umschalter bleiben stehen (nur angeglichen), Inhalt und Fußleiste werden getauscht.
	// Vorher wurde das ganze Fenster neu gebaut: Kopf verschwand kurz, Scroll sprang nach oben.
	function setPagesView(html) {
		const t = document.createElement("div"); t.innerHTML = html;
		const top = st.pop.querySelector(":scope > .heft-pages-top"), freshTop = t.querySelector(":scope > .heft-pages-top");
		if (!top || !freshTop) { st.pop.innerHTML = html; return; }
		U.morph(top, freshTop.innerHTML);
		top.className = freshTop.className;
		while (top.nextSibling) top.nextSibling.remove();
		freshTop.remove();
		st.pop.append(...t.childNodes);
	}
	function refreshPagesPop() {
		if (!st.pop || st.pop.dataset.kind !== "pages" || !st.doc) return;
		const scroll = st.pop.querySelector(".heft-pop-grid")?.scrollTop || 0;
		setPagesView(pagesPopHtml());
		lastPopSig = pagesPopSig();
		const grid = st.pop.querySelector(".heft-pop-grid"); if (grid) grid.scrollTop = scroll;
		paintPopThumbs();
		wirePagesPop();
	}
	// Aus Verlauf zurück zur Seitenübersicht.
	function backToPagesGrid() {
		if (st.pop && st.pop.dataset.kind !== "pages") { st.pop.dataset.kind = "pages"; setPagesView(pagesPopHtml()); lastPopSig = pagesPopSig(); paintPopThumbs(); wirePagesPop(); }
	}
	function paintPageSelection(i, on) {
		if (!st.exportSel || !st.pop) return;
		on ? st.exportSel.add(i) : st.exportSel.delete(i);
		const thumb = st.pop.querySelector('[data-hethumb="' + i + '"]');
		if (thumb) {
			thumb.classList.toggle("active", on);
			thumb.setAttribute("aria-selected", on ? "true" : "false");
			const label = thumb.querySelector(":scope > span"); if (label) label.textContent = (i + 1) + (on ? " ✓" : "");
		}
		const n = st.exportSel.size, total = st.doc.pages.length;
		const sub = st.pop.querySelector(".heft-pages-manager-head small"); if (sub) sub.textContent = selectionSub(n);
		const del = st.pop.querySelector("[data-hepagesdelete]"); if (del) { del.disabled = !canDeletePages(total, n); del.innerHTML = lead("trash") + "Löschen (" + n + ")"; }
		const exp = st.pop.querySelector("[data-heexportopen]"); if (exp) { exp.disabled = !n; exp.textContent = "Exportieren (" + n + ")"; }
		const all = st.pop.querySelector("[data-heselectall]"); if (all) all.textContent = selectAllLabel(n, total);
	}
	function movePageAt(from, to) {
		if (!st.doc) return;
		const currentId = fx.page() && fx.page().id;
		const beforePages = st.doc.pages.map((pg) => ({ id: pg.id }));
		if (!movePage(st.doc.pages, from, to)) return;
		fx.recordOps(beforePages, [{ t: "pgo", order: st.doc.pages.map((pg) => pg.id) }]);
		st.idx = Math.max(0, st.doc.pages.findIndex((pg) => pg.id === currentId));
		st.sel = null; st.lassoSel = null;
		fx.scheduleSave(); fx.rebuildScroll(); refreshPagesPop(); fx.updateChrome();
	}
	function wirePagesPop() {
		if (!st.pop || st.pop.dataset.kind !== "pages") return;
		const grid = st.pop.querySelector(".heft-pop-grid"); if (!grid) return;
		if (st.exportSel) {
			grid.classList.add("is-selecting");
			grid.addEventListener("pointerdown", (e) => {
				const thumb = e.target.closest("[data-hethumb]"); if (!thumb) return;
				e.preventDefault(); const i = Number(thumb.dataset.hethumb);
				pageSelectGesture = { id: e.pointerId, on: !st.exportSel.has(i), seen: new Set() };
				try { grid.setPointerCapture(e.pointerId); } catch {  }
				pageSelectGesture.seen.add(i); paintPageSelection(i, pageSelectGesture.on);
			});
			grid.addEventListener("pointermove", (e) => {
				if (!pageSelectGesture || e.pointerId !== pageSelectGesture.id) return;
				e.preventDefault(); const hit = document.elementFromPoint(e.clientX, e.clientY)?.closest?.("[data-hethumb]");
				if (hit && grid.contains(hit)) { const i = Number(hit.dataset.hethumb); if (!pageSelectGesture.seen.has(i)) { pageSelectGesture.seen.add(i); paintPageSelection(i, pageSelectGesture.on); } }
				const r = grid.getBoundingClientRect(); if (e.clientY < r.top + 28) grid.scrollTop -= 18; else if (e.clientY > r.bottom - 28) grid.scrollTop += 18;
			});
			const end = (e) => { if (!pageSelectGesture || e.pointerId !== pageSelectGesture.id) return; pageSelectGesture = null; st.suppressPageClickUntil = Date.now() + 450; };
			grid.addEventListener("pointerup", end); grid.addEventListener("pointercancel", end);
			return;
		}
		grid.addEventListener("dragstart", (e) => { const t = e.target.closest("[data-hethumb]"); if (!t) return; pageDragFrom = Number(t.dataset.hethumb); t.classList.add("dragging"); e.dataTransfer.effectAllowed = "move"; });
		grid.addEventListener("dragover", (e) => { const t = e.target.closest("[data-hethumb]"); if (!t || pageDragFrom < 0) return; e.preventDefault(); grid.querySelectorAll(".drag-target").forEach((x) => x.classList.remove("drag-target")); t.classList.add("drag-target"); });
		grid.addEventListener("drop", (e) => { const t = e.target.closest("[data-hethumb]"); if (!t || pageDragFrom < 0) return; e.preventDefault(); const from = pageDragFrom, to = Number(t.dataset.hethumb); pageDragFrom = -1; st.suppressPageClickUntil = Date.now() + 450; movePageAt(from, to); });
		grid.addEventListener("dragend", () => { pageDragFrom = -1; grid.querySelectorAll(".dragging,.drag-target").forEach((x) => x.classList.remove("dragging", "drag-target")); });
		grid.querySelectorAll("[data-hepagedrag]").forEach((handle) => {
			handle.addEventListener("pointerdown", (e) => { e.preventDefault(); e.stopPropagation(); pageDragFrom = Number(handle.dataset.hepagedrag); try { handle.setPointerCapture(e.pointerId); } catch {  } });
			handle.addEventListener("pointermove", (e) => { if (pageDragFrom < 0) return; const hit = document.elementFromPoint(e.clientX, e.clientY)?.closest?.("[data-hethumb]"); grid.querySelectorAll(".drag-target").forEach((x) => x.classList.remove("drag-target")); if (hit && grid.contains(hit)) hit.classList.add("drag-target"); });
		handle.addEventListener("pointerup", (e) => { if (pageDragFrom < 0) return; const hit = document.elementFromPoint(e.clientX, e.clientY)?.closest?.("[data-hethumb]"); const from = pageDragFrom; pageDragFrom = -1; grid.querySelectorAll(".drag-target").forEach((x) => x.classList.remove("drag-target")); st.suppressPageClickUntil = Date.now() + 450; if (hit && grid.contains(hit)) movePageAt(from, Number(hit.dataset.hethumb)); });
		handle.addEventListener("pointercancel", () => { pageDragFrom = -1; grid.querySelectorAll(".drag-target").forEach((x) => x.classList.remove("drag-target")); });
		});
	}

	// FIX (25. Juli, "Werkzeugleiste springt manchmal in Heften"):
	// Zwei Angaben in der Leiste ändern sich ständig — der Seitenzähler (bei JEDEM
	// Scrollen) und die Aktiv/Inaktiv-Zustände von Rückgängig/Wiederholen (bei JEDEM
	// Strich). Solange beide im gerenderten HTML standen, war lastChromeHtml praktisch
	// immer verschieden und die komplette Leiste wurde durch einen NEUEN DOM-Knoten
	// ersetzt. Folge: die frei verschiebbare Optionen-Palette sprang an ihre
	// Ausgangsposition zurück, ein offenes Menü verlor seinen Anker und die Leiste
	// flackerte kurz. Beide Angaben werden deshalb nicht mehr gerendert, sondern
	// direkt am lebenden Knoten nachgezogen — die Leiste bleibt dieselbe.
	function syncVolatileChrome() {
		if (!st.host || !st.doc) return;
		const no = st.host.querySelector(".heft-pageno-inline");
		if (no) {
			const label = (st.idx + 1) + "/" + st.doc.pages.length;
			if (no.textContent !== label) no.textContent = label;
		}
		const u = st.host.querySelector("[data-heundo]");
		if (u) u.disabled = !fx.history.canUndo();
		const r = st.host.querySelector("[data-heredo]");
		if (r) r.disabled = !fx.history.canRedo();
	}
	// Die Seiten-Vorschau nur neu aufbauen, wenn sich wirklich etwas an ihr ändert —
	// sonst wurden bei jedem Strich alle Miniaturen neu gezeichnet (Flackern).
	let lastPopSig = "";
	const pagesPopSig = () => st.doc.pages.length + "|" + st.idx + "|" + (st.exportSel ? [...st.exportSel].sort((a, b) => a - b).join(",") : "-");
	function refreshPagesPopIfNeeded() {
		if (!st.pop || st.pop.dataset.kind !== "pages" || !st.doc) { lastPopSig = ""; return; }
		const sigNow = pagesPopSig();
		if (sigNow === lastPopSig) return;
		const [lastLen, , lastSel] = lastPopSig.split("|");
		lastPopSig = sigNow;
		// Nur die aktuelle Seite hat gewechselt: Markierung umsetzen statt neu bauen (kein Flackern, Scroll bleibt).
		if (!st.exportSel && lastSel === "-" && Number(lastLen) === st.doc.pages.length) {
			st.pop.querySelectorAll("[data-hethumb]").forEach((t) => t.classList.toggle("active", Number(t.dataset.hethumb) === st.idx));
			return;
		}
		refreshPagesPop();
	}
	let lastChromeHtml = "";
	// Beim Aushängen: Leistenzustand vergessen, nichts an abgehängten Knoten festhalten.
	function resetChrome() {
		trayPos = null; trayDrag = null; boundTray = null;
		clearTimeout(writingOffT); writingOffT = 0; writing = false;
		lastChromeHtml = ""; lastPopSig = "";
	}
	function updateChrome() {
		if (!st.host || !st.doc) return;
		// EINE Stelle für alle Werkzeugwechsel (Stift-Knopf, Favoriten, Bild, Radierer halten):
		// Auswahl gehört nur zum Lasso. Vorher blieben Rahmen und Leiste beim Stift stehen.
		if (st.lassoSel && st.tool !== "lasso") dropLasso();
		const html = toolbarHtml();
		const chrome = st.host.querySelector(".heft-chrome");
		if (chrome && html === lastChromeHtml) { syncVolatileChrome(); updateLassoBar(); refreshPagesPopIfNeeded(); return; }
		lastChromeHtml = html;
		// 26. Juli: Leiste ANGLEICHEN statt austauschen (U.morph). Das Ersetzen war die
		// Ursache für das schlagartige Verschwinden: die neuen Knoten mussten ihren
		// backdrop-filter (Unschärfe) erst neu aufbauen und die Einblend-Animation der
		// Options-Leiste startete bei JEDER Kleinigkeit (Farbe, Werkzeug, Position) von
		// vorn — dazwischen war für einen Frame nichts zu sehen.
		// Die Options-Leiste trägt ein data-key: ohne ihn glich morph beim Ausklappen nach
		// Position ab und baute die Ecke oben rechts (KI-Chat, ＋) zur Leiste um.
		if (chrome) {
			const t = document.createElement("div"); t.innerHTML = html;
			const fresh = t.firstElementChild;
			if (fresh) {
				if (chrome.className !== fresh.className) { chrome.className = fresh.className; applyWriting(); }
				U.morph(chrome, fresh.innerHTML);
			}
		}
		else st.host.insertAdjacentHTML("beforeend", html);
		bindTrayDrag();
		syncVolatileChrome();
		updateLassoBar();
		refreshPagesPopIfNeeded();
	}

	// Auswahl aufheben UND ihren Rahmen von der Seite nehmen (nur null setzen ließ ihn stehen).
	function dropLasso() {
		const lpi = st.lassoSel && st.lassoSel.pageIdx;
		st.lassoSel = null;
		st.lassoRecolorOpen = false;
		if (lpi != null) fx.redrawPage(lpi);
	}
	function updateLassoBar() {
		// Eine ausgewählte Form bekommt dieselbe Leiste.
		const shape = selectedShape(st);
		updateLassoBarUI(st.host, shape ? { strokes: [shape] } : st.lassoSel, lead, {
			canPaste: !!st.clipboard && st.tool === "lasso",
			recolorOpen: !!st.lassoRecolorOpen,
		});
	}

	let boundTray = null;
	function bindTrayDrag() {
		const tray = st.host && st.host.querySelector("[data-hetray]");
		// Knoten-Identität statt Attribut prüfen: U.morph gleicht Attribute an das frische
		// HTML an und würde eine Markierung wie data-hebound wieder entfernen — die
		// Listener hängen dann mehrfach am selben Element.
		if (!tray || boundTray === tray) return;
		boundTray = tray;
		tray.dataset.hebound = "1";
		tray.addEventListener("pointerdown", onTrayPointerDown);
		tray.addEventListener("pointermove", onTrayPointerMove);
		tray.addEventListener("pointerup", onTrayPointerUp);
		tray.addEventListener("pointercancel", onTrayPointerUp);
	}

	// Scans für Miniaturen verkleinert im Hintergrund dekodieren: drawImage des vollen JPEGs
	// dekodierte im Hauptthread (~30 ms pro Scan) — 20 sichtbare Scan-Seiten ≈ 1 s Ruckler.
	// Lebt nur, solange die Übersicht offen ist (closePop gibt die Bitmaps frei), höchstens THUMB_BITMAP_MAX Stück.
	const THUMB_BITMAP_MAX = 48;
	function thumbBitmap(im, width) {
		const key = (im.ref || im.id) + "@" + width;
		if (!thumbBitmaps.has(key)) {
			const src = imgSrc(im);
			if (!src) return Promise.resolve(null); // Blob noch nicht geladen: nicht merken, später erneut
			thumbBitmaps.set(key, fetch(src).then((r) => r.blob())
				.then((b) => createImageBitmap(b, { resizeWidth: width, resizeQuality: "medium" })).catch(() => null));
			if (thumbBitmaps.size > THUMB_BITMAP_MAX) {
				const [oldKey, old] = thumbBitmaps.entries().next().value;
				thumbBitmaps.delete(oldKey);
				old.then((b) => b && b.close());
			}
		}
		return thumbBitmaps.get(key);
	}
	function dropThumbBitmaps() {
		thumbBitmaps.forEach((p) => p.then((b) => b && b.close()));
		thumbBitmaps.clear();
	}
	async function paintThumbEl(t) {
		const i = Number(t.dataset.hethumb), cv = t.querySelector("canvas"), pg = st.doc && st.doc.pages[i];
		if (!cv || !pg) return;
		const ims = pageImages(pg);
		const bmps = await Promise.all(ims.map((im) => thumbBitmap(im, Math.max(1, Math.ceil(im.w * cv.width / PAGE_W)))));
		if (!t.isConnected || !st.doc || st.doc.pages[i] !== pg) return; // Übersicht zu oder Seiten verschoben
		// Eine inzwischen verdrängte (geschlossene) Bitmap hat Breite 0 → volles Bild als Rückfall.
		fx.paintInto(cv, pg, i, (im) => { const b = bmps[ims.indexOf(im)]; return b && b.width ? b : fx.imgEl(im); });
		t.dataset.painted = "1";
	}
	// Nur schon gezeichnete Miniaturen auffrischen; die übrigen malt der Observer beim Hineinscrollen.
	function renderThumb(i) {
		if (!st.pop || st.pop.dataset.kind !== "pages" || !st.doc || !st.doc.pages[i]) return;
		const t = st.pop.querySelector('[data-hethumb="' + i + '"]');
		if (t && t.dataset.painted) paintThumbEl(t);
	}

	const addPageGhostHtml = () => '<button type="button" class="heft-addpage" data-headdend="1">＋ Neue Seite</button>';

	return { setWriting, openVerlaufPop, pagesHtml, viewHtml, closePop, togglePop, refreshPagesPop, backToPagesGrid, resetChrome, updateChrome, dropLasso, bindTrayDrag, renderThumb };
}

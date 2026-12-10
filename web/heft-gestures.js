"use strict";

// Finger-Gesten des Hefts: Verschieben, Pinch-Zoom, Schwung, Doppeltipp-Zoom, Zwei-/Drei-Finger-Tipp
// (rückgängig/wiederholen) und Mausrad. Aus heft-viewport.js herausgelöst; die Ansicht (view,
// gesture, Zeichnen) kommt über v, Stift-Status und Rückgängig über ctx (heft.js).

export function createHeftGestures(st, ctx, v) {
	const { view, gesture, viewport, paintView, schedulePaint, stopAnim, navReset, zoomAt, animateZoom, clampZoom, ZOOM_MAX } = v;

	// Alle Gesten macht heft.js selbst, es gibt kein natives Scrollen mehr.
	function applyTouchAction() {
		const scroll = v.scrollEl();
		if (scroll) scroll.style.touchAction = "none";
		st.canvases.forEach((cv) => { if (cv) cv.style.touchAction = "none"; });
	}

	function onPenBoundary(e) {
		if (e.pointerType !== "pen") return;
		if (e.type === "pointerover") e.currentTarget.style.touchAction = "none";
	}

	// Handballen: KEINE Erkennung ueber die Kontaktflaeche (ein Daumen meldet die
	// gleiche Flaeche). Setzt der Stift innerhalb von PALM_UNDO_MS nach einer
	// Beruehrung auf, war es die Hand und die Verschiebung wird zurueckgenommen
	// (siehe onDown).
	const PALM_UNDO_MS = 350;
	const fingersOf = (list) => [...list].filter((t) => t.touchType !== "stylus");
	const touchMid = (t) => [(t[0].clientX + t[1].clientX) / 2, (t[0].clientY + t[1].clientY) / 2];
	const touchDist = (t) => Math.max(1, Math.hypot(t[0].clientX - t[1].clientX, t[0].clientY - t[1].clientY));
	// EIN Finger verschiebt nur im Stift-Modus (sonst zeichnet er), ZWEI Finger
	// verschieben und zoomen immer.
	const panWithOneFinger = () => ctx.touchNavigates();
	function startGesture(fingers) {
		if (fingers.length >= 2) {
			gesture.pinch = { d0: touchDist(fingers), mid0: touchMid(fingers), k0: view.k, x0: view.x, y0: view.y };
			gesture.last = null;
		} else {
			gesture.pinch = null;
			gesture.last = fingers.length === 1 ? [fingers[0].clientX, fingers[0].clientY] : null;
		}
		gesture.lastT = performance.now();
		gesture.vx = gesture.vy = 0;
	}
	function onTouchStart(e) {
		// Stift aktiv → Touch-Gesten komplett ignorieren (Zoom, Pan, Undo).
		// Greift plattformuebergreifend (Android hat kein touchType, aber
		// pointerdown mit pointerType=pen feuert VOR touchstart).
		if (ctx.penRecently()) return;
		// Finger zieht gerade die Lasso-Auswahl: nicht gleichzeitig die Seite verschieben.
		if (st.drawing && st.drawing.byTouch) return;
		const fingers = fingersOf(e.touches);
		if (!fingers.length) return;
		// Nur Finger behalten, die wirklich noch liegen: Baut sich die Seite mitten in einer
		// Berührung neu auf, erreicht deren touchend .heft-scroll nicht mehr – der Finger blieb
		// sonst für immer in der Liste und keine Geste startete mehr frisch.
		const down = new Set(fingers.map((t) => t.identifier));
		for (const id of gesture.pts.keys()) if (!down.has(id)) gesture.pts.delete(id);
		// Neue Geste = vorher lag kein Finger. Vorher galt „genau ein Finger registriert“; setzten
		// zwei oder drei Finger im selben Ereignis auf, blieben Startzeit, „bewegt“ und Fingerzahl
		// der vorigen Geste stehen und Tipps (Rückgängig, Wiederholen, Doppeltipp-Zoom) zählten nie.
		const fresh = gesture.pts.size === 0;
		for (const t of fingersOf(e.changedTouches)) gesture.pts.set(t.identifier, { x: t.clientX, y: t.clientY });
		if (fresh) gesture.maxCount = 0;
		gesture.maxCount = Math.max(gesture.maxCount, fingers.length);
		if (fresh) {
			gesture.moved = false; gesture.startedAt = Date.now();
			// Ansicht VOR der Beruehrung merken (Handballen-Nachsorge in onDown).
			const before = { x: view.x, y: view.y, k: view.k };
			gesture.restore = () => { view.x = before.x; view.y = before.y; view.k = before.k; paintView(true); };
		}
		if (fingers.length < 2 && !panWithOneFinger()) return;
		e.preventDefault(); stopAnim();
		startGesture(fingers);
	}
	function onTouchMove(e) {
		if (ctx.penRecently()) { navReset(); return; }
		if (st.drawing && st.drawing.byTouch) return;
		for (const t of e.changedTouches) {
			const s = gesture.pts.get(t.identifier);
			if (s && Math.hypot(t.clientX - s.x, t.clientY - s.y) > 6) gesture.moved = true;
		}
		const fingers = fingersOf(e.touches);
		if (!fingers.length) return;
		if (fingers.length >= 2) {
			e.preventDefault();
			if (!gesture.pinch) startGesture(fingers);
			const g = gesture.pinch, vp = viewport();
			if (!g || !vp) return;
			const k = clampZoom(g.k0 * (touchDist(fingers) / g.d0));
			const mid = touchMid(fingers);
			// Der Basis-Punkt, der beim Gestenstart unter dem Fingermittelpunkt lag, liegt
			// danach unter dem AKTUELLEN Mittelpunkt: Zoomen und Verschieben in EINER
			// Rechnung, ohne Zwischenschritt und ohne Nachkorrektur.
			const bx = g.x0 + (g.mid0[0] - vp.left) / g.k0, by = g.y0 + (g.mid0[1] - vp.top) / g.k0;
			view.k = k;
			view.x = bx - (mid[0] - vp.left) / k;
			view.y = by - (mid[1] - vp.top) / k;
			schedulePaint(true);
			return;
		}
		if (!gesture.last || !panWithOneFinger()) return;
		e.preventDefault();
		const t = fingers[0], now = performance.now();
		const dx = t.clientX - gesture.last[0], dy = t.clientY - gesture.last[1];
		const dt = Math.max(8, now - gesture.lastT);
		gesture.vx = dx / dt; gesture.vy = dy / dt; gesture.lastT = now;
		gesture.last = [t.clientX, t.clientY];
		view.x -= dx / view.k; view.y -= dy / view.k;
		schedulePaint();
	}
	// Schwung nach dem Loslassen (das leistete vorher der native Scroller).
	function startFling() {
		let vx = gesture.vx, vy = gesture.vy, last = performance.now();
		const step = (now) => {
			const dt = Math.min(32, now - last); last = now;
			const decay = Math.pow(0.996, dt);
			vx *= decay; vy *= decay;
			const px = view.x, py = view.y;
			view.x -= vx * dt / view.k; view.y -= vy * dt / view.k;
			paintView(false);
			const still = Math.abs(view.x - px) < 0.15 && Math.abs(view.y - py) < 0.15;
			if (Math.hypot(vx, vy) < 0.03 || still) { gesture.fling = 0; paintView(true); return; }
			gesture.fling = requestAnimationFrame(step);
		};
		gesture.fling = requestAnimationFrame(step);
	}
	// true = es sind noch Finger unten, die Geste laeuft weiter.
	function endGesture(e) {
		for (const t of e.changedTouches) gesture.pts.delete(t.identifier);
		const fingers = fingersOf(e.touches);
		if (fingers.length) { startGesture(fingers); return true; }
		gesture.pinch = null; gesture.last = null;
		return false;
	}
	function onTouchEnd(e) {
		if (endGesture(e)) return;
		// Stift-Touches duerfen keine Finger-Gesten (Zoom, Undo, Fling) ausloesen.
		if (ctx.penRecently()) return;
		const ended = fingersOf(e.changedTouches);
		if (!ended.length) return;
		const quick = Date.now() - gesture.startedAt < 300 && !gesture.moved;
		const count = gesture.maxCount; gesture.maxCount = 0;
		if (quick && count === 2) {
			// Undo erst beim DOPPEL-Tipp mit zwei Fingern (vorher reichte EIN Zwei-Finger-Tipp —
			// zu viele versehentliche Rückgängig beim Umgreifen/Abstützen).
			const now2f = Date.now();
			if (now2f - gesture.lastTwoTap < 500) { gesture.lastTwoTap = 0; ctx.undo(); }
			else gesture.lastTwoTap = now2f;
			return;
		}
		if (quick && count >= 3) { ctx.redo(); return; }
		if (quick && count === 1 && ended.length) {
			const t = ended[0], now = Date.now();
			if (now - gesture.lastTap < 330 && Math.hypot(t.clientX - gesture.tapX, t.clientY - gesture.tapY) < 64) {
				gesture.lastTap = 0;
				animateZoom(view.k >= 1.9 ? 1 : Math.max(2.2, Math.min(ZOOM_MAX, view.k * 1.8)), t.clientX, t.clientY);
				return;
			}
			gesture.lastTap = now; gesture.tapX = t.clientX; gesture.tapY = t.clientY;
			return;
		}
		if (gesture.moved && count === 1 && performance.now() - gesture.lastT < 90 && Math.hypot(gesture.vx, gesture.vy) > 0.25) startFling();
		else paintView(true);
	}
	function onTouchCancel(e) {
		gesture.moved = true;
		if (endGesture(e)) return;
		paintView(true);
	}
	let wheelCommitT = 0;
	function onWheelZoom(e) {
		e.preventDefault(); stopAnim();
		if (e.ctrlKey || e.metaKey) zoomAt(view.k * Math.exp(-e.deltaY * 0.0022), e.clientX, e.clientY, false);
		else { view.x += e.deltaX / view.k; view.y += e.deltaY / view.k; schedulePaint(); }
		clearTimeout(wheelCommitT);
		wheelCommitT = setTimeout(() => paintView(true), 160);
	}
	const reset = () => clearTimeout(wheelCommitT);

	return { PALM_UNDO_MS, applyTouchAction, onPenBoundary, onTouchStart, onTouchMove, onTouchEnd, onTouchCancel, onWheelZoom, reset };
}

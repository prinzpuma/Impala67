"use strict";

import { S, STATE } from "./state.js";
import { U } from "./util.js";

// telemetrie.js — Lern-Telemetrie v4 (4. August 2026: Fach + verzögerte Retention)
// Neu in v3 (DRY): TELE.mark(feature) — experimente.js markiert Nutzung pro Karte,
// sie landet als exp-Array im review-Event; TELE.onReview(fn) liefert die
// Messwerte an Abonnenten (lernmuster.js) statt einer zweiten Zustandsmaschine.
// Grundsätze unverändert:
// 1. Alles läuft über das bestehende Event-Log (STATE.dispatch "teleEvent") und synct über Drive.
// 2. KEINE Hooks in fremden Modulen: ein Capture-Click-Listener beobachtet die
//    data-Attribute des Lernmodus (render-anki.js) — app.js, srs.js & Co. bleiben unangetastet.
// 3. Öffentliche API: TELE.log / TELE.mark / TELE.onReview / TELE.thinkMedian / TELE.exportDump
//    (Nutzer: lernzeit.js, experimente.js, lernmuster.js; #btnTeleExport aus settings.js wird weiter HIER behandelt).
//    Inhalt des review-Events und alle Auswertungen rechnet der Kern (impala-model study_log.rs, stats.rs, analysis.rs).
// 4. Telemetrie darf den UI-Fluss NIE stören: fire-and-forget, alle Fehler werden geschluckt.

export const TELE = (() => {
	// bewusst über localStorage statt Import — vermeidet einen Zyklus mit lernzeit.js
	const timerActive = () => Number(localStorage.getItem("impala67_lernzeit_timer_end") || 0) > Date.now();

	// Einstellung „Lernanalyse“: gilt für Bewertungen hier und für die Lernzeit (lernzeit.js).
	const enabled = () => localStorage.getItem("impala67Telemetry") !== "off";
	function log(kind, data) {
		if (!enabled()) return;
		try { STATE.dispatch("teleEvent", { id: U.uid(), kind, data: data || {} }).catch(() => {}); }
		catch { /* Telemetrie ist nie kritisch */ }
	}

	// ---------- 🧪 Experiment-Marker + Review-Abonnenten (v3) ----------
	// EIN Ort sammelt, welche Experimente auf der aktuellen Karte benutzt wurden
	// (experimente.js ruft mark()); onGrade hängt sie als exp-Array ans review-Event.
	let expUsed = new Set();
	const mark = (feature) => { if (feature) expUsed.add(String(feature)); };
	// Abonnenten bekommen Messwerte und Note (lernmuster.js: Ehrlichkeits-/Pausen-Hinweise) —
	// DRY: keine zweite Zustandsmaschine über dieselben Buttons in anderen Modulen.
	const reviewSubs = [];
	const onReview = (fn) => { if (typeof fn === "function") reviewSubs.push(fn); };

	// ---------- Lern-Sitzung (Zustandsmaschine über die bestehenden Anki-Buttons) ----------
	let session = null;

	function startSession(deck) {
		if (session) endSession("restart");
		expUsed = new Set();
		session = { startedAt: Date.now(), deck: deck || null, graded: 0,
			frontShownAt: Date.now(), revealedAt: 0, cardHidden: false, hiddenCount: 0, typed: false };
		log("studyStart", { deck: deck || null, due: STATE.dueCards ? STATE.dueCards().length : null, timer: timerActive() });
	}
	function endSession(reason) {
		if (!session) return;
		log("studyEnd", { deck: session.deck, graded: session.graded,
			durationMs: Date.now() - session.startedAt, distractions: session.hiddenCount, reason: reason || "leave" });
		session = null;
	}
	function onGrade(cardId, grade, renderedReviewId) {
		if (!cardId) return;
		const now = Date.now();
		const base = session || { frontShownAt: now, revealedAt: 0, graded: 0, cardHidden: false, typed: false };
		const revealed = base.revealedAt || now;
		const measure = {
			grade: Number(grade) || 0,
			thinkMs: revealed - base.frontShownAt, // Denkzeit: Frage → „Antwort zeigen“
			gradeMs: now - revealed, // Bewertungszeit: „Antwort zeigen“ → Note
			pos: base.graded, // wievielte Karte der Sitzung (Ermüdungs-Analyse)
			// Getippt/diktiert (Feynman-Erklärfeld) → die Uhr maß Schreibarbeit, keine Denkpause.
			typed: !!base.typed || !!S.ankiFeyn || expUsed.has("feynman"),
			distracted: base.cardHidden, // App während dieser Karte verlassen?
			timer: timerActive(),
			exp: [...expUsed], // 🧪 auf dieser Karte benutzte Experimente (TELE.mark)
		};
		const median = STATE.thinkMedian(); // vor dieser Bewertung
		// Fach, Lernstand, Abstand und Selbsteinschätzung ergänzt der Kern (Stand VOR der Bewertung, Capture-Phase).
		if (enabled()) {
			const data = STATE.reviewLog(cardId, measure.grade, renderedReviewId || U.uid(), measure);
			if (data) log("review", data);
		}
		expUsed = new Set(); // Marker gelten pro Karte
		reviewSubs.forEach((fn) => { try { fn(measure, median); } catch (err) { /* Abonnenten sind nie kritisch */ } });
		if (session) Object.assign(session, { graded: session.graded + 1, frontShownAt: now, revealedAt: 0, cardHidden: false, typed: false });
	}

	// Capture-Phase: läuft VOR den app.js-Handlern (und damit vor dem Re-Render und
	// vor dem cardReview-Dispatch, der c.srs überschreibt). Reihenfolge = Prüf-Reihenfolge.
	const ACTIONS = {
		"data-ankistudy": (v) => startSession(v || null),
		"data-ankishowback": () => { if (session && !session.revealedAt) session.revealedAt = Date.now(); },
		"data-ankigrade": (v, t) => onGrade(t.getAttribute("data-card"), v, t.getAttribute("data-review-id")),
		"data-deckstudyrepeat": (v) => startSession(v || S.ankiDeck),
		"data-deckstudyall": (v) => startSession(v || S.ankiDeck),
		"data-ankitab": (v) => { if (session && v !== "study") endSession("nav"); },
		"data-ankideckopen": () => endSession("nav"), // „Zu den Stapeln“ nach der letzten Karte
	};
	// PERF (Audit 21. Juli): Selektor einmal bauen — dieser Capture-Listener läuft bei
	// JEDEM Klick in der App; der String-Aufbau pro Klick war unnötige Arbeit.
	const ACTION_SELECTOR = Object.keys(ACTIONS).map((a) => `[${a}]`).join(",") + ",#btnTeleExport";
	document.addEventListener("click", (e) => {
		const t = e.target?.closest?.(ACTION_SELECTOR);
		if (!t) return;
		const attr = Object.keys(ACTIONS).find((a) => t.hasAttribute(a));
		if (attr) ACTIONS[attr](t.getAttribute(attr), t);
		else if (t.id === "btnTeleExport") exportDump();
	}, true);

	// Zurückgenommene Bewertung mit genau ihrer ID streichen, auch beim zweiten Rückgängig, aus den Lernoptionen
	// oder nach dem Verlassen der Sitzung.
	STATE.onAfterDispatch((ev) => {
		if (ev?.type !== "cardReviewUndo") return;
		if (session?.graded > 0) session.graded--;
		if (session) Object.assign(session, { frontShownAt: Date.now(), revealedAt: 0, cardHidden: false, typed: false });
		log("reviewUndo", { reviewId: ev.payload?.reviewId || null });
	});

	// Tippen/Diktieren im Feynman-Erklärfeld markieren — danach ist die gemessene Zeit
	// Schreibzeit und darf weder als Zögern noch als Unsicherheit gedeutet werden.
	document.addEventListener("input", (e) => {
		const t = e.target;
		if (session && t && t.classList && t.classList.contains("exp-answer")) session.typed = true;
	}, true);

	// Fokus-Verlust: App-Wechsel während Lern-Sitzung oder laufendem Timer.
	document.addEventListener("visibilitychange", () => {
		if (!document.hidden) return;
		if (session) { session.hiddenCount++; session.cardHidden = true; }
		if (session || timerActive()) log("focusLoss", { during: session ? "study" : "timer", view: S.view || null });
	});
	window.addEventListener("pagehide", () => endSession("close"));

	// ---------- Export (Einstellungen → Backup) ----------
	// Rohdaten als JSON für eigene Auswertungen (Tabellenkalkulation, Python, …).
	function exportDump() {
		const dump = {
			exportedAt: new Date().toISOString(),
			app: "Impala67",
			telemetry: S.telemetry || [],
			reviews: S.reviews || [],
			learningSessions: Object.values(S.learningSessions || {}).filter((s) => s && !s.deleted),
			cards: Object.values(S.cards || {}).filter((c) => c && !c.trashed).map((c) => ({
				id: c.id, deck: c.deck || "Standard",
				state: c.srs?.state ?? null, reps: c.srs?.reps || 0,
				lapses: c.srs?.lapses || 0, due: c.srs?.due ?? null,
				suspended: !!c.suspended, leech: !!c.leech,
			})),
		};
		U.download(`impala67-lerndaten-${new Date().toISOString().slice(0, 10)}.json`, JSON.stringify(dump, null, 2));
		U.toast("Lerndaten exportiert.", "success");
	}

	// Persönliche Denkzeit-Basis (letzte 300 Bewertungen, 0 bei zu wenig Daten) aus dem Kern.
	const thinkMedian = () => STATE.thinkMedian();

	return { enabled, log, mark, onReview, thinkMedian, exportDump };
})();

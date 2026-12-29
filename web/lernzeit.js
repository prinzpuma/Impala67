"use strict";

import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { UI } from "./ui.js";
import { TELE } from "./telemetrie.js";
import { FACH } from "./fach.js";
import { TIER_SVG, TIER_SCHLAF_SVG } from "./lernzeit-tier.js";
import { icon } from "./icons.js";
import { CORE } from "./rust-core.js";

// lernzeit.js — automatische Lernzeit-Erfassung: Segmente je Kontext (Karten, Heft, Notiz,
// KI), Idle-Tierchen, Pausen-Erinnerung und Tagessummen für die Startseite (render.js,
// lernanalyse.js). Das frühere eigene Startseiten-Widget ist entfallen.

export const LERNZEIT = (() => {
	const TICK_MS = 5000;
	const TIMER_KEY = "impala67_lernzeit_timer_end";
	const TIMER_MIN_KEY = "impala67_lernzeit_timer_minutes";
	const TIMER_PAUSE_KEY = "impala67_lernzeit_timer_paused_left"; // Altlast: nur noch aufräumen
	const GOAL_KEY = "impala67WeekGoalMinutes";

	// Leerlauf, Pausen, neue Sitzungen und die 40-Minuten-Erinnerung regelt der Kern, gleich für alle Versionen.
	const clock = new CORE.LearningClock(() => U.uid());
	let animal = null; // dezentes Tier am Rand im Leerlauf (nicht in Notizen)
	let animalLeaveTimer = 0;
	// Nach der ersten Eingabe bleibt das Tier noch kurz sichtbar und geht dann sanft –
	// sonst ist es beim ersten Touch weg, bevor man es überhaupt wahrnimmt.
	const ANIMAL_LINGER_MS = 2500;
	const ANIMAL_LEAVE_MS = 400;
	let timerEndsAt = Number(localStorage.getItem(TIMER_KEY) || 0);

	function isBreakReminderEnabled() {
		try {
			// Wie `getBreakReminder` in settings.js: standardmäßig aus, gespeichert als „on“/„off“.
			const v = localStorage.getItem("impala67BreakReminder");
			return v === "on" || v === "true" || v === "1";
		} catch {
			return false;
		}
	}

	const dayKey = (value) => U.dayKey(value);
	function subjectNowMeta() {
		const page = S.currentPageId && S.pages[S.currentPageId];
		if (S.view === "anki" && S.ankiTab === "study") {
			return FACH.context({ deck: S.ankiDeck, pageId: page?.id });
		}
		if (page) return FACH.page(page);
		if (S.aiBusy) return { name: "KI / Allgemein", source: "ai" };
		return { name: FACH.DEFAULT_SUBJECT, source: "fallback" };
	}
	function settingsAreOpen() {
		const overlay = document.getElementById("overlay");
		return !!(overlay && !overlay.hidden && overlay.querySelector(".settings-modal-v2"));
	}
	function categoryNow() {
		const subject = subjectNowMeta();
		// Einstellungen über einer Lernansicht dürfen weder Lernzeit sammeln noch
		// die Idle-Frage zeigen; S.view selbst bleibt beim Öffnen unverändert.
		if (settingsAreOpen()) return null;
		// „Lernanalyse“ aus (Einstellungen, Lernen): auch keine Lernzeiten aufzeichnen, wie die Apps.
		if (!TELE.enabled()) return null;
		if (S.view === "chat") return { category: "ai", sourceId: S.currentChatId || null, subject: subject.name, subjectSource: subject.source };
		if (S.view === "anki" && S.ankiTab === "study") return { category: "cards", sourceId: S.ankiDeck || null, subject: subject.name, subjectSource: subject.source };
		const page = S.currentPageId && S.pages[S.currentPageId];
		if (page && page.kind === "heft" && S.view === "page") return { category: "notebook", sourceId: page.id, subject: subject.name, subjectSource: subject.source };
		if (page && S.view === "page") return { category: "notes", sourceId: page.id, subject: subject.name, subjectSource: subject.source };
		return null;
	}

	// Führt aus, was die Lernuhr zurückgibt; false: Leerlauf, das Tier darf bleiben.
	function apply(step) {
		if (step.save) STATE.dispatch("learningSessionUpsert", step.save).catch((e) => console.warn("[lernzeit] Sitzung speichern:", e));
		if (step.animal) showAnimal();
		if (step.remind) showBreakReminderPrompt();
		return !step.animal;
	}
	// Lernzeit zählt nur, solange das Fenster sichtbar UND im Vordergrund ist (eine nebenbei
	// offene Notiz hinter einem anderen Fenster ist kein Lernen). hasFocus() gilt auch für iframes.
	function away() {
		return document.hidden || (typeof document.hasFocus === "function" && !document.hasFocus());
	}
	// Aktivität melden — EINE Stelle für alle Eingabewege (Maus, Stift, Tastatur und das
	// 🎮 Gamepad aus controller.js, das keine pointer-/keydown-Ereignisse erzeugt). Jede
	// Eingabe beendet eine Leerlauf-Pause: Lernzeit läuft sofort weiter, das Tier verabschiedet
	// sich kurz danach (leaveAnimal), die Eingabe selbst wirkt ganz normal.
	function poke() {
		if (apply(clock.poke(Date.now()))) leaveAnimal();
	}

	function leaveAnimal() {
		if (!animal || animalLeaveTimer) return;
		animalLeaveTimer = setTimeout(() => {
			animal?.classList.add("lz-tier--leaving");
			animalLeaveTimer = setTimeout(hideAnimal, ANIMAL_LEAVE_MS);
		}, ANIMAL_LINGER_MS);
	}
	function hideAnimal() {
		clearTimeout(animalLeaveTimer);
		animalLeaveTimer = 0;
		if (!animal) return;
		animal.closest("#btnAiFab")?.classList.remove("lz-idle");
		animal.remove();
		animal = null;
	}
	// Dezent statt Kasten: ein kleines Impala, bei jeder Pause in einer anderen Pose (abwechselnd).
	// Es fängt keine Eingaben ab und weicht dem KI-Knopf unten rechts aus; die Plakette („badge“)
	// zieht bei sichtbarem KI-Knopf direkt in den Knopf ein.
	const POSES = ["peek", "sleep", "side", "badge"];
	let poseIdx = Math.floor(Math.random() * POSES.length);
	function showAnimal() {
		if (animal) return;
		const pose = POSES[poseIdx++ % POSES.length];
		const fab = document.getElementById("btnAiFab");
		const fabShown = !!fab && getComputedStyle(fab).display !== "none";
		const pause = '<span class="lz-tier-pause">' + icon("pause") + "</span>";
		const art = '<span class="lz-tier-art">' + (pose === "sleep" ? TIER_SCHLAF_SVG : TIER_SVG) + "</span>";
		animal = document.createElement("span");
		animal.setAttribute("role", "status");
		animal.setAttribute("aria-label", "Lernzeit pausiert – jede Eingabe setzt sie fort");
		if (pose === "badge" && fabShown) {
			animal.className = "lz-tier lz-tier--infab";
			animal.innerHTML = art + pause;
			fab.classList.add("lz-idle");
			fab.appendChild(animal);
			return;
		}
		animal.id = "lzAnimal";
		animal.className = "lz-tier lz-tier--" + pose + (fabShown ? " lz-tier--fab" : "");
		animal.innerHTML = art + (pose === "badge" ? pause : "") + (pose === "sleep" ? '<i class="lz-z">z</i><i class="lz-z">z</i>' : "");
		document.body.appendChild(animal);
	}

	function showBreakReminderPrompt() {
		UI.openDialog(U.el("overlay"), {
			title: "Zeit für eine kurze Pause?", icon: "coffee", center: true,
			body: '<p class="hint">Du lernst schon <b>40 Minuten</b> am Stück. Eine 5-minütige Pause hilft deinem Gehirn, das Gelernte zu festigen.</p>',
			actions: [{ label: "Weiterlernen", attrs: { "data-lz-break": "dismiss" } }, { label: "5 Min Pause", variant: "primary", attrs: { "data-lz-break": "5" } }],
		});
	}

	function openTimerDone(minutes) {
		const box = UI.openDialog(U.el("overlay"), {
			title: "Lernblock geschafft", icon: "party", center: true, focus: false,
			body: '<p class="hint"><b>' + minutes + ' Minuten</b> fokussiert gelernt. Gute Arbeit!</p>',
			actions: [{ label: "5 Min weiter", attrs: { "data-lz-start": "5" } }, { label: "Pause machen", variant: "primary", attrs: { "data-lz-close": "1" } }],
		});
		if (!box) U.toast("Lernblock geschafft — " + minutes + " Minuten.", "success");
	}

	// ---------- Timer (v3: mit Pause/Fortsetzen + Fortschritt) ----------
	function timerTotalMin() { return Math.max(1, Math.round(Number(localStorage.getItem(TIMER_MIN_KEY)) || 25)); }
	function startTimer(minutes) {
		const min = Math.max(5, Math.min(240, Number(minutes) || 25));
		timerEndsAt = Date.now() + min * 60000;
		localStorage.setItem(TIMER_KEY, String(timerEndsAt));
		localStorage.setItem(TIMER_MIN_KEY, String(min));
		localStorage.removeItem(TIMER_PAUSE_KEY);
		poke();
		TELE.log("timerStart", { minutes: min });
	}

	function tick() {
		// Hintergrund oder anderes Fenster vorn: nichts zählen.
		const meta = away() ? null : categoryNow();
		if (apply(clock.show(Date.now(), meta)) && (!meta || meta.category === "notes")) hideAnimal();
		if (!meta && away()) return;
		if (timerEndsAt && Date.now() >= timerEndsAt) {
			const minutes = timerTotalMin();
			timerEndsAt = 0;
			localStorage.removeItem(TIMER_KEY);
			localStorage.removeItem(TIMER_PAUSE_KEY);
			TELE.log("timerDone", { minutes });
			apply(clock.hold(Date.now(), false)); // die nächste Eingabe setzt fort
			openTimerDone(minutes);
			return;
		}
		apply(clock.tick(Date.now(), isBreakReminderEnabled()));
	}

	// ---------- Auswertung ----------
	// 🩹 FIX (18. Juli 2026): Zwei Geräte gleichzeitig → Zeit wurde DOPPELT gezählt.
	// Ursache: Jedes Gerät schreibt eigene Segmente ins Event-Log; nach dem
	// Drive-Sync liegen beide nebeneinander, und die Auswertung hat alle
	// durationSeconds stumpf addiert. Jetzt: Intervall-VEREINIGUNG — zeitlich
	// überlappende Segmente zählen nur einmal (Wanduhr-Zeit statt Summe).
	function mergedSeconds(sessions) {
		return Number(CORE.lzMergedSeconds(sessions || []));
	}
	function currentAsSession() {
		return clock.live(Date.now());
	}
	function totalsByDay() {
		return STATE.learningTotals(currentAsSession());
	}
	// Lernphasen der letzten `count` Tage (heute zuletzt) mit Uhrzeit und Fach für die Startseite.
	function studyDays(count) {
		return STATE.studyDays(currentAsSession(), count);
	}
	function totalForDay(key) {
		const totals = totalsByDay();
		return totals[key] || 0;
	}
	function weekStart(offset = 0) {
		const d = new Date();
		d.setHours(0, 0, 0, 0);
		d.setDate(d.getDate() - ((d.getDay() + 6) % 7) + offset * 7);
		return d;
	}
	function weekData(offset = 0, totals = null) {
		const t = totals || totalsByDay();
		const raw = CORE.lzWeekData(t, Date.now(), offset);
		const start = weekStart(offset);
		return raw.map((seconds, index) => {
			const d = new Date(start); d.setDate(d.getDate() + index);
			return { d, seconds };
		});
	}
	function streakDays(totals = null) {
		const t = totals || totalsByDay();
		return CORE.lzStreakDays(t, Date.now());
	}
	function weekGoalMinutes() {
		return CORE.lzNormalizeWeekGoal(Number(localStorage.getItem(GOAL_KEY)) || 0);
	}
	function cycleGoal() {
		const next = CORE.lzCycleWeekGoal(weekGoalMinutes());
		localStorage.setItem(GOAL_KEY, String(next));
		TELE.log("goalChange", { minutes: next });
		if (typeof window !== "undefined") window.dispatchEvent(new CustomEvent("lz:goal-changed", { detail: { minutes: next } }));
		U.toast("Wochenziel: " + Math.round(next / 60 * 10) / 10 + " h", "success");
	}

	// Kennzahlen für die Home-Seite (render.js) — eine Quelle für alle Widgets.
	function statsForHome(totals = totalsByDay()) {
		const goal = weekGoalMinutes();
		const week = weekData(0, totals);
		const weekSeconds = week.reduce((sum, x) => sum + x.seconds, 0);
		return {
			todaySeconds: totals[dayKey()] || 0,
			streakDays: streakDays(totals),
			goalPct: Math.round(weekSeconds / 60 / goal * 100),
		};
	}


	["pointerdown", "pointermove", "keydown", "wheel", "touchstart"].forEach((type) => window.addEventListener(type, poke, { passive: true }));
	window.addEventListener("focus", poke);
	// Das Settings-Overlay ändert S.view nicht. Auf seine DOM-Änderung reagieren wir
	// deshalb sofort, statt erst bis zum nächsten Fünf-Sekunden-Tick zu warten.
	const overlay = document.getElementById("overlay");
	if (overlay && typeof MutationObserver !== "undefined") {
		new MutationObserver(() => tick()).observe(overlay, { childList: true, attributes: true, attributeFilter: ["hidden"] });
	}
	document.addEventListener("visibilitychange", () => {
		if (!document.hidden) poke();
		tick();
	});
	window.addEventListener("pagehide", () => { apply(clock.show(Date.now(), null)); });
	document.addEventListener("click", (event) => {
		const source = event && event.target;
		const target = source && source.nodeType === 1 && source.closest ? source.closest("[data-lz-start],[data-lz-goal],[data-lz-close],[data-lz-break]") : null;
		if (!target) return;
		if (target.dataset.lzBreak) {
			const action = target.dataset.lzBreak;
			U.closeOverlay();
			if (action === "5") {
				apply(clock.hold(Date.now(), true)); // die nächste Eingabe setzt fort
				U.toast("5 Minuten Pause — Zeit zum Durchatmen!", "info");
			}
		}
		else if (target.dataset.lzStart) {
			startTimer(target.dataset.lzStart);
			// Der Verlängern-Button sitzt im Abschluss-Overlay. Nach dem Neustart des
			// Timers darf dieses die App nicht weiter blockieren.
			if (target.closest("#overlay")) U.closeOverlay();
		}
		else if (target.dataset.lzGoal) cycleGoal();
		else if (target.dataset.lzClose !== undefined) U.closeOverlay();
	});

	let tickTimer = 0;
	function startInterval() {
		if (tickTimer) return;
		tickTimer = setInterval(tick, TICK_MS);
	}
	function contextChanged() {
		tick();
	}

	return {
		mergedSeconds,
		totalForDay,
		totalsByDay,
		studyDays,
		weekData,
		streakDays,
		weekGoalMinutes,
		cycleGoal,
		statsForHome,
		poke,
		contextChanged,
		startInterval,
	};
})();

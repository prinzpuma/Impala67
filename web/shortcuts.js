"use strict";

import { S } from "./state.js";
import { U } from "./util.js";
import { RENDER } from "./render.js";
import { RENDER_ANKI } from "./render-anki.js";
import { neighbourCard } from "./anki-cards.js";
import { SEARCH } from "./search.js";
import { TABS } from "./tabs.js";
import { SPLIT } from "./split-view.js";
import { POPOVERS } from "./popovers.js";
import { VOICE } from "./voice.js";
import { toggleSidebar } from "./sidebar-toggle.js";
import { closeOverlay } from "./app-dialogs.js";

const renderSidebar = (...args) => RENDER.renderSidebar(...args);
const renderMain = (...args) => RENDER.renderMain(...args);

// Offener Dialog (#overlay oder darüberliegend): Leertaste, Enter und Ziffern gehören ihm, nicht der Lernkarte dahinter.
const dialogOpen = () => U.el("overlay")?.hidden === false || !!document.querySelector(".stack-dialog");

// Taste drückt den sichtbaren Knopf (wie controller.js): Denkzeit, Lernanalyse und Feynman-Feedback hängen am
// Klick. Direkt bewertet fehlte jede per Tastatur gelernte Karte in der Auswertung.
function pressStudy(selector) {
	const button = document.querySelector(".anki-study-mode " + selector);
	if (button && !button.disabled) button.click();
}

function isTypingTarget(el) {
	if (!el || el === document.body) return false;
	const tag = (el.tagName || "").toLowerCase();
	if (tag === "input" || tag === "textarea" || tag === "select") return true;
	if (el.isContentEditable) return true;
	return !!(el.closest && el.closest("input, textarea, select, [contenteditable=true]"));
}

// 🖱️ Mausrad-KLICK = Auto-Scroll (Windows-Geste): Klick setzt den Anker, Maus
// hoch/runter ziehen scrollt stufenlos (Totzone 10px, beschleunigend). Ziehen und
// loslassen beendet; kurzer Klick bleibt aktiv bis Klick/Taste/Rad/Fensterwechsel.
function wireAutoScroll() {
	let a = null; // { el, oy, y }
	const stop = () => { a = null; document.body.style.cursor = ""; };
	const scrollable = (el) => {
		while (el && el !== document.body) {
			if (el.scrollHeight - el.clientHeight > 4 && /(auto|scroll)/.test(getComputedStyle(el).overflowY)) return el;
			el = el.parentElement;
		}
		return document.scrollingElement;
	};
	document.addEventListener("mousedown", (e) => {
		if (a) { stop(); e.preventDefault(); return; } // nächster Klick beendet die Geste
		if (e.button !== 1 || (e.target.closest && e.target.closest("canvas, iframe, video"))) return;
		e.preventDefault(); // kein Mittelklick-Einfügen, kein Link-in-neuem-Tab
		a = { el: scrollable(e.target), oy: e.clientY, y: e.clientY };
		document.body.style.cursor = "all-scroll";
		(function frame() {
			if (!a) return;
			const d = a.y - a.oy, abs = Math.abs(d);
			if (abs > 10) a.el.scrollTop += Math.sign(d) * Math.min(Math.pow((abs - 10) / 14, 1.4), 26);
			requestAnimationFrame(frame);
		})();
	}, true);
	document.addEventListener("mousemove", (e) => { if (a) a.y = e.clientY; });
	document.addEventListener("mouseup", (e) => { if (a && e.button === 1 && Math.abs(e.clientY - a.oy) > 6) stop(); });
	document.addEventListener("auxclick", (e) => { if (e.button === 1) e.preventDefault(); }, true);
	document.addEventListener("keydown", stop);
	document.addEventListener("wheel", stop, { passive: true });
	window.addEventListener("blur", stop);
}

export function wireShortcuts() {
	wireAutoScroll();

	document.addEventListener("keydown", (e) => {
		// Escape schließt: Befehls-Menü, Overlays (Einstellungen, Dialoge), das ⋯-Seitenmenü
		if (e.key === "Escape") {
			if (VOICE.isActive()) { VOICE.stop(); return; }
			if (SEARCH.isPaletteOpen()) { SEARCH.closePalette(); return; }
			if (SPLIT.closePicker()) return;
			const closed = POPOVERS.closeAll();
			if (closed.model) RENDER.renderModelMenu();
			if (closed.sidebar) RENDER.renderSidebar();
			if (closed.main) RENDER.renderMain();
			if (closed.model || closed.sidebar || closed.main || closed.attach) return;
			if (e.target.dataset && (e.target.dataset.renamename || e.target.dataset.deckrenamename)) return;
			const o = U.el("overlay");
			if (o && !o.hidden) { closeOverlay(); return; }
			if (S.pageMenuOpenId) { S.pageMenuOpenId = null; renderSidebar(); if (S.view === "library") renderMain(); return; }
		}

		// Alt+Leertaste startet/stoppt Spracheingabe für den kontextuellen Side-Chat.
		// Kein Dauerhören: ein Durchgang, dann wird die vorhandene Chat-Pipeline genutzt.
		if (e.altKey && !e.ctrlKey && !e.metaKey && e.code === "Space") {
			e.preventDefault();
			VOICE.toggle("side");
			return;
		}

		// Strg/Cmd+B klappt die linke Seitenleiste auf/zu. Der Editor fängt Strg+B vorher nur ab,
		// wenn Text markiert ist (dann fett) — sonst kommt die Taste hier an.
		if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "b" && !e.defaultPrevented) {
			e.preventDefault();
			toggleSidebar();
			return;
		}

		// Strg/Cmd+K öffnet/schließt wie in Notion das Befehls-Menü (Suche + Aktionen)
		// Mit markiertem Text im Editor hat Strg+K schon einen Link gesetzt (defaultPrevented).
		if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k" && !e.defaultPrevented) {
			e.preventDefault();
			SEARCH.handleSearchToggle({ focus: true });
			return;
		}

		// Strg/Cmd+1..9 wechselt direkt zu offenen Tabs (9 = letzter Tab)
		if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key >= "1" && e.key <= "9") {
			if (S.tabs && S.tabs.length) {
				const n = Number(e.key);
				const idx = n === 9 ? S.tabs.length - 1 : n - 1;
				if (idx >= 0 && idx < S.tabs.length) {
					e.preventDefault();
					TABS.openPage(S.tabs[idx], { switchTab: true });
					return;
				}
			}
		}

		// Alt+← / Alt+→ navigiert im Verlauf; Alt+T öffnet das Neue-Tab-Menü; Alt+S schaltet Split-View um
		if (e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey && !isTypingTarget(e.target)) {
			if (e.key === "ArrowLeft") { e.preventDefault(); TABS.navBack(); return; }
			if (e.key === "ArrowRight") { e.preventDefault(); TABS.navForward(); return; }
			if (e.key.toLowerCase() === "t") { e.preventDefault(); SEARCH.openNewTabMenu({ focus: true }); return; }
			if (e.key.toLowerCase() === "s") { e.preventDefault(); SPLIT.toggle(); return; }
		}

		// Anki-Study: ␣/Enter = Antwort, bei Rückseite = Gut; 1–4 = bewerten
		if (!e.ctrlKey && !e.metaKey && !e.altKey && !isTypingTarget(e.target)) {
			if (S.view === "anki" && S.ankiTab === "study") {
				if (dialogOpen()) return;
				if (e.key === " " || e.key === "Enter") {
					e.preventDefault();
					// Gehaltene Taste wiederholt sich: Sie deckte sonst auf, bewertete mit „Gut“ und lief so durch den Stapel.
					if (e.repeat) return;
					pressStudy(S.reviewShowBack ? '[data-ankigrade="3"]' : "[data-ankishowback]");
					return;
				}
				if (e.key >= "1" && e.key <= "4") {
					// Nur bei sichtbarer Antwort (sonst versehentlich bewerten)
					if (!S.reviewShowBack) return;
					e.preventDefault();
					pressStudy('[data-ankigrade="' + e.key + '"]');
					return;
				}
			}
			// Kartenliste: ↑/↓ wählt die Nachbarkarte
			else if (S.view === "anki" && (e.key === "ArrowUp" || e.key === "ArrowDown") && U.el("overlay")?.hidden !== false) {
				const id = neighbourCard(e.key === "ArrowDown" ? 1 : -1);
				if (id) { e.preventDefault(); RENDER_ANKI.selectCard(id, "nearest"); }
			}
		}
	});
}

export const SHORTCUTS = {
	wireShortcuts
};
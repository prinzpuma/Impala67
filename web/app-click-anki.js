"use strict";

// Klicks im Karteikarten-Bereich (Tabs, Lernen, Bewerten, Karten- und Stapel-Verwaltung)
// sowie im Kalender der Daily Notes. Aus dem zentralen Klick-Handler in app.js herausgelöst.

import { RENDER } from "./render.js";
import { RENDER_ANKI } from "./render-anki.js";
import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { TABS } from "./tabs.js";
import { focusRenameInput } from "./app-sidebar-events.js";
import { PLATFORM } from "./platform.js";
import { closestOf } from "./app-ui.js";
import { closeOverlay, openPromptDialog, setAnkiZen, resetStudyCard, rateAndReviewCard, showStudyAnswer } from "./app-dialogs.js";

// Spät gebunden ((...a) =>) wegen Modul-Zyklen — wie in app.js.
const render = (...a) => RENDER.render(...a);
const openAnkiView = () => TABS.openView("anki");
const renderSidebar = (...a) => RENDER.renderSidebar(...a);
const renderMain = (...a) => RENDER.renderMain(...a);
const ankiCardsOf = (...a) => RENDER_ANKI.ankiCardsOf(...a);
const openCardEditor = (...a) => RENDER_ANKI.openCardEditor(...a);

function startCustomStudy(deck, mode) {
	if (mode === "repeat") {
		const cards = STATE.learnedToday(deck);
		if (!cards.length) {
			U.toast("In diesem Stapel wurden heute noch keine Karten gelernt.", "info");
			return false;
		}
		S.ankiDeck = deck || null;
		S.ankiCustomQueue = cards.map((c) => c.id).sort(() => Math.random() - 0.5);
		S.ankiCustomTitle = "Heute gelernt (" + cards.length + ")";
	} else {
		// Bewusst MIT ausgesetzten Karten: „Alle“ heißt alle Karten des Stapels.
		const cards = ankiCardsOf(deck);
		if (!cards.length) {
			U.toast("Dieser Stapel enthält keine aktiven Karten.", "info");
			return false;
		}
		S.ankiDeck = deck || null;
		S.ankiCustomQueue = cards.map((c) => c.id).sort(() => Math.random() - 0.5);
		S.ankiCustomTitle = "Alle Karten (" + cards.length + ")";
	}
	S.ankiTab = "study";
	resetStudyCard();
	if (S.view !== "anki") openAnkiView();
	else renderMain();
	return true;
}
const $ = (id) => U.el(id);

// Stapel-⋯-Menü und seine Aktionen. Läuft VOR dem Außenklick-Schließen der Popovers,
// sonst zerstört closeOutside das Menü im selben Klick. true = erledigt.
export async function handleDeckMenuClick(e) {
	const deckMenuBtn = closestOf(e, "[data-deckmenu]");
	if (deckMenuBtn) {
		e.preventDefault();
		e.stopPropagation();
		const name = deckMenuBtn.dataset.deckmenu;
		const loc = deckMenuBtn.closest("#tree") ? "sidebar" : "main";
		const open = !(S.deckMenuOpenName === name && S.deckMenuLocation === loc);
		S.pageMenuOpenId = null;
		S.topMenu = null;
		S.modelMenuOpen = false;
		S.deckMenuOpenName = open ? name : null;
		S.deckMenuLocation = open ? loc : null;
		if (loc === "sidebar" || !open) renderSidebar();
		if (S.view === "anki") renderMain();
		return true;
	}
	const deckAction = closestOf(e, "[data-deckdel],[data-deckrename],[data-deckduplicate],[data-deckarchive],[data-deckstudyrepeat],[data-deckstudyall]");
	if (deckAction) {
		e.preventDefault();
		e.stopPropagation();
		const name = deckAction.dataset.deckdel || deckAction.dataset.deckrename || deckAction.dataset.deckduplicate || deckAction.dataset.deckarchive || deckAction.dataset.deckstudyrepeat || deckAction.dataset.deckstudyall;
		S.deckMenuOpenName = null;
		S.deckMenuLocation = null;
		renderSidebar();
		if (S.view === "anki") renderMain();
		if (deckAction.hasAttribute("data-deckstudyrepeat")) {
			startCustomStudy(name, "repeat");
			return true;
		}
		if (deckAction.hasAttribute("data-deckstudyall")) {
			startCustomStudy(name, "all");
			return true;
		}
		if (deckAction.hasAttribute("data-deckrename")) {
			if (PLATFORM.isTouch()) {
				openPromptDialog("Stapel umbenennen", async (newName) => {
					const trimmed = newName.trim();
					if (trimmed && trimmed !== name) {
						await STATE.dispatch("deckRename", { from: name, to: trimmed });
					}
				}, name);
				return true;
			}
			S.renamingDeck = name;
			if (S.view === "anki") renderMain();
			renderSidebar();
			const inp = document.querySelector('[data-deckrenamename="' + CSS.escape(name) + '"]');
			if (inp) focusRenameInput(inp);
			return true;
		}
		if (deckAction.hasAttribute("data-deckduplicate")) {
			await STATE.dispatch("deckDuplicate", { name });
			return true;
		}
		if (deckAction.hasAttribute("data-deckarchive")) {
			await STATE.dispatch("deckArchive", { name });
			if (S.ankiDeck && STATE.deckInTree(S.ankiDeck, name)) S.ankiDeck = null;
			resetStudyCard();
			U.toast("Stapel archiviert.", "success");
			return true;
		}
		// data-deckdel
		const n = ankiCardsOf(name).length;
		const msg = 'Stapel „' + name + '“ in den Papierkorb legen?' +
			(n ? " " + n + " Karte(n) (inkl. Unterstapel) wandern mit und sind wiederherstellbar." : "");
		if (await U.confirm(msg, { title: "Stapel löschen", ok: "In Papierkorb", danger: true })) {
			await STATE.dispatch("deckTrash", { name });
			if (S.ankiDeck && STATE.deckInTree(S.ankiDeck, name)) S.ankiDeck = null;
			U.toast("Stapel im Papierkorb.", "success");
		} else {
			render();
		}
		return true;
	}

	// Übrige Menüpunkte (Ansehen, Neue Karte, Optionen …) erledigen die normalen Klick-Handler;
	// das Menü schließt erst danach, damit der Eintrag bis dahin im DOM bleibt.
	if (closestOf(e, "[data-deckmenu-panel]")) {
		S.deckMenuOpenName = null;
		S.deckMenuLocation = null;
		setTimeout(() => { renderSidebar(); if (S.view === "anki") renderMain(); });
	}
	return false;
}

// true = Klick gehört hierher und ist erledigt.
export async function handleAnkiClick(t, e) {
	// ---------- Anki-Bereich: Tabs, Lernen, Bewerten, Sortieren, Karten-Verwaltung ----------
	// ⛶ Vollbild (23. Juli): Body-Klasse blendet Seitenleiste + Tab-Leiste aus — rein per
	// CSS auf die sichtbare Anki-Ansicht begrenzt (css/anki.css, :has), erneut klicken = zurück.
	if (t.dataset.ankizen) { setAnkiZen(!S.ankiZen); return true; }
	if (t.dataset.ankitab) { if (t.dataset.ankitab !== "study") { S.ankiCustomQueue = null; S.ankiCustomTitle = null; } S.ankiTab = t.dataset.ankitab; resetStudyCard(); renderMain(); return true; }
	if (t.hasAttribute("data-ankistudy")) {
		S.ankiCustomQueue = null;
		S.ankiCustomTitle = null;
		S.ankiDeck = t.dataset.ankistudy || null;
		// Interleaved Practice: nur der „Gemischt lernen“-Button aktiviert den Misch-Modus
		S.ankiMix = t.hasAttribute("data-ankimix");
		// 🧑‍🏫 Feynman-Modus als eigene Lern-Option aus der Stapel-Übersicht
		S.ankiFeyn = t.hasAttribute("data-ankifeyn");
		S.ankiTab = "study";
		resetStudyCard();
		// Home v4: der Stapel-Überblick startet das Lernen direkt von der Homeseite —
		// dafür ggf. in die Karteikarten-Ansicht wechseln (Ansicht ohne Tab wie die Bibliothek).
		if (S.view !== "anki") openAnkiView();
		else renderMain();
		return true;
	}
	if (t.hasAttribute("data-deckstudyrepeat")) { startCustomStudy(t.dataset.deckstudyrepeat || S.ankiDeck || null, "repeat"); return true; }
	if (t.hasAttribute("data-deckstudyall")) { startCustomStudy(t.dataset.deckstudyall || S.ankiDeck || null, "all"); return true; }
	// DRY: Klick auf „Antwort zeigen“ nutzt denselben Aufdeck-Pfad wie die
	// Leertaste — inkl. Festpinnen der sichtbaren Karte (Bug-Fix, s. oben).
	if (t.dataset.ankishowback) { showStudyAnswer(t.dataset.card); return true; }
	if (t.dataset.ankiwaitrefresh) { resetStudyCard(); renderMain(); return true; }
	if (t.dataset.ankigrade) {
		try { navigator.vibrate?.(15); } catch { /* ohne Vibration */ }
		await rateAndReviewCard(t.dataset.card, Number(t.dataset.ankigrade), t.dataset.reviewId);
		resetStudyCard();
		return true;
	}
	if (t.dataset.ankimore) {
		S.ankiBrowserLimit = (S.ankiBrowserLimit || 200) + 500;
		renderMain();
		return true;
	}
	if (t.dataset.ankisort) {
		if (S.ankiSort === t.dataset.ankisort) S.ankiSortDir = -(S.ankiSortDir || 1);
		else { S.ankiSort = t.dataset.ankisort; S.ankiSortDir = 1; }
		renderMain();
		return true;
	}
	if (t.hasAttribute("data-ankideckfilter")) {
		S.ankiDeck = t.dataset.ankideckfilter || null;
		S.ankiTab = "browser";
		renderMain();
		return true;
	}
	if (t.dataset.ankisuspend) {
		const c = S.cards[t.dataset.ankisuspend];
		// In der Lern-Ansicht heißt der Knopf immer „Aussetzen“ – auch wenn eine
		// „Alle Karten“-Runde gerade eine bereits ausgesetzte Karte zeigt.
		const fromStudy = !!c && c.id === S.reviewCardId;
		if (fromStudy) {
			resetStudyCard();
			if (Array.isArray(S.ankiCustomQueue)) S.ankiCustomQueue = S.ankiCustomQueue.filter((id) => id !== c.id);
		}
		if (c) await STATE.dispatch("cardUpdate", { id: c.id, patch: { suspended: fromStudy ? true : !c.suspended } });
		return true;
	}
	if (t.dataset.ankiarchive) {
		if (t.dataset.ankiarchive === S.reviewCardId) resetStudyCard();
		await STATE.dispatch("cardArchive", { id: t.dataset.ankiarchive });
		U.toast("Karte archiviert.", "success");
		return true;
	}
	if (t.dataset.ankiunarchive) {
		await STATE.dispatch("cardUnarchive", { id: t.dataset.ankiunarchive });
		U.toast("Karte wiederhergestellt.", "success");
		return true;
	}
	if (t.dataset.deckunarchive) {
		await STATE.dispatch("deckUnarchive", { name: t.dataset.deckunarchive });
		U.toast("Stapel wiederhergestellt.", "success");
		return true;
	}
	if (t.dataset.ankidel) {
		// Soft-Delete → Papierkorb (wiederherstellbar)
		if (await U.confirm("Diese Karte in den Papierkorb legen?", { title: "Karte löschen", ok: "In Papierkorb", danger: true })) {
			await STATE.dispatch("cardTrash", { id: t.dataset.ankidel });
			U.toast("Karte im Papierkorb.", "success");
		}
		return true;
	}
	if (t.dataset.ankiedit) { openCardEditor(t.dataset.ankiedit); return true; }
	if (t.dataset.ankinewcard) { openCardEditor(null, { deck: t.dataset.carddeck }); return true; }
	if (t.dataset.cardeditorsave) {
		const front = ($("cardFront") || {}).value || "";
		const back = ($("cardBack") || {}).value || "";
		// Stapel aus Select bzw. „Neuer Stapel“-Feld (kein freies datalist mehr)
		const deck = (RENDER_ANKI.readCardEditorDeck && RENDER_ANKI.readCardEditorDeck()) || "Standard";
		if (!front.trim()) { U.toast("Die Vorderseite darf nicht leer sein.", "error"); return true; }
		if (deck === "__new__" || !String(deck).trim()) { U.toast("Bitte einen Stapel wählen oder einen neuen Namen eingeben.", "error"); return true; }
		// Neuen Stapel-Namen im Baum anlegen, falls noch unbekannt
		if (deck !== "Standard" && !(S.decks || {})[deck] && !Object.values(S.cards).some((c) => (c.deck || "") === deck)) {
			await STATE.dispatch("deckCreate", { name: deck });
		}
		if (t.dataset.cardeditorsave === "new") {
			await STATE.dispatch("cardCreate", { id: U.uid(), front, back, deck });
		} else {
			await STATE.dispatch("cardUpdate", { id: t.dataset.cardeditorsave, patch: { front, back, deck } });
		}
		// Bug-Fix (Karteikarten): Nicht mitten im Lernen den aktiven Stapel
		// wechseln — ✎ Bearbeiten im Lernmodus kappte sonst die laufende
		// Session auf den Stapel der gerade bearbeiteten Karte.
		if (S.ankiTab !== "study") S.ankiDeck = deck === "Standard" ? null : deck;
		closeOverlay();
		return true;
	}

	// ---------- Stapel-Baum: Stapel öffnen (nicht bei ⋯ / + / Menü) ----------
	if (t.hasAttribute("data-deckopen") && !closestOf(e, ".row-add, .page-menu, input, button")) {
		S.ankiDeck = t.dataset.deckopen || null;
		S.deckMenuOpenName = null;
		S.deckMenuLocation = null;
		S.ankiCustomQueue = null;
		S.ankiCustomTitle = null;
		if (S.ankiTab === "study") S.ankiTab = "decks";
		render();
		return true;
	}
	if (t.dataset.decknew || t.dataset.decksub) {
		const parent = t.dataset.decksub || "";
		openPromptDialog(parent ? 'Name des Unterstapels von „' + parent.split("::").pop() + '“' : "Name des neuen Stapels", async (name) => {
			const full = (parent ? parent + "::" : "") + name;
			await STATE.dispatch("deckCreate", { name: full });
			S.ankiDeck = full;
		});
		return true;
	}
	return false;
}

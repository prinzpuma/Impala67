"use strict";

// Klicks im Karteikarten-Bereich (Tabs, Lernen, Bewerten, Karten- und Stapel-Verwaltung)
// sowie im Kalender der Daily Notes. Aus dem zentralen Klick-Handler in app.js herausgelöst.

import { RENDER } from "./render.js";
import { RENDER_ANKI } from "./render-anki.js";
import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { diagramCardAt } from "./anki-diagram.js";
import { TABS } from "./tabs.js";
import { focusRenameInput, renameDeck } from "./app-sidebar-events.js";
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

// S.ankiTab bleibt „study“, wenn man die Ansicht mitten im Lernen verlässt: Nur zusammen mit S.view gilt es.
const inStudy = () => S.view === "anki" && S.ankiTab === "study";
const rememberReturn = () => { if (!inStudy()) S.ankiReturnDeck = S.view === "anki" ? S.ankiDeck : null; };
function clearList() {
	S.ankiSearch = "";
	S.ankiFilter = "";
	S.ankiPick = null;
	S.ankiBrowserLimit = 0;
}
// Stapelseite öffnen (null = Startseite), auf Wunsch mit einer gewählten Karte.
function openDeck(deck, cardId = null) {
	S.ankiDeck = deck;
	S.ankiTab = "decks";
	S.ankiCustomQueue = null;
	S.ankiCustomTitle = null;
	clearList();
	S.ankiPick = cardId;
	resetStudyCard();
	if (S.view !== "anki") openAnkiView();
	else { render(); $("main")?.scrollTo?.(0, 0); }
}

function startCustomStudy(deck, mode) {
	if (mode === "repeat") {
		const cards = STATE.learnedToday(deck);
		if (!cards.length) {
			U.toast("In diesem Stapel wurden heute noch keine Karten gelernt.", "info");
			return false;
		}
		rememberReturn();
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
		rememberReturn();
		S.ankiDeck = deck || null;
		S.ankiCustomQueue = cards.map((c) => c.id).sort(() => Math.random() - 0.5);
		S.ankiCustomTitle = "Alle Karten (" + cards.length + ")";
	}
	// Eine neue Runde beginnt ohne Erklärpflicht; nur die direkt angehängte behält den Modus (wie die Apps).
	if (!inStudy()) S.ankiFeyn = false;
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
	const deckAction = closestOf(e, "[data-deckdel],[data-deckrename],[data-deckarchive],[data-deckstudyrepeat],[data-deckstudyall]");
	if (deckAction) {
		e.preventDefault();
		e.stopPropagation();
		const name = deckAction.dataset.deckdel || deckAction.dataset.deckrename || deckAction.dataset.deckarchive || deckAction.dataset.deckstudyrepeat || deckAction.dataset.deckstudyall;
		const place = S.deckMenuLocation;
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
					await renameDeck(name, newName);
				}, name);
				return true;
			}
			S.renamingDeck = name;
			S.renamingDeckIn = place; // nur dort, wo das Menü offen war; zwei Felder nähmen sich den Fokus
			if (S.view === "anki") renderMain();
			renderSidebar();
			const inp = document.querySelector('[data-deckrenamename="' + CSS.escape(name) + '"]');
			if (inp) focusRenameInput(inp);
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

	// Übrige Menüpunkte (Neue Karte, Optionen …) erledigen die normalen Klick-Handler;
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
	if (t.dataset.ankitab) {
		if (t.dataset.ankitab !== "study") { S.ankiCustomQueue = null; S.ankiCustomTitle = null; }
		// Lernen beenden führt dorthin zurück, wo es begonnen hat.
		if (t.dataset.ankiexit) S.ankiDeck = S.ankiReturnDeck;
		if (t.dataset.ankitab === "browser") { S.ankiDeck = null; clearList(); }
		S.ankiTab = t.dataset.ankitab;
		resetStudyCard();
		render();
		if (t.dataset.ankitab === "browser" && !PLATFORM.isTouch()) $("ankiSearch")?.focus();
		return true;
	}
	if (t.hasAttribute("data-ankideckopen")) { openDeck(t.dataset.ankideckopen || null); return true; }
	if (t.dataset.ankipick) { RENDER_ANKI.selectCard(t.dataset.ankipick); return true; }
	// Strich im Diagramm: Karte in ihrem Stapel zeigen
	if (t.dataset.ankilines) {
		const card = diagramCardAt(e);
		if (!card) return true;
		openDeck(STATE.activeDeckNames().find((n) => n === (card.deck || "Standard").split("::")[0]) || card.deck || "Standard", card.id);
		document.querySelector('#main .kk-row[aria-current="true"]')?.scrollIntoView({ block: "center" });
		return true;
	}
	if (t.hasAttribute("data-ankistats")) {
		S.ankiDeck = t.dataset.ankistats || null;
		S.ankiTab = "stats";
		if (S.view !== "anki") openAnkiView();
		else render();
		return true;
	}
	if (t.dataset.ankisort) { S.ankiSort = t.dataset.ankisort; S.ankiBrowserLimit = 0; renderMain(); return true; }
	if (t.hasAttribute("data-ankifilter")) { S.ankiFilter = t.dataset.ankifilter; S.ankiPick = null; S.ankiBrowserLimit = 0; renderMain(); return true; }
	if (t.hasAttribute("data-ankistudy")) {
		S.ankiCustomQueue = null;
		S.ankiCustomTitle = null;
		rememberReturn();
		S.ankiDeck = t.dataset.ankistudy || null;
		if (t.dataset.ankimore10) STATE.studyMore(S.ankiDeck);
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
		S.ankiBrowserLimit = (S.ankiBrowserLimit || 60) + 120;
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
		let deck = RENDER_ANKI.readCardEditorDeck();
		if (!front.trim()) { U.toast("Die Vorderseite darf nicht leer sein.", "error"); return true; }
		if (!String(deck).trim()) { U.toast("Bitte einen Stapel wählen oder einen neuen Namen eingeben.", "error"); return true; }
		if ($("cardDeck")?.value === "__new__" && STATE.isDeckArchived(deck)) { U.toast("Der Stapel „" + deck + "“ liegt im Archiv.", "error"); return true; }
		// Doppelklick legte die Karte sonst zweimal an.
		if (t.disabled) return true;
		t.disabled = true;
		try {
			// Neuen Stapel-Namen im Baum anlegen, falls noch unbekannt (oder im Papierkorb)
			try { deck = await STATE.createDeck(deck, true); }
			catch (err) { U.toast(err?.message || String(err), "error"); return true; }
			if (t.dataset.cardeditorsave === "new") {
				await STATE.dispatch("cardCreate", { id: U.uid(), front, back, deck });
			} else {
				await STATE.dispatch("cardUpdate", { id: t.dataset.cardeditorsave, patch: { front, back, deck } });
			}
		} finally {
			t.disabled = false;
		}
		// Bug-Fix (Karteikarten): Nicht mitten im Lernen den aktiven Stapel
		// wechseln — ✎ Bearbeiten im Lernmodus kappte sonst die laufende
		// Session auf den Stapel der gerade bearbeiteten Karte.
		if (S.ankiTab !== "study") S.ankiDeck = S.ankiDeck && STATE.deckInTree(deck, S.ankiDeck) ? S.ankiDeck : null;
		if (t.dataset.cardeditornext) { U.toast("Karte gespeichert.", "success"); openCardEditor(null, { deck }); }
		else closeOverlay();
		return true;
	}

	// ---------- Stapel-Baum: Stapel öffnen (nicht bei ⋯ / + / Menü) ----------
	if (t.hasAttribute("data-deckopen") && !closestOf(e, ".row-add, .page-menu, input, button")) {
		S.ankiDeck = t.dataset.deckopen || null;
		S.deckMenuOpenName = null;
		S.deckMenuLocation = null;
		S.ankiCustomQueue = null;
		S.ankiCustomTitle = null;
		S.ankiTab = "decks";
		clearList();
		render();
		return true;
	}
	if (t.dataset.decknew || t.dataset.decksub) {
		const parent = t.dataset.decksub || "";
		openPromptDialog(parent ? 'Name des Unterstapels von „' + parent.split("::").pop() + '“' : "Name des neuen Stapels", async (name) => {
			try { S.ankiDeck = await STATE.createDeck((parent ? parent + "::" : "") + name); }
			catch (err) { U.toast(err?.message || String(err), "error"); return; }
			render();
		});
		return true;
	}
	return false;
}

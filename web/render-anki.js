"use strict";
// render-anki.js — Karteikarten-Ansicht: welche Seite, ihr Kopf und das Einsetzen ins Dokument.
// Inhalte: anki-overview.js (Start), anki-cards.js (Karten, Editor), anki-stats.js, anki-study.js (Lernen).
import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { UI } from "./ui.js";
import { BUS } from "./event-bus.js";
import { ANALYSE } from "./lernmuster.js";
import { statsPageHtml } from "./anki-stats.js";
import { mountDiagram } from "./anki-diagram.js";
import { ankiOverviewHtml, cardsText, deckMenuHtml, deckTreeHtml, studyButton } from "./anki-overview.js";
import { cardListHtml, openCardEditor, pickCard, readCardEditorDeck } from "./anki-cards.js";
import { ankiStudyHtml, studyMotion } from "./anki-study.js";
import { POPOVERS } from "./popovers.js";

// Formeln, Code und Bilder in frisch eingesetzten Karten
function paintCards(root) {
	U.renderMath(root);
	U.highlightCode(root);
	BUS.emit("ui:hydrate-images", root);
}

// Karte in der Liste wählen (Klick, Pfeiltasten)
function selectCard(id, scroll) {
	const box = pickCard(id, scroll);
	if (box) paintCards(box);
}

// „Standard“ ist der Name für Karten ohne eigenen Stapel und erscheint wie jeder andere.
const ankiDecks = () => STATE.activeDeckNames();

// Karten eines Stapels samt Unterstapeln, ohne Papierkorb. activeCards() liefert eine Kopie.
function ankiCardsOf(deck) {
	const cards = STATE.activeCards();
	return deck ? cards.filter((c) => STATE.deckInTree(c.deck || "Standard", deck)) : cards;
}

// Lernen möglich, solange heute noch etwas offen ist (auch spätere Lernschritte).
const ankiStudyOpen = (deck) => !STATE.studySnapshot(deck).done;

// Kopf aller Seiten außer Start und Lernen: zurück, Titel und beim Stapel dessen Aktionen.
function headHtml(tab) {
	const deck = tab === "archive" ? null : S.ankiDeck;
	const d = deck ? STATE.cardsOverview([]).decks.find((x) => x.name === deck) : null;
	const cards = tab === "decks" || tab === "browser";
	const snap = d && cards ? STATE.studySnapshot(deck) : null;
	const total = d ? d.total : STATE.activeCards().length;
	const title = { stats: "Statistik", archive: "Archiv" }[tab] || (d ? d.label : "Alle Karten");
	const note = !cards ? (d ? d.label : "") : cardsText(total) + (d?.learnedToday ? ", " + d.learnedToday + " heute gelernt" : "");
	const up = cards ? { "data-ankideckopen": (deck && STATE.deckParent(deck)) || "" } : deck ? { "data-ankitab": "decks" } : { "data-ankideckopen": "" };
	return '<header class="kk-top">' + UI.iconButton("chevron-left", "Zurück", { attrs: up }) +
		"<div><h1>" + U.esc(title) + "</h1>" + (note ? "<p>" + U.esc(note) + "</p>" : "") + "</div>" +
		(cards ? UI.iconButton("plus", "Neue Karte", { attrs: { "data-ankinewcard": "1", "data-carddeck": deck } }) : "") +
		(cards && d ? UI.iconButton("dots", "Stapel verwalten", { attrs: { "data-deckmenu": d.name } }) + studyButton(d.name, snap.available, d.learnedToday, d.total, snap.done ? snap.heldBack : 0) : "") + "</header>";
}

function pageHtml(tab) {
	if (tab === "stats") return headHtml(tab) + ankiStatsHtml();
	if (tab === "archive") return headHtml(tab) + ankiArchiveHtml();
	return tab === "browser" || S.ankiDeck ? headHtml(tab) + cardListHtml() : ankiOverviewHtml();
}

function renderAnki(main) {
	try {
		// Der gewählte Stapel kann inzwischen gelöscht, archiviert oder umbenannt sein.
		if (S.ankiDeck && S.ankiTab !== "study" && !ankiDecks().includes(S.ankiDeck)) S.ankiDeck = null;
		const tab = S.ankiTab || "decks";
		const isStudy = tab === "study";
		const fills = tab === "browser" || (tab === "decks" && S.ankiDeck);
		const animate = isStudy ? studyMotion(main) : null;
		const openMenu = !isStudy && S.deckMenuLocation === "main" && S.deckMenuOpenName;
		const menuDeck = openMenu && STATE.cardsOverview([]).decks.find((d) => d.name === openMenu);
		U.morph(main, '<div class="library anki' + (isStudy ? " anki-study-mode" : fills ? " is-cards" : tab === "decks" ? " is-home" : "") + '">' +
			(isStudy ? ankiStudyHtml() : '<div class="anki-page">' + pageHtml(tab) + "</div>") + (menuDeck ? deckMenuHtml(menuDeck) : "") + "</div>");
		paintCards(main);
		mountDiagram(main);
		// Lernkarte steht im DOM: Experimente (experimente.js) hängen ihre Knöpfe an.
		if (isStudy) BUS.emit("anki:study-rendered", main);
		animate?.();
		if (menuDeck) {
			const name = CSS.escape(openMenu);
			const anchor = main.querySelector(`[data-deckmenu="${name}"]`);
			const menu = main.querySelector(`[data-deckmenu-panel="${name}"]`);
			if (anchor && menu) POPOVERS.position(anchor, menu, { align: "end", gap: 2 });
		}
	} catch (err) {
		console.error("[Anki] Fehler beim Rendern der Karteikarten-Ansicht:", err);
		S.ankiTab = "decks";
		S.reviewCardId = null;
		try {
			S.ankiDeck = null;
			U.morph(main, '<div class="library anki is-home"><div class="anki-page">' + ankiOverviewHtml() + "</div></div>");
			mountDiagram(main);
		} catch (fallbackErr) {
			main.innerHTML = '<div class="library anki"><div class="empty"><b>Karteikarten-Ansicht wird neu geladen…</b><br><small>' + U.esc(String(err?.message || err)) + '</small><br><br><button data-ankitab="decks" class="primary">Zu den Stapeln</button></div></div>';
		}
	}
}

// Archivierte Stapel tragen ihre Karten nur abgeleitet mit. Deshalb zeigt das
// Archiv ganze Stapel und daneben nur einzeln archivierte Karten.
function ankiArchiveHtml() {
	const row = (title, note, attrs) => '<div class="kk-arch"><span><b>' + U.esc(title) + "</b><small>" + U.esc(note) + "</small></span>" + UI.button("Wiederherstellen", { size: "sm", attrs }) + "</div>";
	const decks = STATE.archivedDeckRoots().map((name) => row(name.split("::").join(" / "),
		cardsText(Object.values(S.cards).filter((c) => c && !c.trashed && STATE.deckInTree(c.deck || "Standard", name)).length), { "data-deckunarchive": name })).join("");
	const cards = STATE.orphanArchivedCards().map((c) => row(String(c.front || "Ohne Vorderseite").slice(0, 100), c.deck || "Standard", { "data-ankiunarchive": c.id })).join("");
	const part = (title, rows) => (rows ? '<h2>' + title + '</h2><div>' + rows + "</div>" : "");
	return '<p class="anki-note">Archiviertes bleibt erhalten, kommt aber nicht mehr beim Lernen und in der Suche vor.</p>' +
		(part("Stapel", decks) + part("Einzelne Karten", cards) || '<div class="kk-empty"><p>Hier liegt noch nichts.</p></div>');
}

// Statistik-Tab: Auswertung liegt im Rust-Kern (STATE.learningStats), Markup in anki-stats.js.
function ankiStatsHtml() {
	const now = new Date();
	const analyse = ANALYSE ? ANALYSE.statsHtml() : "";
	return statsPageHtml(STATE.learningStats(S.ankiDeck, now), analyse, now);
}

export const RENDER_ANKI = {
	ankiDecks,
	ankiCardsOf,
	ankiStudyOpen,
	deckTreeHtml,
	renderAnki,
	selectCard,
	openCardEditor,
	readCardEditorDeck
};

BUS.provide("anki:read-card-editor-deck", () => readCardEditorDeck());

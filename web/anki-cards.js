"use strict";
// anki-cards.js — Karten eines Stapels bzw. aller Stapel (Liste und gewählte Karte) und Karten-Editor.
// Klicks: app-click-anki.js, Styles: css/anki.css.
import { icon } from "./icons.js";
import { FACH } from "./fach.js";
import { subjectColor } from "./home-lernzeit.js";
import { PLATFORM } from "./platform.js";
import { S, STATE } from "./state.js";
import { UI } from "./ui.js";
import { U } from "./util.js";

const esc = (s) => U.esc(s);
const PAGE = 60;
const deckOf = (c) => c.deck || "Standard";

const FILTERS = [
	["", "Alle", () => true],
	["due", "Fällig", (c, now) => !c.suspended && c.srs.state !== "new" && (c.srs.due || "") <= now],
	["new", "Neu", (c) => !c.suspended && c.srs.state === "new"],
	["hard", "Oft vergessen", (c) => (c.srs.lapses || 0) >= 3 || c.leech],
	["off", "Ausgesetzt", (c) => c.suspended],
];
const SORTS = [
	["due", "Nächster Termin", (c) => c.srs.due || "", 1],
	["created", "Neueste zuerst", (c) => c.created || "", -1],
	["lapses", "Am häufigsten vergessen", (c) => c.srs.lapses || 0, -1],
	["front", "Alphabetisch", (c) => (c.front || "").toLowerCase(), 1],
];

function whenText(c, now) {
	if (c.suspended) return "ausgesetzt";
	if (c.srs.state === "new") return "neu";
	if ((c.srs.due || "") <= now.toISOString()) return "heute";
	const days = Math.round((new Date(c.srs.due).setHours(0, 0, 0, 0) - new Date(now).setHours(0, 0, 0, 0)) / 864e5);
	return days <= 0 ? "später heute" : days === 1 ? "morgen" : "in " + days + " Tagen";
}
// Kopflinie im Editor in der Farbe des Fachs; ohne Fach klassisch rot.
function lineStyle(card) {
	const color = card ? subjectColor(FACH.card(card).name) : "";
	return color && color !== "var(--fach-0)" ? "--kk-line:" + color + ";" : "";
}

function factsText(c) {
	if (!c.srs.reps) return "Noch nie gelernt";
	return c.srs.reps + "-mal gelernt" + (c.srs.lapses ? ", " + c.srs.lapses + "-mal vergessen" : "") +
		(c.srs.state === "review" ? ", Abstand " + Math.max(1, Math.round(c.srs.stability)) + (Math.round(c.srs.stability) > 1 ? " Tage" : " Tag") : "");
}

const factsRow = (c) => '<footer><small>' + factsText(c) + "</small>" +
	UI.iconButton("pen", "Bearbeiten", { attrs: { "data-ankiedit": c.id } }) +
	UI.iconButton(c.suspended ? "play" : "pause", c.suspended ? "Wieder lernen" : "Aussetzen", { attrs: { "data-ankisuspend": c.id } }) +
	UI.iconButton("trash", "In den Papierkorb", { attrs: { "data-ankidel": c.id } }) + "</footer>";
const detailHtml = (c) => '<div class="kk-det-text"><div class="kk-text is-front md">' + U.md(c.front) + '</div><div class="kk-text is-back md">' + U.md(c.back) + "</div></div>" + factsRow(c);

function filterMenu(cards, iso) {
	const filter = FILTERS.find((f) => f[0] === S.ankiFilter) || FILTERS[0];
	const sort = SORTS.find((s) => s[0] === S.ankiSort) || SORTS[0];
	return '<details class="anki-new"><summary class="kk-filter' + (filter[0] ? " is-on" : "") + '" aria-label="Filtern und sortieren">' + icon("sliders") + (filter[0] ? filter[1] : "Filter") + "</summary>" + UI.menu([
		{ heading: "Zeigen" },
		...FILTERS.map(([key, label, test]) => ({ label, hint: String(cards.filter((c) => test(c, iso)).length), active: key === filter[0] || undefined, attrs: { "data-ankifilter": key } })),
		"-", { heading: "Sortieren" },
		...SORTS.map(([key, label]) => ({ label, active: key === sort[0] || undefined, attrs: { "data-ankisort": key } })),
	], { cls: "anki-new-menu" }) + "</details>";
}

// Stapel (S.ankiDeck) oder alle Karten: links die Liste, rechts die gewählte Karte.
export function cardListHtml() {
	const now = new Date();
	const iso = now.toISOString();
	const root = S.ankiDeck;
	const q = (S.ankiSearch || "").trim().toLowerCase();
	let cards = STATE.activeCards();
	if (root) cards = cards.filter((c) => STATE.deckInTree(deckOf(c), root));
	const any = cards.length;
	if (q) cards = cards.filter((c) => (c.front + "\n" + c.back).toLowerCase().includes(q));
	const menu = filterMenu(cards, iso);
	const filter = FILTERS.find((f) => f[0] === S.ankiFilter) || FILTERS[0];
	const sort = SORTS.find((s) => s[0] === S.ankiSort) || SORTS[0];
	if (!any) return '<div class="kk-empty"><p>Hier gibt es noch keine Karten.</p>' + UI.button("Neue Karte", { variant: "primary", icon: "plus", attrs: { "data-ankinewcard": "1", "data-carddeck": root } }) + "</div>";
	// Nach Stapel gruppiert, darin sortiert (Schlüssel einmal je Karte).
	cards = cards.filter((c) => filter[2](c, iso)).map((c) => ({ c, d: deckOf(c), v: sort[2](c) }))
		.sort((a, b) => U.cmpDe(a.d, b.d) || (a.v < b.v ? -1 : a.v > b.v ? 1 : 0) * sort[3]).map((x) => x.c);
	let limit = S.ankiBrowserLimit || PAGE;
	const at = cards.findIndex((c) => c.id === S.ankiPick);
	if (at >= limit) limit = S.ankiBrowserLimit = at + PAGE; // vom Diagramm aus gewählte Karte muss sichtbar sein
	const shown = cards.slice(0, limit);
	if (at < 0) S.ankiPick = shown[0]?.id || null;
	let last = root;
	const rows = shown.map((c) => {
		const d = deckOf(c);
		const group = d !== last ? '<h3><button type="button" data-ankideckopen="' + esc(d) + '">' + esc((root ? d.slice(root.length + 2) : d).split("::").join(" / ")) + "</button></h3>" : "";
		last = d;
		return group + '<button type="button" class="kk-row" data-ankipick="' + c.id + '" aria-current="' + (c.id === S.ankiPick) + '"><span class="kk-row-front md">' + U.md(c.front) + '</span><span class="kk-row-when">' + whenText(c, now) + "</span></button>";
	}).join("");
	const picked = S.ankiPick && S.cards[S.ankiPick];
	return '<div class="kk-two"><div class="kk-left"><div class="kk-find"><input id="ankiSearch" type="search" placeholder="Suchen" aria-label="Karten durchsuchen" autocomplete="off" value="' + esc(S.ankiSearch || "") + '">' + menu + "</div>" +
		'<div class="kk-list">' + (rows || '<p class="anki-note">Keine Karte gefunden.</p>') +
		(cards.length > shown.length ? '<button type="button" class="kk-more" data-ankimore="1">' + (cards.length - shown.length) + " weitere zeigen</button>" : "") + "</div></div>" +
		'<article class="kk-det">' + (picked ? detailHtml(picked) : "") + "</article></div>";
}

// Karte wählen, ohne die ganze Liste neu zu bauen. Danach zeichnet der Aufrufer Bilder und Code.
export function pickCard(id, scroll) {
	const c = S.cards[id];
	const box = document.querySelector("#main .kk-det");
	if (!c || !box) return null;
	S.ankiPick = id;
	for (const row of document.querySelectorAll("#main .kk-row")) {
		const on = row.dataset.ankipick === id;
		row.setAttribute("aria-current", String(on));
		if (on && scroll) row.scrollIntoView({ block: scroll });
	}
	box.innerHTML = detailHtml(c);
	return box;
}
export function neighbourCard(dir) {
	const rows = [...document.querySelectorAll("#main .kk-row")];
	return rows[rows.findIndex((r) => r.dataset.ankipick === S.ankiPick) + dir]?.dataset.ankipick || null;
}

// ---------- Karten-Editor: Vorder- und Rückseite als zwei Karteikarten ----------
// Liest den gewählten Stapel aus Select bzw. „Neuer Stapel“-Feld.
export function readCardEditorDeck() {
	const sel = U.el("cardDeck");
	let deck = sel ? String(sel.value || "").trim() : "";
	if (deck === "__new__") return (U.el("cardDeckNew")?.value || "").split("::").map((part) => part.trim()).join("::"); // leer: Der Aufrufer fragt nach
	return deck || S.ankiDeck || "Standard";
}

export function openCardEditor(cardId, prefill) {
	const c = cardId ? S.cards[cardId] : null;
	const front = c ? c.front : prefill?.front || "";
	const back = c ? c.back : prefill?.back || "";
	const known = STATE.activeDeckNames(S.ankiDeck);
	const decks = known.length ? [...known] : ["Standard"];
	const current = (c && deckOf(c)) || prefill?.deck || S.ankiDeck || decks[0];
	if (!decks.includes(current)) decks.unshift(current);
	const side = (id, label, value, placeholder) => '<label class="kk-card kk-edit"><span class="kk-head">' + label + '</span><textarea id="' + id + '" rows="7" placeholder="' + placeholder + '">' + esc(value) + "</textarea></label>";
	UI.openDialog(U.el("overlay"), {
		title: c ? "Karte bearbeiten" : "Neue Karte", size: "lg", cls: "card-editor", focus: false,
		body: '<div class="kk-edit-deck"><label for="cardDeck">Stapel</label><select id="cardDeck">' +
				decks.map((d) => '<option value="' + esc(d) + '"' + (d === current ? " selected" : "") + ">" + esc(d.split("::").join(" / ")) + "</option>").join("") +
				'<option value="__new__">Neuer Stapel …</option></select>' +
				'<input id="cardDeckNew" placeholder="Name des neuen Stapels" aria-label="Name des neuen Stapels" autocomplete="off" hidden></div>' +
			'<div class="kk-edit-pair" style="' + lineStyle(c) + '">' + side("cardFront", "Frage", front, "Was willst du wissen?") + side("cardBack", "Antwort", back, "Kurz und eindeutig") + "</div>" +
			'<details class="card-advanced"><summary>Lückentext statt Frage und Antwort</summary>' +
				'<p class="hint">Markiere in der Frage ein Wort und mach daraus eine Lücke. Jede Lücke wird eine eigene Karte.</p>' +
				'<div class="row-btns"><button type="button" class="btn-sm" data-clozewrap="1">Lücke einfügen</button>' +
				'<button type="button" class="btn-sm" data-clozesave="1">Als Lückentext speichern</button></div></details>',
		actions: [
			{ label: "Abbrechen", variant: "quiet", close: true }, "spacer",
			!c && { label: "Speichern und nächste", attrs: { "data-cardeditorsave": "new", "data-cardeditornext": "1" } },
			{ label: "Speichern", variant: "primary", attrs: { "data-cardeditorsave": c ? c.id : "new" } },
		],
	});
	const sel = U.el("cardDeck");
	const neu = U.el("cardDeckNew");
	sel?.addEventListener("change", () => {
		neu.hidden = sel.value !== "__new__";
		if (neu.hidden) return;
		neu.focus();
		if (!PLATFORM.isTouch()) neu.select();
	});
	U.el(front && !back ? "cardBack" : "cardFront")?.focus();
}

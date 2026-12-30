"use strict";
// anki-overview.js — Startseite der Karteikarten (Tag, Diagramm, Stapel) und Stapelbaum der Seitenleiste.
// Alle Zahlen kommen fertig aus dem Rust-Kern (STATE.cardsOverview, impala-model overview.rs);
// hier entsteht nur Markup. Klicks: app-click-anki.js, Diagramm: anki-diagram.js, Styles: css/anki.css.
import { diagramHtml } from "./anki-diagram.js";
import { COLLAPSE } from "./collapse.js";
import { icon } from "./icons.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { S, STATE } from "./state.js";
import { UI } from "./ui.js";
import { U } from "./util.js";

const esc = (s) => U.esc(s);
export const plural = (n, one, many) => n + " " + (n === 1 ? one : many);
export const cardsText = (n) => plural(n, "Karte", "Karten");
export const nextDay = (days) => (!days ? "" : days === 1 ? "morgen" : "in " + days + " Tagen");
export const minutesText = (n) => "etwa " + plural(n, "Minute", "Minuten");

// Portion geschafft, aber es liegt noch etwas: freiwillig weiterlernen.
export const moreButton = (deck, more, cls = "") => '<button type="button" class="' + cls + '" data-ankistudy="' + esc(deck || "") + '" data-ankimore10="1">Noch ' + Math.min(more, STATE.MORE_CARDS) + "</button>";

// „Lernen“ mit den weiteren Lernarten daneben; deck leer = alle Stapel. Ohne offene Karten bleibt nur das Üben.
export function studyButton(deck, open, learned, total, more = 0) {
	if (!total) return "";
	const name = deck || "";
	return '<div class="kk-go' + (open ? "" : " is-rest") + '">' + (open ? '<button type="button" data-ankistudy="' + esc(name) + '">Lernen</button>' : more ? moreButton(name, more) : "") +
		'<details class="anki-new"><summary aria-label="Weitere Lernarten" title="Weitere Lernarten">' + (open || more ? "" : "Üben") + icon("chevron-down") + "</summary>" + UI.menu([
			open && { label: "Mit eigenen Worten", desc: "Erst erklären, dann prüft die KI", icon: "explain", attrs: { "data-ankistudy": name, "data-ankifeyn": "1" } },
			learned && { label: "Heute Gelerntes", desc: cardsText(learned) + " noch einmal", icon: "rotate", attrs: { "data-deckstudyrepeat": name } },
			{ label: "Alle Karten", desc: cardsText(total) + ", egal wann sie dran sind", icon: "cards", attrs: { "data-deckstudyall": name } },
		], { cls: "anki-new-menu" }) + "</details></div>";
}

// ---------- Oben: der heutige Tag ----------
function dayText(t, hasDecks) {
	switch (t.phase) {
		case "empty": return hasDecks ? ["Noch keine Karten", "Schreib die erste Karte oder importiere welche."] : ["Leg deinen ersten Stapel an", "Oder importiere einen aus Anki, TXT oder CSV."];
		case "open": return [cardsText(t.open) + " heute", minutesText(t.minutes) + (t.learned ? ", " + t.learned + " schon gelernt" : "")];
		case "waiting": {
			const at = t.nextLearnAt && new Date(t.nextLearnAt).toLocaleTimeString("de-DE", { hour: "2-digit", minute: "2-digit" });
			return ["Kurze Pause", plural(t.open, "Karte kommt", "Karten kommen") + " heute noch einmal" + (at ? ", ab " + at + " Uhr" : "")];
		}
		default: return ["Für heute fertig", (t.learned ? cardsText(t.learned) + " gelernt. " : "") + (t.nextInDays ? "Weiter geht es " + nextDay(t.nextInDays) + "." : "Gerade ist nichts geplant.")];
	}
}

function dayHtml(t, total, hasDecks) {
	const [title, note] = dayText(t, hasDecks);
	const actions = total ? studyButton(null, t.phase === "open", t.learned, total, t.phase === "done" ? t.more : 0)
		: '<div class="kk-start">' + UI.button("Importieren", { attrs: { "data-ankiimport": "1" } }) +
			UI.button(hasDecks ? "Neue Karte" : "Neuer Stapel", { variant: "primary", attrs: hasDecks ? { "data-ankinewcard": "1" } : { "data-decknew": "1" } }) + "</div>";
	return '<header class="kk-day"><div class="kk-day-top"><div><h1>' + title + '</h1><p class="kk-sum">' + note + "</p></div>" + actions + "</div>" + (total ? diagramHtml() : "") + "</header>";
}

// ---------- Darunter: die Stapel ----------
function deckNote(d) {
	if (!d.total) return "Noch leer";
	if (d.today) return d.open ? minutesText(d.minutes) : "später heute weiter";
	if (d.open) return cardsText(d.total);
	return d.nextInDays ? "weiter " + nextDay(d.nextInDays) : "fertig";
}

// Startknopf; der Ring füllt sich mit dem, was heute schon gelernt ist.
const RING = 2 * Math.PI * 16;
function ringHtml(d) {
	if (!d.total) return "<span></span>";
	if (!d.open) return '<span class="kk-ring is-done" title="' + (d.today ? "Später heute weiter" : "Für heute fertig") + '">' + icon(d.today ? "clock" : "check") + "</span>";
	const part = d.learnedToday / (d.learnedToday + d.today || 1);
	return '<button type="button" class="kk-ring" data-ankistudy="' + esc(d.name) + '" aria-label="' + esc(d.label) + ' lernen" title="' + esc(d.label) + " lernen" + (d.learnedToday ? ", heute schon " + d.learnedToday + " gelernt" : "") + '">' +
		'<svg viewBox="0 0 36 36" aria-hidden="true"><circle cx="18" cy="18" r="16"/>' + (part ? '<circle cx="18" cy="18" r="16" stroke-dasharray="' + (part * RING).toFixed(1) + " " + RING.toFixed(1) + '"/>' : "") + "</svg>" + icon("play") + "</button>";
}

function deckRow(d, open) {
	const name = esc(d.name);
	const title = S.renamingDeck === d.name && S.renamingDeckIn !== "sidebar"
		? '<input class="row-rename-input" data-deckrenamename="' + name + '" value="' + esc(d.label) + '" aria-label="Name des Stapels" autocomplete="off">'
		: '<button type="button" class="kk-name" data-ankideckopen="' + name + '"><span>' + esc(d.label) + "</span>" + (d.depth ? "" : "<small>" + deckNote(d) + "</small>") + "</button>";
	return '<div class="kk-dk' + (d.depth ? "" : " is-top") + '" style="--d:' + d.depth + '" data-kkdeck="' + name + '">' +
		(d.hasKids ? UI.iconButton("chevron-right", "Unterstapel ein-/ausklappen", { cls: "kk-fold", attrs: { "data-collapse": "deck:" + d.name, "aria-expanded": String(open) } }) : "<span></span>") +
		title + '<span class="kk-count">' + (d.today || "") + "</span>" + ringHtml(d) + UI.iconButton("dots", "Stapel verwalten", { attrs: { "data-deckmenu": d.name } }) + "</div>";
}

// Eingeklappt ist der Standard; gemerkt wird es wie in der Seitenleiste (COLLAPSE, auf allen Geräten gleich).
function treeHtml(decks, parent) {
	return decks.filter((d) => (d.parent || null) === parent && (d.total || d.name !== "Standard")).map((d) => {
		const open = d.hasKids && !COLLAPSE.isCollapsed("deck:" + d.name);
		const kids = d.hasKids ? '<div class="kk-kids' + (open ? " is-open" : "") + '"' + (open ? "" : " inert") + "><div>" + treeHtml(decks, d.name) + "</div></div>" : "";
		return parent ? deckRow(d, open) + kids : '<section class="kk-g">' + deckRow(d, open) + kids + "</section>";
	}).join("");
}

export function ankiOverviewHtml() {
	const { today, decks } = STATE.cardsOverview();
	const total = decks.reduce((n, d) => n + (d.depth ? 0 : d.total), 0);
	const tree = treeHtml(decks, null);
	return dayHtml(today, total, decks.length > 0) +
		(decks.length ? '<div class="kk-bar"><h2>Stapel</h2>' +
			UI.iconButton("search", "Alle Karten durchsuchen", { attrs: { "data-ankitab": "browser" } }) +
			UI.iconButton("plus", "Neue Karte", { attrs: { "data-ankinewcard": "1" } }) +
			'<details class="anki-new"><summary class="icon-btn" aria-label="Mehr" title="Mehr">' + icon("dots") + "</summary>" + UI.menu([
				{ label: "Neuer Stapel", icon: "layers", attrs: { "data-decknew": "1" } },
				{ label: "Lernoptionen", icon: "sliders", attrs: { "data-deckconf": "*" } },
				{ label: "Importieren", icon: "download", attrs: { "data-ankiimport": "1" } },
				{ label: "Exportieren", icon: "upload", attrs: { "data-ankiexport": "1" } },
				"-",
				{ label: "Statistik", icon: "chart", attrs: { "data-ankistats": "" } },
				{ label: "Archiv", icon: "archive", attrs: { "data-ankitab": "archive" } },
			], { cls: "anki-new-menu" }) + "</details></div>" + tree : "");
}

// ---------- Seitenleiste ----------
// Baum in Anzeigereihenfolge ohne das, was unter eingeklappten Stapeln liegt.
function visibleDecks(decks) {
	let closed = Infinity;
	return decks.flatMap((d) => {
		if (d.depth > closed) return [];
		const collapsed = d.hasKids && COLLAPSE.isCollapsed("deck:" + d.name);
		closed = collapsed ? d.depth : Infinity;
		return [{ ...d, collapsed }];
	});
}

export function deckTreeHtml() {
	return PERF_PROFILER.measure("anki.deck-tree", () => {
		const decks = visibleDecks(STATE.cardsOverview().decks);
		const rows = decks.map((d) => {
			const name = esc(d.name);
			return '<div class="row deck-tree-row' + (S.ankiDeck === d.name ? " active" : "") + '" draggable="true" data-deck="' + name + '" data-deckopen="' + name + '" style="--row-depth:' + d.depth + '">' +
				(d.hasKids
					? '<button class="row-chevron' + (d.collapsed ? "" : " open") + '" data-collapse="deck:' + name + '" title="Ein-/Ausklappen">' + icon("chevron-right") + "</button>"
					: '<span class="row-chevron spacer"></span>') +
				(S.renamingDeck === d.name && S.renamingDeckIn === "sidebar"
					? '<input class="row-rename-input" data-deckrenamename="' + name + '" value="' + esc(d.label) + '" aria-label="Name des Stapels" autocomplete="off">'
					: '<span class="row-title">' + esc(d.label) + "</span>") +
				(d.today ? '<span class="deck-count" title="heute offen">' + d.today + "</span>" : "") +
				'<button type="button" class="row-add" draggable="false" data-deckmenu="' + name + '" title="Stapel verwalten">' + icon("dots") + "</button>" +
				'<button type="button" class="row-add" draggable="false" data-ankinewcard="1" data-carddeck="' + name + '" title="Neue Karte in diesem Stapel">' + icon("plus") + "</button>" +
				(S.deckMenuOpenName === d.name && S.deckMenuLocation === "sidebar" ? deckMenuHtml(d) : "") +
				"</div>";
		}).join("");
		return '<div class="ws-head"><button type="button" class="ws-name deck-all" data-ankideckopen="">Alle Stapel</button>' +
			'<button class="mini" data-decknew="1" title="Neuer Stapel">+</button></div>' +
			(rows || '<div class="empty small">Noch keine Stapel. Mit + legst du einen an.</div>');
	}, {}, 15);
}

// Stapelmenü, gleich auf der Seite und in der Seitenleiste: nur Verwalten, Lernarten stehen neben „Lernen“.
// data-deckmenu-panel unterscheidet es vom Seiten-⋯.
export function deckMenuHtml(d) {
	const name = d.name;
	return UI.menu([
		{ label: "Neue Karte", icon: "plus", attrs: { "data-ankinewcard": "1", "data-carddeck": name } },
		{ label: "Neuer Unterstapel", icon: "layers", attrs: { "data-decksub": name } },
		"-",
		{ label: "Umbenennen", icon: "pen", attrs: { "data-deckrename": name } },
		{ label: "Lernoptionen", icon: "sliders", attrs: { "data-deckconf": name } },
		{ label: "Statistik", icon: "chart", attrs: { "data-ankistats": name } },
		"-",
		{ label: "Archivieren", icon: "archive", attrs: { "data-deckarchive": name } },
		{ label: "In den Papierkorb", icon: "trash", danger: true, attrs: { "data-deckdel": name } },
	], { cls: "page-menu", attrs: { "data-deckmenu-panel": name } });
}

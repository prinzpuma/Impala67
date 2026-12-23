"use strict";
// anki-overview.js — Karteikarten-Übersicht (Tab „Stapel“) und Stapelbaum der Seitenleiste.
// Alle Zahlen kommen fertig aus dem Rust-Kern (STATE.cardsOverview, impala-model overview.rs);
// hier entsteht nur Markup. Klicks: app-click-anki.js, Styles: css/anki.css.
import { ankiSec } from "./anki-stats.js";
import { COLLAPSE } from "./collapse.js";
import { icon, lead } from "./icons.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { S, STATE } from "./state.js";
import { UI } from "./ui.js";
import { U } from "./util.js";

const esc = (s) => U.esc(s);
const plural = (n, one, many) => n + " " + (n === 1 ? one : many);
const cards = (n) => plural(n, "Karte", "Karten");
const nextDay = (days) => (!days ? "" : days === 1 ? "morgen" : "in " + days + " Tagen");

const overview = () => STATE.cardsOverview(STATE.activeDeckNames().filter((n) => COLLAPSE.isCollapsed("deck:" + n)));

// Kenntnisstand eines Stapels bzw. Tagesstand: [Klasse, Bezeichnung, Anzahl]
const stockParts = (d) => [
	["st-sicher", "sicher", d.stockMature],
	["st-wiederholen", "im Aufbau", d.stockYoung],
	["st-lernen", "in Lernschritten", d.stockLearning],
	["st-neu", "neu", d.stockNew],
];
const dayParts = (t) => [
	["st-sicher", "gelernt", t.learned],
	["st-wiederholen", "wiederholen", t.review],
	["st-lernen", t.learn === 1 ? "Lernschritt" : "Lernschritte", t.learn],
	["st-neu", "neu", t.new],
];
const segments = (parts) => parts.filter((p) => p[2]).map(([cls, , n]) => '<i class="' + cls + '" style="flex-grow:' + n + '"></i>').join("");
const partsText = (parts) => parts.filter((p) => p[2]).map(([, label, n]) => n + " " + label).join(" · ");

// ---------- Heute: ein Satz, der Tag als Balken, Lernen starten ----------
const learnBtn = (label, attrs, opts = {}) => UI.button(label, { ...opts, attrs: { "data-ankistudy": "", ...attrs } });

function todayText(t, hasDecks) {
	const next = nextDay(t.nextInDays);
	switch (t.phase) {
		case "empty":
			return hasDecks
				? { title: "Noch keine Karten", note: "Leg die erste an oder importiere einen Stapel." }
				: { title: "Leg deinen ersten Stapel an", note: "Oder importiere einen aus Anki, TXT oder CSV." };
		case "open":
			return { title: cards(t.open) + (t.open === 1 ? " wartet" : " warten") + " auf dich", note: "etwa " + plural(t.minutes, "Minute", "Minuten") };
		case "waiting": {
			const at = t.nextLearnAt && new Date(t.nextLearnAt).toLocaleTimeString("de-DE", { hour: "2-digit", minute: "2-digit" });
			return { title: "Kurze Pause", note: plural(t.learn, "Lernschritt", "Lernschritte") + " heute noch" + (at ? ", weiter um " + at + " Uhr" : "") };
		}
		default:
			return { title: "Für heute ist alles gelernt", note: next ? "Weiter geht es " + next + "." : "" };
	}
}

function todayActions(t, hasDecks) {
	if (t.phase === "open") {
		return learnBtn("Lernen", {}, { variant: "primary", icon: "play" }) +
			learnBtn("Gemischt", { "data-ankimix": "1" }, { variant: "tonal", icon: "shuffle", title: "Fällige Karten aller Stapel gemischt statt Stapel für Stapel" }) +
			learnBtn("Feynman", { "data-ankifeyn": "1" }, { variant: "tonal", icon: "explain", title: "Erst in eigenen Worten erklären, dann von der KI prüfen lassen" });
	}
	if (t.phase !== "empty") return "";
	return UI.button(hasDecks ? "Neue Karte" : "Neuer Stapel", { variant: "primary", icon: "plus", attrs: hasDecks ? { "data-ankinewcard": "1" } : { "data-decknew": "1" } }) +
		UI.button("Import", { variant: "tonal", icon: "download", attrs: { "data-ankiimport": "1" } });
}

function todayHtml(t, hasDecks) {
	const { title, note } = todayText(t, hasDecks);
	const parts = dayParts(t);
	const actions = todayActions(t, hasDecks);
	return '<section class="card anki-today is-' + t.phase + '"><div class="anki-today-text"><h2>' + title + "</h2>" + (note ? "<p>" + note + "</p>" : "") + "</div>" +
		(actions ? '<div class="anki-today-actions">' + actions + "</div>" : "") +
		(t.open || t.learned
			? '<div class="anki-today-day"><div class="anki-stack" aria-hidden="true">' + segments(parts) + '</div><div class="anki-legend">' +
				parts.filter((p) => p[2]).map(([cls, label, n]) => '<span><i class="' + cls + '"></i><b>' + n + "</b> " + label + "</span>").join("") + "</div></div>"
			: "") + "</section>";
}

// ---------- Stapel: je Hauptstapel eine Karte, Unterstapel als Zeilen darin ----------
function chevron(d, cls) {
	if (!d.hasKids) return '<span class="' + cls + '"></span>';
	const label = d.collapsed ? "Unterstapel anzeigen" : "Unterstapel ausblenden";
	return '<button type="button" class="icon-btn row-chevron ' + cls + (d.collapsed ? "" : " open") + '" data-collapse="deck:' + esc(d.name) + '" aria-expanded="' + !d.collapsed + '" aria-label="' + label + '" title="' + label + '">' + icon("chevron-right") + "</button>";
}

const renameInput = (d) => '<input class="row-rename-input" data-deckrenamename="' + esc(d.name) + '" value="' + esc(d.label) + '" aria-label="Name des Stapels" autocomplete="off">';

function deckToday(d) {
	if (d.today) return "<b>" + d.today + "</b><small>" + (d.open ? d.minutes + " Min." : "später") + "</small>";
	if (!d.total) return "";
	return '<small class="deck-done">' + icon("check") + (nextDay(d.nextInDays) || "fertig") + "</small>";
}

function deckRowHtml(d) {
	const name = esc(d.name);
	const todayTitle = d.today ? "Heute offen: " + partsText(dayParts({ review: d.review, learn: d.learn, new: d.new, learned: 0 })) : "Heute nichts offen";
	// Ein Tipp auf die Zeile lernt den Stapel; ist nichts offen, zeigt er die Karten.
	const main = d.open ? 'data-ankistudy="' + name + '" title="Lernen"' : 'data-ankideckfilter="' + name + '" title="Karten ansehen"';
	const start = !d.open ? ""
		: d.depth ? UI.iconButton("play", d.label + " lernen", { attrs: { "data-ankistudy": d.name } })
			: UI.button("Lernen", { variant: "tonal", attrs: { "data-ankistudy": d.name } });
	return '<div class="deck-row' + (d.depth ? " is-sub" : "") + (S.ankiDeck === d.name ? " is-current" : "") + '" style="--deck-depth:' + d.depth + '">' +
		chevron(d, "deck-chevron") +
		(S.renamingDeck === d.name ? renameInput(d)
			: '<button type="button" class="deck-main" ' + main + '><span class="deck-name">' + esc(d.label) + '</span><span class="deck-meta">' +
				(d.total ? cards(d.total) : "Noch leer") + (d.suspended ? " · " + d.suspended + " ausgesetzt" : "") + "</span></button>") +
		(d.total > d.suspended
			? '<span class="deck-stock anki-stack" role="img" title="' + partsText(stockParts(d)) + '" aria-label="Kenntnisstand: ' + partsText(stockParts(d)) + '">' + segments(stockParts(d)) + "</span>"
			: '<span class="deck-stock"></span>') +
		'<span class="deck-today" title="' + todayTitle + '">' + deckToday(d) + "</span>" +
		'<span class="deck-start">' + start + "</span>" +
		UI.iconButton("dots", "Weitere Optionen", { attrs: { "data-deckmenu": d.name } }) +
		(S.deckMenuOpenName === d.name && S.deckMenuLocation === "main" ? deckMenuHtml(d) : "") +
		"</div>";
}

export function ankiOverviewHtml() {
	const { today, decks } = overview();
	const groups = [];
	for (const d of decks) {
		if (!d.depth) groups.push("");
		groups[groups.length - 1] += deckRowHtml(d);
	}
	const legend = '<div class="anki-legend" aria-hidden="true">' + stockParts({}).map(([cls, label]) => '<span><i class="' + cls + '"></i>' + label + "</span>").join("") + "</div>";
	return todayHtml(today, decks.length > 0) + (decks.length
		? '<div class="deck-head">' + ankiSec("Stapel") + (today.phase === "empty" ? "" : legend) + "</div>" +
			'<div class="deck-list">' + groups.map((rows) => '<section class="card deck-group">' + rows + "</section>").join("") + "</div>"
		: "");
}

// ---------- Seitenleiste ----------
export function deckTreeHtml() {
	return PERF_PROFILER.measure("anki.deck-tree", () => {
		const { decks } = overview();
		const rows = decks.map((d) => {
			const name = esc(d.name);
			return '<div class="row deck-tree-row' + (S.ankiDeck === d.name ? " active" : "") + '" draggable="true" data-deck="' + name + '" data-deckopen="' + name + '" style="--row-depth:' + d.depth + '">' +
				(d.hasKids
					? '<button class="row-chevron' + (d.collapsed ? "" : " open") + '" data-collapse="deck:' + name + '" title="Ein-/Ausklappen">' + icon("chevron-right") + "</button>"
					: '<span class="row-chevron spacer"></span>') +
				(S.renamingDeck === d.name ? renameInput(d) : '<span class="row-title">' + lead("cards") + esc(d.label) + "</span>") +
				(d.today ? '<span class="deck-badge due" title="heute offen">' + d.today + "</span>" : "") +
				'<button type="button" class="row-add" draggable="false" data-deckmenu="' + name + '" title="Weitere Optionen">' + icon("dots") + "</button>" +
				'<button type="button" class="row-add" draggable="false" data-decksub="' + name + '" title="Unterstapel anlegen">' + icon("plus") + "</button>" +
				(S.deckMenuOpenName === d.name && S.deckMenuLocation === "sidebar" ? deckMenuHtml(d) : "") +
				"</div>";
		}).join("");
		return '<div class="ws-head"><span class="ws-name">Stapel</span>' +
			'<button class="mini" data-decknew="1" title="Neuer Stapel">+</button></div>' +
			(rows || '<div class="empty small">Noch keine Stapel — mit + einen anlegen</div>');
	}, {}, 15);
}

// ⋯-Menü je Stapel, gleich in Übersicht und Seitenleiste. data-deckmenu-panel unterscheidet es vom Seiten-⋯.
function deckMenuHtml(d) {
	const name = d.name;
	return UI.menu([
		d.open && { label: "Feynman-Modus", icon: "explain", attrs: { "data-ankistudy": name, "data-ankifeyn": "1" } },
		d.learnedToday && { label: "Heute Gelerntes wiederholen", icon: "rotate", hint: String(d.learnedToday), attrs: { "data-deckstudyrepeat": name } },
		d.total && { label: "Alle Karten wiederholen", icon: "cards", hint: String(d.total), attrs: { "data-deckstudyall": name } },
		d.total && "-",
		{ label: "Karten ansehen", icon: "search", attrs: { "data-ankideckfilter": name } },
		{ label: "Neue Karte", icon: "plus", attrs: { "data-ankinewcard": "1", "data-carddeck": name } },
		{ label: "Unterstapel anlegen", icon: "layers", attrs: { "data-decksub": name } },
		"-",
		{ label: "Umbenennen", icon: "pen", attrs: { "data-deckrename": name } },
		{ label: "Duplizieren", icon: "copy", attrs: { "data-deckduplicate": name } },
		{ label: "Optionen", icon: "gear", attrs: { "data-deckconf": name } },
		"-",
		{ label: "Archivieren", icon: "archive", attrs: { "data-deckarchive": name } },
		{ label: "In Papierkorb", icon: "trash", danger: true, attrs: { "data-deckdel": name } },
	].filter(Boolean), { cls: "page-menu", attrs: { "data-deckmenu-panel": name } });
}

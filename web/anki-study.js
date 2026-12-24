"use strict";
// anki-study.js — Lernansicht: eine große Karte, darunter die Bewertung.
// Reihenfolge wie Anki: Lernschritte, dann Wiederholungen, dann Neue. Leertaste deckt auf bzw. bewertet „Gut“.
// experimente.js hängt sich an .study-card, [data-ankishowback] und .grades; controller.js an die data-anki*-Knöpfe.
import { BUS } from "./event-bus.js";
import { moreButton, nextDay, plural } from "./anki-overview.js";
import { EXTRAS } from "./extras.js";
import { icon, lead } from "./icons.js";
import { SRS } from "./srs.js";
import { S, STATE } from "./state.js";
import { UI } from "./ui.js";
import { U } from "./util.js";

const esc = (s) => U.esc(s);
// Tastenhinweis des Controllers steckt direkt im Knopf; leer, solange kein Pad verbunden ist.
const pad = (id) => BUS.call("controller:badge", id) ?? "";

// Die gezeigte Karte bleibt festgepinnt (S.reviewCardId): Während die Frage offen ist, können Lernschritte
// fällig werden oder fremde Events rendern – die Vorderseite darf dann nicht wechseln.
// Eigene Runden („Alle Karten“) zeigen auch ausgesetzte Karten.
function pickCard(snap, isCustom) {
	const pinned = S.reviewCardId && S.cards[S.reviewCardId];
	if (pinned && !pinned.trashed && !STATE.isCardArchived(pinned) && (!pinned.suspended || isCustom)) return pinned;
	// Die offene Karte ist weg (z. B. auf einem anderen Gerät gelöscht): Die nächste kommt verdeckt.
	if (S.reviewCardId) S.reviewShowBack = false;
	S.reviewCardId = null;
	let c = null;
	if (isCustom) {
		while (S.ankiCustomQueue.length && !c) {
			const cand = S.cards[S.ankiCustomQueue[0]];
			if (cand && !cand.trashed && !STATE.isCardArchived(cand)) c = cand;
			else S.ankiCustomQueue.shift();
		}
	} else c = snap.dueNow[0] || null;
	if (c) S.reviewCardId = c.id;
	return c;
}

function cardsLeft(snap, isCustom) {
	if (isCustom) return S.ankiCustomQueue?.length || 0;
	const { neu, learn, review } = snap.counts;
	return neu + learn + review;
}

function topHtml(c, left) {
	const mode = Array.isArray(S.ankiCustomQueue) ? S.ankiCustomTitle || "Wiederholen" : S.ankiFeyn ? "Mit eigenen Worten" : "";
	return '<header class="study-top">' +
		'<button type="button" class="quiet study-exit" data-ankitab="decks" data-ankiexit="1" aria-label="Lernen beenden">' + icon("chevron-left") + "<span>" + esc(S.ankiDeck ? STATE.deckLabel(S.ankiDeck) : "Alle Stapel") + "</span>" + pad("exit") + "</button>" +
		(mode ? '<span class="study-mode">' + esc(mode) + "</span>" : "") +
		'<div class="study-left">' + (c?.leech ? '<b title="Diese Karte vergisst du oft. Vielleicht hilft eine einfachere Frage.">oft vergessen</b>' : "") + (c ? "noch " + left : "") + "</div>" +
		'<div class="study-tools">' +
			UI.iconButton("undo", "Letzte Bewertung rückgängig machen", { disabled: !EXTRAS.canUndoReview(), attrs: { "data-ankiundo": "1" } }) +
			(c ? UI.iconButton("pen", "Karte bearbeiten", { attrs: { "data-ankiedit": c.id } }) : "") +
			'<details class="anki-new"><summary class="icon-btn" aria-label="Mehr" title="Mehr">' + icon("dots") + "</summary>" + UI.menu([
				c && { label: "Karte aussetzen", desc: "Kommt erst wieder, wenn du es willst", icon: "pause", attrs: { "data-ankisuspend": c.id } },
				{ label: "Lernoptionen", desc: "Karten pro Tag, oft Vergessenes", icon: "sliders", attrs: { "data-deckconf": S.ankiDeck || c?.deck || "*" } },
				{ label: "Vollbild", icon: "expand", active: S.ankiZen ? true : undefined, attrs: { "data-ankizen": "1" } },
				{ note: "Tasten: Leertaste deckt auf, 1 bis 4 bewertet." },
			], { cls: "anki-new-menu" }) + "</details>" +
		"</div></header>";
}

// ---------- Fertig, Pause, nichts fällig ----------
function restHtml(snap, isCustom) {
	const deck = S.ankiDeck;
	const back = UI.button("Zu den Stapeln", { variant: "primary", attrs: { "data-ankideckopen": "" } });
	const repeat = (label) => UI.button(label, { attrs: { "data-deckstudyrepeat": deck || "" } });
	const all = UI.button("Alle Karten üben", { attrs: { "data-deckstudyall": deck || "" } });
	let v;
	if (isCustom) {
		S.ankiCustomQueue = null;
		S.ankiCustomTitle = null;
		v = { ic: "check", title: "Runde geschafft", text: "Du hast alle Karten dieser Runde gesehen.", actions: back + repeat("Heute Gelerntes wiederholen") };
	} else if (snap.finishedForNow && snap.learnWaiting?.length) {
		const at = snap.nextLearnAt?.toLocaleTimeString("de-DE", { hour: "2-digit", minute: "2-digit" });
		v = {
			ic: "clock", title: "Kurze Pause",
			text: plural(snap.learnWaiting.length, "Karte kommt", "Karten kommen") + " heute noch einmal" + (at ? ", die nächste um " + at + " Uhr." : ".") +
				(snap.lockedAhead ? " Die Pause gehört dazu: Sofort wiederholt bleibt weniger hängen." : ""),
			actions: UI.button("Weiter, wenn fällig", { variant: "primary", attrs: { "data-ankiwaitrefresh": "1" } }) + UI.button("Zu den Stapeln", { attrs: { "data-ankideckopen": "" } }),
		};
	} else {
		const { today, decks } = STATE.cardsOverview([]);
		const d = deck ? decks.find((x) => x.name === deck) : null;
		const learned = d ? d.learnedToday : today.learned;
		const next = nextDay(d ? d.nextInDays : today.nextInDays);
		v = {
			ic: "check", title: "Für heute fertig",
			text: (learned ? plural(learned, "Karte", "Karten") + " gelernt. " : "") + (next ? "Die nächsten kommen " + next + "." : "Gerade ist nichts weiter geplant."),
			actions: (snap.heldBack ? moreButton(deck, snap.heldBack) : "") + back + (learned ? repeat("Heute Gelerntes wiederholen") : "") + (snap.heldBack ? "" : all),
		};
	}
	return topHtml(null, 0) + '<div class="study-card study-rest"><div class="study-sheet">' + icon(v.ic) + "<h2>" + v.title + "</h2><p>" + v.text + '</p><div class="modal-actions">' + v.actions + "</div></div></div>";
}

// ---------- Karte ----------
const GRADES = [[1, "Nochmal", "1"], [2, "Schwer", "2"], [3, "Gut", "3"], [4, "Einfach", "4"]];

// Feynman-Lernart: Erklärfeld direkt unter der Karte. Diktat und Prüfung verdrahtet experimente.js.
const feynHtml = (c) => '<div class="feyn-inline" data-feyncard="' + c.id + '">' +
	'<textarea class="exp-answer" rows="4" aria-label="Deine Erklärung" placeholder="Erkläre es so einfach, dass es ein Kind versteht …"></textarea>' +
	'<div class="feyn-inline-actions"><button type="button" class="quiet" data-expfeynmic="1" title="Diktieren statt tippen">' + lead("mic") + "Diktieren</button>" +
	'<button type="button" class="quiet" data-ankishowback="1" data-card="' + c.id + '">Ohne Erklärung aufdecken' + pad("show") + "</button>" +
	'<button type="button" class="primary" data-expfeyncheck="1" title="Die KI vergleicht deine Erklärung mit der Rückseite und schlägt eine Note vor (Strg+Enter)">Prüfen und aufdecken</button></div>' +
	'<div class="exp-feynout"></div></div>';

export function ankiStudyHtml() {
	const isCustom = Array.isArray(S.ankiCustomQueue);
	const snap = isCustom ? null : STATE.studySnapshot(S.ankiDeck);
	const c = pickCard(snap, isCustom);
	if (!c) return restHtml(snap, isCustom);
	const back = S.reviewShowBack;
	const pv = SRS.preview(c.srs);
	const sheet = '<div class="study-sheet"><div class="card-face front md">' + U.md(c.front) + "</div>" + (back ? '<div class="card-face back md">' + U.md(c.back) + "</div>" : "") + "</div>";
	const dock = back
		? '<div class="grades">' + GRADES.map(([g, label, key]) => '<button type="button" data-ankigrade="' + g + '" data-card="' + c.id + '" data-review-id="' + U.uid() + '"><span class="grade-name">' + label + '</span><span class="grade-ivl">' + pv[g] + '</span><kbd class="grade-key">' + key + "</kbd>" + pad("g" + g) + "</button>").join("") + "</div>"
		: S.ankiFeyn ? feynHtml(c)
			: '<div class="modal-actions study-reveal"><button type="button" class="primary study-show" data-ankishowback="1" data-card="' + c.id + '">Antwort zeigen' + pad("show") + "</button></div>";
	return topHtml(c, cardsLeft(snap, isCustom)) + '<div class="study-card' + (back ? " revealed" : "") + '" data-cardid="' + c.id + '">' + sheet + dock + "</div>";
}

// Bewegung: Beim Aufdecken gleitet die Frage nach oben, die nächste Karte kommt von rechts.
// Vor dem Rendern merken, danach mit der neuen Ansicht vergleichen; blockiert keine Eingabe.
export function studyMotion(main) {
	const read = () => {
		const card = main.querySelector(".study-card[data-cardid]");
		return card && { id: card.dataset.cardid, open: card.classList.contains("revealed"), front: card.querySelector(".front"), y: card.querySelector(".front").getBoundingClientRect().top };
	};
	const before = matchMedia("(prefers-reduced-motion: reduce)").matches ? undefined : read();
	return () => {
		const now = before === undefined ? null : read();
		if (!now) return;
		const ease = { duration: 280, easing: "cubic-bezier(.2,.8,.2,1)" };
		if (before?.id !== now.id) now.front.animate([{ opacity: 0, transform: "translateX(28px)" }, { opacity: 1, transform: "none" }], ease);
		else if (now.open && !before.open) now.front.animate([{ transform: "translateY(" + (before.y - now.y) + "px)" }, { transform: "none" }], ease);
	};
}

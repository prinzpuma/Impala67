"use strict";
import { COLLAPSE } from "./collapse.js";
import { SRS } from "./srs.js";
import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { EXTRAS } from "./extras.js";
import { icon, lead } from "./icons.js";
import { UI } from "./ui.js";
import { BUS } from "./event-bus.js";
import { ANALYSE } from "./lernmuster.js";
import { statHtml, ankiSec, statsPageHtml } from "./anki-stats.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { PLATFORM } from "./platform.js";
import { POPOVERS } from "./popovers.js";

const hydrateImages = (root) => BUS.emit("ui:hydrate-images", root);
// 🎮 Controller (27. Juli): Der Tastenhinweis steckt DIREKT in der Schaltfläche, die
// die Taste auslöst — kein schwebendes Overlay, das etwas überdecken kann. Liefert
// einen leeren String, solange kein Pad verbunden bzw. die Steuerung aus ist.
const pad = (id) => BUS.call("controller:badge", id) ?? "";

// render-anki.js — aus render.js ausgelagert (Datei-Split): der komplette Anki-Bereich
// (Stapel-Baum, Stapel-Liste, Karten-Browser, Statistik mit Heatmap & Retention,
// Lern-Ansicht, Karten-Editor). Lädt in index.html direkt nach render.js.

// ---------- Anki-Bereich (🃏-Tab): Stapel / Browser / Statistik / Lernen ----------
// „Standard“ ist der Default-Name für Karten ohne expliziten Stapel — erscheint wie
// jeder andere Stapel in Baum/Liste und ist löschbar (Karten im Teilbaum werden mitgelöscht).
function ankiDecks() {
	return STATE.activeDeckNames();
}

// Karten eines Stapels INKLUSIVE aller Unterstapel ("Mathe" enthält "Mathe::Analysis").
// Papierkorb-Karten sind ausgeblendet (Soft-Delete). activeCards() ist memoiziert und
// liefert eine Kopie — Aufrufer dürfen sie weiter sortieren.
function ankiCardsOf(deck) {
	const cards = STATE.activeCards();
	return deck ? cards.filter((c) => STATE.deckInTree(c.deck || "Standard", deck)) : cards;
}

// „Heute gelernt“: nur Karten, die noch im Lernplan sind (nicht ausgesetzt).
function getCardsReviewedToday(deck) {
	const t = new Date();
	const back = t.getHours() < 4 ? 1 : 0;
	const dayStart = new Date(t.getFullYear(), t.getMonth(), t.getDate() - back, 4).getTime();
	const reviewedCardIds = new Set();
	for (const r of (S.reviews || [])) {
		if (r && r.cardId && r.grade > 0) {
			const rt = new Date(r.t).getTime();
			if (Number.isFinite(rt) && rt >= dayStart) {
				reviewedCardIds.add(r.cardId);
			}
		}
	}
	return ankiCardsOf(deck).filter((c) => !c.suspended && reviewedCardIds.has(c.id));
}

// Anki hat für die „für den Moment fertig“-Ansicht KEINEN Hintergrund-Timer und
// KEINE live tickende Sekunden-Anzeige — das war vorher selbst erfunden und
// buggy (löste alle ~1 Sekunde einen Re-Render aus, auch wenn die nächste
// Lernkarte erst in Stunden fällig war). Anki zeigt einfach eine statische
// „Congratulations“-Meldung; man kommt per erneutem Öffnen des Stapels zurück.

// Aktuell fällige Queue (Learning → Review → New) inkl. Tageslimits
function ankiDueOf(deck) {
	return STATE.studySnapshot(deck).dueNow;
}
// Study Now aktiv, solange heute noch etwas offen ist (inkl. späterer Learning-Schritte)
function ankiStudyOpen(deck) {
	const snap = STATE.studySnapshot(deck);
	return !snap.done;
}

// Stapel-Baum für die linke Spalte: Unterstapel per "::"-Namensschema (wie in Anki),
// ein-/ausklappbar wie der Seitenbaum, mit Fällig/Neu-Zählern und Aktionen je Zeile.
// „Standard“ erscheint wie jeder andere Stapel (inkl. ⋯ → Löschen); „Alle Stapel“
// bleibt überflüssig (Lernen über die Stapel-Übersicht).
function deckTreeHtml() {
	return PERF_PROFILER.measure("anki.deck-tree", () => {
		const collapsed = STATE.activeDeckNames().filter((n) => COLLAPSE.isCollapsed("deck:" + n));
		const entries = STATE.deckTree(collapsed);
		const rows = entries.map((entry) => {
			const name = entry.name;
			const label = entry.label;
			const depth = entry.depth;
			const hasKids = entry.hasKids;
			const isCollapsed = entry.collapsed;
			const key = "deck:" + name;
			const due = entry.dueNow;
			const neu = entry.new;
			const chevron = hasKids
				? '<button class="row-chevron' + (isCollapsed ? "" : " open") + '" data-collapse="' + U.esc(key) + '" title="Ein-/Ausklappen">' + icon("chevron-right") + '</button>'
				: '<span class="row-chevron spacer"></span>';
			const menuOpen = S.deckMenuOpenName === name && S.deckMenuLocation === "sidebar";
			const renaming = S.renamingDeck === name;
			return '<div class="row deck-tree-row' + (S.ankiDeck === name ? " active" : "") + '" draggable="true" data-deck="' + U.esc(name) + '" data-deckopen="' + U.esc(name) + '" style="--row-depth:' + depth + '">' +
				chevron +
				(renaming
					? '<input class="row-rename-input" data-deckrenamename="' + U.esc(name) + '" value="' + U.esc(label) + '" autocomplete="off">'
					: '<span class="row-title">' + lead("cards") + U.esc(label) + "</span>") +
				(due ? '<span class="deck-badge due" title="fällig">' + due + "</span>" : "") +
				(neu ? '<span class="deck-badge" title="neu">' + neu + "</span>" : "") +
				'<button type="button" class="row-add" draggable="false" data-deckmenu="' + U.esc(name) + '" title="Weitere Optionen">' + icon("dots") + '</button>' +
				'<button type="button" class="row-add" draggable="false" data-decksub="' + U.esc(name) + '" title="Unterstapel anlegen">' + icon("plus") + '</button>' +
				(menuOpen ? deckMenuHtml(name) : "") +
				"</div>";
		}).join("");
		return '<div class="ws-head"><span class="ws-name">Stapel</span>' +
			'<button class="mini" data-decknew="1" title="Neuer Stapel">+</button></div>' +
			(entries.length ? rows : '<div class="empty small">Noch keine Stapel — mit + einen anlegen</div>');
	}, {}, 15);
}

// ⋯-Menü je Stapel (wie das Seiten-⋯): Wiederholen · Bearbeiten · Archiv/Papierkorb.
// data-deckmenu-panel markiert das Stapel-Popover eindeutig (nicht mit Seiten-⋯ verwechseln).
function deckMenuHtml(name) {
	const todayCount = getCardsReviewedToday(name).length;
	const allCount = ankiCardsOf(name).length;
	return UI.menu([
		{ label: "Heute Gelerntes wiederholen", icon: "rotate", hint: todayCount ? String(todayCount) : "", attrs: { "data-deckstudyrepeat": name } },
		{ label: "Alle Karten wiederholen", icon: "cards", hint: allCount ? String(allCount) : "", attrs: { "data-deckstudyall": name } },
		"-",
		{ label: "Umbenennen", icon: "pen", attrs: { "data-deckrename": name } },
		{ label: "Duplizieren", icon: "copy", attrs: { "data-deckduplicate": name } },
		"-",
		{ label: "Archivieren", icon: "archive", attrs: { "data-deckarchive": name } },
		{ label: "In Papierkorb", icon: "trash", danger: true, attrs: { "data-deckdel": name } },
	], { cls: "page-menu", attrs: { "data-deckmenu-panel": name } });
}

function renderAnki(main) {
	try {
		const tab = S.ankiTab || "decks";
		const isStudy = tab === "study";
		const tbtn = (id, label) => '<button type="button" data-ankitab="' + id + '" class="' + (tab === id ? "active" : "") + '">' + label + "</button>";
		let html = '<div class="library anki' + (isStudy ? " anki-study-mode" : "") + '">';
		// Kopf: Titel · Reiter · rechts leise Nebenaktionen und „Neu“ als Hauptaktion mit Menü
		if (!isStudy) html += '<div class="lib-head"><h1>' + lead("cards") + (S.ankiDeck ? U.esc(S.ankiDeck) : "Karteikarten") + "</h1>" +
			'<div class="tabs mode-btns">' + tbtn("decks", "Stapel") + tbtn("browser", "Browser") + tbtn("stats", "Statistik") + tbtn("archive", "Archiv") + "</div>" +
			'<div class="lib-head-actions">' +
			UI.button("Optionen", { variant: "quiet", icon: "gear", title: "Tageslimits & Leech-Verhalten (Stapel-Optionen)", attrs: { "data-deckconf": S.ankiDeck || "*" } }) +
			UI.iconButton("expand", "Vollbild: Seitenleiste und Tab-Leiste aus-/einblenden", { attrs: { "data-ankizen": "1" } }) +
			'<details class="anki-new"><summary class="is-primary" title="Neue Karte, neuer Stapel, Import oder Export">' + icon("plus", "i-lead") + "Neu" + icon("chevron-down", "anki-new-caret") + "</summary>" +
			UI.menu([
				{ label: "Neue Karte", desc: "Frage & Antwort erstellen", icon: "cards", attrs: { "data-ankinewcard": "1" } },
				{ label: "Neuer Stapel", desc: "Unterstapel per „Eltern::Kind“", icon: "plus", attrs: { "data-decknew": "1" } },
				"-",
				{ label: "Import", desc: "TXT, CSV oder Anki-Paket", icon: "download", attrs: { "data-ankiimport": "1" } },
				{ label: "Export", desc: "TXT, CSV oder Anki-Paket", icon: "upload", attrs: { "data-ankiexport": "1" } },
			], { cls: "anki-new-menu" }) +
			"</details></div></div>";
		// Alle Tabs teilen EIN Container (Mitte, 1120 px); der Lernmodus braucht die volle Breite.
		if (isStudy) html += ankiStudyHtml();
		else html += '<div class="anki-page">' + ({ browser: ankiBrowserHtml, stats: ankiStatsHtml, archive: ankiArchiveHtml }[tab] || ankiDecksHtml)() + "</div>";
		html += "</div>";
		U.morph(main, html);
		U.renderMath(main);
		U.highlightCode(main);
		hydrateImages(main);
		// Lernkarte steht im DOM: Experimente (experimente.js) hängen ihre Knöpfe an.
		if (isStudy) BUS.emit("anki:study-rendered", main);
		if (S.deckMenuOpenName && S.deckMenuLocation === "main") {
			const name = CSS.escape(S.deckMenuOpenName);
			const anchor = main.querySelector(`[data-deckmenu="${name}"]`);
			const menu = main.querySelector(`[data-deckmenu-panel="${name}"]`);
			if (anchor && menu) POPOVERS.position(anchor, menu, { align: "end", gap: 2 });
		}
	} catch (err) {
		console.error("[Anki] Fehler beim Rendern der Karteikarten-Ansicht:", err);
		S.ankiTab = "decks";
		S.reviewCardId = null;
		try {
			let fallback = '<div class="library anki"><div class="lib-head"><h1>' + lead("cards") + 'Karteikarten</h1>' +
				'<div class="tabs mode-btns"><button type="button" data-ankitab="decks" class="active">Stapel</button></div></div>' +
				ankiDecksHtml() + '</div>';
			U.morph(main, fallback);
		} catch (fallbackErr) {
			main.innerHTML = '<div class="library anki"><div class="empty"><b>Karteikarten-Ansicht wird neu geladen…</b><br><small>' + U.esc(String(err?.message || err)) + '</small><br><br><button data-ankitab="decks" class="primary">Zu den Stapeln</button></div></div>';
		}
	}
}

// Stapel-Übersicht wie Ankis Deck-Liste: hierarchisch eingerückt (Unterstapel per "::"),
// Zähler inklusive Unterstapel, Lernen/Durchsuchen/Unterstapel je Zeile.
function ankiDecksHtml() {
	const collapsed = STATE.activeDeckNames().filter((n) => COLLAPSE.isCollapsed("deck:" + n));
	const flat = STATE.deckTree(collapsed);
	const rows = flat.map((entry) => {
		const d = entry.name;
		const depth = entry.depth;
		const hasKids = entry.hasKids;
		const isCollapsed = entry.collapsed;
		const label = entry.label;
		const cardCount = entry.total;
		const susp = entry.suspended;
		const cnt = { review: entry.review, learn: entry.learn, neu: entry.new };
		const open = entry.open;
		const deckIco = hasKids
			? '<button class="icon-btn deck-ico deck-collapse" data-collapse="deck:' + U.esc(d) + '" aria-expanded="' + (!isCollapsed) + '" title="Unterstapel ' + (isCollapsed ? "anzeigen" : "ausblenden") + '">' + (isCollapsed ? "▸" : "▾") + "</button>"
			: '<span class="deck-ico" aria-hidden="true">' + (depth ? "↳" : icon("cards")) + "</span>";
		return '<div class="card deck-row" style="--deck-depth:' + depth + '">' + deckIco +
			'<span class="deck-info">' +
				(S.renamingDeck === d
					? '<input class="row-rename-input" data-deckrenamename="' + U.esc(d) + '" value="' + U.esc(label) + '" autocomplete="off">'
					: '<span class="deck-name">' + U.esc(label) + "</span>") +
			'<span class="deck-meta">' + cardCount + " Karten" + (susp ? " · " + susp + " ausgesetzt" : "") + "</span></span>" +
			'<span class="deck-counts" title="Fällige Wiederholungen (mit Tageslimit) · offene Lernschritte heute · neue Karten (mit Tageslimit)">' +
				(cnt.review + cnt.learn + cnt.neu
					? (cnt.review ? '<b class="cnt-due">' + cnt.review + " fällig</b>" : '<b class="cnt-open">' + (cnt.learn + cnt.neu) + " offen</b>") + "<small>" + cnt.learn + " lernen · " + cnt.neu + " neu</small>"
					: '<small class="deck-done">✓ fertig für heute</small>') +
			"</span>" +
			'<span class="deck-actions">' +
				'<button class="icon-btn deck-tool" data-ankideckfilter="' + U.esc(d) + '" title="Stapel durchsuchen">' + icon("search") + '</button>' +
				'<button class="icon-btn deck-tool" data-decksub="' + U.esc(d) + '" title="Unterstapel anlegen">' + icon("plus") + '</button>' +
				'<button class="icon-btn deck-tool" data-deckarchive="' + U.esc(d) + '" title="Stapel archivieren">' + icon("archive") + '</button>' +
				// 🗑 Direkt-Löschen — nutzt weiterhin den bestehenden [data-deckdel]-Handler
				// in app.js (Nachfrage + Soft-Delete via deckTrash).
				'<button class="icon-btn deck-tool danger" data-deckdel="' + U.esc(d) + '" title="Stapel in den Papierkorb">' + icon("trash") + '</button>' +
				'<button class="primary deck-study" data-ankistudy="' + U.esc(d) + '" ' + (open ? "" : "disabled") + ">Lernen</button>" +
				// 🧑‍🏫 Feynman-Modus als eigene Lern-Option je Stapel (Phase 2, beim Start wählbar)
				'<button class="tonal deck-feyn" data-ankistudy="' + U.esc(d) + '" data-ankifeyn="1" ' + (open ? "" : "disabled") + ' title="Feynman-Modus: erst selbst erklären (tippen oder diktieren), die KI prüft gegen die Rückseite und schlägt die Note vor">' + lead("explain") + 'Feynman</button>' +
				'<button type="button" class="icon-btn deck-tool" data-deckmenu="' + U.esc(d) + '" title="Weitere Optionen">' + icon("dots") + '</button>' +
			"</span>" +
			(S.deckMenuOpenName === d && S.deckMenuLocation === "main" ? deckMenuHtml(d) : "") +
			"</div>";
	}).join("");
	// 🃏 Übersicht v3 wie der Homescreen (home-view.js): ein Satz vorn — die Kartenzahl ist selbst
	// der Startknopf —, darunter Modi und zwei Kennzahlen, dann die ruhige Stapel-Liste. Dieselben
	// data-Attribute wie vorher, damit die app.js-Handler unverändert greifen. Styles: css/anki.css.
	const g = STATE.studySnapshot(null).counts;
	const openAll = ankiStudyOpen(null);
	const dis = openAll ? "" : "disabled";
	// grobe Sessionschätzung: ~2,5 Karten pro Minute, mindestens 1 Minute
	const minutes = Math.max(1, Math.round(g.total / 2.5));
	const minText = minutes + (minutes === 1 ? " Minute" : " Minuten");
	const word = g.total === 1 ? "Karte" : "Karten";
	const dueTitle = g.review + " Wiederholungen, " + g.learn + " Lernschritte, " + g.neu + " neue Karten";
	const leadText = !flat.length ? "Lege deinen ersten Stapel an — über „＋ Neu“."
		: g.total
			? (openAll ? '<button type="button" class="text-link" data-ankistudy="">' + g.total + " " + word + "</button>" : g.total + " " + word) + " warten auf dich, etwa " + minText + "."
			: "Für heute ist alles gelernt.";
	// Modi nur, wenn es etwas zu starten gibt — sonst wären sie tote, ausgegraute Knöpfe
	const modes = openAll
		? '<div class="anki-modes">' +
			'<button type="button" class="tonal" data-ankistudy="" data-ankifeyn="1" title="Alle Stapel im Feynman-Modus: erst in eigenen Worten erklären, dann von der KI prüfen lassen">' + lead("explain") + 'Feynman-Modus</button>' +
			'<button type="button" class="tonal" data-ankistudy="" data-ankimix="1" title="Fällige Karten aller Stapel gemischt statt Stapel für Stapel — Interleaved Practice festigt das Langzeitgedächtnis">' + lead("shuffle") + 'Gemischt</button>' +
		"</div>"
		: "";
	const dueCard = g.total
		? statHtml({ tag: "button", cls: "due", label: "Heute fällig", value: g.total + " " + word, note: "etwa " + minText + " · Lernen starten",
			attrs: 'type="button" data-ankistudy="" ' + dis + ' title="' + U.esc(dueTitle) + '"' })
		: statHtml({ label: "Heute fällig", value: flat.length ? "✓ Alles gelernt" : "Keine Karten", valueCls: flat.length ? "done" : "",
			note: flat.length ? "Morgen geht’s weiter" : "Stapel anlegen" });
	const overview = '<section class="anki-home"><p class="anki-lead">' + leadText + "</p>" + modes +
		'<div class="anki-stats">' + dueCard + statHtml({ label: "Neue Karten", value: g.neu, note: "im heutigen Tageslimit" }) + "</div></section>";
	return overview + ankiSec("Deine Stapel") +
		'<div class="deck-list">' + (rows || '<div class="empty small">Noch keine Stapel — über „＋ Neu“ einen anlegen</div>') + "</div>";
}

// Karten-Browser: Suche, Stapel-Filter-Chips, sortierbare Spalten, Zeilen-Aktionen.
function ankiBrowserHtml() {
	const q = (S.ankiSearch || "").trim().toLowerCase();
	const key = S.ankiSort || "due";
	const dir = S.ankiSortDir || 1;
	let cards = ankiCardsOf(S.ankiDeck);
	if (q) cards = cards.filter((c) => (c.front + "\n" + c.back).toLowerCase().includes(q));
	const val = (c) => {
		if (key === "front") return (c.front || "").toLowerCase();
		if (key === "deck") return (c.deck || "Standard").toLowerCase();
		if (key === "state") return (c.suspended ? "z" : (c.srs?.state || "new"));
		if (key === "interval") return c.srs?.stability || 0;
		if (key === "reps") return c.srs?.reps || 0;
		if (key === "lapses") return c.srs?.lapses || 0;
		if (key === "created") return c.created || "";
		return c.srs?.due || "";
	};
	// Im Gesamt-Browser stehen die Karten zuerst nach Stapel gruppiert — wie in Anki.
	// Innerhalb eines Stapels gilt weiterhin die gewählte Spaltensortierung.
	// PERF: Sortierschlüssel einmal je Karte statt bei jedem der n·log n Vergleiche.
	cards = cards.map((c) => ({ c, d: c.deck || "Standard", v: val(c) })).sort((a, b) => {
		if (!S.ankiDeck) {
			const deckCompare = U.cmpDe(a.d, b.d);
			if (deckCompare) return deckCompare;
		}
		return (a.v < b.v ? -1 : a.v > b.v ? 1 : 0) * dir;
	}).map((x) => x.c);
	// Nur ein Fenster rendern — 2000+ Zeilen auf einmal machten den Tab spürbar zäh.
	const shown = cards.slice(0, S.ankiBrowserLimit || 200);
	const arrow = (k) => (key === k ? (dir === 1 ? " ↑" : " ↓") : "");
	const chips = '<button class="menu-chip' + (!S.ankiDeck ? " active" : "") + '" data-ankideckfilter="">Alle</button>' +
		ankiDecks().map((d) => '<button class="menu-chip' + (S.ankiDeck === d ? " active" : "") + '" data-ankideckfilter="' + U.esc(d) + '">' + U.esc(d) + "</button>").join("");
	const stateLabel = { new: "Neu", learning: "Lernen", relearning: "Neu lernen", review: "Wiederholen" };
	return '<div class="anki-toolbar"><input id="ankiSearch" placeholder="Karten durchsuchen…" autocomplete="off" value="' + U.esc(S.ankiSearch || "") + '">' +
		'<div class="menu-chips">' + chips + "</div></div>" +
		'<div class="anki-browser-table"><table class="lib-table anki-table"><thead><tr>' +
			'<th data-ankisort="front" title="Klicken zum Sortieren">Vorderseite' + arrow("front") + "</th>" +
			'<th data-ankisort="deck" title="Klicken zum Sortieren">Stapel' + arrow("deck") + "</th>" +
			'<th data-ankisort="state" title="Klicken zum Sortieren">Status' + arrow("state") + "</th>" +
			'<th data-ankisort="due" title="Klicken zum Sortieren">Fällig' + arrow("due") + "</th>" +
			'<th data-ankisort="interval" title="Klicken zum Sortieren">Intervall' + arrow("interval") + "</th>" +
			'<th data-ankisort="reps" title="Klicken zum Sortieren">Wdh.' + arrow("reps") + "</th>" +
			'<th data-ankisort="lapses" title="Klicken zum Sortieren">Fehler' + arrow("lapses") + "</th>" +
			"<th></th>" +
		"</tr></thead><tbody>" +
		shown.map((c, i) =>
			((!S.ankiDeck && (!i || (shown[i - 1].deck || "Standard") !== (c.deck || "Standard")))
				? '<tr class="anki-deck-group"><td colspan="8">Stapel: ' + U.esc(c.deck || "Standard") + "</td></tr>" : "") +
			'<tr class="' + (c.suspended ? "suspended" : "") + '">' +
				'<td class="anki-front" data-ankiedit="' + c.id + '" title="Zum Bearbeiten klicken">' + U.esc(c.front.length > 90 ? c.front.slice(0, 90) + "…" : c.front) + "</td>" +
				"<td>" + U.esc(c.deck || "Standard") + "</td>" +
				"<td>" + (c.suspended ? lead("pause") + "Ausgesetzt" : (stateLabel[c.srs.state] || c.srs.state)) + "</td>" +
				"<td>" + U.fmtDate(c.srs.due) + "</td>" +
				"<td>" + (c.srs.state === "new" ? "—" : Math.max(1, Math.round(c.srs.stability)) + " T") + "</td>" +
				"<td>" + (c.srs.reps || 0) + "</td>" +
				"<td>" + (c.srs.lapses || 0) + "</td>" +
				'<td class="anki-rowbtns">' +
					'<button class="icon-btn" data-ankiedit="' + c.id + '" title="Bearbeiten">' + icon("pen") + '</button>' +
					'<button class="icon-btn" data-ankisuspend="' + c.id + '" title="' + (c.suspended ? "Fortsetzen" : "Aussetzen") + '">' + icon(c.suspended ? "play" : "pause") + "</button>" +
					'<button class="icon-btn" data-ankiarchive="' + c.id + '" title="Archivieren">' + icon("archive") + '</button>' +
					'<button class="icon-btn danger" data-ankidel="' + c.id + '" title="Löschen">' + icon("trash") + '</button>' +
				"</td></tr>"
		).join("") + "</tbody></table></div>" +
		(cards.length > shown.length ? '<div class="row-btns anki-more"><button data-ankimore="1">↓ ' + (cards.length - shown.length) + " weitere Karten anzeigen</button></div>" : "") +
		(!cards.length ? '<div class="empty small">Keine Karten' + (q ? " für diese Suche" : "") + "</div>" : "");
}

// Archivierte Stapel tragen ihre Karten nur abgeleitet mit. Deshalb zeigt das
// Archiv explizite Stapel-Wurzeln und daneben nur eigenständig archivierte Karten.
function ankiArchiveHtml() {
	const deckRows = STATE.archivedDeckRoots().map((name) => {
		const count = Object.values(S.cards).filter((c) => c && !c.trashed && STATE.deckInTree(c.deck || "Standard", name)).length;
		return '<div class="card deck-row"><span class="deck-ico" aria-hidden="true">' + icon("archive") + '</span>' +
			'<span class="deck-info"><span class="deck-name">' + U.esc(name) + '</span><span class="deck-meta">' + count + (count === 1 ? " Karte" : " Karten") + ' inklusive Unterstapel</span></span>' +
			'<span class="deck-actions"><button class="btn-sm" data-deckunarchive="' + U.esc(name) + '">Wiederherstellen</button></span></div>';
	}).join("");
	const cardRows = STATE.orphanArchivedCards().map((card) => '<div class="card deck-row"><span class="deck-ico" aria-hidden="true">' + icon("cards") + '</span>' +
		'<span class="deck-info"><span class="deck-name">' + U.esc(String(card.front || "Ohne Vorderseite").slice(0, 100)) + '</span><span class="deck-meta">' + U.esc(card.deck || "Standard") + '</span></span>' +
		'<span class="deck-actions"><button class="btn-sm" data-ankiunarchive="' + U.esc(card.id) + '">Wiederherstellen</button></span></div>').join("");
	return ankiSec("Archiv", "Archivierte Karten bleiben erhalten, erscheinen aber nicht beim Lernen, in der aktiven Kartensuche oder im Wissensgraphen.") +
		ankiSec("Stapel") + '<div class="deck-list">' + (deckRows || '<div class="empty small">Keine archivierten Stapel</div>') + "</div>" +
		ankiSec("Einzelne Karten") + '<div class="deck-list">' + (cardRows || '<div class="empty small">Keine einzeln archivierten Karten</div>') + "</div>";
}

// Statistik-Tab: Auswertung liegt im Rust-Kern (STATE.learningStats), Markup in anki-stats.js.
function ankiStatsHtml() {
	const now = new Date();
	const analyse = ANALYSE ? ANALYSE.statsHtml() : "";
	return statsPageHtml(STATE.learningStats(S.ankiDeck, now), analyse, now);
}


// Lern-Ansicht — Anki-nah:
// Queue Learning→Review→New, Learn-Ahead 20 Min, Space=Antwort / bei Rückseite=Gut.
function ankiStudyHtml() {
	const isCustom = Array.isArray(S.ankiCustomQueue);
	const snap = isCustom ? null : STATE.studySnapshot(S.ankiDeck);
	// Eine einmal gezeigte Frage darf nicht mehr vom Queue-Kopf abhängen. Während
	// sie offen ist, können Learning-Karten fällig werden oder fremde Events einen
	// Render ausloesen. Ohne diese Bindung wechselte dann mitten im Nachdenken die
	// Vorderseite; Aufdecken, KI-Hilfen und Bewertung bezogen sich teils auf andere Karten.
	// Eigene Runden („Alle Karten“) zeigen auch ausgesetzte Karten — welche Karten
	// drankommen, legt dort allein die Warteschlange fest.
	let c = S.reviewCardId && S.cards[S.reviewCardId];
	if (c && (c.trashed || (c.suspended && !isCustom))) c = null;
	if (!c) {
		S.reviewCardId = null;
		if (isCustom) {
			while (S.ankiCustomQueue.length && !c) {
				const id = S.ankiCustomQueue[0];
				const cand = S.cards[id];
				if (cand && !cand.trashed) c = cand;
				else S.ankiCustomQueue.shift();
			}
		} else {
			c = snap.dueNow[0] || null;
		}
		if (c) S.reviewCardId = c.id;
	}
	const cnt = snap ? snap.counts : { neu: 0, learn: 0, review: 0 };
	const remainingCustom = isCustom ? S.ankiCustomQueue.length : 0;
	// Anki-Deck-Übersicht: New | Learning | Review
	const countsHtml = isCustom
		? '<span class="study-counts" title="Wiederholungs-Sitzung"><b class="cnt-open">' + remainingCustom + '</b> noch zu lernen</span>'
		:
		'<span class="study-counts" title="Neu · Lernen · Wiederholen (wie Anki)">' +
			'<b class="cnt-new">' + cnt.neu + '</b> neu · ' +
			'<b class="cnt-learn">' + cnt.learn + '</b> lernen · ' +
			'<b class="cnt-due">' + cnt.review + '</b> wdh.' +
		'</span>';
	// Der Lernkopf bleibt bewusst klein, bietet aber immer einen klaren Rückweg
	// zur Stapelübersicht, nachdem die globale Tab-Leiste im Fokusmodus verborgen ist.
	const undoBtn = '<button type="button" class="mini study-zen" data-ankiundo="1"' + (EXTRAS.canUndoReview() ? "" : " disabled") +
		' title="Letzte Bewertung rückgängig machen" aria-label="Letzte Bewertung rückgängig machen">' + icon("undo") + "</button>";
	const head = '<div class="study-head">' +
		'<button class="mini" data-ankitab="decks" title="Zur Stapelübersicht">‹ Stapel' + pad("exit") + '</button>' +
		'<span>Stapel: <b>' + U.esc(S.ankiDeck || "Alle") + "</b>" + (isCustom ? ' · ' + lead("rotate") + U.esc(S.ankiCustomTitle || "Wiederholen") : "") + (S.ankiMix ? " · " + lead("shuffle") + "gemischt" : "") + (S.ankiFeyn ? " · " + lead("explain") + "Feynman" : "") + "</span>" +
		'<span class="study-keys hint" title="Tastatur">␣ Antwort/Gut · 1–4 bewerten</span>' +
		undoBtn +
		// ⛶ Vollbild (23. Juli): gleicher Schalter wie in der Kopfzeile der Übersicht
		'<button class="mini" data-ankizen="1" title="Vollbild: Seitenleiste und Tab-Leiste aus-/einblenden">' + icon("expand") + '</button></div>';

	// Wirklich fertig für heute (keine Learning-Schritte mehr heute)
	if (isCustom && !c) {
		S.ankiCustomQueue = null;
		S.ankiCustomTitle = null;
		const d = S.ankiDeck || "";
		return head + '<div class="study-done study-card"><h2>' + lead("party") + 'Wiederholung fertig!</h2>' +
			'<p class="hint">Du hast alle Karten dieser Runde durchgearbeitet.</p>' +
			'<div class="modal-actions">' +
				'<button class="primary" data-ankitab="decks">Zur Stapelübersicht</button>' +
				(d ? '<button data-deckstudyrepeat="' + U.esc(d) + '">Nochmal wiederholen</button>' : "") +
			'</div></div>';
	}

	if (!c && snap && snap.done) {
		return head + '<div class="study-done study-card"><h2>' + lead("party") + 'Gratulation!</h2>' +
			'<p class="hint">Du hast diesen Stapel für heute fertig — keine fälligen Karten und keine offenen Lernschritte mehr.</p>' +
			'<div class="modal-actions">' +
				(S.ankiDeck ? '<button class="primary" data-deckstudyrepeat="' + U.esc(S.ankiDeck) + '">Heute gelernt nochmal wiederholen</button>' : "") +
				(S.ankiDeck ? '<button data-deckstudyall="' + U.esc(S.ankiDeck) + '">Alle Karten wiederholen</button>' : "") +
				'<button data-ankitab="decks">Zurück zu den Stapeln</button>' +
			'</div></div>';
	}

	// Anki: „Congratulations! You have finished this deck for now.“ — Learning-Karten
	// kommen später am Tag zurück. Anki zeigt hier eine STATISCHE Meldung ohne
	// Live-Countdown; man aktualisiert manuell (Button) oder kommt später zurück.
	if (!c && snap.finishedForNow && snap.learnWaiting && snap.learnWaiting.length) {
		return head +
			'<div class="study-wait study-card">' +
				'<h2>' + lead("party") + 'Geschafft!</h2>' +
				'<p class="hint">Du hast diesen Stapel für den Moment fertig gelernt.</p>' +
				'<p class="hint">' + snap.learnWaiting.length + (snap.learnWaiting.length === 1 ? ' Lernkarte ist' : ' Lernkarten sind') + ' später heute wieder dran.</p>' +
				(snap.lockedAhead ? '<p class="hint">' + lead("lock") + 'Kurzzeitgedächtnis-Falle: ' + snap.lockedAhead + ' frisch bewertete Karte(n) sind kurz gesperrt — sofortiges Nochmal-Drillen fühlt sich gut an, landet aber nicht im Langzeitgedächtnis.</p>' : "") +
				'<div class="modal-actions">' +
					'<button class="primary" data-ankiwaitrefresh="1">Erneut prüfen</button>' +
					(S.ankiDeck ? '<button data-deckstudyrepeat="' + U.esc(S.ankiDeck) + '">Heute gelernt trotzdem wiederholen</button>' : "") +
					'<button data-ankitab="decks">Zur Stapelübersicht</button>' +
				'</div></div>';
	}

	// Fallback wenn keine Karte verfügbar ist (z.B. Tageslimits erreicht oder Deck leer)
	if (!c) {
		return head +
			'<div class="study-done study-card"><h2>' + lead("party") + 'Keine Karten fällig</h2>' +
			'<p class="hint">Für diesen Stapel gibt es gerade keine weiteren fälligen Karten zum Lernen.</p>' +
			'<div class="modal-actions">' +
				(S.ankiDeck ? '<button class="primary" data-deckstudyall="' + U.esc(S.ankiDeck) + '">Alle Karten wiederholen</button>' : "") +
				'<button data-ankitab="decks">Zur Stapelübersicht</button></div></div>';
	}

	// `c` ist bereits beim Anzeigen der Frage festgepinnt, nicht erst beim Aufdecken.
	const pv = c.srs ? SRS.preview(c.srs) : { 1: "1m", 2: "10m", 3: "1d", 4: "4d" };
	const cardState = c.srs?.state || "new";
	const stLabel = isCustom ? "Wiederholung" : ({ new: "Neu", learning: "Lernen", relearning: "Neu lernen", review: "Wiederholen" }[cardState] || cardState);
	// 🃏 Karten-Redesign v1 (22. Juli, Nacht): ruhige Kopfzeile statt langer Meta-Kette —
	// Stapel links, Status rechts als Pille; Details (Wdh./Fehler/Intervall) nur noch als Tooltip.
	// EINE Kopfzeile statt zwei: Rückweg, Stapel samt Lernart, Tastenhinweis und Vollbild stehen
	// in der Kartenzeile — der separate Lernkopf (`head`) bleibt nur für die Fertig-/Warte-Ansichten.
	let html = '<div class="study-card' + (S.reviewShowBack ? " revealed" : "") + '">' +
		'<div class="study-meta-bar" title="' + (c.srs.reps || 0) + " Wiederholungen · " + (c.srs.lapses || 0) + " Fehler · " +
			(c.srs.state === "review" ? Math.max(1, Math.round(c.srs.stability)) + " Tage Intervall" : "Lernschritt") + '">' +
			'<button type="button" class="quiet btn-sm study-exit-btn" data-ankitab="decks" data-ankiexit="1" aria-label="Lernen beenden">← Stapel' + pad("exit") + '</button>' +
			'<span class="study-meta-deck">' + U.esc(c.deck || "Standard") +
				(isCustom ? ' · ' + lead("rotate") + U.esc(S.ankiCustomTitle || "Wiederholen") : "") + (S.ankiMix ? " · " + lead("shuffle") + "gemischt" : "") + (S.ankiFeyn ? " · " + lead("explain") + "Feynman" : "") + "</span>" +
			(c.leech ? '<span class="leech-badge" title="Leech">' + lead("bug") + 'Leech</span>' : "") +
			'<span class="study-keys hint" title="Tastatur">␣ Antwort/Gut · 1–4 bewerten</span>' +
			'<span class="study-meta-state">' + stLabel + "</span>" +
			undoBtn +
			'<button type="button" class="mini study-zen" data-ankizen="1" title="Vollbild: Seitenleiste und Tab-Leiste aus-/einblenden" aria-label="Vollbild">' + icon("expand") + '</button>' +
		"</div>" +
		// Bug-Fix („kommt noch“, 22. Juli): Klick/Tipp auf die Frage deckt NICHT mehr
		// auf — das löste versehentliches Aufdecken aus (z. B. beim Markieren/Scrollen).
		// Aufdecken nur noch bewusst über „Antwort zeigen“ bzw. die Leertaste.
		'<div class="study-side-label">Frage</div>' +
		'<div class="card-face front md">' + U.md(c.front) + "</div>";
	if (S.reviewShowBack) {
		// Anki-Look: Vorder-/Rückseite als EINE Karte; die Trennlinie trägt jetzt das Label „Antwort“
		html += '<div class="study-divider"><span>Antwort</span></div>' +
			'<div class="card-face back md">' + U.md(c.back) + "</div>" +
			// Anki-Layout: Zähler „neu · lernen · wdh.“ direkt über den Buttons
			'<div class="study-counts-row">' + countsHtml + "</div>" +
			'<div class="grades">' +
				'<button data-ankigrade="1" data-card="' + c.id + '" data-review-id="' + U.uid() + '">Nochmal<span class="grade-ivl">' + pv[1] + '</span><span class="grade-key">1' + pad("g1") + '</span></button>' +
				'<button data-ankigrade="2" data-card="' + c.id + '" data-review-id="' + U.uid() + '">Schwer<span class="grade-ivl">' + pv[2] + '</span><span class="grade-key">2' + pad("g2") + '</span></button>' +
				'<button data-ankigrade="3" data-card="' + c.id + '" data-review-id="' + U.uid() + '">Gut<span class="grade-ivl">' + pv[3] + '</span><span class="grade-key">3 / ␣' + pad("g3") + '</span></button>' +
				'<button data-ankigrade="4" data-card="' + c.id + '" data-review-id="' + U.uid() + '">Einfach<span class="grade-ivl">' + pv[4] + '</span><span class="grade-key">4' + pad("g4") + '</span></button>' +
			'</div>';
	} else {
		// Telemetrie (telemetrie.js): optionale Selbsteinschätzung VOR dem Aufdecken.
		// Rein beobachtend — beeinflusst weder Queue noch Bewertung, wird aber mit dem
		// Review protokolliert (Kalibrierung: Gefühl vs. tatsächlicher Erfolg).
		// Selbsteinschätzung (25. Juli): Die App erkennt jetzt selbst an der Antwortzeit, wie
		// sicher eine Karte saß (telemetrie.js → confidenceAuto). Die Chips erscheinen daher
		// nur noch, wenn man sie in den Einstellungen ausdrücklich einschaltet.
		const confPref = localStorage.getItem("impala67Confidence");
		const confOn = !!confPref && confPref !== "off"; // Einstellung: Selbsteinschätzung (Standard: automatisch)
		html += '<div class="study-reveal-controls">' +
			(confOn ? '<div class="confidence-row"><span class="hint">Wie sicher bist du?</span>' +
				'<button type="button" class="menu-chip" data-confidence="sure" title="Ich weiß die Antwort sicher">' + lead("check-circle") + 'Sicher</button>' +
				'<button type="button" class="menu-chip" data-confidence="unsure" title="Ich bin unsicher">' + lead("help") + 'Unsicher</button>' +
				'<button type="button" class="menu-chip" data-confidence="guess" title="Ich müsste raten">' + lead("dice") + 'Geraten</button></div>' : "") +
			// Zähler und Selbsteinschätzung bleiben unmittelbar beim Aufdecken.
			'<div class="study-counts-row">' + countsHtml + "</div>" +
			// 🧑‍🏫 Feynman-Lernmodus (beim Stapel-Start gewählt): KEIN Dialog mehr —
			// das Erklär-Feld ist direkt in die Karte eingebaut. Diktat & Prüfung
			// verdrahtet experimente.js (data-expfeynmic / data-expfeyncheck, Capture);
			// nach der Prüfung deckt es die Karte automatisch auf und zeigt das
			// Feedback über den Bewertungs-Buttons (kein Kontextwechsel mehr).
			(S.ankiFeyn
				? '<div class="feyn-inline" data-feyncard="' + c.id + '">' +
					'<div class="hint feyn-inline-head">' + lead("explain") + 'Erkläre die Antwort in eigenen Worten — so einfach, dass es ein Kind versteht.</div>' +
					'<textarea class="exp-answer" rows="4" placeholder="Meine Erklärung … (Strg+Enter = prüfen)"></textarea>' +
					'<div class="row-btns feyn-inline-actions">' +
						'<button type="button" class="mini" data-expfeynmic="1" title="Diktieren statt tippen (Web Speech API)">' + lead("mic") + 'Diktieren</button>' +
						'<button type="button" class="primary" data-expfeyncheck="1" title="Die KI prüft deine Erklärung gegen die Rückseite, deckt auf und schlägt eine Note vor">Prüfen & aufdecken</button>' +
					'</div>' +
					'<div class="exp-feynout"></div>' +
				'</div>'
				: "") +
			'<div class="modal-actions">' +
				'<button data-ankishowback="1" data-card="' + c.id + '"' + (S.ankiFeyn ? ' class="mini" title="Direkt aufdecken, ohne vorher zu erklären"' : ' class="primary study-show"') + '>' + (S.ankiFeyn ? "Ohne Erklärung aufdecken" : "Antwort zeigen") + pad("show") + '</button></div>' +
			'</div>';
	}
	html += "</div>" + studyFooterHtml(c);
	return html;
}

// Anki-Fußleiste im Lernmodus: „✎ Bearbeiten“ unten links, „⚙️ Optionen“ unten
// rechts — beide Aktionen existierten bereits (data-ankiedit / data-deckconf).
function studyFooterHtml(c) {
	return '<div class="study-footer">' +
		'<button class="mini" data-ankiedit="' + c.id + '" title="Diese Karte bearbeiten">' + lead("pen") + 'Bearbeiten' + pad("edit") + '</button>' +
		'<div class="study-footer-options">' +
			'<button class="mini" data-ankisuspend="' + c.id + '" title="Diese Karte aussetzen">' + lead("pause") + 'Aussetzen' + pad("susp") + '</button>' +
			'<button class="mini" data-deckconf="' + U.esc(c.deck || S.ankiDeck || "Standard") + '" title="Stapel-Optionen">' + lead("gear") + 'Optionen</button>' +
		'</div>' +
	'</div>';
}

// Stapel-Liste für den Editor: alle bekannten Stapel inkl. „Standard“ (falls vorhanden).
// Fallback „Standard“, wenn noch gar kein Stapel existiert (neue Karte anlegen).
function editorDecks() {
	const list = STATE.activeDeckNames(S.ankiDeck);
	return list.length ? list : ["Standard"];
}

// Liest den gewählten Stapel aus Select bzw. „Neuer Stapel“-Feld.
function readCardEditorDeck() {
	const sel = U.el("cardDeck");
	const neu = U.el("cardDeckNew");
	let deck = sel ? String(sel.value || "").trim() : "";
	if (deck === "__new__") {
		const n = neu ? neu.value.trim() : "";
		deck = n || S.ankiDeck || "Standard";
	}
	if (!deck) deck = S.ankiDeck || "Standard";
	return deck;
}

// Karten-Editor: echtes <select> mit aktuellen Stapeln (kein unzuverlässiges datalist),
// optionales Feld für neuen Stapel, Cloze unter „Mehr“ versteckt.
function openCardEditor(cardId, prefill) {
	const c = cardId ? S.cards[cardId] : null;
	const initFront = c ? c.front : (prefill && prefill.front ? prefill.front : "");
	const initBack = c ? c.back : (prefill && prefill.back ? prefill.back : "");
	const decks = editorDecks();
	// Vorauswahl: bestehende Karte → ihr Stapel; sonst aktiver Anki-Stapel; sonst erster Eintrag
	let current = (c && (c.deck || "Standard")) || S.ankiDeck || decks[0] || "Standard";
	if (!decks.includes(current)) decks.unshift(current);

	const opts = decks.map((d) =>
		'<option value="' + U.esc(d) + '"' + (d === current ? " selected" : "") + ">" + U.esc(d) + "</option>"
	).join("");

	UI.openDialog(U.el("overlay"), {
		title: c ? "Karte bearbeiten" : "Neue Karte", size: "", cls: "card-editor", focus: false,
		body: '<div class="field"><label for="cardDeck">Stapel</label>' +
				'<select id="cardDeck">' + opts + '<option value="__new__">+ Neuer Stapel …</option></select>' +
				'<input id="cardDeckNew" placeholder="Name des neuen Stapels" aria-label="Name des neuen Stapels" autocomplete="off" hidden></div>' +
			UI.field("Vorderseite", '<textarea id="cardFront" rows="4" placeholder="Frage …">' + U.esc(initFront) + "</textarea>") +
			UI.field("Rückseite", '<textarea id="cardBack" rows="4" placeholder="Antwort …">' + U.esc(initBack) + "</textarea>") +
			'<details class="card-advanced"><summary>Lückentext</summary>' +
				'<p class="hint">Text markieren → „Lücke einfügen“. „Als Lückentext speichern“ erzeugt pro Lücke eine Karte.</p>' +
				'<div class="row-btns">' +
					'<button type="button" class="btn-sm" data-clozewrap="1">［…］ Lücke einfügen</button>' +
					'<button type="button" class="btn-sm" data-clozesave="1">Als Lückentext speichern</button>' +
				"</div></details>",
		actions: [{ label: "Abbrechen", close: true }, { label: "Speichern", variant: "primary", attrs: { "data-cardeditorsave": c ? c.id : "new" } }],
	});

	const sel = U.el("cardDeck");
	const neu = U.el("cardDeckNew");
	if (sel && neu) {
		sel.addEventListener("change", () => {
			const isNew = sel.value === "__new__";
			neu.hidden = !isNew;
			if (isNew) {
				neu.focus();
				if (!PLATFORM.isTouch()) {
					neu.select();
				} else {
					try {
						const len = neu.value.length;
						neu.setSelectionRange(len, len);
					} catch { /* ignore */ }
				}
			}
		});
	}
	const front = U.el("cardFront");
	const back = U.el("cardBack");
	if (initFront && !initBack && back) back.focus();
	else if (front) front.focus();
}

export const RENDER_ANKI = {
	ankiDecks,
	ankiCardsOf,
	getCardsReviewedToday,
	ankiDueOf,
	ankiStudyOpen,
	deckTreeHtml,
	deckMenuHtml,
	renderAnki,
	openCardEditor,
	readCardEditorDeck
};

BUS.provide("anki:read-card-editor-deck", () => readCardEditorDeck());


"use strict";

// Chat-Darstellung (Seitenpanel und Vollbild): Nachrichten, Denk-Box, Streaming-Entwurf, Rückfragen,
// Änderungs-Karten, Anhang- und Kontext-Chips. Aus render.js ausgelagert. Zustand des Abgleichs
// (fertige Blasen, Live-Bereich, Streaming-Stand) liegt in einer WeakMap je Element, nicht am DOM.

import { CHATS } from "./chats.js";
import { S } from "./state.js";
import { BUS } from "./event-bus.js";
import { TABS } from "./tabs.js";
import { U } from "./util.js";
import { CORE } from "./rust-core.js";
import { POPOVERS } from "./popovers.js";
import { HEFT } from "./heft.js";
import { icon, lead, pageIcon } from "./icons.js";
import { UI } from "./ui.js";
import { chatStartHtml, chatSuggestsHtml } from "./chat-start.js";

const $ = (id) => U.el(id);
const esc = (s) => U.esc(s);
const viewState = new WeakMap();
const viewOf = (el) => { let v = viewState.get(el); if (!v) viewState.set(el, (v = {})); return v; };

// ---------- Chat: Nachrichten, Thinking (live + final), Edit-Karten, Datei-Chips ----------
// locked = darunter stehen nicht rückgängig gemachte Edits. Wird EINMAL pro Durchlauf aus der
// Liste bestimmt statt pro Blase — vorher findIndex + slice je Nachricht, also quadratisch.
function userMsgHtml(m, locked) {
	return '<div class="msg user">' +
		`<button class="icon-btn msg-edit${locked ? " locked" : ""}" data-editmsg="${m.mid}" title="${locked ? "Erst spätere Änderungen rückgängig machen" : "Bearbeiten"}">${icon(locked ? "lock" : "pen")}</button>` +
		(m.content ? esc(m.content) : "") +
		(m.image ? `<img class="msg-img" src="${m.image}" alt="Anhang">` : "") +
		(m.textFile ? fileChipHtml(m) : "") +
		(m.pdfFile ? `<div class="file-chip"><span>${lead("file")}${esc(m.pdfFile.name)} · ${m.pdfFile.pages || "?"} Seiten</span></div>` : "") +
		"</div>";
}

// Lange geklebte Texte als .txt-Karte (Modell bekommt den Inhalt trotzdem als Kontext)
const fileChipHtml = (m) => `<div class="file-chip"><span>${lead("file")}${esc(m.textFile.name)} · ${m.textFile.size} Zeichen</span><button class="btn-sm" data-filedownload="${m.mid}">Herunterladen</button></div>`;

// Werkzeug-Karte je Tool-Aufruf („Hat … verwendet“)
const TOOL_LABELS = {
	inspect: "App-Daten gelesen", change: "Änderungen ausgeführt", view_heft_page: "Heftseite angesehen",
	read_page: "Seite gelesen", search_notes: "Notizen durchsucht", semantic_search: "Semantische Suche",
	create_page: "Seite erstellt", append_to_page: "Seite ergänzt", replace_page_content: "Seite überschrieben",
	create_flashcard: "Karteikarte erstellt", create_cloze_card: "Cloze-Karten erstellt", move_page: "Seite verschoben",
	list_pages: "Seiten aufgelistet", list_due_cards: "Fällige Karten",
	ask_choice: "Rückfrage gestellt", delete_page: "Seite gelöscht", delete_flashcard: "Karte gelöscht", delete_deck: "Stapel gelöscht",
	// 26. Juli: Karten-Verwaltung, Hefte und Werkzeuge zeigten bisher nur ihren rohen
	// Tool-Namen im Chip (z.B. „move_flashcards“) — jetzt alle mit Klartext-Beschriftung.
	create_flashcards: "Karteikarten erstellt", delete_flashcards: "Karten gelöscht", list_flashcards: "Karten durchgesehen",
	list_decks: "Stapel aufgelistet", create_deck: "Stapel angelegt", rename_deck: "Stapel umbenannt", move_deck: "Stapel verschoben",
	move_flashcards: "Karten verschoben", update_flashcard: "Karte überarbeitet", suspend_flashcards: "Karten pausiert",
	reset_card_progress: "Lernfortschritt zurückgesetzt", get_context: "Kontext geholt",
	write_to_heft: "Ins Heft geschrieben", get_heft_page_image: "Heftseite angesehen",
	search_chat_history: "Frühere Chats durchsucht", calculate: "Gerechnet", request_tools: "Werkzeuge freigeschaltet",
	search: "Notizen durchsucht", read_pages: "Seiten gelesen", create_pages: "Seiten erstellt",
	edit_page: "Seite bearbeitet", organize_pages: "Seiten organisiert", list_cards: "Karten durchgesehen",
	create_cards: "Karteikarten erstellt", edit_cards: "Karten bearbeitet", edit_deck: "Stapel bearbeitet",
	search_chats: "Frühere Chats durchsucht", organize_library: "Bibliothek sortiert", set_cover: "Cover gesetzt",
	wikipedia: "Wikipedia gelesen", wikidata: "Wikidata abgefragt", search_papers: "Fachartikel gesucht",
};
const toolChipHtml = (m) => `<div class="tool-chip${m.error ? " err" : ""}" title="Werkzeug: ${esc(m.name)}">${icon("gear")} ${esc(TOOL_LABELS[m.name] || m.name)}${m.detail ? ` <span class="tool-detail">· ${esc(m.detail)}</span>` : ""}${m.error ? " — Fehler" : ""}</div>`;

// Markup EINER fertigen Nachricht (der Live-Entwurf läuft getrennt)
function msgHtml(m, locked) {
	return m.role === "edit" ? editCardHtml(m)
		: m.role === "question" ? questionCardHtml(m)
		: m.role === "tool" ? toolChipHtml(m)
		: m.role === "thought" ? thinkBoxHtml({ text: m.reasoning, expanded: !!m.reasoningExpanded, live: false, label: "Gedankengang", toggleAttr: `data-reasoningtoggle="${m.mid}"` })
		: m.role === "assistant" ? assistantMsgHtml(m)
		: userMsgHtml(m, locked);
}

function chatLiveParts(historyList) {
	if (!S.aiBusy) return { think: "", rest: "" };
	// Maßgeblich ist der CHAT-TYP, nicht die Identität des Arrays: lädt man während einer
	// laufenden Antwort einen anderen Chat, ist S.sideChat ein NEUES Array — die
	// „Denkt nach“-Box verschwand dadurch mitten im Denken, obwohl die KI weiterlief.
	const type = historyList === S.chat ? "full" : "side";
	if ((S.aiActiveChatType || "side") !== type) return { think: "", rest: "" };
	const id = type === "full" ? S.currentChatId : S.sideChatId;
	if (S.aiActiveChatId !== id) return { think: "", rest: "" };
	const activeList = historyList;
	// Offene ask_choice-Karte IST der Wartezustand — keine zweite busy-Zeile. Nur die LETZTE
	// Nachricht zählt: Solange der Lauf wartet, steht seine Karte ganz unten. Eine verwaiste
	// Karte aus einem abgebrochenen Lauf weiter oben blendete sonst jede busy-Zeile aus.
	const last = activeList[activeList.length - 1];
	const waitingChoice = last?.role === "question" && !last.answered;
	// Think-Box UND Draft parallel — sonst wirkt geleaktes Reasoning wie die Antwort
	const think = S.aiThinkingDraft ? thinkingLiveHtml() : "";
	// Ein Antwortentwurf wird abschnittsweise gestreamt (streamDraft), sonst die Statuszeile.
	const draft = S.aiDraft || "";
	const rest = draft || S.aiThinkingDraft || waitingChoice ? "" : '<div class="msg assistant busy">' + esc(S.aiStatus || "…") + "</div>";
	return { think, rest, draft };
}

// PERF: Eine gestreamte Antwort wächst nur am Ende. Fertige Abschnitte werden EINMAL
// gerendert und bleiben stehen; pro Streaming-Schritt wird nur der letzte, noch wachsende
// Abschnitt neu geparst. Vorher lief alle 80 ms die GANZE Antwort durch Markdown,
// Sanitizer (der teuerste Teil), DOM-Ersatz, KaTeX und Highlighting — bei langen
// Antworten auf alten Geräten mehr Arbeit, als ein Frame hat. Die fertige Nachricht
// rendert danach wie bisher als Ganzes (msgHtml).
// Grenze = Zeilenanfang nach einer Leerzeile, an dem getrenntes Parsen dasselbe ergibt:
// nicht in Code-/Formelblock, nicht eingerückt, kein Listenpunkt (sonst würden lockere
// Listen oder Fortsetzungsabsätze zerrissen). Nur vollständige Zeilen zählen.
// Rohes HTML (<details> …) kann über Leerzeilen reichen, ein Linkverweis „[1]: url“ wirkt
// auf frühere Absätze zurück — dann -1: diese Antwort wie bisher am Stück rendern.
const SPLIT_UNSAFE = /^ {0,3}(?:<|\[[^\]]+\]:)/;
const LIST_START = /^(?:[-*+]|\d{1,9}[.)])(?:\s|$)/;
const FENCE_START = /^ {0,3}(`{3,}|~{3,})/;
function stableMdEnd(text, from) {
	let end = from, fence = "", math = false, blank = false;
	for (let pos = from, nl = text.indexOf("\n", pos); nl >= 0; pos = nl + 1, nl = text.indexOf("\n", pos)) {
		const line = text.slice(pos, nl);
		if (fence) {
			if (line.trimStart().startsWith(fence)) fence = "";
			continue;
		}
		if (!math && !line.trim()) { blank = true; continue; }
		if (!math && SPLIT_UNSAFE.test(line)) return -1;
		if (!math && blank && pos > from && !/^[ \t]/.test(line) && !LIST_START.test(line)) end = pos;
		blank = false;
		const f = !math && FENCE_START.exec(line);
		if (f) { fence = f[1]; continue; }
		// Formelblöcke ($$ … $$ bzw. \[ … \]) dürfen Leerzeilen enthalten
		if (line.split("$$").length % 2 === 0) math = !math;
		if (line.split("\\[").length !== line.split("\\]").length) math = !math;
	}
	return end;
}
function mdChunk(parent, src) {
	const wrap = document.createElement("div");
	wrap.style.display = "contents"; // kein eigener Kasten: Abstände wie aus einem Guss
	wrap.innerHTML = U.md(src);
	parent.append(wrap);
	U.renderMath(wrap);
	U.highlightCode(wrap);
	return wrap;
}
function streamDraft(host, draft) {
	let st = viewOf(host).stream;
	if (!st || !draft.startsWith(st.stable)) {
		host.innerHTML = '<div class="msg assistant busy"><div class="md"></div></div>';
		st = viewOf(host).stream = { md: host.querySelector(".md"), stable: "", tail: null, tailSrc: "", whole: false };
	}
	let end = st.whole ? 0 : stableMdEnd(draft, st.stable.length);
	if (end < 0) {
		st.md.replaceChildren();
		st.stable = ""; st.tail = null; st.whole = true; end = 0;
	}
	if (end > st.stable.length) {
		st.tail?.remove(); st.tail = null;
		mdChunk(st.md, draft.slice(st.stable.length, end));
		st.stable = draft.slice(0, end);
	}
	const tail = draft.slice(end);
	if (!st.tail || st.tailSrc !== tail) {
		const old = st.tail;
		st.tail = mdChunk(st.md, tail);
		st.tailSrc = tail;
		old?.remove();
	}
	st.text = draft;
}

// PERF-WURZEL: Der Verlauf wird nachrichtenweise abgeglichen. Vorher entschied EIN Hash über
// den ganzen Verlauf, ob das komplette Protokoll neu gebaut wird — jede fertige Nachricht,
// jedes Undo und jede beantwortete Rückfrage warf ALLE Blasen weg und ließ KaTeX/Highlighting
// über den ganzen Chat erneut laufen. Der Hash selbst lief zudem bei JEDEM Streaming-Frame über
// alle Felder aller Nachrichten (inkl. Bild-Data-URLs), zweimal (Panel + Vollbild).
// Jetzt: je Blase ein kurzer Kennwert aus genau den Werten, die ihr Aussehen bestimmen —
// konstanter Aufwand pro Nachricht, Neuaufbau nur dort, wo sich wirklich etwas geändert hat.
// Lange Texte gehen über Länge + Anfang + Ende ein (Bild-Data-URLs nie ganz).
const brief = (v) => { const s = v == null ? "" : String(v); return s.length > 128 ? s.length + s.slice(0, 64) + s.slice(-64) : s; };
const midOf = (m, i) => String(m.mid ?? "i" + i);
const rowKeyOf = (m, i, locked) => [
	midOf(m, i), m.role, brief(m.content), brief(m.reasoning), brief(m.image), brief(m.summary),
	m.undone ? 1 : 0, m.answered ? 1 : 0, m.answer || "", m.reasoningExpanded ? 1 : 0,
	m.error ? 1 : 0, m.detail || "", m.name || "", m.pageTitle || "",
	(m.textFile || m.pdfFile || {}).name || "", locked ? 1 : 0,
	// FIX: Das „Anpassen“-Menü hängt an S.refineOpenMid, nicht an der Nachricht — es floss nirgends
	// in den Vergleich ein. Der Klick blieb wirkungslos, bis zufällig etwas anderes neu baute.
	S.refineOpenMid === m.mid ? 1 : 0,
].join("");

const enhance = (nodes) => nodes.forEach((n) => { if (n.nodeType === Node.ELEMENT_NODE) { U.renderMath(n); U.highlightCode(n); } });
// Baut eine Blase und setzt sie vor `before` ein. Formel-/Code-Satz nur über diese Knoten.
function buildRow(m, locked, before) {
	const tpl = document.createElement("template");
	tpl.innerHTML = msgHtml(m, locked);
	const nodes = [...tpl.content.childNodes];
	before.before(tpl.content);
	enhance(nodes);
	return nodes;
}

// Gleicht die fertigen Nachrichten vor `end` an `list` an. Rückgabe: wurde etwas verändert?
function chatStaticPlan(log, list) {
	const rows = viewOf(log).chatRows || (viewOf(log).chatRows = []);
	// Ab dem letzten offenen Edit ist Bearbeiten gesperrt — einmal bestimmt statt pro Blase gesucht
	let lastOpenEdit = -1;
	for (let i = 0; i < list.length; i++) if (list[i].role === "edit" && !list[i].undone) lastOpenEdit = i;
	if (rows.length !== list.length) return { dirty: true, lastOpenEdit };
	for (let i = 0; i < list.length; i++) {
		const locked = i < lastOpenEdit;
		if (rows[i].mid !== midOf(list[i], i) || rows[i].key !== rowKeyOf(list[i], i, locked)) return { dirty: true, lastOpenEdit };
	}
	return { dirty: false, lastOpenEdit };
}

function syncChatStatic(log, list, end, lastOpenEdit) {
	const rows = viewOf(log).chatRows || (viewOf(log).chatRows = []);
	let dirty = false, i = 0;
	for (; i < rows.length && i < list.length; i++) {
		const locked = i < lastOpenEdit;
		const key = rowKeyOf(list[i], i, locked);
		if (rows[i].key === key) continue;
		// Andere Nachricht an dieser Stelle = Liste ab hier umgebaut: Rest verwerfen statt patchen
		if (rows[i].mid !== midOf(list[i], i)) break;
		const nodes = buildRow(list[i], locked, rows[i].nodes[0]);
		rows[i].nodes.forEach((n) => n.remove());
		rows[i] = { mid: midOf(list[i], i), key, nodes };
		dirty = true;
	}
	for (let k = rows.length - 1; k >= i; k--) { rows[k].nodes.forEach((n) => n.remove()); rows.pop(); dirty = true; }
	for (; i < list.length; i++) {
		const locked = i < lastOpenEdit;
		rows.push({ mid: midOf(list[i], i), key: rowKeyOf(list[i], i, locked), nodes: buildRow(list[i], locked, end) });
		dirty = true;
	}
	return dirty;
}

function renderChatLog(log, historyList) {
	// FIX (26. Juli): Scroll-Position VOR jeder DOM-Änderung merken. Beim Neuaufbau werden alle
	// fertigen Nachrichten entfernt und neu eingesetzt — dabei schrumpft scrollHeight kurz auf
	// (fast) 0 und der Browser klemmt scrollTop auf 0. Genau das war der Sprung nach oben,
	// sobald man eine Rückfrage/Löschbestätigung beantwortet hat (answered → neue Signatur →
	// Rebuild): der Chat stand plötzlich am Anfang und der Gedankengang schien verschwunden.
	// Zentral gelöst in util.js: U.scrollAnchor merkt Position UND "stand am Ende"
	// und zieht beides über die nächsten Frames nach (Bilder/LaTeX brauchen Frames).
	historyList ||= [];
	let staticEnd = viewOf(log).chatStaticEnd, live = viewOf(log).chatLive;
	// Fertige Nachrichten bleiben direkte Kinder (CSS/Event-Delegation); nur der
	// Live-Bereich bekommt einen unsichtbaren Container als Patch-Ziel
	if (!staticEnd || !live || staticEnd.parentNode !== log || live.parentNode !== log) {
		staticEnd = document.createComment("chat-static-end");
		live = document.createElement("div");
		live.className = "chat-live";
		live.style.display = "contents";
		log.replaceChildren(staticEnd, live);
		viewOf(log).chatStaticEnd = staticEnd;
		viewOf(log).chatLive = live;
		viewOf(log).chatRows = [];
	}
	// FIX: Live-Bereich nicht mehr pro Streaming-Delta per innerHTML ersetzen —
	// Klicks zwischen Mousedown/-up gingen verloren, die Think-Box ließ sich nie
	// aufklappen. Think und Draft getrennt patchen, Toggle bleibt stabil im DOM
	const liveParts = chatLiveParts(historyList);
	let thinkHost = viewOf(live).thinkHost, restHost = viewOf(live).restHost;
	if (!thinkHost || !restHost || thinkHost.parentNode !== live || restHost.parentNode !== live) {
		thinkHost = document.createElement("div");
		thinkHost.style.display = "contents";
		restHost = document.createElement("div");
		restHost.style.display = "contents";
		live.replaceChildren(thinkHost, restHost);
		viewOf(live).thinkHost = thinkHost;
		viewOf(live).restHost = restHost;
		viewOf(thinkHost).structure = null;
		viewOf(restHost).chatHtml = null;
	}
	const staticPlan = chatStaticPlan(log, historyList);
	const thinkStructure = liveParts.think ? "think:" + (S.thinkingLiveExpanded ? "1" : "0") : "";
	const currentThinkBody = thinkHost.querySelector(".think-body");
	const nextThinkText = liveParts.think ? (S.thinkingLiveExpanded ? S.aiThinkingDraft : U.lastLines(S.aiThinkingDraft, 2)) : "";
	const liveDirty = viewOf(thinkHost).structure !== thinkStructure
		|| (!!liveParts.think && currentThinkBody?.textContent !== nextThinkText)
		|| (liveParts.draft ? viewOf(restHost).stream?.text !== liveParts.draft : viewOf(restHost).chatHtml !== liveParts.rest);
	// Unveränderte Logs sind beim Tabwechsel der Normalfall. Dann keine
	// Layout-Messung und kein Scroll-Nachziehen über mehrere Animationsframes.
	if (!staticPlan.dirty && !liveDirty) return;
	const restoreScroll = U.scrollAnchor(log, { bottomPad: 160 });
	const wasNearBottom = restoreScroll.atBottom;
	if (staticPlan.dirty && syncChatStatic(log, historyList, staticEnd, staticPlan.lastOpenEdit) && !wasNearBottom) restoreScroll();
	if (viewOf(thinkHost).structure !== thinkStructure) {
		thinkHost.innerHTML = liveParts.think;
		viewOf(thinkHost).structure = thinkStructure;
	} else if (liveParts.think) {
		const body = thinkHost.querySelector(".think-body");
		const thinkText = S.thinkingLiveExpanded ? S.aiThinkingDraft : U.lastLines(S.aiThinkingDraft, 2);
		if (body && body.textContent !== thinkText) {
			body.textContent = thinkText;
			if (S.thinkingLiveExpanded) body.scrollTop = body.scrollHeight; // am neuesten Gedanken bleiben
		}
	}
	if (liveParts.draft) {
		streamDraft(restHost, liveParts.draft);
		viewOf(restHost).chatHtml = null;
	} else if (viewOf(restHost).chatHtml !== liveParts.rest) {
		viewOf(restHost).stream = null;
		restHost.innerHTML = liveParts.rest;
		viewOf(restHost).chatHtml = liveParts.rest;
		U.renderMath(restHost);
		U.highlightCode(restHost);
	}
	// Ans Ende folgen — außer der Nutzer hat hochgescrollt, um nachzulesen. Maßgeblich ist
	// die Position VOR dem Rebuild (danach wäre sie durch das Neu-Einsetzen verfälscht).
	if (wasNearBottom || !viewOf(log).chatAutoScrolled) { log.scrollTop = log.scrollHeight; viewOf(log).chatAutoScrolled = true; }
	else restoreScroll();
}

// Rückfrage-Karte (ask_choice): Frage + Options-Zeilen, nach Klick nur die Antwort
function questionCardHtml(m) {
	if (m.answered) {
		return `<div class="msg assistant question-card answered"><div class="q-label">Rückfrage</div><div class="q-text">${esc(m.question)}</div><div class="q-picked"><span class="q-check">✓</span> <b>${esc(m.answer)}</b></div></div>`;
	}
	const opts = Array.isArray(m.options) ? m.options : [];
	return `<div class="msg assistant question-card pending" data-qmid="${esc(m.mid)}"><div class="q-label">Rückfrage</div><div class="q-text">${esc(m.question)}</div><div class="q-options">` +
		opts.map((o, i) => `<button type="button" class="tonal btn-sm q-opt" data-answerq="${esc(m.mid)}" data-answeridx="${i}"><span class="q-opt-label">${esc(o)}</span></button>`).join("") + "</div></div>";
}

// Seitenkontext ist einfach ein weiterer Anhang-Chip: gleiches Markup, gleiche Klassen
// und dasselbe ✕ wie Bild/PDF/Textdatei. „Entfernt“ hält nur, bis die Seite neu
// geöffnet wird (tabs.js setzt S.sideContextOff zurück) — nichts wird gespeichert.
// EIN Bauplan für beide Composer: ai.js schickt die geöffnete Seite seit dem 27. Juli in
// JEDEM Chat mit, angezeigt wurde das aber nur im Seitenpanel — im Vollbild-Chat sah man
// nie, dass Kontext mitgeht (Roadmap-Bug „Seitenkontext wird visuell nicht mitgeschickt“).
function contextChipHtml() {
	const pg = S.currentPageId ? S.pages[S.currentPageId] : null;
	// Im Karteikarten-Bereich schickt ai.js bewusst KEINEN Seitenkontext — ein Chip wäre gelogen.
	if (!pg || S.view === "anki" || S.sideContextOff === pg.id) return "";
	// Gleiche Auflösung wie in ai.js: Heft direkt offen ODER via HEFT.activeId eingebettet.
	// Sonst zeigte der Chip 📄 + Titel der Elternseite, obwohl eine Heft-Seite als Bild reist.
	const heft = pg.kind === "heft" ? pg : (HEFT.activeId ? S.pages[HEFT.activeId] : null);
	const isHeft = !!(heft && heft.kind === "heft");
	const title = (isHeft ? heft.title : pg.title) || "Unbenannte Seite";
	// FIX: Der Chip behauptete immer „wird mitgesendet“, obwohl ai.js den Seitentext kappt.
	// Bei langen Seiten wirkte es dadurch, als würde Kontext verschluckt. Jetzt steht dort,
	// wie viel wirklich mitging (ai.js legt das nach jeder Anfrage in S.pageCtxInfo ab).
	const info = S.pageCtxInfo && S.pageCtxInfo.id === pg.id ? S.pageCtxInfo : null;
	const k = (n) => (n >= 1000 ? Math.round(n / 1000) + "k" : String(n));
	const meta = isHeft
		? "Heft · Seite " + ((HEFT.activeIndex || 0) + 1) + " wird als Bild mitgesendet"
		: info && info.sent < info.total
			? "Seitenkontext · Anfang mitgesendet (" + k(info.sent) + " von " + k(info.total) + " Zeichen) — Rest auf Nachfrage"
			: "Seitenkontext · wird mitgesendet";
	return `<span class="chip-ico">${icon(isHeft ? "notebook" : "file")}</span><span class="chip-body"><b>${esc(title)}</b><small>${esc(meta)}</small></span><button class="chip-x" data-removecontext="1" title="Seitenkontext entfernen">✕</button>`;
}

function renderSideContextChip() {
	const chip = $("sideContextChip");
	if (!chip) return;
	const html = contextChipHtml();
	chip.hidden = !html;
	chip.innerHTML = html;
}

// Verlauf-Dropdown im Seitenchat — bewusst KEINE eigene Chat-Liste: dieselbe
// CHATS.load()-Quelle wie die Sidebar, nur als kleines Menü am Uhr-Knopf. Die Auswahl
// führt den alten Chat IM PANEL weiter (data-sidechat, app.js).
function renderChatHistMenu() {
	const m = $("chatHistMenu");
	if (!m) return;
	m.hidden = !S.chatHistOpen;
	if (!S.chatHistOpen) return;
	const list = CHATS.load();
	m.innerHTML = UI.menuItems(list.length
		? [{ heading: "Letzte Chats" }, ...list.map((c) => ({ label: c.title || "Chat", icon: "chat", hint: U.fmtDate(c.updated || c.created), active: c.id === S.sideChatId ? true : undefined, attrs: { "data-sidechat": c.id } }))]
		: [{ note: "Noch keine gespeicherten Chats." }]);
	POPOVERS.position($("btnChatHist"), m, { align: "end", gap: 6 });
	if (!viewOf(m).wired) { // einmalig: Klick daneben schließt das Menü
		viewOf(m).wired = true;
		document.addEventListener("click", (e) => {
			const t = e.target instanceof Element ? e.target : null;
			if (!S.chatHistOpen || (t && (m.contains(t) || t.closest("#btnChatHist")))) return;
			S.chatHistOpen = false;
			m.hidden = true;
		});
	}
}

function renderChat() {
	renderSideContextChip();
	// Der Vollbild-Chat zeigt den Seitenkontext im eigenen Chip — sonst blieb er nach ✕ stehen
	renderPendingChip("full");
	renderChatHistMenu();
	const log = $("chatLog");
	if (log) renderChatLog(log, S.sideChat);
}

// Ganze Chat-Ansicht statt nur des Logs behalten: Header, Composer, Entwurf und
// Nachrichten sind eine Einheit. Maximal sechs geparkte DOM-Bäume begrenzen RAM.
const CHATVIEW_CACHE = new Map(); // chatId → .chat-full-wrap
function cacheChatView(wrap) {
	if (!wrap) return;
	const key = String(wrap.dataset.chatid || "");
	CHATVIEW_CACHE.delete(key);
	CHATVIEW_CACHE.set(key, wrap);
	for (const oldKey of CHATVIEW_CACHE.keys()) {
		if (CHATVIEW_CACHE.size <= 6) break;
		CHATVIEW_CACHE.delete(oldKey);
	}
}
function parkFullChat(main, keepKey) {
	const wrap = main.querySelector(":scope > .chat-full-wrap");
	if (!wrap || wrap.dataset.chatid === keepKey) return;
	wrap.remove();
	cacheChatView(wrap);
}
function takeChatView(key) {
	const wrap = CHATVIEW_CACHE.get(key);
	if (!wrap) return null;
	CHATVIEW_CACHE.delete(key);
	return wrap;
}

// Vollbild-Chat im Hauptbereich — gleiche Bausteine wie das Seitenpanel.
// FIX: bestehendes Chat-Fenster WIEDERVERWENDEN statt pro Hintergrund-Render neu
// bauen — sonst riss ein frisches #mainChatLog die Ansicht per Auto-Scroll nach
// unten und getippter Text im Eingabefeld ging verloren
function renderFullChat(main) {
	const s = S.currentChatId ? CHATS.load().find((x) => x.id === S.currentChatId) : null;
	const title = (s && s.title) || "Neuer Chat";
	const empty = !S.chat.length;
	const chatKey = String(S.currentChatId || "");
	parkFullChat(main, chatKey);
	let oldWrap = main.querySelector(":scope > .chat-full-wrap");
	if (!oldWrap) {
		oldWrap = takeChatView(chatKey);
		if (oldWrap) main.replaceChildren(oldWrap);
	}
	if (oldWrap && oldWrap.dataset.chatid === String(S.currentChatId || "")) {
		const h1 = oldWrap.querySelector(".chat-full-head h1");
		const wantTitle = "✦ " + title;
		if (h1 && h1.textContent !== wantTitle) h1.textContent = wantTitle;
		renderMainChatLog();
		renderPendingChip("full");
		return;
	}
	main.innerHTML =
		`<div class="chat-full-wrap${empty ? " is-empty" : ""}" data-chatid="${esc(String(S.currentChatId || ""))}">` +
			'<div class="chat-full-head"><button type="button" class="chip ai-status-chip" id="aiStatusChipFull" title="KI-Status" data-aistatus="1"></button>' +
			`<h1>✦ ${esc(title)}</h1></div>` +
			(empty ? chatStartHtml() : "") +
			'<div id="mainChatLog" class="chat-log-full"></div>' +
			'<form id="mainChatForm" class="composer chat-form-full"><div id="mainPendingChip" hidden></div>' +
				'<div class="composer-body"><textarea id="mainChatInput" rows="1" placeholder="Frag deinen KI-Coach…"></textarea></div>' +
				'<div class="composer-actions"><div class="composer-actions-left">' +
					'<button type="button" id="btnAttachFull" class="icon-btn composer-tool" title="Fotos und Dateien hinzufügen" aria-label="Anhängen">' + icon("plus") + '</button>' +
					'<button type="button" id="btnModelChipFull" class="icon-btn composer-tool" title="Modell wählen"></button>' +
				'</div><button id="mainChatSubmit" class="composer-send" type="submit" title="Senden" aria-label="Senden" disabled>' + icon("arrow-up") + '</button></div>' +
				'<div id="modelMenuFull" class="menu model-menu" role="menu" hidden></div></form>' +
			(empty ? chatSuggestsHtml() : "") + "</div>";
	renderMainChatLog();
	renderPendingChip("full");
	BUS.emit("ui:render-status-dot");
}

function renderMainChatLog() {
	const log = $("mainChatLog");
	if (!log) return;
	// Erste Nachricht: Begrüßung und Vorschläge weichen dem Verlauf
	const wrap = log.parentElement;
	if (S.chat.length && wrap.classList.contains("is-empty")) {
		wrap.classList.remove("is-empty");
		wrap.querySelector(".chat-start")?.remove();
		wrap.querySelector(".chat-suggests")?.remove();
	}
	renderChatLog(log, S.chat);
}

// EINE "Gedankengang"-Box für live UND finalisiert (gleiche Struktur/Optik)
function thinkBoxHtml(opts) {
	const expanded = !!opts.expanded;
	const text = String(opts.text || "").trim();
	const words = text ? text.split(/\s+/).filter(Boolean).length : 0;
	let label = opts.label || "Gedankengang";
	if (!opts.live && words > 0) {
		label += ` (${words} Wörter)`;
	}
	return `<div class="think-box${opts.live ? " live" : ""}${expanded ? " expanded" : opts.live ? " peek" : ""}">` +
		`<button type="button" class="think-toggle" ${opts.toggleAttr} aria-expanded="${expanded ? "true" : "false"}">` +
			`<span class="think-icon">${icon("bulb")}</span><span class="think-label">${esc(label)}</span><span class="think-chevron">${icon("chevron-right")}</span></button>` +
		`<div class="think-body-wrap"><div class="think-body">${esc(text || "…denkt nach…")}</div></div></div>`;
}

// Live: Mini-Vorschau mit den letzten 2 Zeilen, ausklappbar
const thinkingLiveHtml = () => thinkBoxHtml({
	text: S.thinkingLiveExpanded ? S.aiThinkingDraft : U.lastLines(S.aiThinkingDraft, 2),
	expanded: !!S.thinkingLiveExpanded, live: true, label: "Gedankengang…", toggleAttr: 'id="btnThinkLive"',
});

function assistantMsgHtml(m) {
	const think = m.reasoning ? thinkBoxHtml({ text: m.reasoning, expanded: !!m.reasoningExpanded, live: false, label: "Gedankengang", toggleAttr: `data-reasoningtoggle="${m.mid}"` }) : "";
	const refine = S.refineOpenMid === m.mid
		? UI.menu([
			{ heading: "Antwort anpassen" },
			{ label: "Länger", icon: "arrow-up", attrs: { "data-refine": m.mid, "data-mode": "longer" } },
			{ label: "Gleich lang, neu formuliert", icon: "arrows-h", attrs: { "data-refine": m.mid, "data-mode": "same" } },
			{ label: "Kürzer", icon: "arrow-down", attrs: { "data-refine": m.mid, "data-mode": "shorter" } },
		], { cls: "refine-menu" })
		: "";
	return think + '<div class="msg assistant"><div class="md">' + U.md(m.content) + "</div>" +
		`<div class="msg-tools"><button class="quiet btn-sm msg-tool-btn" data-copymsg="${m.mid}" title="Antwort in die Zwischenablage kopieren">${lead("copy")}Kopieren</button>` +
		`<button class="quiet btn-sm msg-tool-btn" data-refinetoggle="${m.mid}" title="Antwort anpassen">${lead("sparkles")}Anpassen</button>${refine}</div></div>`;
}

function editCardHtml(m) {
	if (m.undo) return `<div class="edit-card${m.undone ? " undone" : ""}"><div class="edit-title">${esc(m.summary || "KI-Änderungen")}</div>` +
		`<div class="edit-actions-row"><span class="edit-subtitle">${m.undone ? "Rückgängig gemacht" : "Atomar gespeichert"}</span>` +
		`<button class="icon-btn edit-undo" data-undo="${m.mid}" ${m.undone ? "disabled" : ""} title="Gesamte KI-Aktion rückgängig machen" aria-label="Rückgängig">${icon("undo")}</button></div></div>`;
	const title = m.pageTitle || "Unbenannt";
	const label = m.created ? "Hat erstellt" : "Hat geändert";
	const pgIco = pageIcon({ icon: m.after?.icon || S.pages[m.pageId]?.icon }, "file", "i-lead");
	return `<div class="edit-card${m.undone ? " undone" : ""}"><div class="edit-title">${esc(m.summary || (label + " " + title))}</div>` +
		`<div class="edit-actions-row"><button class="tonal btn-sm" data-difftoggle="${m.mid}">Änderungen anzeigen</button>` +
		`<button class="icon-btn edit-undo" data-undo="${m.mid}" ${m.undone ? "disabled" : ""} title="Rückgängig machen" aria-label="Rückgängig">${icon("undo")}</button></div>` +
		`<div class="edit-subtitle">${label}</div><div class="edit-files-list"><div class="edit-file-item">${pgIco}${esc(title)}</div></div></div>`;
}

// Seitenartige Diff-Vorschau: grün/rot markierte Blöcke statt Code-Diff
function changePageBodyHtml(beforeContent, afterContent) {
	const before = String(beforeContent || ""), after = String(afterContent || "");
	if (!before && after) return '<div class="change-page-body md highlight-page-add">' + U.md(after) + "</div>";
	if (!after && before) return '<div class="change-page-body md highlight-page-del">' + U.md(before) + "</div>";
	const diff = JSON.parse(CORE.diffLines(before, after));
	if (!diff.length) return '<div class="change-page-body md">' + U.md(after) + "</div>";
	const chunks = [];
	let buf = [], kind = "same";
	const flush = () => {
		if (!buf.length) return;
		chunks.push(`<div class="change-block ${kind} md">` + U.md(buf.join("\n")) + "</div>");
		buf = [];
	};
	diff.forEach((d) => {
		const t = d.type === "add" || d.type === "del" ? d.type : "same";
		if (t !== kind) { flush(); kind = t; }
		buf.push(d.text);
	});
	flush();
	return '<div class="change-page-body">' + chunks.join("") + "</div>";
}

function openChangePreview(m) {
	const o = U.takeOverlay();
	if (!o || !m) return;
	const before = m.before || {}, after = m.after || {};
	const title = after.title || m.pageTitle || before.title || "Unbenannte Seite";
	const pgIco = pageIcon({ icon: after.icon || S.pages[m.pageId]?.icon }, "file");
	o.hidden = false;
	o.classList.add("change-overlay");
	o.innerHTML =
		'<div class="change-page-flyout" role="dialog" aria-label="Änderungsvorschau">' +
			UI.iconButton("x", "Schließen", { cls: "modal-x", id: "btnCloseOverlay" }) +
			`<div class="change-page-toolbar"><span class="change-page-badge">${m.created ? "Neu" : "Geändert"} · KI</span>` +
			`<span class="hint">${m.created ? "Seite erstellt" : "Seite geändert"}</span><span class="spacer"></span>` +
			`<button type="button" class="btn-sm" data-undo="${m.mid}" ${m.undone ? "disabled" : ""}>${lead("undo")}Rückgängig</button>` +
			(m.pageId ? `<button type="button" class="btn-sm quiet" data-openchangepage="${esc(m.pageId)}">Seite öffnen</button>` : "") + "</div>" +
			`<article class="change-page-sheet"><div class="change-page-heading"><span class="change-page-icon">${pgIco}</span><h1 class="change-page-title">${esc(title)}</h1></div>` +
			changePageBodyHtml(before.content, after.content) + "</article>" +
			'<div class="change-page-legend"><span class="leg add">+ hinzugefügt</span><span class="leg del">− entfernt</span><span class="leg same">unverändert</span></div></div>';
	const sheet = o.querySelector(".change-page-sheet");
	if (sheet) { U.renderMath(sheet); U.highlightCode(sheet); BUS.emit("ui:hydrate-images", sheet); }
	// „Seite öffnen“: Vorschau schließen und navigieren. Den Hintergrund-Klick erledigt popovers.js.
	o.querySelector("[data-openchangepage]")?.addEventListener("click", (e) => {
		const id = e.currentTarget.dataset.openchangepage;
		U.closeOverlay();
		TABS.openPage(id);
	});
}

function renderPendingChip(type) {
	const chip = $(type === "full" ? "mainPendingChip" : "pendingChip");
	if (!chip) return;
	let html = "";
	if (S.pendingAttachmentTarget === type) {
		// EIN Markup für alle Anhang-Arten (Bild/Text/PDF): Icon · Titel · Meta · ✕
		const att = (ico, name, meta, btnAttr) =>
			`<span class="chip-ico">${ico}</span><span class="chip-body"><b>${esc(name)}</b><small>${esc(meta)}</small></span><button class="chip-x" ${btnAttr} title="Anhang entfernen">✕</button>`;
		if (S.pendingImage) html = att(`<img src="${S.pendingImage}" alt="">`, "Bild", "wird mitgesendet", 'data-removeattachment="1"');
		else if (S.pendingTextFile) html = att(icon("file"), S.pendingTextFile.name, S.pendingTextFile.size + " Zeichen · wird als Datei angehängt", 'id="btnRemoveTextFile"');
		else if (S.pendingPdf) html = att(icon("file"), S.pendingPdf.name, (S.pendingPdf.pages || "?") + " Seiten · wird als PDF-Kontext angehängt", 'id="btnRemovePdf"');
	}
	// Der Vollbild-Chat hat kein eigenes Kontext-Element (das 📄-Chip lebte nur im Panel) —
	// er hängt hier mit dran. Zwei Chips gleichzeitig: jeder in seiner eigenen Hülle, damit
	// die Anhang-Optik unverändert bleibt.
	const ctx = type === "full" ? contextChipHtml() : "";
	if (ctx && html) {
		chip.hidden = false;
		chip.classList.remove("attach-chip");
		chip.innerHTML = `<div class="attach-chip">${ctx}</div><div class="attach-chip">${html}</div>`;
		return;
	}
	const single = html || ctx;
	chip.hidden = !single;
	chip.classList.toggle("attach-chip", !!single);
	chip.innerHTML = single;
}

export { renderChat, parkFullChat, renderFullChat, renderMainChatLog, openChangePreview, renderPendingChip };

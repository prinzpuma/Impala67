"use strict";

// Wissensgraph als Landkarte in zwei Ansichten: „Themen“ (Fach → Thema → Unterthema aus der Analyse in
// graph-analysis.js, mit Lernstand) und „Seiten“ (Ordner und Erwähnungen). Der Kern ordnet die Karte an
// (core/impala-karte), graph-map.js zeichnet sie; hier liegen Kopfzeile, Suche, Legende und Details.
import { STATE, S } from "./state.js";
import { AI } from "./ai.js";
import { TABS } from "./tabs.js";
import { U } from "./util.js";
import { icon } from "./icons.js";
import { CORE } from "./rust-core.js";
import { createGraphMap } from "./graph-map.js";
import { analyseCards, graphAnalysisGap, graphIsStale, storedGraph } from "./graph-analysis.js";

const esc = (s) => U.esc(String(s ?? ""));

const KINDS = {
	fragile: "Auffrischen", building: "Im Aufbau", mastered: "Gelernt", discover: "Noch nicht gelernt", gap: "Lernlücke",
	note: "Notiz", heft: "Heft",
};
const LEGEND = {
	topics: [["fragile", "Auffrischen"], ["building", "Im Aufbau"], ["mastered", "Gelernt"], ["discover", "Neu"], ["gap", "Lücke"]],
	pages: [["note", "Notizen"], ["heft", "Hefte"]],
};
// Reihenfolge in Listen: was als Nächstes dran ist, steht oben
const RANK = ["fragile", "discover", "building", "gap", "mastered", "note", "heft"];

export const GRAPH = (() => {
	let overlay = null, view = null, map = null;
	let mode = "topics", filter = null, query = "";
	let picked = null;        // { node } | { region } als ID, damit die Auswahl eine neue Karte übersteht
	let linking = null;       // { from, prereq }: der nächste Tipp wählt das Ziel
	let editing = false, synth = null, analysing = false, status = null;

	const $ = (sel) => overlay.querySelector(sel);
	const nodeIndex = (id) => map.nodes.findIndex((n) => n.id === id);
	const regionIndex = (id) => map.regions.findIndex((r) => r.id === id);
	const percent = (v) => Math.round(v * 100) + "%";
	const count = (n, one, many) => n + " " + (n === 1 ? one : many);
	const mark = (kind) => `<i class="graph-mark is-${kind}"></i>`;
	const narrow = () => overlay.clientWidth < 760;

	// ---- Karte --------------------------------------------------------------------------------------

	function load(keep = false) {
		map = mode === "topics" ? STATE.topicMap() : STATE.pageMap();
		view.show(map, keep);
		if (!map || (picked?.node && nodeIndex(picked.node) < 0) || (picked?.region && regionIndex(picked.region) < 0)) picked = null;
		render();
	}

	function pick(next, fly = false) {
		if (linking && next?.node) { finishLink(next.node); return; }
		if (next?.node !== picked?.node) { editing = false; synth = null; }
		picked = next;
		render();
		if (!next || !fly) return;
		if (next.node) view.toNode(nodeIndex(next.node));
		else view.toRegion(regionIndex(next.region));
	}

	function onTap(hit) {
		if (!hit) { if (!linking) pick(null); return; }
		if (hit.node != null) pick({ node: map.nodes[hit.node].id }, narrow());
		else if (!linking) pick({ region: map.regions[hit.region].id }, true);
	}

	// ---- Oberfläche ---------------------------------------------------------------------------------

	function render() {
		if (!overlay) return;
		overlay.querySelectorAll("[data-view]").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.view === mode)));
		$("[data-graph-analyse]").hidden = mode !== "topics" || !map;
		$(".graph-empty").hidden = !!map;
		$(".graph-empty").innerHTML = map ? "" : emptyHtml();
		$(".graph-zoom").hidden = !map;
		$(".graph-legend").innerHTML = map ? legendHtml() : "";
		$(".graph-next").innerHTML = nextHtml();
		$(".graph-panel").innerHTML = panelHtml();
		$(".graph-panel").hidden = !picked;
		overlay.classList.toggle("has-panel", !!picked);
		renderStatus();
		if (!map) return;
		view.select({ node: picked?.node ? nodeIndex(picked.node) : -1, region: picked?.region ? regionIndex(picked.region) : -1 });
		applyFilter();
	}

	const emptyHtml = () => (mode === "topics"
		? `<h2>Baue deine Themenlandkarte</h2><p>Die KI ordnet deine Karteikarten in Fächer und Themen. Jedes Fach wird eine Insel, und was du lernst, färbt sich ein.</p><button type="button" class="primary" data-graph-analyse>Jetzt analysieren</button>`
		: `<h2>Noch keine Seiten</h2><p>Lege eine Notiz oder ein Heft an, dann erscheint die Seite hier.</p>`);

	function legendHtml() {
		const counts = {};
		for (const n of map.nodes) counts[n.kind] = (counts[n.kind] || 0) + 1;
		return LEGEND[mode].filter(([kind]) => counts[kind]).map(([kind, label]) =>
			`<button type="button" data-kind="${kind}" aria-pressed="${filter === kind}">${mark(kind)}<span>${label}</span><small>${counts[kind]}</small></button>`).join("");
	}

	function nextHtml() {
		const next = map?.next != null ? map.nodes[map.next] : null;
		if (!next || picked || linking) return "";
		return `<button type="button" data-node="${esc(next.id)}"><span class="graph-pin">${icon("pin")}</span><span><small>Als Nächstes</small><b>${esc(next.title)}</b></span><em>${next.due ? next.due + " fällig" : KINDS[next.kind]}</em></button>`;
	}

	const nodeRow = (n) => `<button type="button" class="graph-row" data-node="${esc(n.id)}">${mark(n.kind)}<span>${esc(n.title)}</span>${n.due ? `<small>${n.due} fällig</small>` : ""}</button>`;
	const nodeList = (title, nodes) => (nodes.length ? `<h3>${title}</h3><div class="graph-rows">${nodes.map(nodeRow).join("")}</div>` : "");
	const byNeed = (nodes) => [...nodes].sort((a, b) => b.due - a.due || RANK.indexOf(a.kind) - RANK.indexOf(b.kind));
	const linked = (i, kind, from, to) => map.edges.filter((e) => e.kind === kind && e[from] === i).map((e) => map.nodes[e[to]]);

	function crumb(...regions) {
		return regions.filter((r) => r?.name).map((r) => `<button type="button" class="text-link" data-region="${esc(r.id)}">${esc(r.name)}</button>`).join("<span>›</span>");
	}

	function panelHtml() {
		if (!picked) return "";
		const i = picked.node ? nodeIndex(picked.node) : regionIndex(picked.region);
		const [path, body] = picked.region ? regionHtml(i) : mode === "topics" ? skillHtml(i) : pageHtml(i);
		return `<header><nav>${path}</nav><button type="button" class="icon-btn" data-graph-unpick aria-label="Details schließen">${icon("x")}</button></header>${body}`;
	}

	const meter = (value, color) => `<div class="graph-meter" style="--value:${percent(value)};--tone:${color}"></div>`;

	function regionHtml(i) {
		const r = map.regions[i], island = r.parent == null;
		const nodes = map.nodes.filter((n) => n.area === i || n.island === i);
		const due = nodes.reduce((sum, n) => sum + n.due, 0);
		let html = `<h2>${esc(r.name)}</h2>`;
		if (mode === "topics") html += meter(r.value, `var(--fach-${r.color})`) + `<p>${percent(r.value)} sitzt${due ? ` · ${due} fällig` : ""} · ${count(r.count, "Unterthema", "Unterthemen")}</p>`;
		else html += `<p>${count(r.count, "Seite", "Seiten")}</p>`;
		const areas = island ? map.regions.filter((a) => a.parent === i && a.name) : [];
		if (areas.length > 1 || (areas.length && mode === "pages")) {
			html += `<h3>${mode === "topics" ? "Themen" : "Ordner"}</h3><div class="graph-rows">` + areas.map((a) => `<button type="button" class="graph-row" data-region="${esc(a.id)}"><span>${esc(a.name)}</span><small>${mode === "topics" ? percent(a.value) : a.count}</small></button>`).join("") + "</div>";
		}
		if (!island || areas.length < 2) html += nodeList(mode === "topics" ? "Unterthemen" : "Seiten", mode === "topics" ? byNeed(nodes) : nodes);
		return [island ? "" : crumb(map.regions[r.parent]), html];
	}

	function skillHtml(i) {
		const n = map.nodes[i], before = linked(i, "prereq", "b", "a"), after = linked(i, "prereq", "a", "b");
		const related = [...linked(i, "bridge", "a", "b"), ...linked(i, "bridge", "b", "a")];
		let html = `<h2>${esc(n.title)}</h2>` + (n.description ? `<p>${esc(n.description)}</p>` : "");
		html += `<div class="graph-state">${mark(n.kind)}<b>${KINDS[n.kind]}</b>${n.rated ? `<span>${percent(n.value)}</span>` : ""}</div>`;
		if (n.kind === "gap") html += `<p>Dazu hast du noch keine Karte.</p>`;
		else {
			html += meter(n.value, `var(--graph-tone-${n.kind})`) + `<p>${n.due ? n.due + " fällig · " : ""}${n.rated} von ${count(n.cards, "Karte", "Karten")} gelernt</p>`;
			html += `<button type="button" class="primary" data-graph-learn>Stapel „${esc(STATE.deckLabel(n.deck))}“ lernen</button>`;
		}
		html += nodeList("Voraussetzungen", before) + nodeList("Baut darauf auf", after) + nodeList("Verwandt", related);
		if (synth?.busy) html += `<p class="graph-synth">Verbindungsfrage wird erstellt …</p>`;
		else if (synth) html += `<div class="graph-synth"><b>${esc(synth.frage || synth.error)}</b>${synth.antwort ? `<p>${esc(synth.antwort)}</p>` : ""}${synth.frage ? `<button type="button" class="btn-sm" data-graph-keep-synth ${synth.saved ? "disabled" : ""}>${synth.saved ? "Als Karte gespeichert" : "Als Karte speichern"}</button>` : ""}</div>`;
		else if (related.length && n.kind !== "gap") html += `<button type="button" class="tonal" data-graph-synth="${esc(related[0].id)}">Frage zu „${esc(related[0].title)}“ erstellen</button>`;
		html += editing ? editHtml(n) : `<button type="button" class="quiet graph-edit-open" data-graph-edit>${icon("pen")}Bearbeiten</button>`;
		return [crumb(map.regions[n.island], map.regions[n.area]), html];
	}

	function editHtml(n) {
		const g = storedGraph(), subject = (id) => g.subjects.find((s) => s.id === id)?.name || "";
		const options = g.topics.map((t) => `<option value="${esc(t.id)}"${t.id === map.regions[n.area].id ? " selected" : ""}>${esc(subject(t.subjectId) + " › " + t.name)}</option>`).join("");
		return `<h3>Bearbeiten</h3><form class="graph-edit"><label>Name<input name="title" maxlength="60" value="${esc(n.title)}"></label><label>Thema<select name="topic">${options}</select></label>` +
			`<button type="submit" class="primary">Speichern</button><div><button type="button" class="btn-sm" data-graph-link="prereq">Ist Voraussetzung für …</button><button type="button" class="btn-sm" data-graph-link="bridge">Verwandt mit …</button></div></form>`;
	}

	function pageHtml(i) {
		const n = map.nodes[i], area = map.regions[n.area];
		const html = `<h2>${esc(n.title)}</h2><button type="button" class="primary" data-graph-open>${n.kind === "heft" ? "Heft" : "Seite"} öffnen</button>` +
			nodeList("Erwähnt", linked(i, "mention", "a", "b")) + nodeList("Erwähnt in", linked(i, "mention", "b", "a"));
		return [crumb(map.regions[n.island], area), html];
	}

	// ---- Suche --------------------------------------------------------------------------------------

	// Ohne Eingabe das Verzeichnis der Inseln, sonst passende Regionen und Orte
	function results() {
		if (!map) return [];
		const q = query.trim().toLowerCase();
		const regions = map.regions.filter((r) => r.name && (q ? r.name.toLowerCase().includes(q) : r.parent == null));
		const nodes = q ? map.nodes.filter((n) => matches(n, q)) : [];
		return [
			...regions.slice(0, q ? 4 : 60).map((r) => `<button type="button" class="graph-row" data-region="${esc(r.id)}"><i class="graph-isle" style="background:var(--fach-${r.color})"></i><span>${esc(r.name)}</span><small>${mode === "topics" ? percent(r.value) : r.count}</small></button>`),
			...nodes.slice(0, 12).map(nodeRow),
		];
	}
	const matches = (n, q) => (n.title + " " + n.description).toLowerCase().includes(q);

	function applyFilter() {
		const q = query.trim().toLowerCase();
		view.setFilter(!filter && !q ? null : (n) => (!filter || n.kind === filter) && (!q || matches(n, q)));
	}

	function renderResults(open) {
		const box = $(".graph-results"), rows = open ? results() : [];
		box.hidden = !open || !map;
		box.innerHTML = rows.join("") || "<p>Nichts gefunden</p>";
	}

	function closeSearch() {
		$(".graph-search input").value = query = "";
		$(".graph-search input").blur();
		renderResults(false);
		applyFilter();
	}

	// ---- Meldungen ----------------------------------------------------------------------------------

	function setStatus(title, text = "", { busy = false, action = "" } = {}) {
		status = title ? { title, text, busy, action } : null;
		renderStatus();
	}
	function renderStatus() {
		if (!overlay) return;
		const box = $(".graph-status");
		box.hidden = !status;
		box.classList.toggle("busy", !!status?.busy);
		box.innerHTML = status ? `<div><b>${esc(status.title)}</b>${status.text ? `<span>${esc(status.text)}</span>` : ""}</div>${status.action}${status.busy ? "" : `<button type="button" class="icon-btn" data-graph-status-close aria-label="Meldung schließen">${icon("x")}</button>`}` : "";
	}
	const again = (label) => `<button type="button" class="btn-sm" data-graph-analyse>${label}</button>`;

	// ---- Aktionen -----------------------------------------------------------------------------------

	async function analyse() {
		if (analysing) return;
		const gap = graphAnalysisGap();
		if (gap) { setStatus(...gap); return; }
		analysing = true;
		try {
			const done = await analyseCards((title, text) => setStatus(title, text, { busy: true }));
			setStatus("Landkarte aktualisiert", `${count(done.skills, "Unterthema", "Unterthemen")} aus ${done.cards} Karten${done.gaps ? `, ${count(done.gaps, "mögliche Lücke", "mögliche Lücken")}` : ""}.`);
			if (overlay && mode === "topics") { picked = null; load(); }
		} catch (error) {
			setStatus("Analyse fehlgeschlagen", error?.message || error, { action: again("Erneut versuchen") });
		} finally { analysing = false; }
	}

	async function storeGraph(next) {
		await STATE.dispatch("settingsSet", { knowledgeGraph: next });
		if (overlay && mode === "topics") load(true);
	}

	async function saveSkill(form) {
		const next = CORE.graphSaveSkill(storedGraph(), picked.node, form.title.value, form.topic.value, U.now());
		if (!next) return;
		editing = false;
		await storeGraph(next);
		if (overlay && picked?.node) view.toNode(nodeIndex(picked.node));
	}

	function startLink(prereq) {
		linking = { from: picked.node, prereq };
		picked = null;
		setStatus("Ziel antippen", prereq ? "Wofür ist das die Voraussetzung?" : "Womit ist das verwandt?");
		render();
	}

	async function finishLink(target) {
		const { from, prereq } = linking;
		if (target === from) return;
		const next = CORE.graphLink(storedGraph(), from, target, prereq, U.now());
		linking = null;
		if (!next) { setStatus("Verbindung nicht möglich", "Die beiden setzen sich sonst gegenseitig voraus."); picked = { node: from }; render(); return; }
		setStatus(null);
		picked = { node: target };
		await storeGraph(next);
	}

	function learn() {
		const deck = map.nodes[nodeIndex(picked.node)].deck;
		S.ankiDeck = deck === "Standard" ? null : deck;
		S.ankiTab = "study"; S.ankiFeyn = false;
		S.reviewCardId = null; S.reviewShowBack = false;
		close(); TABS.openView("anki");
	}

	async function synthesize(otherId) {
		const id = picked.node, title = map.nodes[nodeIndex(id)].title, other = map.nodes[nodeIndex(otherId)].title;
		synth = { busy: true };
		render();
		let result;
		try {
			const spec = CORE.graphSynthPrompt(title, other);
			result = CORE.graphParseSynth(await AI.complete(spec.prompt, spec.system));
			if (!result.frage) throw new Error("Die KI hat keine Frage geliefert.");
		} catch (error) { result = { error: "Fehlgeschlagen: " + (error?.message || error) }; }
		if (!overlay || picked?.node !== id) return;
		synth = result;
		render();
	}

	async function keepSynth() {
		const kept = synth;
		try {
			await STATE.dispatch("cardCreate", { id: U.uid(), front: "🧩 " + kept.frage, back: kept.antwort, deck: "Synthese" });
			kept.saved = true;
		} catch (error) { setStatus("Speichern fehlgeschlagen", error?.message || error); }
		render();
	}

	function onClick(event) {
		const target = event.target.closest?.("button");
		if (!target) return;
		const d = target.dataset;
		if (d.graphClose !== undefined) close();
		else if (d.graphAnalyse !== undefined) analyse();
		else if (d.view) { if (d.view !== mode) { mode = d.view; filter = picked = linking = null; closeSearch(); setStatus(null); load(); } }
		else if (d.kind) { filter = filter === d.kind ? null : d.kind; $(".graph-legend").innerHTML = legendHtml(); applyFilter(); }
		else if (d.zoom) d.zoom === "fit" ? view.whole() : view.zoom(d.zoom === "in" ? 1.5 : 1 / 1.5);
		else if (d.graphUnpick !== undefined) pick(null);
		else if (d.graphStatusClose !== undefined) { linking = null; setStatus(null); render(); }
		else if (d.node || d.region) { if (!linking || d.node) { closeSearch(); pick(d.node ? { node: d.node } : { region: d.region }, true); } }
		else if (d.graphOpen !== undefined) { const id = picked.node; close(); TABS.openPage(id); }
		else if (d.graphLearn !== undefined) learn();
		else if (d.graphEdit !== undefined) { editing = true; render(); $(".graph-edit input").focus(); }
		else if (d.graphLink) startLink(d.graphLink === "prereq");
		else if (d.graphSynth) synthesize(d.graphSynth);
		else if (d.graphKeepSynth !== undefined) keepSynth();
	}

	function onKey(event) {
		if (!overlay || event.key !== "Escape") return;
		event.stopPropagation();
		if (!$(".graph-results").hidden) closeSearch();
		else if (linking) { linking = null; setStatus(null); render(); }
		else if (picked) pick(null);
		else close();
	}

	// ---- Öffnen und Schließen -------------------------------------------------------------------------

	// Ränder, die Kopfzeile, Leiste unten und Details verdecken
	function insets() {
		const small = narrow(), panel = picked && !$(".graph-panel").hidden;
		return {
			top: (small ? 128 : 76) + (status ? 48 : 0), left: 24,
			right: panel && !small ? 372 : 24,
			bottom: small ? (panel ? overlay.clientHeight * 0.48 : 132) : 84,
		};
	}

	function open() {
		close();
		overlay = document.createElement("div");
		overlay.className = "graph-overlay";
		overlay.setAttribute("role", "dialog");
		overlay.setAttribute("aria-label", "Wissensgraph");
		overlay.innerHTML =
			`<canvas aria-label="Landkarte; einzelne Orte erreichst du über die Suche" role="img"></canvas>` +
			`<header class="graph-head"><div class="graph-title"><h1>Wissensgraph</h1><nav class="seg" aria-label="Ansicht"><button type="button" data-view="topics">Themen</button><button type="button" data-view="pages">Seiten</button></nav></div><div class="graph-tools">` +
			`<div class="graph-find"><label class="search-field graph-search">${icon("search")}<input type="search" placeholder="Auf der Karte suchen" aria-label="Auf der Karte suchen" autocomplete="off"></label><div class="graph-results" hidden></div></div>` +
			`<button type="button" class="icon-btn" data-graph-analyse title="Neu analysieren" aria-label="Neu analysieren">${icon("sync")}</button><button type="button" class="icon-btn" data-graph-close title="Schließen" aria-label="Schließen">${icon("x")}</button></div></header>` +
			`<div class="graph-status" role="status" hidden></div><section class="graph-empty" hidden></section>` +
			`<div class="graph-legend" role="group" aria-label="Nach Lernstand hervorheben"></div><div class="graph-next"></div>` +
			`<div class="graph-zoom"><button type="button" class="icon-btn" data-zoom="in" aria-label="Vergrößern">${icon("plus")}</button><button type="button" class="icon-btn" data-zoom="out" aria-label="Verkleinern">${icon("minus")}</button><button type="button" class="icon-btn" data-zoom="fit" title="Ganze Karte" aria-label="Ganze Karte">${icon("expand")}</button></div>` +
			`<aside class="graph-panel" hidden></aside>`;
		document.body.append(overlay);
		view = createGraphMap($("canvas"), { insets, onTap });
		overlay.addEventListener("click", onClick);
		overlay.addEventListener("submit", (event) => { event.preventDefault(); saveSkill(event.target.elements); });
		const input = $(".graph-search input");
		input.addEventListener("focus", () => renderResults(true));
		input.addEventListener("input", () => { query = input.value; renderResults(true); applyFilter(); });
		input.addEventListener("keydown", (event) => { if (event.key === "Enter") $(".graph-results button")?.click(); });
		$("canvas").addEventListener("pointerdown", () => { if (!$(".graph-results").hidden) { input.blur(); renderResults(false); } });
		if (graphIsStale()) setStatus("Neue Lerninhalte", "Die Landkarte kennt sie noch nicht.", { action: again("Neu analysieren") });
		load();
	}

	function close() {
		view?.destroy();
		overlay?.remove();
		overlay = view = map = picked = linking = filter = synth = status = null;
		query = ""; mode = "topics"; editing = false;
	}

	document.addEventListener("click", (event) => { if (event.target.closest?.("#btnGraph")) { event.preventDefault(); open(); } }, true);
	document.addEventListener("keydown", onKey);

	return { open, close };
})();

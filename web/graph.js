"use strict";

import { S, STATE } from "./state.js";
import { SRS } from "./srs.js";
import { AI } from "./ai.js";
import { DB } from "./db.js";
import { vectorModelKey } from "./embedding.js";
import { TABS } from "./tabs.js";
import { U } from "./util.js";
import { icon } from "./icons.js";
import { CORE } from "./rust-core.js";

// Kompakter Wissensgraph: Embeddings ordnen Karten, das LLM benennt die
// resultierenden Skills. Fachliche Daten synchronisieren über settingsSet;
// die großen, jederzeit erneuerbaren Vektoren bleiben lokal in IndexedDB.
export const GRAPH = (() => {
	const VERSION = 5;
	const OLD_KEY = "impala67GraphKI";
	const VECTOR_PREFIX = "graph-card:";
	let overlay = null;
	let selectedId = null;
	let mode = "explore";
	let query = "";
	let pendingLink = null;
	let resizeObserver = null;
	let analysing = false;

	const activeCards = () => STATE.activeCards().filter((c) => c && String(c.front || "").trim());
	const graph = () => S.settings.knowledgeGraph && S.settings.knowledgeGraph.v === VERSION ? S.settings.knowledgeGraph : null;
	// Der gespeicherte Graph behält seine Zuordnungen, damit Wiederherstellen ohne
	// Neuanalyse funktioniert. Für die Anzeige werden archivierte Karten und dadurch
	// leere Skills/Verbindungen nur als Projektion ausgeblendet.
	function visibleGraph() {
		const stored = graph();
		if (!stored) return null;
		const skills = (stored.skills || []).map((skill) => ({
			...skill,
			cardIds: (skill.cardIds || []).filter((id) => {
				const card = S.cards[id];
				return card && !card.trashed && !STATE.isCardArchived(card);
			}),
		})).filter((skill) => skill.gap || skill.cardIds.length);
		const skillIds = new Set(skills.map((skill) => skill.id));
		const normalizedSkills = skills.map((skill) => ({
			...skill,
			prereqIds: (skill.prereqIds || []).filter((id) => skillIds.has(id)),
		}));
		const topicIds = new Set(normalizedSkills.map((skill) => skill.topicId));
		const subjectIds = new Set(normalizedSkills.map((skill) => skill.subjectId));
		return {
			...stored,
			skills: normalizedSkills,
			topics: (stored.topics || []).filter((topic) => topicIds.has(topic.id)),
			subjects: (stored.subjects || []).filter((subject) => subjectIds.has(subject.id)),
			bridges: (stored.bridges || []).filter((edge) => skillIds.has(edge.a) && skillIds.has(edge.b)),
		};
	}
	const deckName = (card) => String(card.deck || "Standard").trim() || "Standard";
	const cardText = (card) => (String(card.front || "") + " — " + String(card.back || "")).replace(/\s+/g, " ").trim().slice(0, 600);
	const toGraphCard = (c) => ({ id: c.id, deck: deckName(c), front: String(c.front || ""), back: String(c.back || ""), pageId: c.pageId || null });
	const hash = (text) => CORE.graphHash(String(text));

	const fingerprint = (cards = activeCards()) => CORE.graphFingerprint(cards.map(toGraphCard), true);
	const isStale = (g = graph()) => !!g && (g.sourceFingerprint !== fingerprint() || g.model !== vectorModelKey(S.settings.embedModel));
	const skillById = (g, id) => (g && g.skills || []).find((skill) => skill.id === id) || null;

	// Erinnerungswahrscheinlichkeit jetzt (null bei neuen Karten).
	const retrievability = (card) => SRS.retrievability(card?.srs) ?? null;

	function mastery(skill) {
		if (skill.gap) return { cards: 0, rated: 0, due: 0, value: 0, state: "gap" };
		const cards = (skill.cardIds || []).map((id) => S.cards[id]).filter((c) => c && !c.trashed && !STATE.isCardArchived(c));
		const rated = cards.map((card) => ({ card, r: retrievability(card) })).filter((x) => x.r != null);
		const due = rated.filter((x) => new Date(x.card.srs.due).getTime() <= Date.now()).length;
		const value = rated.length ? rated.reduce((sum, x) => sum + x.r, 0) / rated.length : 0;
		let state = "discover";
		if (rated.length) state = due || value < .7 ? "fragile" : "building";
		if (rated.length >= 3 && !due && value >= .85) state = "mastered";
		return { cards: cards.length, rated: rated.length, due, value, state };
	}

	const stateLabel = (m) => ({ gap: "Lernlücke", discover: "Noch nicht gelernt", building: "Im Aufbau", fragile: "Auffrischen", mastered: "Gelernt" })[m.state];

	function setStatus(html, busy = false) {
		const box = overlay && overlay.querySelector(".graph-status");
		if (!box) return;
		box.hidden = !html;
		box.innerHTML = html || "";
		box.classList.toggle("busy", busy);
	}

	async function vectorsFor(cards) {
		const all = await DB.allVecs();
		const provider = S.settings.embedProviderId || "";
		const model = vectorModelKey(S.settings.embedModel);
		const out = new Map();
		const stale = [];
		const activeIds = new Set(cards.map((card) => card.id));
		await Promise.all(Object.keys(all).filter((key) => key.startsWith(VECTOR_PREFIX) && !activeIds.has(key.slice(VECTOR_PREFIX.length))).map((key) => DB.delVec(key)));
		for (const card of cards) {
			const text = cardText(card), contentHash = hash(text);
			const rec = all[VECTOR_PREFIX + card.id];
			if (rec && rec.kind === "knowledge-card" && rec.model === model && rec.provider === provider && rec.hash === contentHash && rec.vec) {
				out.set(card.id, rec.vec instanceof Float32Array ? rec.vec : Float32Array.from(rec.vec));
			} else stale.push({ card, text, contentHash });
		}
		for (let at = 0; at < stale.length; at += 64) {
			const batch = stale.slice(at, at + 64);
			setStatus("<b>Analysiere Karten</b><span>Embeddings " + Math.min(at + batch.length, stale.length) + " / " + stale.length + "</span>", true);
			const vecs = await AI.embed(batch.map((x) => x.text));
			await Promise.all(batch.map((item, i) => {
				const vec = Float32Array.from(vecs[i]);
				out.set(item.card.id, vec);
				return DB.putVec(VECTOR_PREFIX + item.card.id, { kind: "knowledge-card", model, provider, hash: item.contentHash, vec });
			}));
		}
		return out;
	}

	async function taxonomyFor(graphCards) {
		const spec = CORE.graphTaxonomyPrompt(graphCards);
		setStatus("<b>Erkenne Fächer und Themen</b><span>Stapel sind nur Hinweise – die KI baut eine allgemeine Taxonomie.</span>", true);
		let list;
		try {
			const raw = await AI.complete(spec.prompt, spec.system);
			list = CORE.graphParseTaxonomy(raw, spec.decks);
		} catch (error) {
			console.warn("Graph-Taxonomie: KI-Antwort unbrauchbar, lokale Einordnung wird verwendet.", error);
			list = spec.decks.map((deck) => CORE.graphFallbackTaxonomy(deck));
		}
		return new Map(list.map((item) => [item.deck, item]));
	}

	function clusterInWorker(cards, vectors, taxonomy) {
		return new Promise((resolve, reject) => {
			const worker = new Worker(new URL("./graph-worker.js", import.meta.url), { type: "module" });
			const timer = setTimeout(() => { worker.terminate(); reject(new Error("Clustering dauerte zu lange.")); }, 120000);
			worker.onmessage = (event) => {
				clearTimeout(timer); worker.terminate();
				if (!event.data || !event.data.ok) reject(new Error(event.data && event.data.error || "Clustering fehlgeschlagen."));
				else resolve(event.data.groups || []);
			};
			worker.onerror = (event) => { clearTimeout(timer); worker.terminate(); reject(new Error(event.message || "Clustering fehlgeschlagen.")); };
			const groups = new Map();
			for (const card of cards) {
				const tax = taxonomy.get(deckName(card)) || CORE.graphFallbackTaxonomy(deckName(card));
				const key = tax.subject + "\u0000" + tax.topic;
				if (!groups.has(key)) groups.set(key, { key, subject: tax.subject, topic: tax.topic, items: [] });
				groups.get(key).items.push({ id: card.id, vec: vectors.get(card.id) });
			}
			worker.postMessage({ groups: [...groups.values()] });
		});
	}

	async function nameClusters(group, graphCards, old, used) {
		const clusters = group.clusters.map((c) => ({ ids: c.ids, center: c.center ? Array.from(c.center) : null }));
		const plan = CORE.graphPlanClusters(group.subject, group.topic, clusters, graphCards, old, [...used]);
		for (const id of plan.used) used.add(id);
		let raw = null;
		if (plan.prompt) {
			setStatus("<b>Strukturiere „" + U.esc(group.subject) + " › " + U.esc(group.topic) + "“</b><span>Die KI benennt " + group.clusters.length + " Unterthemen.</span>", true);
			raw = await AI.complete(plan.prompt.prompt, plan.prompt.system);
		}
		return CORE.graphApplyClusters(group.subject, group.topic, clusters, plan.matchedIds, graphCards, raw, old);
	}

	async function analyse() {
		if (analysing) return;
		if (!S.settings.embedModel) {
			setStatus('<b>Embedding-Modell fehlt</b><span>Für große Sammlungen bitte unter Einstellungen → KI ein Embedding-Modell auswählen.</span>');
			return;
		}
		const cards = activeCards();
		if (cards.length < 4) { setStatus("<b>Noch zu wenig Lernstoff</b><span>Mindestens vier Karteikarten werden benötigt.</span>"); return; }
		analysing = true;
		try {
			const graphCards = cards.map(toGraphCard);
			const vectors = await vectorsFor(cards);
			const taxonomy = await taxonomyFor(graphCards);
			setStatus("<b>Ordne Wissen</b><span>Lokales Clustering läuft außerhalb der Oberfläche.</span>", true);
			const groups = await clusterInWorker(cards, vectors, taxonomy);
			const old = S.settings.knowledgeGraph || null;
			const used = new Set();
			const drafts = [];
			for (const group of groups) drafts.push(...await nameClusters(group, graphCards, old, used));
			const next = CORE.graphFinalize(
				groups.map((group) => group.subject),
				drafts,
				old,
				U.now(),
				vectorModelKey(S.settings.embedModel),
				CORE.graphFingerprint(graphCards, true),
			);
			await STATE.dispatch("settingsSet", { knowledgeGraph: next });
			selectedId = null;
			setStatus("<b>Themenlandkarte aktualisiert</b><span>" + next.skills.filter((skill) => !skill.gap).length + " gelernte Unterthemen · " + next.skills.filter((skill) => skill.gap).length + " mögliche Lücken · " + cards.length + " Karten.</span>");
			render();
		} catch (error) {
			setStatus("<b>Analyse fehlgeschlagen</b><span>" + U.esc(String(error && error.message || error)) + "</span><button type=\"button\" class=\"btn-sm\" data-graph-analyse>Erneut versuchen</button>");
		} finally { analysing = false; }
	}

	function levelOf(skill, g, seen = new Set()) {
		if (seen.has(skill.id)) return 0;
		seen.add(skill.id);
		const parents = (skill.prereqIds || []).map((id) => skillById(g, id)).filter(Boolean);
		return parents.length ? 1 + Math.max(...parents.map((parent) => levelOf(parent, g, new Set(seen)))) : 0;
	}

	function recommendation(g) {
		return (g.skills || []).map((skill) => ({ skill, m: mastery(skill) })).sort((a, b) => {
			const score = (x) => x.m.due * 100 + (x.m.state === "fragile" ? 40 : 0) + (x.m.state === "discover" ? 15 : 0) + (1 - x.m.value) * 10;
			return score(b) - score(a);
		})[0] || null;
	}

	function nodeHtml(skill, g, recommended) {
		const m = mastery(skill), selected = skill.id === selectedId;
		const subject = (g.subjects || []).find((item) => item.id === skill.subjectId);
		const topic = (g.topics || []).find((item) => item.id === skill.topicId);
		const dim = query && ![skill.title, skill.description, subject && subject.name, topic && topic.name].join(" ").toLowerCase().includes(query.toLowerCase());
		return '<button type="button" class="graph-skill state-' + m.state + (selected ? " selected" : "") + (dim ? " dim" : "") + '" data-skill="' + U.esc(skill.id) + '" data-level="' + levelOf(skill, g) + '" style="--progress:' + Math.round(m.value * 100) + '%">' +
			'<span class="graph-skill-ring"></span><span class="graph-skill-copy"><b>' + U.esc(skill.title) + '</b><small>' + stateLabel(m) + (skill.gap ? " · keine Karten" : " · " + m.cards + " Karten") + '</small></span>' +
			(recommended && recommended.skill.id === skill.id ? '<span class="graph-next">Nächster Schritt</span>' : "") + '</button>';
	}

	function lanesHtml(g) {
		const rec = mode === "learn" ? recommendation(g) : null;
		return (g.subjects || []).map((subject) => {
			const skills = g.skills.filter((skill) => skill.subjectId === subject.id);
			const topicHtml = (g.topics || []).filter((topic) => topic.subjectId === subject.id).map((topic) => {
				const topicSkills = skills.filter((skill) => skill.topicId === topic.id);
				if (!topicSkills.length) return "";
				const levels = new Map();
				for (const skill of topicSkills) { const level = levelOf(skill, g); if (!levels.has(level)) levels.set(level, []); levels.get(level).push(skill); }
				const rows = [...levels.entries()].sort((a, b) => b[0] - a[0]).map(([level, list]) => '<div class="graph-level" data-level="' + level + '">' + list.map((skill) => nodeHtml(skill, g, rec)).join("") + '</div>').join("");
				const value = Math.round(topicSkills.reduce((sum, skill) => sum + mastery(skill).value, 0) / topicSkills.length * 100);
				return '<section class="graph-topic"><header><b>' + U.esc(topic.name) + '</b><span>' + value + '%</span></header><div class="graph-levels">' + rows + '</div></section>';
			}).join("");
			const avg = skills.length ? Math.round(skills.reduce((sum, skill) => sum + mastery(skill).value, 0) / skills.length * 100) : 0;
			return '<section class="graph-lane" data-subject="' + U.esc(subject.id) + '"><header><span>' + U.esc(subject.name) + '</span><small>' + avg + '%</small></header><div class="graph-topics">' + topicHtml + '</div></section>';
		}).join("");
	}

	function inspectorHtml(g) {
		const skill = skillById(g, selectedId);
		if (!skill) return '<div class="graph-inspector-empty"><b>Unterthema auswählen</b><span>Tippe auf einen Knoten, um Lernstand und fachliche Verbindungen zu sehen.</span></div>';
		const m = mastery(skill);
		const subject = g.subjects.find((item) => item.id === skill.subjectId);
		const topic = (g.topics || []).find((item) => item.id === skill.topicId);
		const prereqs = (skill.prereqIds || []).map((id) => skillById(g, id)).filter(Boolean);
		const related = (g.bridges || []).filter((edge) => edge.a === skill.id || edge.b === skill.id).map((edge) => ({ edge, skill: skillById(g, edge.a === skill.id ? edge.b : edge.a) })).filter((x) => x.skill);
		let html = '<div class="graph-inspector-head"><span>' + U.esc(subject && subject.name || "") + (topic ? " › " + U.esc(topic.name) : "") + '</span><button type="button" class="icon-btn" data-graph-inspector-close aria-label="Details schließen">' + icon("x") + '</button></div>' +
			'<h2>' + U.esc(skill.title) + '</h2><p>' + U.esc(skill.description || "Aus deinen Karten abgeleitetes Unterthema.") + '</p>' +
			'<div class="graph-mastery"><div><b>' + Math.round(m.value * 100) + '%</b><span>' + stateLabel(m) + '</span></div><div><b>' + m.due + '</b><span>jetzt fällig</span></div><div><b>' + m.rated + '/' + m.cards + '</b><span>bewertet</span></div></div>' +
			(skill.gap ? '<div class="graph-gap-note">Noch keine Karte deckt dieses Unterthema ab.</div>' : '<button type="button" class="primary graph-learn" data-graph-learn="' + U.esc(skill.id) + '">Zugehörige Karten lernen</button>');
		if (prereqs.length) html += '<h3>Voraussetzungen</h3><div class="graph-relations">' + prereqs.map((item) => '<button type="button" class="btn-sm" data-skill="' + U.esc(item.id) + '">' + U.esc(item.title) + '</button>').join("") + '</div>';
		if (related.length) html += '<h3>Verwandte Unterthemen</h3><div class="graph-relations">' + related.map((item) => '<button type="button" class="btn-sm" data-skill="' + U.esc(item.skill.id) + '">' + U.esc(item.skill.title) + '</button>').join("") + '</div><button type="button" class="tonal graph-synth" data-graph-synth="' + U.esc(skill.id) + '">Verbindung als Synthese-Frage</button>';
		if (mode === "edit") {
			html += '<div class="graph-edit"><h3>Bearbeiten</h3><label>Name<input data-graph-title value="' + U.esc(skill.title) + '"></label>' +
				'<label>Fach › Thema<select data-graph-topic>' + (g.topics || []).map((item) => { const owner = g.subjects.find((subject2) => subject2.id === item.subjectId); return '<option value="' + U.esc(item.id) + '"' + (item.id === skill.topicId ? " selected" : "") + '>' + U.esc((owner && owner.name || "") + " › " + item.name) + '</option>'; }).join("") + '</select></label>' +
				'<button type="button" class="primary" data-graph-save="' + U.esc(skill.id) + '">Änderungen speichern</button>' +
				'<div class="graph-edit-links"><button type="button" class="btn-sm" data-graph-link="bridge">Unterthemen verbinden</button><button type="button" class="btn-sm" data-graph-link="prereq">Als Voraussetzung verbinden</button></div></div>';
		}
		return html;
	}

	function render() {
		if (!overlay) return;
		const g = visibleGraph();
		const stage = overlay.querySelector(".graph-stage");
		const inspector = overlay.querySelector(".graph-inspector");
		if (!g || !g.skills || !g.skills.length) {
			stage.innerHTML = '<div class="graph-empty"><span>' + icon("graph") + '</span><h2>Baue deine Themenlandkarte</h2><p>Die KI ordnet deine Karten in Fächer, Teilgebiete und verknüpfte Unterthemen.</p><button type="button" class="primary" data-graph-analyse>Jetzt analysieren</button></div>';
			inspector.innerHTML = "";
			return;
		}
		stage.innerHTML = '<svg class="graph-lines" aria-hidden="true"></svg><div class="graph-lanes">' + lanesHtml(g) + '</div>';
		inspector.innerHTML = inspectorHtml(g);
		overlay.classList.toggle("inspector-open", !!selectedId);
		requestAnimationFrame(drawLines);
	}

	function drawLines() {
		const g = visibleGraph(), stage = overlay && overlay.querySelector(".graph-stage"), svg = stage && stage.querySelector(".graph-lines");
		if (!g || !svg) return;
		const base = stage.getBoundingClientRect();
		const scrollLeft = stage.scrollLeft, scrollTop = stage.scrollTop;
		const nodeCache = new Map();
		const getRect = (id) => {
			if (nodeCache.has(id)) return nodeCache.get(id);
			const el = stage.querySelector('[data-skill="' + CSS.escape(id) + '"]');
			const rect = el ? el.getBoundingClientRect() : null;
			nodeCache.set(id, rect);
			return rect;
		};
		const path = (a, b, cls) => {
			const ar = getRect(a), br = getRect(b); if (!ar || !br) return "";
			const x1 = ar.left + ar.width / 2 - base.left + scrollLeft, y1 = ar.top + ar.height / 2 - base.top + scrollTop;
			const x2 = br.left + br.width / 2 - base.left + scrollLeft, y2 = br.top + br.height / 2 - base.top + scrollTop;
			const mid = (y1 + y2) / 2;
			return '<path class="' + cls + '" d="M' + x1 + ' ' + y1 + ' C' + x1 + ' ' + mid + ',' + x2 + ' ' + mid + ',' + x2 + ' ' + y2 + '"></path>';
		};
		let html = "";
		for (const skill of g.skills) for (const parent of skill.prereqIds || []) html += path(parent, skill.id, "prereq");
		for (const edge of g.bridges || []) if (mode === "learn" || selectedId === edge.a || selectedId === edge.b) html += path(edge.a, edge.b, "bridge" + (edge.gap ? " gap" : ""));
		svg.setAttribute("width", Math.max(stage.scrollWidth, stage.clientWidth));
		svg.setAttribute("height", Math.max(stage.scrollHeight, stage.clientHeight));
		svg.innerHTML = html;
	}

	async function saveSkill(id) {
		const g = structuredClone(graph()), skill = skillById(g, id);
		if (!skill) return;
		const title = String((overlay.querySelector("[data-graph-title]") || {}).value || "").trim();
		const topicIdValue = String((overlay.querySelector("[data-graph-topic]") || {}).value || "");
		if (title) { skill.title = title.slice(0, 60); skill.customTitle = true; }
		const topic = (g.topics || []).find((item) => item.id === topicIdValue);
		if (topic && (skill.topicId !== topic.id || skill.subjectId !== topic.subjectId)) {
			skill.topicId = topic.id; skill.subjectId = topic.subjectId;
			skill.customTopic = true; skill.customSubject = true;
		}
		g.updated = U.now();
		await STATE.dispatch("settingsSet", { knowledgeGraph: g });
		render();
		U.toast("Skill gespeichert", "success");
	}

	async function completeLink(targetId) {
		if (!pendingLink || pendingLink.from === targetId) return;
		const g = structuredClone(graph()), from = skillById(g, pendingLink.from), target = skillById(g, targetId);
		if (!from || !target) return;
		if (pendingLink.type === "prereq") {
			target.prereqIds = [...new Set([...(target.prereqIds || []), from.id])];
			target.manualPrereqIds = [...new Set([...(target.manualPrereqIds || []), from.id])];
		} else {
			const key = [from.id, target.id].sort().join("|");
			if (!(g.bridges || []).some((edge) => [edge.a, edge.b].sort().join("|") === key)) g.bridges.push({ id: "bridge:" + hash(key), a: from.id, b: target.id, manual: true, score: 1 });
		}
		pendingLink = null; g.updated = U.now();
		await STATE.dispatch("settingsSet", { knowledgeGraph: g });
		selectedId = targetId; setStatus("<b>Verbindung gespeichert</b>"); render();
	}

	function learnSkill(id) {
		const g = visibleGraph(), skill = skillById(g, id);
		if (!skill) return;
		const counts = new Map();
		for (const cardId of skill.cardIds || []) {
			const card = S.cards[cardId]; if (!card || card.trashed || STATE.isCardArchived(card)) continue;
			const deck = deckName(card); counts.set(deck, (counts.get(deck) || 0) + 1);
		}
		const deck = [...counts].sort((a, b) => b[1] - a[1])[0]?.[0] || null;
		S.ankiDeck = deck === "Standard" ? null : deck;
		S.ankiTab = "study"; S.ankiMix = false; S.ankiFeyn = false;
		S.reviewCardId = null; S.reviewShowBack = false;
		close(); TABS.openPage("anki:main");
	}

	async function synthesize(id) {
		const g = visibleGraph(), skill = skillById(g, id);
		const edge = (g.bridges || []).find((item) => item.a === id || item.b === id);
		const other = edge && skillById(g, edge.a === id ? edge.b : edge.a);
		if (!skill || !other) return;
		setStatus("<b>Erzeuge Synthese-Frage</b><span>„" + U.esc(skill.title) + "“ × „" + U.esc(other.title) + "“</span>", true);
		try {
			const spec = CORE.graphSynthPrompt(skill.title, other.title);
			const raw = await AI.complete(spec.prompt, spec.system);
			const result = CORE.graphParseSynth(raw);
			setStatus('<b>' + U.esc(result.frage || "Synthese-Frage") + '</b><span>' + U.esc(result.antwort || "") + '</span><button type="button" class="btn-sm" data-graph-save-synth data-front="' + U.esc(result.frage || "") + '" data-back="' + U.esc(result.antwort || "") + '">Als Karte speichern</button>');
		} catch (error) { setStatus("<b>Synthese fehlgeschlagen</b><span>" + U.esc(String(error && error.message || error)) + "</span>"); }
	}

	function onClick(event) {
		const target = event.target.closest && event.target.closest("button, [data-mode]");
		if (!target) return;
		if (target.dataset.graphClose !== undefined) { close(); return; }
		if (target.dataset.graphAnalyse !== undefined) { analyse(); return; }
		if (target.dataset.mode) { mode = target.dataset.mode; pendingLink = null; overlay.querySelectorAll("[data-mode]").forEach((button) => button.classList.toggle("active", button.dataset.mode === mode)); render(); return; }
		if (target.dataset.graphInspectorClose !== undefined) { selectedId = null; render(); return; }
		if (target.dataset.skill) {
			if (pendingLink) { completeLink(target.dataset.skill); return; }
			selectedId = target.dataset.skill; render(); return;
		}
		if (target.dataset.graphLearn) { learnSkill(target.dataset.graphLearn); return; }
		if (target.dataset.graphSave) { saveSkill(target.dataset.graphSave); return; }
		if (target.dataset.graphLink) { pendingLink = { from: selectedId, type: target.dataset.graphLink }; setStatus("<b>Ziel auswählen</b><span>Tippe jetzt auf den Skill, den du verbinden möchtest.</span>"); return; }
		if (target.dataset.graphSynth) { synthesize(target.dataset.graphSynth); return; }
		if (target.dataset.graphSaveSynth !== undefined) {
			STATE.dispatch("cardCreate", { id: U.uid(), front: "🧩 " + target.dataset.front, back: target.dataset.back, deck: "Synthese" })
				.then(() => setStatus("<b>Synthese-Karte gespeichert</b>"))
				.catch((error) => setStatus("<b>Speichern fehlgeschlagen</b><span>" + U.esc(String(error && error.message || error)) + "</span>"));
		}
	}

	function open() {
		close();
		overlay = document.createElement("div");
		overlay.className = "graph-overlay";
		overlay.innerHTML = '<header class="graph-head"><div class="graph-brand"><span>' + icon("graph") + '</span><div><h1>Wissensgraph</h1><small>Deine Themenlandkarte</small></div></div>' +
			'<nav class="seg graph-modes" aria-label="Graph-Modus"><button type="button" data-mode="explore" class="active">Erkunden</button><button type="button" data-mode="learn">Lernen</button><button type="button" data-mode="edit">Bearbeiten</button></nav>' +
			'<div class="graph-actions"><label class="search-field graph-search">' + icon("search") + '<input type="search" placeholder="Unterthemen suchen" autocomplete="off"></label><button type="button" class="icon-btn" data-graph-analyse title="Analyse aktualisieren" aria-label="Analyse aktualisieren">' + icon("sync") + '</button><button type="button" class="icon-btn" data-graph-close aria-label="Schließen">' + icon("x") + '</button></div></header>' +
			'<div class="graph-status" hidden></div><main class="graph-shell"><div class="graph-stage"></div><aside class="graph-inspector"></aside></main>';
		document.body.appendChild(overlay);
		overlay.addEventListener("click", onClick);
		overlay.querySelector(".graph-search input").addEventListener("input", (event) => { query = event.target.value || ""; render(); });
		overlay.querySelector(".graph-stage").addEventListener("scroll", () => requestAnimationFrame(drawLines), { passive: true });
		resizeObserver = new ResizeObserver(() => requestAnimationFrame(drawLines));
		resizeObserver.observe(overlay.querySelector(".graph-stage"));
		const g = graph();
		if (g && isStale(g)) setStatus('<b>Neue Lerninhalte erkannt</b><span>Die Themenlandkarte kann kontrolliert aktualisiert werden.</span><button type="button" class="btn-sm" data-graph-analyse>Jetzt aktualisieren</button>');
		else if (!g) {
			const old = U.storage.getJson(OLD_KEY, null);
			if (old && old.topics) setStatus("<b>Alter Wissensgraph erkannt</b><span>Die neue Analyse ordnet deine Karten als verknüpfte Unterthemen.</span>");
		}
		render();
	}

	function close() {
		if (resizeObserver) resizeObserver.disconnect();
		resizeObserver = null;
		if (overlay) overlay.remove();
		overlay = null; selectedId = null; pendingLink = null; query = ""; mode = "explore";
	}

	document.addEventListener("click", (event) => { if (event.target.closest && event.target.closest("#btnGraph")) { event.preventDefault(); open(); } }, true);
	document.addEventListener("keydown", (event) => { if (event.key === "Escape" && overlay) { if (selectedId) { selectedId = null; render(); } else close(); } });

	return { open, close };
})();

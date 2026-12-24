"use strict";

// Analyse des Wissensgraphen: Embeddings ordnen die Karten, die KI benennt Fächer, Themen und
// Unterthemen. Das Ergebnis synchronisiert über settingsSet; die großen, jederzeit erneuerbaren
// Vektoren bleiben lokal in IndexedDB. Angezeigt wird es in graph.js.
import { S, STATE } from "./state.js";
import { AI } from "./ai.js";
import { DB } from "./db.js";
import { vectorModelKey } from "./embedding.js";
import { U } from "./util.js";
import { CORE } from "./rust-core.js";

const VERSION = 5;
const VECTOR_PREFIX = "graph-card:";

const deckName = (card) => String(card.deck || "Standard").trim() || "Standard";
const cardText = (card) => (String(card.front || "") + " — " + String(card.back || "")).replace(/\s+/g, " ").trim().slice(0, 600);
const toGraphCard = (c) => ({ id: c.id, deck: deckName(c), front: String(c.front || ""), back: String(c.back || ""), pageId: c.pageId || null });
const hash = (text) => CORE.graphHash(String(text));
const activeCards = () => STATE.activeCards().filter((c) => c && String(c.front || "").trim());

export const storedGraph = () => (S.settings.knowledgeGraph?.v === VERSION ? S.settings.knowledgeGraph : null);

/** Neue oder geänderte Karten bzw. ein anderes Embedding-Modell seit der letzten Analyse? */
export function graphIsStale() {
	const g = storedGraph();
	return !!g && (g.model !== vectorModelKey(S.settings.embedModel) || g.sourceFingerprint !== CORE.graphFingerprint(activeCards().map(toGraphCard), true));
}

async function vectorsFor(cards, onStatus) {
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
		onStatus("Analysiere Karten", "Embeddings " + Math.min(at + batch.length, stale.length) + " / " + stale.length);
		const vecs = await AI.embed(batch.map((x) => x.text));
		await Promise.all(batch.map((item, i) => {
			const vec = Float32Array.from(vecs[i]);
			out.set(item.card.id, vec);
			return DB.putVec(VECTOR_PREFIX + item.card.id, { kind: "knowledge-card", model, provider, hash: item.contentHash, vec });
		}));
	}
	return out;
}

async function taxonomyFor(graphCards, onStatus) {
	const spec = CORE.graphTaxonomyPrompt(graphCards);
	onStatus("Erkenne Fächer und Themen", "Stapel sind nur Hinweise – die KI baut eine allgemeine Taxonomie.");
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

async function nameClusters(group, graphCards, old, used, onStatus) {
	const clusters = group.clusters.map((c) => ({ ids: c.ids, center: c.center ? Array.from(c.center) : null }));
	const plan = CORE.graphPlanClusters(group.subject, group.topic, clusters, graphCards, old, [...used]);
	for (const id of plan.used) used.add(id);
	let raw = null;
	if (plan.prompt) {
		onStatus("Strukturiere „" + group.subject + " › " + group.topic + "“", "Die KI benennt " + group.clusters.length + " Unterthemen.");
		raw = await AI.complete(plan.prompt.prompt, plan.prompt.system);
	}
	return CORE.graphApplyClusters(group.subject, group.topic, clusters, plan.matchedIds, graphCards, raw, old);
}

/** Was der Analyse noch fehlt, als `[Titel, Hinweis]`, sonst `null`. */
export function graphAnalysisGap() {
	if (!S.settings.embedModel) return ["Embedding-Modell fehlt", "Bitte unter Einstellungen → KI ein Embedding-Modell auswählen."];
	if (activeCards().length < 4) return ["Noch zu wenig Lernstoff", "Mindestens vier Karteikarten werden benötigt."];
	return null;
}

/** Alle Karten neu ordnen und speichern. `onStatus(titel, hinweis)` meldet den Fortschritt. */
export async function analyseCards(onStatus) {
	const cards = activeCards();
	const graphCards = cards.map(toGraphCard);
	const vectors = await vectorsFor(cards, onStatus);
	const taxonomy = await taxonomyFor(graphCards, onStatus);
	onStatus("Ordne Wissen", "Ähnliche Karten werden zusammengelegt.");
	const groups = await clusterInWorker(cards, vectors, taxonomy);
	const old = S.settings.knowledgeGraph || null;
	const used = new Set();
	const drafts = [];
	for (const group of groups) drafts.push(...await nameClusters(group, graphCards, old, used, onStatus));
	const next = CORE.graphFinalize(
		groups.map((group) => group.subject),
		drafts,
		old,
		U.now(),
		vectorModelKey(S.settings.embedModel),
		CORE.graphFingerprint(graphCards, true),
	);
	await STATE.dispatch("settingsSet", { knowledgeGraph: next });
	return { cards: cards.length, skills: next.skills.filter((s) => !s.gap).length, gaps: next.skills.filter((s) => s.gap).length };
}

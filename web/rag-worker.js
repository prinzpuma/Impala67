"use strict";


// rag-ranking.js lädt den Rust-Kern mit top-level await. Statisch importiert hing bis dahin kein
// Listener: Die erste Suche nach dem Start ging verloren, und der Chat wartete 8 s aufs Zeitlimit,
// bevor die KI-Anfrage überhaupt losging. Deshalb erst bei Bedarf laden.
const rankingReady = import("./rag-ranking.js");

let dbPromise = null;

function openDb() {
	dbPromise ??= new Promise((resolve, reject) => {
		const req = indexedDB.open("impala67");
		req.onsuccess = () => {
			const db = req.result;
			db.onversionchange = () => { db.close(); dbPromise = null; forgetAll(); };
			resolve(db);
		};
		req.onerror = () => reject(req.error);
	}).catch((error) => { dbPromise = null; throw error; });
	return dbPromise;
}

// Vektoren (pageId → Eintrag) bleiben geladen; db.js meldet jede Änderung über den Kanal, dann wird
// nur dieser Eintrag nachgelesen. Meldung `null` = alles verwerfen (Speicher geleert).
let rows = null, built = null, builtIdentity = "";
const changed = new Set();
function dropIndex() {
	built?.index.free();
	built = null;
}
function forgetAll() {
	rows = null;
	changed.clear();
	dropIndex();
}
new BroadcastChannel("impala67-vecs").onmessage = ({ data }) => {
	if (data === null) forgetAll();
	else changed.add(data);
};

const result = (req) => new Promise((resolve, reject) => {
	req.onsuccess = () => resolve(req.result);
	req.onerror = () => reject(req.error);
});

async function currentRows() {
	if (rows && !changed.size) return rows;
	const db = await openDb();
	// Vor dem Lesen leeren: Was währenddessen dazukommt, bleibt für das nächste Mal vorgemerkt.
	const keys = [...changed];
	changed.clear();
	const store = db.transaction("vecs").objectStore("vecs");
	if (!rows) {
		const [ids, values] = await Promise.all([result(store.getAllKeys()), result(store.getAll())]);
		rows = new Map(ids.map((id, i) => [id, values[i]]));
	} else {
		const values = await Promise.all(keys.map((key) => result(store.get(key))));
		keys.forEach((key, i) => (values[i] ? rows?.set(key, values[i]) : rows?.delete(key)));
	}
	dropIndex();
	return rows;
}

async function loadIndex(msg) {
	const { buildRagIndex } = await rankingReady;
	const current = await currentRows();
	if (built && builtIdentity === msg.identity) return built;
	dropIndex();
	built = buildRagIndex(Object.fromEntries(current), msg.model, msg.providerId);
	builtIdentity = msg.identity;
	return built;
}

// Stand je Seite ohne Texte und Vektoren (rag.js reindexStale).
const metaOf = (all) => Object.fromEntries([...all].map(([id, rec]) => [id, { updated: rec?.updated, model: rec?.model, providerId: rec?.providerId }]));

const JOBS = {
	search: async (msg) => (await rankingReady).rankRag(await loadIndex(msg), msg),
	related: async (msg) => (await rankingReady).relatedPages(await loadIndex(msg), msg.pages, msg.pageId, msg.k),
	meta: async () => metaOf(await currentRows()),
};

// Nacheinander: Zwei Anfragen gleichzeitig würden sonst beide alles lesen und den Index doppelt bauen.
let running = Promise.resolve();
self.addEventListener("message", ({ data: msg }) => {
	const job = JOBS[msg?.type];
	if (!job || !msg.id) return;
	running = running.then(async () => {
		try {
			self.postMessage({ type: "result", id: msg.id, value: await job(msg) });
		} catch (error) {
			self.postMessage({ type: "error", id: msg.id, error: String(error?.message || error) });
		}
	});
});

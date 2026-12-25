// Tests für den PWA-Update-Modus:
// - Delta-Installation im echten Service-Worker-Code (node:vm + Cache-/Netz-Mocks):
//   unveränderte Dateien werden aus dem Vorversion-Cache übernommen, nur Geändertes
//   wird geladen; alle Fallback- und Schutzpfade bleiben erhalten.
// - build-assets-manifest.mjs (Deploy-Skript) am fixture-Verzeichnis.
// - cmpSemver aus updater.js (Ordnung von Release- und Dev-Versionen).
import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";
import { webcrypto, createHash } from "node:crypto";

import { buildAssetsManifest, parseAppFiles } from "../.github/scripts/build-assets-manifest.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const SW_PATH = path.join(ROOT, "web", "service-worker.js");
const SW_SOURCE = fs.readFileSync(SW_PATH, "utf8");

const VERSION = SW_SOURCE.match(/const CACHE = "impala67-v([^"]+)"/)[1];
const CACHE_NAME = "impala67-v" + VERSION;
const ORIGIN = "https://app.test";

const APP_FILES = parseAppFiles(SW_SOURCE);
const CDN_FILES = [...SW_SOURCE.match(/const CDN_FILES = \[([\s\S]*?)\];/)[1].matchAll(/["'](https?:[^"']+)["']/g)].map((m) => m[1]);
const CDN_COUNT = CDN_FILES.length;

const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");
const encoder = new TextEncoder();

// Pfad der App-Datei als URL-Pfad: "./" -> "/", "./a.js" -> "/a.js"
const urlPath = (entry) => entry.replace(/^\.\//, "/");

// updater.js muss im Cache genau die BUILD_VERSION der Cache-Version tragen —
// sonst verweigert die Installation. Der Mock-Inhalt bringt das Marker mit.
const updaterContent = (note) => encoder.encode(`const BUILD_VERSION = "${VERSION}";\n// ${note}`);

function typeFor(pathname) {
	if (/\.(js|mjs)$/.test(pathname)) return "text/javascript";
	if (/\.css$/.test(pathname)) return "text/css";
	if (/\.wasm$/.test(pathname)) return "application/wasm";
	if (/\.json$/.test(pathname)) return "application/json";
	if (/\.svg$/.test(pathname)) return "image/svg+xml";
	if (/\.html?$/.test(pathname) || pathname === "/") return "text/html";
	return "application/octet-stream";
}

// Serverinhalt dieser Version: deterministisch je Eintrag.
function serverContent(entry) {
	return encoder.encode("server:" + entry);
}
function buildServerFiles(overrides = {}) {
	const files = new Map();
	for (const entry of APP_FILES) {
		const override = overrides[entry];
		let bytes, type;
		if (override) {
			bytes = override.bytes;
			type = override.type;
		} else if (entry === "./updater.js") {
			bytes = updaterContent("server");
			type = "text/javascript";
		} else {
			bytes = serverContent(entry);
			type = typeFor(urlPath(entry));
		}
		files.set(urlPath(entry), { bytes, type });
	}
	return files;
}
function buildManifest(serverFiles, version = VERSION) {
	const files = {};
	for (const entry of APP_FILES) {
		files[entry] = sha256(serverFiles.get(urlPath(entry)).bytes);
	}
	return { version, files };
}

// ---Mocks: CacheStorage + fetch -------------------------------------------------
function makeMocks({ serverFiles, manifest, manifestRaw = null, cdnFail = false }) {
	const stores = new Map(); // Cache-Name -> Map(Schlüssel -> Response)
	const deleted = [];
	const fetchLog = [];

	async function fetchMock(url, opts) {
		const u = new URL(String(url));
		fetchLog.push({ href: u.href, path: u.pathname, host: u.hostname, cache: opts?.cache });
		if (u.hostname !== "app.test") {
			if (cdnFail) throw new TypeError("Mock: CDN nicht erreichbar");
			return new Response("// cdn-lib", { headers: { "content-type": "text/javascript" } });
		}
		if (u.pathname === "/assets.json") {
			if (manifestRaw) return manifestRaw.clone();
			if (manifest == null) return new Response("", { status: 404 });
			return new Response(JSON.stringify(manifest), { headers: { "content-type": "application/json" } });
		}
		const hit = serverFiles.get(u.pathname);
		if (!hit) return new Response("", { status: 404 });
		return new Response(hit.bytes, { status: hit.status || 200, headers: { "content-type": hit.type } });
	}

	const caches = {
		deleted,
		async keys() { return [...stores.keys()]; },
		async open(name) {
			if (!stores.has(name)) stores.set(name, new Map());
			const map = stores.get(name);
			return {
				async match(key) {
					const hit = map.get(String(key));
					return hit ? hit.clone() : undefined;
				},
				async put(key, res) { map.set(String(key), res.clone()); },
				async keys() { return [...map.keys()]; },
				async add(url) {
					const res = await fetchMock(new URL(String(url), ORIGIN + "/service-worker.js"), {});
					if (!res.ok) throw new Error("cache.add fehlgeschlagen: " + url);
					map.set(String(url), res.clone());
				},
				async delete(key) { return map.delete(String(key)); },
			};
		},
		async delete(name) { deleted.push(name); return stores.delete(name); },
	};

	function addStore(name, entries) {
		const map = new Map();
		for (const [key, res] of entries) map.set(key, res);
		stores.set(name, map);
	}
	function storeEntries(name) { return stores.get(name); }

	return { caches, fetchMock, fetchLog, addStore, storeEntries, deleted };
}

// Lädt den echten Service-Worker-Code in eine vm-Umgebung mitMocks.
function loadServiceWorker(mocks) {
	const handlers = {};
	const selfMock = {
		location: new URL(ORIGIN + "/service-worker.js"),
		addEventListener: (type, fn) => { handlers[type] = fn; },
		skipWaiting: async () => { selfMock.__skipped = true; },
		clients: { claim: async () => { selfMock.__claimed = true; } },
	};
	const sandbox = {
		self: selfMock,
		caches: mocks.caches,
		fetch: mocks.fetchMock,
		Response, Request, URL,
		crypto: webcrypto,
		console,
	};
	vm.createContext(sandbox);
	vm.runInContext(SW_SOURCE, sandbox);
	return { handlers, self: selfMock };
}

function runInstall(handlers) {
	return new Promise((resolve, reject) => {
		handlers.install({ waitUntil: (p) => p.then(resolve, reject) });
	});
}

const sameOriginFetches = (fetchLog) => fetchLog.filter((f) => f.host === "app.test");
async function storedText(mocks, cacheName, key) {
	const res = mocks.storeEntries(cacheName)?.get(key);
	return res ? await res.clone().text() : undefined;
}
// Jeder APP_FILES-Eintrag liegt im neuen Cache (CDN-Einträge kommen dazu, daher
// nicht einfach die Gesamtgröße vergleichen).
function assertCacheComplete(mocks, message) {
	const keys = new Set(mocks.storeEntries(CACHE_NAME).keys());
	const missing = APP_FILES.filter((entry) => !keys.has(entry));
	assert.deepEqual(missing, [], message || "neuer Cache ist vollständig");
}

// Vorversion-Cache befüllen: contentFn entscheidet den Inhalt je Eintrag.
// Standard = Serverstandard-Inhalt (inkl. BUILD_VERSION-Marker in updater.js),
// damit "unverändert" im Test wirklich unverändert ist.
function defaultContent(entry) {
	return entry === "./updater.js" ? updaterContent("server") : serverContent(entry);
}
function previousCacheEntries(contentFn = defaultContent) {
	return APP_FILES.map((entry) => {
		const bytes = contentFn(entry);
		return [entry, new Response(bytes, { headers: { "content-type": typeFor(urlPath(entry)) } })];
	});
}

// ---Delta-Installation-----------------------------------------------------------

test("Erstinstallation ohne Vorversion-Cache lädt alle App-Dateien", async () => {
	const serverFiles = buildServerFiles();
	const mocks = makeMocks({ serverFiles, manifest: buildManifest(serverFiles) });
	const { handlers } = loadServiceWorker(mocks);
	await runInstall(handlers);

	const downloads = sameOriginFetches(mocks.fetchLog).filter((f) => f.path !== "/assets.json");
	assert.equal(downloads.length, APP_FILES.length, "jede App-Datei wurde geladen");
	assertCacheComplete(mocks);
	// CDN-Bibliotheken werden best effort vorab geladen.
	assert.equal(mocks.fetchLog.filter((f) => f.host !== "app.test").length, CDN_COUNT);
});

test("Delta-Update lädt nur geänderte Dateien, übernimmt den Rest aus dem Vorversion-Cache", async () => {
	const serverFiles = buildServerFiles();
	const manifest = buildManifest(serverFiles);
	const mocks = makeMocks({ serverFiles, manifest });
	// Zwei Vorversion-Caches: der neuere (0.0.9) steht auf Serverstand, der ältere (0.0.1) auf Altinhalt.
	mocks.addStore("impala67-v0.0.9", previousCacheEntries());
	mocks.addStore("impala67-v0.0.1", previousCacheEntries((entry) => encoder.encode("alt:" + entry)));
	// Zwischen 0.0.9 und der Zielversion haben genau zwei Dateien geändert.
	serverFiles.set(urlPath("./updater.js"), { bytes: updaterContent("NEU"), type: "text/javascript" });
	serverFiles.set(urlPath("./version.json"), { bytes: encoder.encode("server:NEU"), type: "application/json" });
	// Manifest-Hashes für die zwei geänderten Dateien direkt nachziehen.
	manifest.files["./updater.js"] = sha256(updaterContent("NEU"));
	manifest.files["./version.json"] = sha256(encoder.encode("server:NEU"));

	const { handlers } = loadServiceWorker(mocks);
	await runInstall(handlers);

	const downloads = sameOriginFetches(mocks.fetchLog).filter((f) => f.path !== "/assets.json");
	const downloadedPaths = downloads.map((f) => f.path).sort();
	assert.deepEqual(downloadedPaths, ["/updater.js", "/version.json"],
		"nur die geänderten Dateien wurden aus dem Netz geladen");
	assertCacheComplete(mocks);
	// Unveränderte Datei wurde aus dem Cache übernommen (kein Netzfetch) und hat den Serverinhalt.
	assert.equal(await storedText(mocks, CACHE_NAME, "./util.js"), "server:./util.js");
	// Geänderte Datei steht frisch im Cache.
	assert.equal(await storedText(mocks, CACHE_NAME, "./updater.js"), `const BUILD_VERSION = "${VERSION}";\n// NEU`);
	// Vorversion-Caches bleiben beim Installieren unangetastet (Aufräumen erst bei activate).
	assert.ok(mocks.storeEntries("impala67-v0.0.9").size > 0);
});

test("Manifest fehlt (404): Fallback lädt alle Dateien wie bisher", async () => {
	const serverFiles = buildServerFiles();
	const mocks = makeMocks({ serverFiles, manifest: null });
	mocks.addStore("impala67-v0.0.9", previousCacheEntries((entry) => encoder.encode("alt:" + entry)));
	const { handlers } = loadServiceWorker(mocks);
	await runInstall(handlers);

	const downloads = sameOriginFetches(mocks.fetchLog).filter((f) => f.path !== "/assets.json");
	assert.equal(downloads.length, APP_FILES.length, "ohne Manifest wird alles geladen");
	assertCacheComplete(mocks);
});

test("Manifest mit falscher Version wird ignoriert (Fallback lädt alles)", async () => {
	const serverFiles = buildServerFiles();
	const mocks = makeMocks({ serverFiles, manifest: buildManifest(serverFiles, "9.9.9") });
	mocks.addStore("impala67-v0.0.9", previousCacheEntries());
	const { handlers } = loadServiceWorker(mocks);
	await runInstall(handlers);

	const downloads = sameOriginFetches(mocks.fetchLog).filter((f) => f.path !== "/assets.json");
	assert.equal(downloads.length, APP_FILES.length, "fremde Manifest-Version darf nichts überspringen");
});

test("HTML-Fallback im Vorversion-Cache wird nie übernommen", async () => {
	const serverFiles = buildServerFiles();
	// Vergifteter Eintrag: util.js liegt als HTML im alten Cache; sein Hash stimmt sogar
	// mit dem Manifest — der HTML-Schutz muss trotzdem eingreifen.
	const poisoned = encoder.encode("<!doctype html><html>fehlerseite</html>");
	const manifest = buildManifest(serverFiles);
	manifest.files["./util.js"] = sha256(poisoned);
	const mocks = makeMocks({ serverFiles, manifest });
	const entries = previousCacheEntries();
	entries.push(["./util.js", new Response(poisoned, { headers: { "content-type": "text/html" } })]);
	mocks.addStore("impala67-v0.0.9", entries);

	const { handlers } = loadServiceWorker(mocks);
	await runInstall(handlers);

	const downloads = sameOriginFetches(mocks.fetchLog).filter((f) => f.path !== "/assets.json");
	assert.deepEqual(downloads.map((f) => f.path), ["/util.js"], "nur die vergiftete Datei wurde neu geladen");
	assert.equal(await storedText(mocks, CACHE_NAME, "./util.js"), "server:./util.js",
		"neue Datei ist der echte JS-Inhalt");
});

test("updater.js-Versionsprüfung bleibt aktiv: falscher BUILD_VERSION lässt die Installation scheitern", async () => {
	const serverFiles = buildServerFiles({
		"./updater.js": { bytes: encoder.encode('const BUILD_VERSION = "0.0.0";'), type: "text/javascript" },
	});
	const mocks = makeMocks({ serverFiles, manifest: buildManifest(serverFiles) });
	const { handlers } = loadServiceWorker(mocks);
	await assert.rejects(runInstall(handlers), /updater.js passt nicht zu Version/);
});

test("CDN-Ausfall blockiert die Installation nicht", async () => {
	const serverFiles = buildServerFiles();
	const mocks = makeMocks({ serverFiles, manifest: buildManifest(serverFiles), cdnFail: true });
	const { handlers } = loadServiceWorker(mocks);
	await runInstall(handlers); // darf ohne Fehler durchlaufen
	assertCacheComplete(mocks, "App-Dateien sind auch bei CDN-Ausfall vollständig");
});

test("Vorversion-Cache-Auswahl ordnet -dev.N numerisch (dev.10 > dev.2)", async () => {
	const serverFiles = buildServerFiles();
	const mocks = makeMocks({ serverFiles, manifest: buildManifest(serverFiles) });
	// dev.2 hat veraltete Inhalte, dev.10 den aktuellen Stand — alphabetisch läge dev.2 vorne.
	mocks.addStore("impala67-v0.0.9-dev.2", previousCacheEntries((entry) => encoder.encode("alt:" + entry)));
	mocks.addStore("impala67-v0.0.9-dev.10", previousCacheEntries());

	const { handlers } = loadServiceWorker(mocks);
	await runInstall(handlers);

	const downloads = sameOriginFetches(mocks.fetchLog).filter((f) => f.path !== "/assets.json");
	assert.deepEqual(downloads, [], "dev.10 wurde gewählt — keine App-Datei musste neu geladen werden");
	assertCacheComplete(mocks);
});

test("CDN-Dateien werden bei Delta-Update aus dem Vorversion-Cache übernommen (ohne HTML-Gift)", async () => {
	const url = CDN_FILES[0];
	for (const { name, body, type, fetched, stored } of [
		{ name: "saubere Datei wird übernommen", body: "// cached-cdn-0", type: "text/javascript", fetched: [], stored: "// cached-cdn-0" },
		{ name: "mit HTML vergiftete Datei wird neu geladen", body: "<html>portal</html>", type: "text/html", fetched: [url], stored: "// cdn-lib" },
	]) {
		const serverFiles = buildServerFiles();
		const mocks = makeMocks({ serverFiles, manifest: buildManifest(serverFiles) });
		const entries = previousCacheEntries();
		entries.push([url, new Response(body, { headers: { "content-type": type } })]);
		mocks.addStore("impala67-v0.0.9", entries);

		const { handlers } = loadServiceWorker(mocks);
		await runInstall(handlers);

		const cdnFetches = mocks.fetchLog
			.filter((f) => f.host !== "app.test" && f.href === url)
			.map((f) => f.href);
		assert.deepEqual(cdnFetches, fetched, name);
		assert.equal(await storedText(mocks, CACHE_NAME, url), stored, name);
	}
});

test("Kaputtes oder HTML-Manifest fällt sauber auf Voll-Download zurück", async () => {
	for (const bad of [
		new Response("<!doctype html><html>404</html>", { status: 200, headers: { "content-type": "text/html" } }),
		new Response("{kaputtes json", { status: 200, headers: { "content-type": "application/json" } }),
	]) {
		const serverFiles = buildServerFiles();
		const mocks = makeMocks({ serverFiles, manifestRaw: bad });
		mocks.addStore("impala67-v0.0.9", previousCacheEntries());
		const { handlers } = loadServiceWorker(mocks);
		await runInstall(handlers);
		const downloads = sameOriginFetches(mocks.fetchLog).filter((f) => f.path !== "/assets.json");
		assert.equal(downloads.length, APP_FILES.length, "kaputtes Manifest löst vollständigen Fallback aus");
	}
});

test("Unvollständiger Vorversion-Cache: fehlende Dateien werden gezielt nachgeladen", async () => {
	const serverFiles = buildServerFiles();
	const mocks = makeMocks({ serverFiles, manifest: buildManifest(serverFiles) });
	// Zwei Dateien fehlen im alten Cache (wie neu hinzugekommene Module beim Update).
	const partial = previousCacheEntries().filter(([key]) => key !== "./util.js" && key !== "./rag.js");
	mocks.addStore("impala67-v0.0.9", partial);

	const { handlers } = loadServiceWorker(mocks);
	await runInstall(handlers);

	const downloads = sameOriginFetches(mocks.fetchLog).filter((f) => f.path !== "/assets.json").map((f) => f.path).sort();
	assert.deepEqual(downloads, ["/rag.js", "/util.js"], "nur die fehlenden Dateien wurden nachgeladen");
	assertCacheComplete(mocks);
});

test("Netzfehler oder HTML-Fallback bei einer Pflichtdatei bricht die Installation ab", async () => {
	const serverFiles = buildServerFiles({
		"./util.js": { bytes: encoder.encode("<html>fehler</html>"), type: "text/html" },
	});
	const mocks = makeMocks({ serverFiles, manifest: buildManifest(serverFiles) });
	const { handlers } = loadServiceWorker(mocks);
	await assert.rejects(runInstall(handlers), /App-Datei nicht ladbar: \.\/util\.js/);
});

// ---Worker-Nachrichten & Aktivierung---------------------------------------------

test("SKIP_WAITING aktiviert, GET_VERSION meldet die Cache-Version", async () => {
	const serverFiles = buildServerFiles();
	const mocks = makeMocks({ serverFiles, manifest: null });
	const { handlers, self } = loadServiceWorker(mocks);

	handlers.message({ data: { type: "SKIP_WAITING" }, waitUntil: () => {} });
	assert.equal(self.__skipped, true);

	let reported = null;
	handlers.message({
		data: { type: "GET_VERSION" },
		ports: [{ postMessage: (msg) => { reported = msg; } }],
		waitUntil: () => {},
	});
	assert.equal(reported?.version, VERSION);
});

test("Aktivierung räumt nur den alten Versions-Cache auf und behält übergreifende Caches", async () => {
	const mocks = makeMocks({ serverFiles: buildServerFiles(), manifest: null });
	for (const name of ["impala67-v0.0.1", "impala67-optional-modules", "impala67-pdf-share", "transformers-cache", "impala67-models-eu"]) {
		mocks.addStore(name, [["./x", new Response("x")]]);
	}
	mocks.addStore(CACHE_NAME, []);
	const { handlers, self } = loadServiceWorker(mocks);

	await new Promise((resolve) => handlers.activate({ waitUntil: resolve }));
	assert.deepEqual(mocks.deleted, ["impala67-v0.0.1"], "nur der Cache der alten Version wird gelöscht");
	assert.equal(self.__claimed, true, "neuer Worker übernimmt die Clients");
});

// ---Manifest-Build (Deploy-Skript)------------------------------------------------

test("build-assets-manifest schreibt Hash je App-Datei ('./' = index.html)", () => {
	const dir = fs.mkdtempSync(path.join(os.tmpdir(), "impala-assets-"));
	try {
		fs.writeFileSync(path.join(dir, "service-worker.js"),
			'const CACHE = "impala67-v9.9.9";\nconst APP_FILES = [\n\t"./",\n\t"./index.html",\n\t"./a.js",\n\t// "./nur-kommentar.js" zählt nicht\n\t"./b.js",\n];\n');
		fs.writeFileSync(path.join(dir, "index.html"), "<!doctype html>Seite");
		fs.writeFileSync(path.join(dir, "a.js"), "console.log(1);");
		fs.writeFileSync(path.join(dir, "b.js"), "x");
		fs.writeFileSync(path.join(dir, "version.json"), JSON.stringify({ version: "9.9.9" }));

		const manifest = buildAssetsManifest(dir);
		assert.equal(manifest.version, "9.9.9");
		assert.deepEqual(Object.keys(manifest.files), ["./", "./index.html", "./a.js", "./b.js"]);
		assert.equal(manifest.files["./"], sha256(fs.readFileSync(path.join(dir, "index.html"))),
			"'./' hasht die Startseite");
		assert.equal(manifest.files["./a.js"], sha256(fs.readFileSync(path.join(dir, "a.js"))));
		const written = JSON.parse(fs.readFileSync(path.join(dir, "assets.json"), "utf8"));
		assert.deepEqual(written, manifest);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

test("build-assets-manifest meldet fehlende App-Dateien", () => {
	const dir = fs.mkdtempSync(path.join(os.tmpdir(), "impala-assets-"));
	try {
		fs.writeFileSync(path.join(dir, "service-worker.js"),
			'const APP_FILES = [\n\t"./index.html",\n\t"./fehlen.js",\n];\n');
		fs.writeFileSync(path.join(dir, "index.html"), "hi");
		fs.writeFileSync(path.join(dir, "version.json"), JSON.stringify({ version: "1.0.0" }));
		assert.throws(() => buildAssetsManifest(dir), /fehlen\.js/);
	} finally {
		fs.rmSync(dir, { recursive: true, force: true });
	}
});

// ---Versionsvergleich (updater.js)-------------------------------------------------

test("cmpSemver ordnet Release-, Dev- und Kurzformen korrekt", async () => {
	globalThis.window = globalThis; // updater.js setzt window.APP_VERSION beim Import
	const { cmpSemver } = await import("../web/updater.js");
	assert.ok(cmpSemver("2.2.88", "2.2.87") > 0);
	assert.ok(cmpSemver("2.2.88-dev.57", "2.2.88") < 0, "Vorabversion gilt als älter als der Release");
	assert.ok(cmpSemver("2.2.88-dev.57", "2.2.88-dev.56") > 0);
	assert.ok(cmpSemver("2.2.9", "2.2.10") < 0, "numerisch, nicht lexikografisch");
	assert.equal(cmpSemver("v2.2.87", "2.2.87"), 0);
	assert.equal(cmpSemver("2.2.87", "2.2.87"), 0);
});

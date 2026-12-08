// E2E: PWA-Update-Zyklus im echten Browser (Chrome/Edge + echte CacheStorage).
// Testet den echten service-worker.js zusammen mit dem echten updater.js:
// 1. v1 installiert vollständig (ohne assets.json greift der Voll-Download-Fallback).
// 2. checkAppUpdate() erkennt v2, startet die Delta-Installation im Hintergrund
//    (nur geänderte Dateien + assets.json werden geladen) und lässt v2 in "waiting".
// 3. installAppUpdate() aktiviert v2 via SKIP_WAITING, lädt die Seite neu, räumt den
//    v1-Cache auf und liefert die aktualisierte App unter v2 aus.
// 4. Ein fehlerhaftes v3 (falscher BUILD_VERSION) scheitert sauber, ohne v2 zu stören.
import { describe, it, before, after } from "node:test";
import assert from "node:assert/strict";
import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";
import { fileURLToPath } from "node:url";
import puppeteer from "puppeteer-core";
import { parseAppFiles } from "../.github/scripts/build-assets-manifest.mjs";

const CHROME_PATHS = [
	process.env.CHROME_BIN,
	process.env.PUPPETEER_EXECUTABLE_PATH,
	"C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
	"C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
	"C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
	"C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
	process.env.LOCALAPPDATA ? path.join(process.env.LOCALAPPDATA, "Google\\Chrome\\Application\\chrome.exe") : null,
	process.env.LOCALAPPDATA ? path.join(process.env.LOCALAPPDATA, "Microsoft\\Edge\\Application\\msedge.exe") : null,
	process.env.PROGRAMFILES ? path.join(process.env.PROGRAMFILES, "Google\\Chrome\\Application\\chrome.exe") : null,
	process.env["PROGRAMFILES(X86)"] ? path.join(process.env["PROGRAMFILES(X86)"], "Google\\Chrome\\Application\\chrome.exe") : null,
	"/usr/bin/google-chrome",
	"/usr/bin/chromium-browser",
	"/usr/bin/chromium",
	"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
];

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const SW_SOURCE_FULL = fs.readFileSync(path.join(ROOT, "web", "service-worker.js"), "utf8");
const UPDATER_SOURCE_FULL = fs.readFileSync(path.join(ROOT, "web", "updater.js"), "utf8");
const APP_FILES = parseAppFiles(SW_SOURCE_FULL);

const PORT = 5198;
const ORIGIN = `http://127.0.0.1:${PORT}`;
const enc = (s) => new TextEncoder().encode(s);
const urlPath = (entry) => entry.replace(/^\.\//, "/");

// Echter Service Worker mit Test-Version und ohne externe CDN-Abrufe (hermetischer Test).
function swSourceFor(version) {
	return SW_SOURCE_FULL
		.replace(/const CACHE = "impala67-v[^"]+"/, `const CACHE = "impala67-v${version}"`)
		.replace(/const CDN_FILES = \[[\s\S]*?\];/, "const CDN_FILES = [];");
}

// Echtes updater.js mit passender BUILD_VERSION.
function updaterSourceFor(version) {
	return UPDATER_SOURCE_FULL.replace(/const BUILD_VERSION = "[^"]+"/, `const BUILD_VERSION = "${version}"`);
}

function mimeFor(p) {
	if (/\.js$/.test(p)) return "text/javascript; charset=utf-8";
	if (/\.css$/.test(p)) return "text/css; charset=utf-8";
	if (/\.wasm$/.test(p)) return "application/wasm";
	if (/\.json$/.test(p)) return "application/json; charset=utf-8";
	if (/\.svg$/.test(p)) return "image/svg+xml";
	if (/\.html$/.test(p) || p === "/") return "text/html; charset=utf-8";
	return "application/octet-stream";
}

// --- Serverzustand: App-Dateien in mehreren Versionen ----------------------------
let site = new Map(); // Pfad -> { bytes, type }
let swSource = "";
let requestLog = [];

const APP_HTML = '<!doctype html><title>Impala67 Update-E2E</title><script type="module" src="/updater.js"></script>';

function writeManifest(version) {
	const files = {};
	for (const entry of APP_FILES) {
		files[entry] = createHash("sha256").update(Buffer.from(site.get(urlPath(entry)).bytes)).digest("hex");
	}
	site.set("/assets.json", {
		bytes: enc(JSON.stringify({ version, files })),
		type: "application/json; charset=utf-8",
	});
}

function buildSiteV1() {
	site = new Map();
	for (const entry of APP_FILES) {
		const p = urlPath(entry);
		let bytes, type;
		if (entry === "./updater.js") {
			bytes = enc(updaterSourceFor("1.0.0"));
			type = "text/javascript; charset=utf-8";
		} else if (entry === "./version.json") {
			bytes = enc(JSON.stringify({ version: "1.0.0" }));
			type = "application/json; charset=utf-8";
		} else if (entry === "./" || p === "/index.html") {
			bytes = enc(APP_HTML);
			type = "text/html; charset=utf-8";
		} else {
			bytes = enc("v1:" + entry);
			type = mimeFor(p);
		}
		site.set(p, { bytes, type });
	}
	// assets.json fehlt bewusst in v1 (Fallback-Pfad wie beim ersten Deploy).
	swSource = swSourceFor("1.0.0");
}

function applyV2() {
	site.get("/updater.js").bytes = enc(updaterSourceFor("2.0.0"));
	site.get("/version.json").bytes = enc(JSON.stringify({ version: "2.0.0" }));
	site.get("/util.js").bytes = enc("v2:./util.js");
	site.get("/rag.js").bytes = enc("v2:./rag.js");
	writeManifest("2.0.0");
	swSource = swSourceFor("2.0.0");
}

// Fehlerhaftes v3: Service Worker meldet 3.0.0, updater.js trägt noch 2.0.0.
function applyBrokenV3() {
	site.get("/version.json").bytes = enc(JSON.stringify({ version: "3.0.0" }));
	writeManifest("3.0.0");
	swSource = swSourceFor("3.0.0");
}

function startServer() {
	return new Promise((resolve, reject) => {
		const server = http.createServer((req, res) => {
			const url = new URL(req.url, ORIGIN);
			requestLog.push({ path: url.pathname, host: url.hostname });
			res.setHeader("Cache-Control", "no-store");
			if (url.pathname === "/service-worker.js") {
				res.writeHead(200, { "Content-Type": "text/javascript; charset=utf-8" });
				res.end(swSource);
				return;
			}
			const hit = site.get(url.pathname);
			if (!hit) {
				res.writeHead(404, { "Content-Type": "text/plain" });
				res.end("404");
				return;
			}
			res.writeHead(200, { "Content-Type": hit.type });
			res.end(Buffer.from(hit.bytes));
		});
		server.once("error", reject);
		server.listen(PORT, "127.0.0.1", () => resolve(server));
	});
}

// --- Tests -----------------------------------------------------------------------
describe("PWA Delta-Update & updater.js E2E (echter Browser)", { concurrency: false }, () => {
	let browser = null;
	let server = null;
	let page = null;
	const consoleErrors = [];

	before(async () => {
		const browserExe = CHROME_PATHS.find((p) => p && fs.existsSync(p));
		if (!browserExe) throw new Error("Chrome or Edge binary not found on this system.");
		buildSiteV1();
		server = await startServer();
		browser = await puppeteer.launch({
			executablePath: browserExe,
			headless: "new",
			args: ["--no-sandbox", "--disable-setuid-sandbox"],
		});
		page = await browser.newPage();
		page.on("console", (msg) => {
			if (msg.type() !== "error") return;
			const url = msg.location()?.url || "";
			// Erwartete 404 in v1 (assets.json fehlt -> Fallback) + fehlendes Favicon.
			if (/\/(assets\.json|favicon\.ico)(\?|$)/.test(url)) return;
			consoleErrors.push(url ? `${msg.text()} (${url})` : msg.text());
		});
		page.on("pageerror", (err) => consoleErrors.push(String(err?.message || err)));
	});

	after(async () => {
		try { if (browser) await browser.close(); } catch { /* bereits zu */ }
		try { if (server) server.close(); } catch { /* bereits zu */ }
	});

	async function waitFor(fn, timeoutMs, what) {
		try {
			await page.waitForFunction(fn, { timeout: timeoutMs });
		} catch {
			const state = await page.evaluate(async () => {
				const r = await navigator.serviceWorker.getRegistration("/");
				return r ? { installing: r.installing?.state ?? null, waiting: r.waiting?.state ?? null, active: r.active?.state ?? null } : null;
			}).catch(() => null);
			assert.fail(`${what} — Zustand: ${JSON.stringify(state)}, Konsolenfehler: ${consoleErrors.join(" | ") || "keine"}`);
		}
	}

	it("v1 installiert vollständig (Fallback ohne assets.json) und updater.js meldet aktuellen Stand", async () => {
		requestLog = [];
		await page.goto(`${ORIGIN}/`, { waitUntil: "load" });
		await waitFor(() => typeof window.checkAppUpdate === "function", 10000, "updater.js lud nicht");

		await page.evaluate(async () => {
			await navigator.serviceWorker.register("/service-worker.js", { updateViaCache: "none" });
		});
		await waitFor(async () => {
			const r = await navigator.serviceWorker.getRegistration("/");
			return Boolean(r && !r.installing && r.active?.state === "activated");
		}, 60000, "v1-Installation dauerte zu lang");

		const requested = new Set(requestLog.filter((r) => r.host === "127.0.0.1" && r.path !== "/service-worker.js").map((r) => r.path));
		for (const entry of APP_FILES) {
			assert.ok(requested.has(urlPath(entry)), `v1 hat ${entry} nicht geladen`);
		}
		assert.ok(requested.has("/assets.json"), "v1 hat assets.json angefragt (404 -> Fallback)");

		const check = await page.evaluate(async () => ({
			version: window.getAppVersion(),
			update: await window.checkAppUpdate(),
			cacheSize: (await (await caches.open("impala67-v1.0.0")).keys()).length,
		}));
		assert.equal(check.version, "1.0.0");
		assert.equal(check.update.hasUpdate, false);
		assert.ok(check.cacheSize >= APP_FILES.length, `v1-Cache unvollständig: ${check.cacheSize} von ${APP_FILES.length}`);
	});

	it("checkAppUpdate() erkennt v2 und lädt im Hintergrund nur die 4 geänderten Dateien", async () => {
		applyV2();
		requestLog = [];

		const result = await page.evaluate(() => window.checkAppUpdate());
		assert.equal(result.hasUpdate, true);
		assert.equal(result.current, "1.0.0");
		assert.equal(result.latest, "2.0.0");

		// Hintergrund-Vorbereitung aus checkAppUpdate() installiert v2 und parkt ihn in "waiting".
		await waitFor(async () => {
			const r = await navigator.serviceWorker.getRegistration("/");
			return Boolean(r && r.waiting && !r.installing);
		}, 60000, "v2-Hintergrundinstallation blieb aus");

		const appRequests = [...new Set(
			requestLog
				.filter((r) => r.host === "127.0.0.1" && r.path !== "/service-worker.js" && r.path !== "/favicon.ico")
				.map((r) => r.path)
		)].sort();
		assert.deepEqual(appRequests, ["/assets.json", "/rag.js", "/updater.js", "/util.js", "/version.json"],
			`v2 hat unerwartete Dateien geladen: ${appRequests.join(", ")}`);

		const check = await page.evaluate(async () => {
			const c = await caches.open("impala67-v2.0.0");
			const util = await c.match("./util.js");
			const state = await c.match("./state.js");
			return {
				keys: (await c.keys()).length,
				utilText: util ? await util.text() : null,
				stateText: state ? await state.text() : null,
				stillV1Running: window.getAppVersion(),
			};
		});
		assert.equal(check.utilText, "v2:./util.js", "geänderte Datei hat den neuen Inhalt");
		assert.equal(check.stateText, "v1:./state.js", "unveränderte Datei kam aus dem v1-Cache");
		assert.ok(check.keys >= APP_FILES.length, `v2-Cache unvollständig: ${check.keys} von ${APP_FILES.length}`);
		assert.equal(check.stillV1Running, "1.0.0", "laufende App bleibt bis zum Klick auf v1");
	});

	it("installAppUpdate() aktiviert v2, lädt neu, räumt v1 auf und läuft unter v2", async () => {
		const nav = page.waitForNavigation({ waitUntil: "load", timeout: 30000 });
		await page.evaluate(() => { window.installAppUpdate(); });
		await nav;
		await waitFor(() => typeof window.getAppVersion === "function", 10000, "updater.js nach Reload nicht geladen");

		const after = await page.evaluate(async () => {
			const res = await fetch("/util.js");
			const keys = await caches.keys();
			return {
				version: window.getAppVersion(),
				controlled: Boolean(navigator.serviceWorker.controller),
				utilText: await res.text(),
				oldCacheGone: !keys.includes("impala67-v1.0.0"),
				hasV2Cache: keys.includes("impala67-v2.0.0"),
			};
		});
		assert.equal(after.version, "2.0.0", "Seite läuft nach Reload auf v2");
		assert.ok(after.controlled, "Seite wird vom v2-Worker gesteuert");
		assert.equal(after.utilText, "v2:./util.js", "Auslieferung enthält v2-Stand");
		assert.ok(after.oldCacheGone, "v1-Cache wurde bei der Aktivierung gelöscht");
		assert.ok(after.hasV2Cache, "v2-Cache ist aktiv");
	});

	it("Fehlerhaftes v3 (BUILD_VERSION-Mismatch) bricht sauber ab und lässt v2 intakt", async () => {
		applyBrokenV3();
		const res = await page.evaluate(async () => {
			const reg = await navigator.serviceWorker.getRegistration("/");
			await reg.update();
			const worker = reg.installing;
			if (!worker) return { state: "no-installing" };
			const finalState = await new Promise((resolve) => {
				const onState = () => {
					if (worker.state === "redundant" || worker.state === "installed" || worker.state === "activated") {
						worker.removeEventListener("statechange", onState);
						resolve(worker.state);
					}
				};
				worker.addEventListener("statechange", onState);
				onState();
			});
			return {
				state: finalState,
				waiting: Boolean(reg.waiting),
				activeVersion: window.getAppVersion(),
				hasV2Cache: (await caches.keys()).includes("impala67-v2.0.0"),
			};
		});
		assert.equal(res.state, "redundant", "fehlerhafter v3-Worker muss abgelehnt werden");
		assert.equal(res.waiting, false, "kein defekter Worker darf warten");
		assert.equal(res.activeVersion, "2.0.0", "v2 bleibt unverändert aktiv");
		assert.ok(res.hasV2Cache, "v2-Cache bleibt erhalten");
		assert.deepEqual(consoleErrors, [], `Browser-Fehler: ${consoleErrors.join(" | ")}`);
	});
});

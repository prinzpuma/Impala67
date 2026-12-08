// E2E: Delta-Update im echten Browser (Chrome/Edge + echte CacheStorage).
// Nachweis, dass der Service Worker mit Delta-Installation real funktioniert:
// v1 lädt alle Dateien (Fallback ohne assets.json), v2 lädt nur die geänderten
// Dateien aus dem Netz und übernimmt den Rest aus dem v1-Cache, SKIP_WAITING
// aktiviert, der alte Cache wird aufgeräumt. Läuft komplett lokal über einen
// Mini-Server mit synthetischen App-Dateien; gestartet via npm run test:e2e.
import test, { describe, it, before, after } from "node:test";
import assert from "node:assert/strict";
import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";
import { fileURLToPath } from "node:url";
import puppeteer from "puppeteer-core";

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
const APP_FILES = (() => {
	const block = SW_SOURCE_FULL.match(/const APP_FILES = \[([\s\S]*?)\];/)[1];
	const list = block.split("\n").filter((l) => !l.trim().startsWith("//")).join("\n");
	return [...list.matchAll(/["'](\.\/[^"']*)["']/g)].map((m) => m[1]);
})();

const PORT = 5198;
const ORIGIN = `http://127.0.0.1:${PORT}`;
const enc = (s) => new TextEncoder().encode(s);
const urlPath = (entry) => entry.replace(/^\.\//, "/");

// Das echte Service-Worker-Skript, nur mit anderer Cache-Version und ohne CDN-
// Dateien (Test läuft hermetisch, ohne Internet).
function swSourceFor(version) {
	return SW_SOURCE_FULL
		.replace(/const CACHE = "impala67-v[^"]+"/, `const CACHE = "impala67-v${version}"`)
		.replace(/const CDN_FILES = \[[\s\S]*?\];/, "const CDN_FILES = [];");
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

// ---Serverzustand: synthetische App-Dateien in zwei Versionen-------------------
let site = new Map(); // Pfad -> { bytes, type }
let swSource = "";
let requestLog = [];

function buildSiteV1() {
	site = new Map();
	for (const entry of APP_FILES) {
		const p = urlPath(entry);
		let bytes, type;
		if (entry === "./updater.js") {
			bytes = enc('const BUILD_VERSION = "1.0.0";\n// v1');
			type = "text/javascript; charset=utf-8";
		} else if (entry === "./version.json") {
			bytes = enc(JSON.stringify({ version: "1.0.0" }));
			type = "application/json; charset=utf-8";
		} else if (entry === "./" || p === "/index.html") {
			bytes = enc("<!doctype html><title>Impala67 SW-Test</title>");
			type = "text/html; charset=utf-8";
		} else {
			bytes = enc("v1:" + entry);
			type = mimeFor(p);
		}
		site.set(p, { bytes, type });
	}
	// assets.json fehlt bewusst: wie beim ersten Deploy nach Umstellung.
	swSource = swSourceFor("1.0.0");
}

// Genau vier Dateien ändern + Manifest mit frischen Hashes schreiben
// (entspricht dem Deploy-Schritt build-assets-manifest.mjs).
function applyV2() {
	site.get("/updater.js").bytes = enc('const BUILD_VERSION = "2.0.0";\n// v2');
	site.get("/version.json").bytes = enc(JSON.stringify({ version: "2.0.0" }));
	site.get("/util.js").bytes = enc("v2:./util.js");
	site.get("/rag.js").bytes = enc("v2:./rag.js");
	const files = {};
	for (const entry of APP_FILES) {
		files[entry] = createHash("sha256").update(Buffer.from(site.get(urlPath(entry)).bytes)).digest("hex");
	}
	site.set("/assets.json", { bytes: enc(JSON.stringify({ version: "2.0.0", files })), type: "application/json; charset=utf-8" });
	swSource = swSourceFor("2.0.0");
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
			if (/^\/register-\d+\.html$/.test(url.pathname)) {
				res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
				res.end("<!doctype html><title>SW-Test</title>");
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

// ---Test--------------------------------------------------------------------------
describe("PWA Delta-Update E2E (echter Browser)", { concurrency: false }, () => {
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
			// Erwartete 404 in diesem Test: assets.json fehlt in v1 (Fallback-Pfad)
			// und das Favicon hat der Mini-Server nicht. Echte Fehler bleiben meldbar.
			if (/\/(assets\.json|favicon\.ico)(\?|$)/.test(url)) return;
			consoleErrors.push(url ? `${msg.text()} (${url})` : msg.text());
		});
		page.on("pageerror", (err) => consoleErrors.push(String(err?.message || err)));
	});

	after(async () => {
		try { if (browser) await browser.close(); } catch { /* bereits zu */ }
		try { if (server) server.close(); } catch { /* bereits zu */ }
	});

	// Wartet mit aussagekräftiger Diagnose (Worker-Zustand + Konsolenfehler).
	async function waitFor(fn, timeoutMs, what) {
		try {
			await page.waitForFunction(fn, { timeout: timeoutMs });
		} catch {
			const state = await page.evaluate(() => {
				const r = window.__reg;
				return r ? { installing: r.installing?.state ?? null, waiting: r.waiting?.state ?? null, active: r.active?.state ?? null } : null;
			}).catch(() => null);
			assert.fail(`${what} — Zustand: ${JSON.stringify(state)}, Konsolenfehler: ${consoleErrors.join(" | ") || "keine"}`);
		}
	}

	it("v1 installiert vollständig — ohne assets.json greift der Voll-Download-Fallback", async () => {
		requestLog = [];
		await page.goto(`${ORIGIN}/register-1.html`, { waitUntil: "load" });
		await page.evaluate(async () => {
			window.__reg = await navigator.serviceWorker.register("/service-worker.js?build=1", { updateViaCache: "none" });
		});
		await waitFor(() => window.__reg && !window.__reg.installing && (window.__reg.active || window.__reg.waiting), 60000,
			"v1-Installation dauerte zu lang");

		const requested = new Set(requestLog.filter((r) => r.host === "127.0.0.1" && r.path !== "/service-worker.js").map((r) => r.path));
		for (const entry of APP_FILES) {
			assert.ok(requested.has(urlPath(entry)), `v1 hat ${entry} nicht geladen`);
		}
		assert.ok(requested.has("/assets.json"), "v1 hat assets.json angefragt (404) — Fallback-Pfad läuft");
		const cacheSize = await page.evaluate(async () => (await (await caches.open("impala67-v1.0.0")).keys()).length);
		assert.ok(cacheSize >= APP_FILES.length, `v1-Cache unvollständig: ${cacheSize} von ${APP_FILES.length}`);
	});

	it("v2 lädt nur die geänderten Dateien und übernimmt den Rest aus dem v1-Cache", async () => {
		applyV2();
		requestLog = [];
		await page.goto(`${ORIGIN}/register-2.html`, { waitUntil: "load" });
		await page.evaluate(async () => {
			// Gleiche Skript-URL wie v1: Update-Check derselben Registrierung (keine Neu-Registrierung).
			window.__reg = await navigator.serviceWorker.register("/service-worker.js?build=1", { updateViaCache: "none" });
		});
		await waitFor(() => window.__reg && window.__reg.waiting && !window.__reg.installing, 60000,
			"v2-Installation blieb aus (Delta-Update fehlgeschlagen?)");

		const appRequests = requestLog
			.filter((r) => r.host === "127.0.0.1" && r.path !== "/service-worker.js"
				&& !/^\/register-\d+\.html$/.test(r.path) && r.path !== "/favicon.ico")
			.map((r) => r.path)
			.sort();
		assert.deepEqual(appRequests, ["/assets.json", "/rag.js", "/updater.js", "/util.js", "/version.json"],
			`v2 hat unerwartete Dateien geladen: ${appRequests.join(", ")}`);

		const check = await page.evaluate(async () => {
			const c = await caches.open("impala67-v2.0.0");
			const util = await c.match("./util.js");
			const state = await c.match("./state.js");
			return { keys: (await c.keys()).length, utilText: util ? await util.text() : null, stateCached: !!state };
		});
		assert.equal(check.utilText, "v2:./util.js", "geänderte Datei hat den frischen Inhalt");
		assert.ok(check.stateCached, "unveränderte Datei wurde aus dem v1-Cache übernommen");
		assert.ok(check.keys >= APP_FILES.length, `v2-Cache unvollständig: ${check.keys} von ${APP_FILES.length}`);
	});

	it("SKIP_WAITING aktiviert v2, alter Cache wird aufgeräumt, Auslieferung kommt aus v2", async () => {
		await page.evaluate(() => {
			window.__oldActive = window.__reg.active;
			window.__reg.waiting.postMessage({ type: "SKIP_WAITING" });
		});
		await waitFor(() => window.__reg && !window.__reg.waiting && window.__reg.active && window.__reg.active !== window.__oldActive, 30000,
			"Aktivierung von v2 dauerte zu lang");
		await page.goto(`${ORIGIN}/register-2.html`, { waitUntil: "load" });
		const after = await page.evaluate(async () => {
			const res = await fetch("/util.js");
			const keys = await caches.keys();
			return {
				controlled: !!navigator.serviceWorker.controller,
				utilText: await res.text(),
				oldCacheGone: !keys.includes("impala67-v1.0.0"),
			};
		});
		assert.ok(after.controlled, "Seite läuft nach dem Reload unter dem neuen Worker");
		assert.equal(after.utilText, "v2:./util.js", "neue Auslieferung kommt aus dem v2-Cache");
		assert.ok(after.oldCacheGone, "Alter Cache wurde bei der Aktivierung aufgeräumt");
		assert.deepEqual(consoleErrors, [], `Browser-Fehler: ${consoleErrors.join(" | ")}`);
	});
});

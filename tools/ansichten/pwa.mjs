// Bilder der PWA mit denselben Beispieldaten und Fenstergrößen wie Android (1280×800) und iPad (1210×834).
// Aufruf: CHROME_BIN=<chrome> node tools/ansichten/pwa.mjs --daten <demo.json> [--ziel ordner] [--nur home,heft]
// Ohne Zugang zu den CDNs (Cloud-Sitzung): --cdn <ordner> mit entpackten npm-Paketen, z. B. katex-0.19.0/.
import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import puppeteer from "puppeteer-core";
import { only, option, outDir, runViews, sleep } from "./gemeinsam.mjs";

const PORT = 8012;
const URL_APP = `http://localhost:${PORT}/`;
const out = outDir("ansichten/pwa");
const data = fs.readFileSync(option("daten"), "utf8");
const cdn = option("cdn");
const root = path.resolve(import.meta.dirname, "../..");
const server = spawn(process.execPath, [path.join(root, "tools", "serve.mjs"), String(PORT)], { stdio: "ignore" });
await sleep(600);
const browser = await puppeteer.launch({ executablePath: process.env.CHROME_BIN, headless: true, args: ["--no-sandbox"] });

/** Datei eines CDN-Pakets aus dem lokalen Ordner. */
function cdnFile(url) {
	const npm = url.match(/^https:\/\/cdn\.jsdelivr\.net\/npm\/((?:@[^/]+\/)?[^@/]+)@([^/]+)\/(.+)$/);
	if (npm) return path.join(cdn, `${npm[1].replace("@", "").replace("/", "-")}-${npm[2]}`, npm[3]);
	const hl = url.match(/^https:\/\/cdnjs\.cloudflare\.com\/ajax\/libs\/highlight\.js\/([^/]+)\/(.+)$/);
	return hl && path.join(cdn, `highlightjs-cdn-assets-${hl[1]}`, hl[2]);
}
const TYPES = { ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2" };

async function session(width, height, dark) {
	const context = await browser.createBrowserContext();
	const page = await context.newPage();
	await page.setViewport({ width, height, deviceScaleFactor: 1, hasTouch: true });
	await page.emulateMediaFeatures([{ name: "prefers-color-scheme", value: dark ? "dark" : "light" }]);
	if (cdn) {
		await page.setRequestInterception(true);
		page.on("request", (req) => {
			const url = req.url();
			if (url.startsWith(URL_APP) || /^(data|blob):/.test(url)) return req.continue();
			const file = cdnFile(url);
			if (!file || !fs.existsSync(file)) return req.abort();
			req.respond({ body: fs.readFileSync(file), contentType: TYPES[path.extname(file)] || "application/octet-stream", headers: { "Access-Control-Allow-Origin": "*" } });
		});
	}
	// Sonst beantwortet der Service Worker die Anfragen nach dem Neuladen, an --cdn vorbei.
	await page.setBypassServiceWorker(true);
	await page.evaluateOnNewDocument(() => localStorage.setItem("impala67FollowSystemTheme", "1"));
	await page.goto(URL_APP, { waitUntil: "domcontentloaded" });
	await page.waitForFunction(() => document.querySelector("#sidebar button"), { timeout: 30_000 });
	await sleep(1000);
	await page.evaluate(async (json) => { await (await import("/db.js")).DB.importAll(json); }, data);
	return page;
}

async function run(prefix, width, height, dark, pick = /./) {
	const filter = only();
	const page = await session(width, height, dark);
	const click = async (label) => {
		const ok = await page.evaluate((text) => {
			const all = [...document.querySelectorAll("button, [data-act], a, [role=button]")].filter((e) => e.offsetParent && e.getBoundingClientRect().width);
			const name = (e) => (e.getAttribute("aria-label") || e.title || e.textContent || "").trim();
			const el = all.find((e) => name(e) === text) || all.find((e) => name(e).startsWith(text));
			el?.click();
			return el ? "" : all.map(name).filter(Boolean).join(" | ").slice(0, 1500);
		}, label);
		if (ok) throw new Error(`„${label}“ nicht gefunden. Sichtbar: ${ok}`);
		await sleep(1200);
	};
	const open = async (id) => { await page.evaluate(async (pid) => (await import("/tabs.js")).openPage(pid), id); await sleep(2000); };
	const scroll = async (n) => { await page.mouse.move(width / 2, height / 2); await page.mouse.wheel({ deltaY: height * 0.6 * n }); await sleep(800); };
	const views = [
		["home", async () => {}],
		["home-unten", async () => scroll(1)],
		["home-lernzeit", async () => { await page.evaluate(() => document.querySelector(".hv-time > summary")?.click()); await sleep(1200); await scroll(0.5); }],
		["notiz", async () => open("p-analysis")],
		["notiz-mitte", async () => { await open("p-analysis"); await scroll(1); }],
		["notiz-unten", async () => { await open("p-analysis"); await scroll(3); }],
		["heft", async () => open("h-blatt")],
		["karten", async () => click("Karteikarten")],
		["karten-lernen", async () => { await click("Karteikarten"); await click("Lernen"); }],
		["karten-antwort", async () => { await click("Karteikarten"); await click("Lernen"); await click("Antwort zeigen"); }],
		["chats", async () => click("Chats")],
		["bibliothek", async () => click("Bibliothek")],
		["wissensgraph", async () => { await click("Wissensgraph"); await sleep(2500); }],
		["papierkorb", async () => click("Papierkorb")],
		["einstellungen", async () => click("Einstellungen")],
		...["Darstellung", "KI", "Sync & Backup", "App"].map((part) => [`einst-${part.split(" ")[0].toLowerCase()}`, async () => { await click("Einstellungen"); await click(part); }]),
		["suche", async () => click("Suchen")],
	].filter(([n]) => pick.test(n)).map(([n, f]) => [`${prefix}-${n}`, f]);
	await runViews(views, {
		only: filter.length ? filter : undefined,
		shot: (name) => page.screenshot({ path: path.join(out, `${name}.png`) }),
		reset: async () => {
			await page.goto(URL_APP, { waitUntil: "domcontentloaded" });
			await page.waitForFunction(() => document.querySelector("#sidebar button"), { timeout: 30_000 });
			await sleep(1500);
		},
	});
	await page.browserContext().close();
}

const MAIN = /home$|notiz$|heft|karten$|wissensgraph|bibliothek|einstellungen/;
try {
	await Promise.all([
		run("tablet", 1280, 800, false),
		run("ipad", 1210, 834, false),
		run("tablet-dunkel", 1280, 800, true, MAIN),
		run("ipad-hoch", 834, 1210, false, MAIN),
	]);
} finally {
	await browser.close();
	server.kill();
}

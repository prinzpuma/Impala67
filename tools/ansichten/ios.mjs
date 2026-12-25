// Bilder der iPad-App im Simulator (macOS), mit den Beispieldaten aus demo.mjs. Bedient wird über die
// Entwickler-Bridge der App (App/DevBridge.swift): Dieses Skript spielt den MCP-Server.
// Aufruf: node tools/ansichten/ios.mjs --app <Impala67.app> --db <impala67.db> [--ziel ordner] [--nur home,heft]
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { WebSocketServer } from "ws";
import { only, option, outDir, runViews, sleep } from "./gemeinsam.mjs";
import { startKi } from "./ki-server.mjs";

const PKG = "org.impala67.app";
const PORT = 8767;
const out = outDir("ansichten/ipad");
const sim = (...args) => execFileSync("xcrun", ["simctl", ...args], { encoding: "utf8", maxBuffer: 64 << 20 });

/* ---- Bridge ---- */
let socket = null;
let calls = 0;
const open = new Map();
const server = new WebSocketServer({ port: PORT, host: "127.0.0.1" });
server.on("connection", (ws) => {
	socket = ws;
	ws.on("message", (raw) => {
		const msg = JSON.parse(raw);
		if (msg.callId == null) return;
		open.get(msg.callId)?.(msg.result);
		open.delete(msg.callId);
	});
	ws.on("close", () => { if (socket === ws) socket = null; });
});
async function call(tool, args = {}) {
	for (let i = 0; !socket && i < 60; i++) await sleep(500);
	if (!socket) throw new Error("App verbindet sich nicht mit der Bridge");
	const callId = ++calls;
	const result = await new Promise((resolve, reject) => {
		open.set(callId, resolve);
		setTimeout(() => reject(new Error(`${tool}: keine Antwort`)), 20_000);
		socket.send(JSON.stringify({ callId, tool, args }));
	});
	if (result?.error) throw new Error(result.error);
	return result;
}
async function tap(label, { last = false, wait = 1000 } = {}) {
	const { elements } = await call("impala_ui_tree", { limit: 800 });
	let hits = elements.filter((e) => e.label === label);
	if (!hits.length) hits = elements.filter((e) => e.label.startsWith(label));
	if (!hits.length) throw new Error(`„${label}“ nicht gefunden. Sichtbar: ${[...new Set(elements.map((e) => e.label).filter(Boolean))].join(" | ").slice(0, 1500)}`);
	const hit = hits.filter((e) => e.traits.includes("button"));
	const el = (hit.length ? hit : hits).at(last ? -1 : 0);
	const result = await call("impala_tap", { index: el.index });
	if (!result.ok) throw new Error(`„${label}“ nahm den Tipp nicht an`);
	await sleep(wait);
}
const page = async (id) => { await call("impala_run_ui_action", { action: "open_page", target: id }); await sleep(2000); };

/* ---- Simulator ---- */
const app = option("app");
const db = option("db");
const plist = (dir, ...args) => execFileSync("plutil", [...args, path.join(dir, "Info.plist")]);
/** Der Simulator lässt sich ohne Fenster nicht drehen: Eine Kopie der App erlaubt nur die gewünschte Lage. */
function variant(landscape) {
	const dir = path.join(path.dirname(app), landscape ? "quer" : "hoch", "Impala67.app");
	fs.rmSync(path.dirname(dir), { recursive: true, force: true });
	fs.cpSync(app, dir, { recursive: true, verbatimSymlinks: true });
	const list = JSON.stringify([landscape ? "UIInterfaceOrientationLandscapeRight" : "UIInterfaceOrientationPortrait"]);
	for (const key of ["UISupportedInterfaceOrientations~ipad", "UISupportedInterfaceOrientations~iphone", "UISupportedInterfaceOrientations"]) {
		try { plist(dir, "-remove", key); } catch { /* gab es nicht */ }
		plist(dir, "-insert", key, "-json", list);
	}
	try { plist(dir, "-remove", "UIRequiresFullScreen"); } catch { /* gab es nicht */ }
	plist(dir, "-insert", "UIRequiresFullScreen", "-bool", "YES");
	return dir;
}
let landscape = true;
let launchArgs = [];
function seedDatabase() {
	const files = path.join(sim("get_app_container", "booted", PKG, "data").trim(), "Library", "Application Support");
	fs.mkdirSync(files, { recursive: true });
	for (const suffix of ["", "-wal", "-shm"]) fs.rmSync(path.join(files, `impala67.db${suffix}`), { force: true });
	fs.copyFileSync(db, path.join(files, "impala67.db"));
}
async function start() {
	try { sim("terminate", "booted", PKG); } catch { /* lief nicht */ }
	socket = null;
	seedDatabase();
	sim("launch", "booted", PKG, "-impala67DevBridgeURL", `ws://127.0.0.1:${PORT}/?token=ansichten`, "-AppleLanguages", "(de)", "-AppleLocale", "de_DE", ...launchArgs);
	await call("ping");
	await sleep(2500);
}
const shot = async (name) => {
	const file = path.join(out, `${name}.png`);
	sim("io", "booted", "screenshot", file);
	// Das Gerät bleibt hochkant; eine Querformat-App liegt mittig dazwischen. Nur diese Fläche behalten.
	const [w, h] = execFileSync("sips", ["-g", "pixelWidth", "-g", "pixelHeight", file], { encoding: "utf8" }).match(/\d+$/gm).map(Number);
	if (landscape && h > w) execFileSync("sips", ["-c", String(Math.round((w * w) / h)), String(w), file]);
};

const nav = async (label) => { await tap(label); await sleep(1000); };
const down = async () => { await call("impala_run_ui_action", { action: "scroll_down" }); await sleep(1500); };
const worksheet = async () => {
	try { await tap("KI-Coach öffnen"); } catch { /* Panel ist schon offen */ }
	// Das leere Eingabefeld trägt keinen Namen: Es liegt gleich über „Anhängen“.
	const { elements } = await call("impala_ui_tree", { limit: 800 });
	const [x, y] = elements.find((e) => e.label === "Anhängen").frame;
	await call("impala_tap", { x: x + 80, y: y - 16 });
	await call("impala_type", { text: "Erstelle ein Arbeitsblatt zu Ableitungen" });
	await sleep(500);
	await tap("Senden");
	await sleep(20_000);
};
const views = (prefix) => [
	["home", async () => {}],
	["home-unten", down],
	["home-karte", async () => { await tap("Weißt du's noch?"); await sleep(1000); }],
	["home-lernzeit", async () => { await tap("Lernzeit"); await sleep(1500); await down(); }],
	["notiz", async () => page("p-analysis")],
	["notiz-mitte", async () => { await page("p-analysis"); await down(); }],
	["notiz-unten", async () => { await page("p-analysis"); await down(); await down(); await down(); }],
	["heft", async () => page("h-blatt")],
	["karten", async () => nav("Karteikarten")],
	["karten-lernen", async () => { await nav("Karteikarten"); await tap("Lernen"); await sleep(1200); }],
	["karten-antwort", async () => { await nav("Karteikarten"); await tap("Lernen"); await sleep(1200); await tap("Antwort zeigen"); await sleep(800); }],
	["chats", async () => nav("Chats")],
	["bibliothek", async () => nav("Bibliothek")],
	["wissensgraph", async () => { await nav("Wissensgraph"); await sleep(2500); }],
	["papierkorb", async () => nav("Papierkorb")],
	["einstellungen", async () => nav("Einstellungen")],
	...["Darstellung", "KI", "Sync & Backup", "App"].map((part) => [`einst-${part.split(" ")[0].toLowerCase()}`, async () => { await nav("Einstellungen"); await tap(part); }]),
	["suche", async () => { await call("impala_run_ui_action", { action: "search_ui" }); await sleep(1200); }],
	["ki-arbeitsblatt", worksheet],
	["ki-arbeitsblatt-heft", async () => { await worksheet(); await call("impala_run_ui_action", { action: "search_ui" }); await sleep(1200); await tap("Übung: Ableitungen"); await sleep(2500); }],
].map(([name, open]) => [`${prefix}-${name}`, open]);

const ki = startKi();
const filter = only();
const wanted = filter.length ? filter : undefined;
const run = async (list, quer, args) => {
	if (wanted && !list.some(([n]) => wanted.some((w) => n.includes(w)))) return;
	landscape = quer;
	launchArgs = args;
	sim("install", "booted", variant(quer));
	await runViews(list, { shot, only: wanted, reset: start });
};
try {
	sim("status_bar", "booted", "override", "--time", "9:41", "--batteryLevel", "100");
	await run(views("quer"), true, []);
	await run(views("quer-dunkel").filter(([n]) => /home$|notiz|heft|karten$|wissensgraph|bibliothek|einstellungen/.test(n)), true, ["-impala67Theme", "dark"]);
	await run(views("hoch").filter(([n]) => /home$|notiz$|heft|karten$|bibliothek|wissensgraph|einstellungen/.test(n)), false, []);
} finally {
	ki.close();
	ki.closeAllConnections();
	server.close();
	for (const ws of server.clients) ws.terminate();
}

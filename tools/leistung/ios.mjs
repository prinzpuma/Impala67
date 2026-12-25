// Leistung der iPad-App im Simulator (macOS), mit den Daten aus daten.mjs. Bedient wird über die Entwickler-Bridge;
// die Hänger des Hauptthreads meldet der Profiler der App, wo die Zeit bleibt, zeigt „sample“ von macOS.
// Aufruf: node tools/leistung/ios.mjs --app <Impala67.app> --db <impala67.db> [--nur notiz,heft]
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { BRIDGE_URL, call, closeBridge, forget, PKG, sim, tap } from "../ansichten/bridge.mjs";
import { only, option, runViews, sleep } from "../ansichten/gemeinsam.mjs";

const db = option("db");
sim("install", "booted", option("app"));
function seedDatabase() {
	const files = path.join(sim("get_app_container", "booted", PKG, "data").trim(), "Library", "Application Support");
	fs.mkdirSync(files, { recursive: true });
	for (const suffix of ["", "-wal", "-shm"]) fs.rmSync(path.join(files, `impala67.db${suffix}`), { force: true });
	fs.copyFileSync(db, path.join(files, "impala67.db"));
}
let pid = "";
async function start() {
	try { sim("terminate", "booted", PKG); } catch { /* lief nicht */ }
	forget();
	const began = Date.now();
	pid = sim("launch", "booted", PKG, "-impala67DevBridgeURL", BRIDGE_URL, "-impala67PerformanceProfiler", "YES", "-AppleLanguages", "(de)", "-AppleLocale", "de_DE").match(/: (\d+)/)[1];
	// Bis der Kern offen ist, antwortet die App mit einem Fehler.
	for (let i = 0; ; i++) {
		try { await call("impala_get_performance_trace", {}); break; } catch (e) { if (i > 300) throw e; await sleep(50); }
	}
	const ready = Date.now() - began;
	await sleep(4000);
	return ready;
}

/** Aufrufbaum des Hauptthreads: Stellen, unter denen viele Messpunkte liegen (1 Punkt etwa 1 ms), App zuerst. */
function hot(file, min = 60) {
	const lines = fs.readFileSync(file, "utf8").split("\n");
	const from = lines.findIndex((l) => /com\.apple\.main-thread/.test(l));
	const next = lines.findIndex((l, i) => i > from && /^ {4}\d+ Thread_/.test(l));
	const seen = new Map();
	for (const l of lines.slice(from + 1, next < 0 ? undefined : next)) {
		const m = l.match(/^[ +!:|]*?(\d+) (.+?) {2}\(in ([^)]+)\)/);
		if (m && Number(m[1]) >= min) seen.set(`${m[3]}: ${m[2]}`, Math.max(seen.get(`${m[3]}: ${m[2]}`) || 0, Number(m[1])));
	}
	const all = [...seen].filter(([n]) => !/RunLoop|_main$|: (main|start)$|UIApplicationMain|GSEventRun/.test(n));
	const own = all.filter(([n]) => n.startsWith("Impala67"));
	return [...own.slice(0, 30), ...all.filter((x) => !own.includes(x)).slice(0, 40)].map(([n, c]) => `   ${c} ms  ${n.slice(0, 200)}`).join("\n");
}
async function measure(name, act, settle = 3000) {
	await call("impala_get_performance_trace", { clear: true });
	const file = `/tmp/mess-${process.pid}.txt`;
	const probe = spawn("sample", [pid, "6", "1", "-mayDie", "-file", file], { stdio: ["ignore", "pipe", "pipe"] });
	let said = "";
	for (const out of [probe.stdout, probe.stderr]) out.on("data", (d) => { said += d; });
	const done = new Promise((resolve) => probe.on("exit", resolve));
	await sleep(400);
	await act();
	await sleep(settle);
	await done;
	const trace = await call("impala_get_performance_trace", {});
	const list = trace.records || trace.entries || trace.anomalies || [];
	console.log(`MESSWERT ${JSON.stringify({ name, eintraege: list.length ? list : trace }).slice(0, 2500)}`);
	console.log(fs.existsSync(file) ? hot(file) : `   (sample: ${said.trim().slice(0, 400)})`);
	fs.rmSync(file, { force: true });
}
const ui = (action, target) => call("impala_run_ui_action", { action, target });
const opens = (name, id) => measure(name, () => ui("open_page", id));
const scrolls = (name) => measure(name, async () => { for (let i = 0; i < 4; i++) { await ui("scroll_down"); await sleep(400); } }, 500);
/** Einen Textblock antippen, bis ein Eingabefeld offen ist. */
async function focusText() {
	const { elements } = await call("impala_ui_tree", { limit: 800 });
	const hits = elements.filter((e) => e.frame[0] > 300 && e.frame[1] > 150 && e.frame[1] < 700 && e.label.length > 30);
	for (const e of hits.slice(0, 8)) {
		await call("impala_tap", { index: e.index });
		await sleep(700);
		try { await call("impala_type", { text: "x" }); return; } catch { /* kein Textblock */ }
	}
	throw new Error(`Kein Textblock nimmt den Tipp an: ${(hits.length ? hits : elements).map((e) => `${e.traits} ${e.frame} ${e.label.slice(0, 30)}`).join(" | ")}`);
}
/** Zeile mit Enter; wartet höchstens 5 s, bis das Eingabefeld der neuen Zeile da ist. */
async function typeSoon(text, i) {
	const began = Date.now();
	for (;;) {
		try { await call("impala_type", { text, submit: true }); break; } catch (e) {
			if (Date.now() - began < 5000) { await sleep(50); continue; }
			const { elements } = await call("impala_ui_tree", { limit: 800 });
			throw new Error(`Nach Zeile ${i}: ${e.message} ${elements.map((x) => `${x.traits} ${x.frame} ${(x.label || x.value || "").slice(0, 30)}`).join(" | ").slice(0, 3000)}`);
		}
	}
	console.log(`   Zeile ${i}: Eingabefeld nach ${Date.now() - began} ms`);
	await sleep(150);
}
const typing = async (name) => {
	await focusText();
	await measure(name, async () => { for (const c of "messwert") { await call("impala_type", { text: c }); await sleep(150); } }, 1000);
	// Neue Blöcke bis unter den Bildrand: Das Eingabefeld muss jedes Mal mitkommen.
	await measure(name.replace("tippen", "20 Blöcke anfügen"), async () => { for (let i = 0; i < 20; i++) { await typeSoon(`Zeile ${i}`, i); } }, 1000);
};
const views = [
	["start", async () => { const all = []; for (let i = 0; i < 5; i++) all.push(await start()); console.log(`MESSWERT ${JSON.stringify({ name: "Start bis zur Antwort der App", ms: all })}`); }],
	["home", async () => scrolls("Startseite scrollen")],
	["notiz-mittel", async () => { await opens("Notiz (120 Blöcke) öffnen", "m-mittel"); await scrolls("Notiz (120 Blöcke) scrollen"); await typing("Notiz (120 Blöcke) tippen"); }],
	["notiz-lang", async () => { await opens("Notiz (1.000 Blöcke) öffnen", "m-lang"); await scrolls("Notiz (1.000 Blöcke) scrollen"); await typing("Notiz (1.000 Blöcke) tippen"); }],
	["heft", async () => { await opens("Heft öffnen", "m-heft"); await scrolls("Heft scrollen"); }],
	["pdf", async () => { await opens("PDF öffnen", "m-pdf"); await scrolls("PDF scrollen"); }],
	["karten", async () => measure("Karteikarten öffnen", () => tap("Karteikarten"))],
	["lernen", async () => {
		await tap("Karteikarten", { wait: 3000 });
		await measure("Lernen starten", () => tap("Lernen"));
		await measure("Antwort zeigen", () => tap("Antwort zeigen"));
	}],
	["coach", async () => measure("KI-Coach öffnen", () => tap("KI-Coach öffnen"))],
	["bibliothek", async () => measure("Bibliothek öffnen", () => tap("Bibliothek"))],
	["graph", async () => measure("Wissensgraph öffnen", () => tap("Wissensgraph"))],
	["chats", async () => measure("Chats öffnen", () => tap("Chats"))],
	["suche", async () => { await measure("Suche öffnen", () => ui("search_ui")); await measure("Suche tippen", async () => { for (const c of "energie") { await call("impala_type", { text: c }); await sleep(150); } }); }],
	["einstellungen", async () => measure("Einstellungen öffnen", () => tap("Einstellungen"))],
];
try {
	seedDatabase();
	execFileSync("sleep", ["1"]);
	await start();
	await sleep(8000);
	const wanted = only();
	await runViews(views, { only: wanted.length ? wanted : undefined, shot: async () => {}, reset: start });
} finally {
	closeBridge();
}

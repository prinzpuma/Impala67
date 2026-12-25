// Bilder der Android-App im laufenden Emulator, mit den Beispieldaten aus demo.mjs. Bedient wird über adb
// und den Baum von uiautomator (Text oder contentDescription), also genau wie mit dem Finger.
// Aufruf: node tools/ansichten/android.mjs --apk <debug.apk> --db <impala67.db> [--ziel ordner] [--nur home,heft]
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { only, option, outDir, runViews, sleep } from "./gemeinsam.mjs";
import { KI_PORT, startKi } from "./ki-server.mjs";

const PKG = "org.impala67.app";
const out = outDir("ansichten/android");
const adb = (...args) => execFileSync("adb", args, { encoding: "utf8", maxBuffer: 64 << 20, stdio: ["ignore", "pipe", "pipe"] });
const sh = (cmd) => adb("shell", cmd);

/* ---- Bedienen ---- */
function tree() {
	for (let i = 0; i < 4; i++) {
		try {
			sh("uiautomator dump /sdcard/ui.xml");
			const xml = sh("cat /sdcard/ui.xml");
			const nodes = [...xml.matchAll(/<node ([^>]*?)\/?>/g)].map((m) => {
				const at = (k) => (m[1].match(new RegExp(` ?${k}="([^"]*)"`)) || [])[1] || "";
				const [x1, y1, x2, y2] = (at("bounds").match(/\d+/g) || [0, 0, 0, 0]).map(Number);
				const text = (s) => s.replaceAll("&quot;", '"').replaceAll("&amp;", "&").replaceAll("&#10;", "\n");
				return { text: text(at("text")), desc: text(at("content-desc")), x1, y1, x2, y2 };
			});
			if (nodes.length > 3) return nodes;
		} catch { /* Oberfläche noch in Bewegung: gleich noch einmal */ }
	}
	throw new Error("Kein Bedienbaum");
}
const matches = (n, label) => n.text === label || n.desc === label;
const starts = (n, label) => n.text.startsWith(label) || n.desc.startsWith(label);
async function tap(label, { last = false, wait = 900 } = {}) {
	const nodes = tree().filter((n) => n.x2 > n.x1 && n.y2 > n.y1);
	let hits = nodes.filter((n) => matches(n, label));
	if (!hits.length) hits = nodes.filter((n) => starts(n, label));
	if (!hits.length) {
		const seen = [...new Set(nodes.map((n) => n.desc || n.text).filter(Boolean))].join(" | ");
		throw new Error(`„${label}“ nicht gefunden. Sichtbar: ${seen.slice(0, 1500)}`);
	}
	const n = last ? hits.at(-1) : hits[0];
	sh(`input tap ${(n.x1 + n.x2) >> 1} ${(n.y1 + n.y2) >> 1}`);
	await sleep(wait);
}
const sees = (label) => tree().some((n) => matches(n, label) || starts(n, label));
let size = [2560, 1600];
async function scroll(part = 0.6) {
	const [w, h] = size;
	const y = Math.round(h * (0.5 + part / 2));
	sh(`input swipe ${w >> 1} ${y} ${w >> 1} ${Math.round(y - h * part)} 500`);
	await sleep(800);
}

const shot = async (name) => {
	fs.writeFileSync(path.join(out, `${name}.png`), execFileSync("adb", ["exec-out", "screencap", "-p"], { maxBuffer: 64 << 20 }));
};

/* ---- Gerät ---- */
function seedDatabase(db) {
	sh(`am force-stop ${PKG}`);
	sh(`run-as ${PKG} rm -rf files/impala67.db files/impala67.db-wal files/impala67.db-shm`);
	sh(`run-as ${PKG} mkdir -p files`);
	adb("push", db, "/data/local/tmp/demo.db");
	sh("chmod 644 /data/local/tmp/demo.db");
	sh(`run-as ${PKG} cp /data/local/tmp/demo.db files/impala67.db`);
}
async function start() {
	sh(`am force-stop ${PKG}`);
	sh(`am start -W -n ${PKG}/.MainActivity`);
	await sleep(3500);
}
async function device(name, w, h, dpi, dark) {
	size = [w, h];
	sh(`am force-stop ${PKG}`);
	sh(`wm size ${w}x${h}`);
	sh(`wm density ${dpi}`);
	sh(`cmd uimode night ${dark ? "yes" : "no"}`);
	await sleep(4000);
	console.log(`== ${name} ${w}×${h} @${dpi}${dark ? " dunkel" : ""}`);
}

const apk = option("apk");
const db = option("db");
if (apk) adb("install", "-r", "-g", apk);
for (const k of ["window_animation_scale", "transition_animation_scale", "animator_duration_scale"]) sh(`settings put global ${k} 0`);
// Emulator: Die Systemoberfläche fragt sonst „Vollbildmodus anzeigen“ über der App.
sh("settings put secure immersive_mode_confirmations confirmed");
sh("settings put system accelerometer_rotation 0");

/** `narrow`: Telefon hochkant, die Seitenleiste liegt über dem Inhalt und geht mit dem Knopf oben links auf. */
const views = (prefix, narrow) => {
	const side = async () => { if (narrow) await tap(sees("☰") ? "☰" : "Linke Spalte ein-/ausklappen"); };
	const nav = async (label) => { await side(); await tap(label); await sleep(900); };
	const pageFromTree = async (title) => { await side(); await tap(title); await sleep(1500); };
	const worksheet = async () => {
		if (sees("KI öffnen")) await tap("KI öffnen");
		await tap("Frag deinen KI-Coach…");
		sh("input text Erstelle%sein%sArbeitsblatt%szu%sAbleitungen");
		await tap("Senden");
		await sleep(20_000);
	};
	return [
		["home", async () => {}],
		["home-unten", async () => { await scroll(); }],
		["home-karte", async () => { await tap("Weißt du's noch?"); await sleep(800); }],
		["home-lernzeit", async () => { if (narrow) await scroll(); await tap("Aufklappen"); await sleep(1500); await scroll(narrow ? 0.3 : 0.5); }],
		...(narrow ? [["seitenleiste", side]] : []),
		["notiz", async () => pageFromTree("Analysis: Ableitungen")],
		["notiz-mitte", async () => { await pageFromTree("Analysis: Ableitungen"); await scroll(); }],
		["notiz-unten", async () => { await pageFromTree("Analysis: Ableitungen"); await scroll(); await scroll(); await scroll(); }],
		["heft", async () => pageFromTree("Übungsblatt 4")],
		["karten", async () => nav("Karteikarten")],
		["karten-lernen", async () => { await nav("Karteikarten"); await tap("Lernen"); await sleep(1200); }],
		["karten-antwort", async () => { await nav("Karteikarten"); await tap("Lernen"); await sleep(1200); await tap("Antwort zeigen"); await sleep(800); }],
		["chats", async () => nav("Chats")],
		["bibliothek", async () => nav("Bibliothek")],
		["wissensgraph", async () => { await nav("Wissensgraph"); await sleep(2500); }],
		["papierkorb", async () => nav("Papierkorb")],
		["einstellungen", async () => nav("Einstellungen")],
		...["Darstellung", "KI", "Sync & Backup", "App"].map((part) => [`einst-${part.split(" ")[0].toLowerCase()}`, async () => { await nav("Einstellungen"); await tap(part, { last: true }); }]),
		["suche", async () => nav("Suchen")],
		["ki-arbeitsblatt", worksheet],
		["ki-arbeitsblatt-heft", async () => { await worksheet(); await start(); await nav("Suchen"); await tap("Übung: Ableitungen"); await sleep(2500); }],
	].map(([name, open]) => [`${prefix}-${name}`, open]);
};

let failed = [];
const run = async (list, filter = only()) => {
	const wanted = filter.length ? filter : undefined;
	if (wanted && !list.some(([n]) => wanted.some((w) => n.includes(w)))) return;
	failed = failed.concat(await runViews(list, { shot, only: wanted, reset: async () => { if (db) seedDatabase(db); await start(); } }));
};
const ki = startKi();
adb("reverse", `tcp:${KI_PORT}`, `tcp:${KI_PORT}`);
await device("Tablet", 2560, 1600, 320, false);
// Erster Start nach der Installation: Die App wird noch übersetzt, das Bild zeigte sonst den Startbildschirm.
await start();
await sleep(12_000);
await run(views("tablet", false));
await device("Tablet", 2560, 1600, 320, true);
await run(views("tablet-dunkel", false).filter(([n]) => /home$|notiz|heft|karten$|wissensgraph|bibliothek|einstellungen/.test(n)));
await device("Telefon", 1080, 2424, 420, false);
await run(views("telefon", true));
if (sees("Impala67 reagiert nicht") || failed.length) fs.writeFileSync(path.join(out, "logcat.txt"), adb("logcat", "-d", "-t", "1500", "*:W"));
ki.close();
ki.closeAllConnections();

// Leistung der Android-App im laufenden Emulator, mit den Daten aus daten.mjs. Gemessen wird die Zeit des
// Hauptthreads je Bild (dumpsys gfxinfo framestats), ohne das im Emulator langsame Zeichnen der Grafik.
// Aufruf: node tools/leistung/android.mjs --apk <messung.apk> --db <impala67.db> [--nur start,notiz] [--profil ja]
//         [--startprofil datei]   schreibt das Startprofil (baseline-prof.txt) statt zu messen
// Braucht ein Systemabbild, in dem „adb root“ geht (google_apis, nicht google_apis_playstore).
import fs from "node:fs";
import { adb, PKG, sh, tap, tree } from "../ansichten/adb.mjs";
import { only, option, runViews, sleep } from "../ansichten/gemeinsam.mjs";

const FILES = `/data/data/${PKG}/files`;
const PERF = "/data/local/tmp/mess.perf";
const profile = option("profil") === "ja";
const profileOut = option("startprofil");

/* ---- Gerät ---- */
adb("root");
await sleep(3000);
adb("wait-for-device");
adb("install", "-r", "-g", option("apk"));
for (const k of ["window_animation_scale", "transition_animation_scale", "animator_duration_scale"]) sh(`settings put global ${k} 1`);
sh("settings put secure immersive_mode_confirmations confirmed");
sh("settings put secure show_ime_with_hard_keyboard 0");
sh("settings put system accelerometer_rotation 0");
sh("wm size 2560x1600");
sh("wm density 320");
adb("push", option("db"), "/data/local/tmp/mess.db");
function seedDatabase() {
	sh(`am force-stop ${PKG}`);
	const owner = sh(`stat -c %U /data/data/${PKG}`).trim();
	sh(`mkdir -p ${FILES} && rm -f ${FILES}/impala67.db* && cp /data/local/tmp/mess.db ${FILES}/impala67.db`);
	sh(`chown -R ${owner}:${owner} ${FILES} && restorecon -R ${FILES}`);
}
/** Kaltstart; Dauer bis zum ersten Bild laut System. */
function launch() {
	sh(`am force-stop ${PKG}`);
	return Number((sh(`am start -W -n ${PKG}/.MainActivity`).match(/TotalTime: (\d+)/) || [])[1]);
}
const start = async () => { launch(); await sleep(5000); };

/* ---- Messen ---- */
/** Alle Bilder seit dem letzten Zurücksetzen: Wartezeit bis zum Beginn und Arbeit des Hauptthreads in ms. */
function frames() {
	const out = [];
	for (const part of sh(`dumpsys gfxinfo ${PKG} framestats`).split("---PROFILEDATA---")) {
		const lines = part.trim().split("\n");
		const head = lines[0].split(",");
		if (!head.includes("SyncQueued")) continue;
		const at = (row, name) => Number(row[head.indexOf(name)]);
		for (const line of lines.slice(1)) {
			const row = line.split(",");
			const begin = at(row, "HandleInputStart"), end = at(row, "SyncQueued"), due = at(row, "IntendedVsync");
			if (row.length < head.length - 1 || !(end > begin) || !(begin >= due)) continue;
			out.push({ due: due / 1e6, end: end / 1e6, wait: (begin - due) / 1e6, work: (end - begin) / 1e6 });
		}
	}
	return out.sort((a, b) => a.due - b.due);
}
const results = [];
/** `act` ausführen, danach die Bilder auswerten. Mit `--profil ja` zusätzlich, wo die Zeit geblieben ist. */
async function measure(name, act, settle = 2500) {
	sh(`dumpsys gfxinfo ${PKG} reset`);
	const pid = sh(`pidof ${PKG}`).trim();
	const began = Number(sh("cat /proc/uptime").split(" ")[0]) * 1000;
	if (profile) sh(`nohup simpleperf record -p ${pid} -t ${pid} -e cpu-clock -f 1000 -g --duration 6 -o ${PERF} > /dev/null 2>&1 &`);
	await act();
	await sleep(profile ? 7500 : settle);
	const list = frames();
	const work = list.map((f) => f.work).sort((a, b) => a - b);
	const longest = Math.max(0, ...list.map((f) => f.wait + f.work));
	const p = (q) => Math.round(work[Math.floor((work.length - 1) * q)] ?? 0);
	const row = { name, bilder: list.length, "längster Hänger": Math.round(longest), "Arbeit max": p(1), "95 %": p(0.95), "50 %": p(0.5), "über 32 ms": list.filter((f) => f.wait + f.work > 32).length, "letztes Bild nach": Math.round((list.at(-1)?.end ?? began) - began) };
	results.push(row);
	console.log(`MESSWERT ${JSON.stringify(row)}`);
	if (profile) hot(name, pid);
}
/** Teuerste Stellen auf dem Hauptthread, eigene Klassen und Kern zuerst. */
function hot(name, pid) {
	const report = sh(`simpleperf report -i ${PERF} --tids ${pid} --children --sort symbol --percent-limit 1.5 2>/dev/null | cut -c1-230`).split("\n");
	const own = report.filter((l) => /org\.impala67|uniffi|impala_/.test(l)).slice(0, 45);
	const rest = report.filter((l) => /%/.test(l) && !own.includes(l)).slice(0, 45);
	console.log(`-- ${name}: eigener Code (mit Aufgerufenem, allein)\n${own.join("\n")}\n-- ${name}: übriger Code\n${rest.join("\n")}`);
}

/* ---- Schritte ---- */
const at = (label) => {
	const n = tree().find((x) => x.x2 > x.x1 && (x.text === label || x.desc === label || x.text.startsWith(label) || x.desc.startsWith(label)));
	if (!n) throw new Error(`„${label}“ nicht gefunden. Sichtbar: ${[...new Set(tree().map((x) => x.desc || x.text).filter(Boolean))].join(" | ").slice(0, 1200)}`);
	return [(n.x1 + n.x2) >> 1, (n.y1 + n.y2) >> 1];
};
/** Ziel zuerst suchen (der Baum kostet die App selbst Zeit), dann erst messen und tippen. */
const tapMeasured = async (name, label, settle) => {
	const [x, y] = at(label);
	await sleep(1500);
	await measure(name, async () => sh(`input tap ${x} ${y}`), settle);
};
const swipe = (from, to, ms = 250) => sh(`input swipe 1500 ${from} 1500 ${to} ${ms}`);
const scrolling = async (name) => measure(name, async () => { for (let i = 0; i < 4; i++) swipe(1200, 400); swipe(500, 1200); }, 800);
const typing = async (name) => {
	sh("input tap 1500 900");
	await sleep(2500);
	await measure(name, async () => { for (const c of "messwert") { sh(`input text ${c}`); await sleep(120); } }, 1500);
};
const views = [
	["start", async () => {
		// „mitgeliefert“: wie nach dem Installieren, nur mit dem Startprofil aus der APK (ohne Gelerntes vom Gerät).
		for (const mode of ["verify", "mitgeliefert", "speed"]) {
			if (mode === "mitgeliefert") {
				sh(`am force-stop ${PKG}; pm art clear-app-profiles ${PKG}`);
				sh(`am broadcast --include-stopped-packages -a androidx.profileinstaller.action.INSTALL_PROFILE -n ${PKG}/androidx.profileinstaller.ProfileInstallReceiver`);
				await sleep(3000);
			}
			sh(`cmd package compile -f -m ${mode === "mitgeliefert" ? "speed-profile" : mode} ${PKG}`);
			const times = [];
			for (let i = 0; i < 6; i++) { times.push(launch()); await sleep(3000); }
			console.log(`MESSWERT ${JSON.stringify({ name: `Start (${mode})`, erstesBild: times })}`);
		}
	}],
	["home", async () => { await measure("Startseite nach Kaltstart", async () => launch(), 5000); await scrolling("Startseite scrollen"); }],
	["notiz-mittel", async () => { await tapMeasured("Notiz (120 Blöcke) öffnen", "Messnotiz mittel"); await scrolling("Notiz (120 Blöcke) scrollen"); await typing("Notiz (120 Blöcke) tippen"); }],
	["notiz-lang", async () => { await tapMeasured("Notiz (1.000 Blöcke) öffnen", "Messnotiz lang"); await scrolling("Notiz (1.000 Blöcke) scrollen"); await typing("Notiz (1.000 Blöcke) tippen"); }],
	["heft", async () => {
		await tapMeasured("Heft öffnen", "Messheft", 3500);
		await scrolling("Heft scrollen");
		await measure("Heft zeichnen", async () => { for (let i = 0; i < 6; i++) sh(`input stylus swipe ${1000 + i * 60} 500 ${1300 + i * 60} 900 200`); }, 1500);
	}],
	["pdf", async () => { await tapMeasured("PDF öffnen", "Messskript PDF", 4000); await scrolling("PDF scrollen"); }],
	["karten", async () => { await tapMeasured("Karteikarten öffnen", "Karteikarten", 3500); await scrolling("Karteikarten scrollen"); }],
	["lernen", async () => {
		await tap("Karteikarten", { wait: 3000 });
		await tapMeasured("Lernen starten", "Lernen");
		await tapMeasured("Antwort zeigen", "Antwort zeigen");
	}],
	["coach", async () => tapMeasured("KI-Coach öffnen", "Frag deinen KI-Coach…")],
	["bibliothek", async () => { await tapMeasured("Bibliothek öffnen", "Bibliothek"); await scrolling("Bibliothek scrollen"); }],
	["graph", async () => tapMeasured("Wissensgraph öffnen", "Wissensgraph", 5000)],
	["chats", async () => tapMeasured("Chats öffnen", "Chats")],
	["suche", async () => {
		await tapMeasured("Suche öffnen", "Suchen");
		await measure("Suche tippen", async () => { for (const c of "energie") { sh(`input text ${c}`); await sleep(120); } }, 3000);
	}],
	["einstellungen", async () => tapMeasured("Einstellungen öffnen", "Einstellungen")],
];

seedDatabase();
await start();
await sleep(15_000);
const wanted = only();
if (profileOut) {
	// Startprofil: Start und die wichtigsten Wege laufen lassen, dann schreibt ART die benutzten Methoden heraus.
	sh(`cmd package compile --reset ${PKG}`);
	for (let i = 0; i < 3; i++) await start();
	for (const label of ["Messnotiz mittel", "Messheft", "Karteikarten", "Bibliothek", "Suchen"]) {
		await start();
		await tap(label, { wait: 3000 }).catch((e) => console.log(e.message));
		for (let i = 0; i < 4; i++) swipe(1200, 400);
		await sleep(1000);
	}
	await start();
	sh(`kill -10 ${sh(`pidof ${PKG}`).trim()}`);
	await sleep(4000);
	console.log(sh(`pm dump-profiles --dump-classes-and-methods ${PKG}`));
	fs.writeFileSync(profileOut, sh(`cat /data/misc/profman/${PKG}-primary.prof.txt`));
	console.log(`Startprofil: ${fs.statSync(profileOut).size} Bytes`);
} else {
	const failed = await runViews(views, { only: wanted.length ? wanted : undefined, shot: async () => {}, reset: start });
	console.log("\n| Ablauf | längster Hänger | Arbeit je Bild (95 %) | Bilder über 32 ms |\n|---|---|---|---|");
	for (const r of results) console.log(`| ${r.name} | ${r["längster Hänger"]} ms | ${r["95 %"]} ms | ${r["über 32 ms"]} von ${r.bilder} |`);
	if (failed.length) console.log(adb("logcat", "-d", "-t", "300", "*:E"));
	const crashes = adb("logcat", "-d", "-b", "crash").trim();
	if (crashes.includes("FATAL")) console.log(`ABSTURZ\n${crashes.slice(0, 20_000)}`);
}

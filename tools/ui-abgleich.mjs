#!/usr/bin/env node
// UI-Abgleich: liest die sichtbaren Texte (Buttons, Titel, Dialoge, Einstellungen, Hinweise …) aus PWA,
// Android und iPad und zeigt je PWA-Datei, welche davon in den nativen Apps fehlen.
// Warum Textvergleich: Die nativen Apps übernehmen Texte und Verhalten der PWA (AGENTS.md §1). Ein Text,
// der nur in der PWA vorkommt, ist darum fast immer eine Funktion oder ein Dialog, der nativ noch fehlt –
// oder ein Text, den die PWA geändert hat und die Apps noch nicht. Ergänzt den Funktionskatalog
// (tools/paritaet.mjs), muss aber nicht von Hand gepflegt werden. Nicht mitgezählt werden Bereiche ohne native
// Umsetzung (NOCH_NICHT_NATIV), reine Browser-Texte und zusammengesetzte Bruchstücke – sie stehen am Ende der Datei.
//   node tools/ui-abgleich.mjs                 schreibt docs/UI-ABGLEICH.md
//   node tools/ui-abgleich.mjs <teil> [<teil>] zeigt nur PWA-Dateien, deren Name <teil> enthält, mit allen Texten in der Konsole
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const OUT = path.join(ROOT, "docs/UI-ABGLEICH.md");
const FILTER = process.argv.slice(2).filter((a) => !a.startsWith("-"));
const rel = (p) => path.relative(ROOT, p).split(path.sep).join("/");

// Dateien ohne Oberfläche (Worker, Brücken, Kern-Hüllen) und lokale Geheimnisse nie einlesen.
const SKIP = [
	/^web\/core\//, /^web\/config\.local/, /^web\/test-/, /-worker\.js$/, /^web\/service-worker\.js$/, /^web\/mcp-bridge/,
	/^web\/rust-core\.js$/, /^ios\/Impala67\/Core\/Generated\//, /DevBridge/,
];
// Zeilen mit Protokollausgaben zählen nicht als Oberfläche.
const LOG_LINE = /\b(console\.\w+|Log\.[vdiwe]|println|debugPrint|NSLog|os_log|logger\.\w+|print)\(/;

function walk(dir, exts, out = []) {
	if (!fs.existsSync(dir)) return out;
	for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
		if (e.name.startsWith(".") || e.name === "build" || e.name === "node_modules") continue;
		const full = path.join(dir, e.name);
		if (e.isDirectory()) walk(full, exts, out);
		else if (exts.some((x) => e.name.endsWith(x)) && !SKIP.some((r) => r.test(rel(full)))) out.push(full);
	}
	return out;
}

// ---- String-Literale aus Code holen (Kommentare, Regex-Literale und Interpolationen beachten) ----
function isRegexStart(src, i) {
	let j = i - 1;
	while (j >= 0 && /\s/.test(src[j])) j--;
	if (j < 0 || "(,=:[!&|?{};+-*%<>~^".includes(src[j])) return true;
	return /\b(return|typeof|case|in|of)$/.test(src.slice(Math.max(0, j - 6), j + 1));
}
function skipRegex(src, i) {
	let cls = false;
	for (i++; i < src.length; i++) {
		const c = src[i];
		if (c === "\\") { i++; continue; }
		if (c === "\n") return i;
		if (cls) { if (c === "]") cls = false; } else if (c === "[") cls = true;
		else if (c === "/") { i++; while (/[a-z]/.test(src[i] || "")) i++; return i; }
	}
	return i;
}
// Liest Code ab i; mit open/close endet es hinter der passenden schließenden Klammer (Interpolation).
function scan(src, i, lang, out, open = null, close = null) {
	let depth = 0;
	while (i < src.length) {
		const c = src[i], d = src[i + 1];
		if (c === "/" && d === "/") { const e = src.indexOf("\n", i); i = e < 0 ? src.length : e; continue; }
		if (c === "/" && d === "*") { const e = src.indexOf("*/", i + 2); i = e < 0 ? src.length : e + 2; continue; }
		if (c === "/" && lang === "js" && isRegexStart(src, i)) { i = skipRegex(src, i); continue; }
		if (c === '"' && lang !== "js" && src.startsWith('"""', i)) { i = readString(src, i + 3, '"""', lang, out); continue; }
		if (c === '"' || (c === "'" && lang === "js") || (c === "`" && lang === "js")) { i = readString(src, i + 1, c, lang, out); continue; }
		if (c === "'" && lang === "kotlin") { i += src[i + 1] === "\\" ? 4 : 3; while (i < src.length && src[i - 1] !== "'") i++; continue; }
		if (close) {
			if (c === open) depth++;
			else if (c === close) { if (depth === 0) return i + 1; depth--; }
		}
		i++;
	}
	return i;
}
function readString(src, i, end, lang, out) {
	let buf = "";
	const flush = () => { out.push(buf); buf = ""; };
	while (i < src.length) {
		if (src.startsWith(end, i)) { flush(); return i + end.length; }
		const c = src[i];
		if (c === "\n" && (end === '"' || end === "'")) { flush(); return i; }
		if (c === "\\") {
			const e = src[i + 1];
			if (lang === "swift" && e === "(") { flush(); i = scan(src, i + 2, lang, out, "(", ")"); continue; }
			if (e === "u" && /^[0-9a-fA-F]{4}$/.test(src.slice(i + 2, i + 6))) { buf += String.fromCharCode(parseInt(src.slice(i + 2, i + 6), 16)); i += 6; continue; }
			buf += e === "n" || e === "t" ? " " : e;
			i += 2;
			continue;
		}
		if (c === "$" && src[i + 1] === "{" && (lang === "kotlin" || end === "`")) { flush(); i = scan(src, i + 2, lang, out, "{", "}"); continue; }
		if (c === "$" && lang === "kotlin" && /[A-Za-z_]/.test(src[i + 1] || "")) { flush(); i++; while (/\w/.test(src[i] || "")) i++; continue; }
		buf += c;
		i++;
	}
	flush();
	return i;
}

// ---- HTML-Text (index.html, HTML in JS-Strings, strings.xml) ----
const ATTR_RE = /\b(?:title|aria-label|placeholder|alt|label|data-tip|data-label)\s*=\s*"([^"]*)"/gi;
function htmlPieces(s) {
	const out = [];
	s = s.replace(/<(script|style)\b[\s\S]*?<\/\1>/gi, " ").replace(/<!--[\s\S]*?-->/g, " ");
	for (const m of s.matchAll(ATTR_RE)) out.push(m[1]);
	// Bruchstücke aus zusammengesetzten Strings: Anfang mitten im Tag ('">Text') und offenes Tag am Ende abschneiden.
	const gt = s.indexOf(">"), lt = s.indexOf("<");
	if (gt >= 0 && (lt < 0 || gt < lt)) s = s.slice(gt + 1);
	const lastLt = s.lastIndexOf("<");
	if (lastLt >= 0 && s.indexOf(">", lastLt) < 0) s = s.slice(0, lastLt);
	for (const part of s.split(/<[^>]*>/)) out.push(part);
	return out;
}
function pieces(file, src) {
	if (file.endsWith(".html")) return htmlPieces(src);
	if (file.endsWith(".xml")) return [...src.matchAll(/<string\b[^>]*>([\s\S]*?)<\/string>/g)].map((m) => m[1].replace(/\\(.)/g, "$1"));
	const lang = file.endsWith(".kt") ? "kotlin" : file.endsWith(".swift") ? "swift" : "js";
	const clean = src.split("\n").map((l) => (LOG_LINE.test(l) ? "" : l)).join("\n");
	const raw = [];
	scan(clean, 0, lang, raw);
	return raw.flatMap((s) => (/<\/?[a-z][^>]*>|^[^<]*">|<[a-z]+\b[^>]*$/i.test(s) ? htmlPieces(s) : [s]));
}

// ---- Was ist ein Oberflächentext? ----
const ENT = { "&nbsp;": " ", "&amp;": "&", "&hellip;": "…", "&quot;": '"', "&lt;": "<", "&gt;": ">", "&shy;": "" };
function display(s) {
	return s.replace(/&[a-z]+;/g, (e) => ENT[e] ?? e).replace(/\.\.\./g, "…").replace(/\s+/g, " ")
		.replace(/^[\s:·–—\-•,.(+|/]+|[\s:·–—\-•,(+|/]+$/g, "").trim();
}
// Tastenkürzel im Titel („Kursiv (Strg+I)“) gibt es nur am Rechner – der Text dahinter zählt.
const keyOf = (t) => t.toLowerCase().replace(/\s*\((?:strg|ctrl|alt|⌘|⇧|shift)[^)]*\)$/, "").replace(/[.…?!:]+$/, "").replace(/[„“"«»]/g, "").trim();
// Bruchstück: Die PWA setzt den Satz erst beim Anzeigen zusammen („3 Karten“, „Stapel „X“ löschen?“, „Update v1.2“).
// Erkennbar an der Nahtstelle: Anfang mit Schlussanführung, Klammer-Ende oder klein weiter („ Karten sind“),
// Ende mit öffnender Anführung („Stapel „“), einzelnem Buchstaben („Update v“) oder Wort + Leerzeichen („Limit “).
// Ein Satz mit Satzzeichen vor der Naht („Fehler: “ + Meldung) bleibt ganz.
const BRUCH = /^(?:[“”»]|\s*[)·,;]|\s+\p{Ll})|(?:[„«~]\s*|(?:^|\s)\p{L}|[\p{L}\d]\s+)$/u;
function isUiText(t) {
	if (t.length < 2 || t.length > 120 || !/\p{L}/u.test(t)) return false;
	if (/[{};=<>\\`]|=>|https?:|^[.#[@]|\d(px|rem|em|vh|vw|ms|dp|sp)\b|^[a-z-]+:\s/.test(t)) return false;
	const words = t.split(" ");
	if (words.length === 1) {
		// Einzelwörter nur als großgeschriebene Wörter („Löschen“, „KI-Zeitstrahl“), keine Bezeichner wie „pageId“ oder „ImpalaStore“.
		return /^\p{Lu}[\p{L}\-]*\d*$/u.test(t) && !/\p{Ll}\p{Lu}/u.test(t) && !/^[\p{Lu}\d_]{6,}$/u.test(t);
	}
	// Mehrere Wörter: Klassenlisten, Schriftnamen und Code-Schlüsselwörter („btn btn-sm“, „use strict“) bestehen nur aus ASCII-Kleinbuchstaben.
	if (words.every((w) => /^[a-z0-9_\-.,/()%']*$/.test(w))) return false;
	// Ganz kleingeschriebene Wortlisten sind Suchbegriffe (z. B. Einstellungssuche), kein sichtbarer Text.
	if (!/\p{Lu}/u.test(t)) return false;
	return !words.some((w) => /^[a-z]+[A-Z]\w*$|\w\.\w+\(|^[a-z_]+\.[a-z_.]+$/.test(w));
}

// ---- Einlesen ----
const PLATTFORMEN = {
	web: { name: "PWA", files: walk(path.join(ROOT, "web"), [".js", ".html"]) },
	android: { name: "Android", files: walk(path.join(ROOT, "android/app/src/main"), [".kt", ".xml"]).filter((f) => f.endsWith(".kt") || f.endsWith("strings.xml")) },
	ios: { name: "iPad", files: walk(path.join(ROOT, "ios/Impala67"), [".swift"]) },
};
const texte = new Map(); // key -> { text, web: Set, android: Set, ios: Set }
for (const [plattform, { files }] of Object.entries(PLATTFORMEN)) {
	for (const file of files) {
		const name = path.basename(file);
		for (const p of pieces(file, fs.readFileSync(file, "utf8"))) {
			const t = display(p);
			const bruch = plattform === "web" && BRUCH.test(p);
			if (!isUiText(t)) continue;
			const k = keyOf(t);
			if (!texte.has(k)) texte.set(k, { text: t, web: new Set(), android: new Set(), ios: new Set() });
			const e = texte.get(k);
			if (plattform === "web" && (!e.web.size || (e.bruch && !bruch))) e.text = t; // Schreibweise der PWA ist die Vorlage
			if (plattform === "web") e.bruch = bruch && e.bruch !== false; // nur Bruchstück, wenn es nirgends ganz vorkommt
			e[plattform].add(name);
		}
	}
}

// ---- Auswerten ----
const ALLGEMEIN = 3; // Texte in so vielen PWA-Dateien („Abbrechen“, „Löschen“) bilden eine eigene Gruppe
// Ausgeblendet, damit die Zahlen echte Lücken zeigen:
// • Bereiche, die es nativ bewusst noch nicht gibt (Funktionskatalog: ❌ in beiden Apps). Fällt weg, sobald gebaut wird.
const NOCH_NICHT_NATIV = { "KI-Zeitstrahl": /^zeitstrahl/ };
// • Texte, die es nur im Browser geben kann (Speicher, Worker, Bibliotheken, Tastatur). ai.js: Werkzeug- und
//   Protokollmeldungen der PWA-KI; in den Apps kommen sie aus dem Kern (core/impala-ai).
// • Bereiche, die eine App bewusst anders löst (Systemfunktion statt PWA-Oberfläche): zählen nur für die andere App.
const ANDERS_GELOEST = { ios: { "Scanner (iPad nutzt die Dokumentenkamera von VisionKit)": /^heft-scanner/ } };
const NUR_PWA_DATEI = /^(ai|settings-shortcuts)\.js$/; // settings-shortcuts.js: Tastenkürzel-Liste (Tastatur am Rechner)
const NUR_PWA_TEXT = /IndexedDB|Service ?Worker|-Worker\b|Tesseract|KaTeX|Browser|Strg\+|⌘|Mausrad|HTTP|Dev-Server|\.js\b|^App neu laden$/i;
const all = [...texte.values()];
const nativ = { android: all.filter((e) => e.android.size), ios: all.filter((e) => e.ios.size) };
const nurIn = (e, re) => [...e.web].every((f) => re.test(f));
const ausgeblendet = new Map(); // Grund -> Texte
for (const e of all.filter((x) => x.web.size)) {
	// Bruchstück zählt als vorhanden, wenn eine App einen Text hat, der es enthält („Update v“ in „Update verfügbar: v“).
	if (e.bruch) for (const p of ["android", "ios"]) {
		const k = keyOf(e.text);
		const treffer = !e[p].size && k.length >= 3 && nativ[p].find((n) => keyOf(n.text).includes(k));
		if (treffer) e[p].add([...treffer[p]][0]);
	}
	for (const [p, bereiche] of Object.entries(ANDERS_GELOEST)) {
		const g = Object.keys(bereiche).find((b) => nurIn(e, bereiche[b]));
		if (!g || e[p].size) continue;
		e.ohne = p;
		if (!ausgeblendet.has(g)) ausgeblendet.set(g, []);
		ausgeblendet.get(g).push(e.text);
	}
	const fehltBeiden = !e.android.size && !e.ios.size;
	const grund = Object.keys(NOCH_NICHT_NATIV).find((g) => nurIn(e, NOCH_NICHT_NATIV[g]))
		|| (fehltBeiden && (nurIn(e, NUR_PWA_DATEI) || NUR_PWA_TEXT.test(e.text)) && "Nur PWA (Browser, Tastatur, Web-KI)")
		|| (fehltBeiden && e.bruch && e.text.split(" ").length < 4 && "Bruchstücke ohne Treffer"); // längere bleiben: meist ein echter Dialogtext
	if (!grund) continue;
	e.aus = true;
	if (!ausgeblendet.has(grund)) ausgeblendet.set(grund, []);
	ausgeblendet.get(grund).push(e.text);
}
const webTexte = all.filter((e) => e.web.size && !e.aus);
const gruppen = new Map();
for (const e of webTexte) {
	for (const f of e.web.size >= ALLGEMEIN ? ["Allgemein (in vielen Dialogen)"] : e.web) {
		if (!gruppen.has(f)) gruppen.set(f, []);
		gruppen.get(f).push(e);
	}
}
// Gegenstück: die native Datei, die die meisten Texte dieser PWA-Datei enthält.
function gegenstueck(list, plattform) {
	const n = new Map();
	for (const e of list) for (const f of e[plattform]) n.set(f, (n.get(f) || 0) + 1);
	const best = [...n].sort((a, b) => b[1] - a[1])[0];
	return best ? best[0] : "–";
}
const zaehlt = (e, p) => e.ohne !== p;
const anzahl = (list, p) => list.filter((e) => zaehlt(e, p)).length;
const fehlt = (list, p) => list.filter((e) => zaehlt(e, p) && !e[p].size).length;
const stats = [...gruppen].map(([datei, list]) => ({
	datei, list: list.sort((a, b) => a.text.localeCompare(b.text, "de")),
	fa: fehlt(list, "android"), fi: fehlt(list, "ios"),
	ga: gegenstueck(list, "android"), gi: gegenstueck(list, "ios"),
})).sort((a, b) => b.fa + b.fi - (a.fa + a.fi) || a.datei.localeCompare(b.datei));

const mark = (e, p) => (!zaehlt(e, p) ? "–" : e[p].size ? "✓" : "✗");
const pct = (a, b) => (b ? Math.round((a / b) * 100) : 100) + " %";

if (FILTER.length) {
	for (const s of stats.filter((s) => FILTER.some((f) => s.datei.includes(f)))) {
		console.log(`\n${s.datei}  (${s.list.length} Texte · Android fehlt ${s.fa} · iPad fehlt ${s.fi} · Gegenstück: ${s.ga} / ${s.gi})`);
		for (const e of s.list) console.log(`  ${mark(e, "android")} ${mark(e, "ios")}  ${e.text}`);
	}
	console.log("\nSpalten: Android, iPad");
	process.exit(0);
}

const esc = (t) => t.replace(/\|/g, "\\|");
const gA = anzahl(webTexte, "android"), gI = anzahl(webTexte, "ios");
const nA = gA - fehlt(webTexte, "android"), nI = gI - fehlt(webTexte, "ios");
const L = [];
L.push("# UI-Abgleich: PWA-Texte in Android und iPad", "");
L.push("<!-- Erzeugt von tools/ui-abgleich.mjs (npm run ui:abgleich), nicht von Hand ändern. -->", "");
L.push("Automatischer Abgleich aller sichtbaren Texte (Buttons, Titel, Dialoge, Einstellungen, Hinweise). Die PWA ist die Vorlage:",
	"Fehlt ein PWA-Text in einer App, fehlt dort meist der Dialog oder die Funktion – oder die App hat einen älteren Wortlaut.",
	"Für einen einzelnen Dialog: `node tools/ui-abgleich.mjs <dateiname>` zeigt alle Texte mit ✓/✗ in der Konsole.",
	"Nicht mitgezählt (Liste am Ende): " + [...ausgeblendet].map(([g, l]) => `${g} ${l.length}`).join(" · ") + ".", "");
L.push(`**${webTexte.length} PWA-Texte** · Android hat ${nA} von ${gA} (${pct(nA, gA)}) · iPad hat ${nI} von ${gI} (${pct(nI, gI)})`, "");
L.push("## Übersicht", "", "| PWA-Datei | Texte | fehlt Android | fehlt iPad | Gegenstück Android | Gegenstück iPad |", "|---|---:|---:|---:|---|---|");
for (const s of stats) L.push(`| [${s.datei}](#${anker(s.datei)}) | ${s.list.length} | ${s.fa || "–"} | ${s.fi || "–"} | ${s.ga} | ${s.gi} |`);
L.push("", "## Fehlende Texte je PWA-Datei", "");
for (const s of stats) {
	if (!s.fa && !s.fi) continue;
	L.push(`### ${s.datei}`, "", `${s.list.length} Texte · Android ${pct(anzahl(s.list, "android") - s.fa, anzahl(s.list, "android"))} · iPad ${pct(anzahl(s.list, "ios") - s.fi, anzahl(s.list, "ios"))}`, "");
	L.push("| Text | Android | iPad |", "|---|:-:|:-:|");
	for (const e of s.list) if (mark(e, "android") === "✗" || mark(e, "ios") === "✗") L.push(`| ${esc(e.text)} | ${mark(e, "android")} | ${mark(e, "ios")} |`);
	L.push("");
}
L.push("## Nicht mitgezählt", "", "Bereiche ohne native Umsetzung, Bereiche, die eine App anders löst (zählen nur dort nicht), reine Browser-Texte und zusammengesetzte Bruchstücke, die keine App enthält.", "");
for (const [g, list] of ausgeblendet) {
	L.push(`<details><summary>${g}: ${list.length} Texte</summary>`, "", [...new Set(list)].sort((a, b) => a.localeCompare(b, "de")).map(esc).join(" · "), "", "</details>", "");
}
L.push("## Nur in den nativen Apps", "", "Texte ohne PWA-Gegenstück: native Extras, Plattform-Texte oder ein Wortlaut, den die PWA inzwischen geändert hat.", "");
for (const p of ["android", "ios"]) {
	const nur = all.filter((e) => e[p].size && !e.web.size);
	const jeDatei = new Map();
	for (const e of nur) for (const f of e[p]) { if (!jeDatei.has(f)) jeDatei.set(f, []); jeDatei.get(f).push(e.text); }
	L.push(`<details><summary>${PLATTFORMEN[p].name}: ${nur.length} Texte</summary>`, "");
	for (const [f, list] of [...jeDatei].sort((a, b) => a[0].localeCompare(b[0]))) L.push(`- **${f}**: ${list.sort().map(esc).join(" · ")}`);
	L.push("", "</details>", "");
}
function anker(t) { return t.toLowerCase().replace(/[^\p{L}\p{N} -]/gu, "").replace(/ /g, "-"); }

fs.writeFileSync(OUT, L.join("\n"));
console.log(`UI-Abgleich: ${webTexte.length} PWA-Texte · Android ${pct(nA, gA)} · iPad ${pct(nI, gI)} → ${rel(OUT)}`);

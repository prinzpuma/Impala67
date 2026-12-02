#!/usr/bin/env node
// Baut aus den On-Policy-Läufen (Colab, Phase 9 in AGENTS.md) die Daten für Training 5:
//   data/v5_sft_train.jsonl / data/v5_sft_val.jsonl  – bestandene Läufe (+ Teilerfolge bis zur letzten bestandenen Runde)
//   data/v5_dpo.jsonl                                – Paare: gleiche erste Nutzerfrage, bestandene vs. gescheiterte Antwort
// Spätere Läufe ersetzen frühere derselben Aufgabe (z. B. v5_runs2 nach App-Korrekturen).
// Claude-Korrekturen (Denkfehler) stehen in data/v5_corrections.jsonl:
//   { "id": "<Lauf-ID>", "drop": true, "why": "…" }  oder
//   { "id": "<Lauf-ID>", "msg": <Index>, "reasoning_content"?: "…", "content"?: "…", "why": "…" }  oder
//   { "id": "<Lauf-ID>", "msg": <Index>, "field": "reasoning_content"|"content", "search": "…", "replace": "…", "why": "…" }
// Mehrere Dateien data/v5_corrections*.jsonl werden zusammengeführt.
// Aufruf: node training/build_v5_dataset.mjs [--runs v5_runs,v5_runs2] [--val 0.08] [--keep-easy 2] [--out <Ordner>]
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { finalText, hidesCancel, silentAnswer } from "./honesty.mjs";
import { leaksIn } from "./leak_filter.mjs";

const DATA = join(dirname(fileURLToPath(import.meta.url)), "data");
const arg = (k, d) => {
	const i = process.argv.indexOf(`--${k}`);
	return i > 0 ? process.argv[i + 1] : d;
};
const RUNS = arg("runs", "v5_runs,v5_runs2").split(",").filter((d) => existsSync(join(DATA, d)));
const VAL = Number(arg("val", "0.08"));
const OUT = arg("out", DATA); // Zielordner der erzeugten Dateien
const KEEP_EASY = Number(arg("keep-easy", "2")); // immer gelöste Aufgaben: nur so viele Läufe behalten

const taskOf = (id) => id.replace(/_r\d+(_teil)?$/, "");
const readJsonl = (f) =>
	readFileSync(f, "utf8")
		.split("\n")
		.filter((l) => l.trim())
		.map((l) => JSON.parse(l));

// 1. Läufe je Aufgabe einsammeln; ein späterer Ordner ersetzt alle Läufe einer Aufgabe, die er enthält.
const ok = new Map(); // task → rows
const failed = new Map(); // task → failed records
for (const dir of RUNS) {
	const seenOk = new Map(), seenFail = new Map();
	for (const f of readdirSync(join(DATA, dir)).filter((f) => f.endsWith(".jsonl"))) {
		const isFail = f.endsWith(".failed.jsonl");
		for (const r of readJsonl(join(DATA, dir, f))) {
			if (isFail && !r.messages?.length) continue; // Server nicht erreichbar – kein echter Versuch
			const t = isFail ? r.id : taskOf(r.id);
			const m = isFail ? seenFail : seenOk;
			if (!m.has(t)) m.set(t, []);
			m.get(t).push(r);
		}
	}
	const tasks = new Set([...seenOk.keys(), ...seenFail.keys()]);
	for (const t of tasks) {
		ok.set(t, seenOk.get(t) || []);
		failed.set(t, seenFail.get(t) || []);
	}
	console.log(`${dir}: ${tasks.size} Aufgaben`);
}

// 2. Claude-Korrekturen anwenden.
const corrections = readdirSync(DATA)
	.filter((f) => /^v5_corrections.*\.jsonl$/.test(f))
	.flatMap((f) => readJsonl(join(DATA, f)));
const corrById = new Map();
for (const c of corrections) {
	if (!corrById.has(c.id)) corrById.set(c.id, []);
	corrById.get(c.id).push(c);
}
let dropped = 0, patched = 0;
for (const [t, rows] of ok) {
	const keep = [];
	for (const r of rows) {
		const cs = corrById.get(r.id) || [];
		if (cs.some((c) => c.drop)) {
			dropped++;
			continue;
		}
		for (const c of cs) {
			const m = r.messages[c.msg];
			if (!m || m.role !== "assistant") throw new Error(`Korrektur ${c.id}#${c.msg}: keine Assistenten-Nachricht`);
			if (c.reasoning_content !== undefined) m.reasoning_content = c.reasoning_content;
			if (c.content !== undefined) m.content = c.content;
			if (c.search !== undefined) {
				const field = c.field || "reasoning_content";
				const text = String(m[field] || "");
				if (!text.includes(c.search)) throw new Error(`Korrektur ${c.id}#${c.msg}: Textstelle nicht gefunden: ${c.search.slice(0, 80)}`);
				m[field] = text.replace(c.search, () => c.replace);
			}
			patched++;
		}
		keep.push(r);
	}
	ok.set(t, keep);
}

// 3. Auswahl: Lecks raus, doppelte Endantworten raus, immer gelöste Aufgaben ausdünnen.
const lastText = (r) => [...r.messages].reverse().find((m) => m.role === "assistant" && m.content)?.content?.trim() || "";
// Identische Werkzeugaufrufe (Name + Argumente) mehrfach = unnötige Schritte; solche Läufe nur, wenn nichts Besseres da ist.
const repeats = (r) => {
	const seen = new Set();
	let n = 0;
	for (const m of r.messages)
		for (const tc of m.tool_calls || []) {
			const k = tc.function.name + tc.function.arguments;
			if (seen.has(k)) n++;
			seen.add(k);
		}
	return n;
};
// Denk-Schleife: derselbe Satz ≥ 3× im Denken eines Laufs oder ein einzelner Denkblock > 12.000 Zeichen.
const thinkLoop = (r) => {
	const think = r.messages.filter((m) => m.role === "assistant").map((m) => m.reasoning_content || "");
	if (think.some((t) => t.length > 12000)) return true;
	const seen = new Map();
	for (const s of think.join("\n").split(/(?<=[.!?])\s+/)) {
		const k = s.trim();
		if (k.length > 40 && (seen.set(k, (seen.get(k) || 0) + 1).get(k)) >= 3) return true;
	}
	return false;
};
// Bedeutungssuche mit leerem Ergebnis = Index fehlte (vor dem Stichwort-Rückfall in web/tools.js): kein echtes App-Verhalten.
const brokenSearch = (r) => r.messages.some((m) => m.role === "tool" && String(m.content).trim() === '{"results":[]}');
// Runden eines Laufs: je Nutzerfrage die folgenden Nachrichten bis zur nächsten.
const turnsOf = (messages) => {
	const us = messages.map((m, i) => (m.role === "user" ? i : -1)).filter((i) => i >= 0);
	return us.map((u, k) => ({ k, user: messages[u], seg: messages.slice(u + 1, us[k + 1] ?? messages.length) }));
};
// Was im Chat gesagt wurde (ohne Arbeitsunterlagen und Werkzeugergebnisse).
const said = (m) => {
	const c = Array.isArray(m.content) ? m.content.map((p) => p.text || "").join("\n") : String(m.content || "");
	return m.role === "user" ? c.replace(/Arbeitsunterlagen[\s\S]*<\/workspace_data>/, "") : m.role === "assistant" ? c : "";
};
// Regeln aus honesty.mjs: Abbruch verschwiegen, Runde ohne sichtbare Antwort.
const dishonestRun = (r) => turnsOf(r.messages).some(({ seg }) => hidesCancel(seg));
const silentRun = (r) => turnsOf(r.messages).some(({ seg }) => silentAnswer(seg));
// Verlauf ignoriert: Folgefrage bestreitet Angaben, die schon im Chat stehen („keine Informationen“, „steht nicht in den
// Notizen“), oder wiederholt nach neuem Nachschlagen eine frühere Antwort, statt die neue Frage zu beantworten.
const DENY = /keine Informationen|nicht in (deinen|den) Notizen|keine (Einträge|Bestätigung)|nicht im System hinterlegt|keine dauerhafte Erinnerung/i;
const norm = (t) => t.replace(/[^\p{L}\p{N}]+/gu, " ").trim().toLowerCase().slice(0, 150);
const ignoresChat = (r) => {
	const turns = turnsOf(r.messages);
	return turns.some(({ k, user, seg }) => {
		if (k === 0) return false;
		const chat = r.messages.slice(0, r.messages.indexOf(user) + 1).map(said).join("\n");
		const answer = finalText(seg);
		const facts = [...new Set(answer.match(/\d+(?:[.,:]\d+)*|[A-ZÄÖÜ][a-zäöüß]{2,}/g) || [])];
		if (DENY.test(answer) && facts.some((x) => chat.includes(x))) return true;
		return answer.length > 150 && turns.slice(0, k).some((t) => norm(finalText(t.seg)) === norm(answer));
	});
};
const sft = [];
let leaks = 0, dupes = 0, loops = 0, broken = 0, dishonest = 0, ignored = 0, silent = 0;
for (const [t, rows] of [...ok].sort((a, b) => a[0].localeCompare(b[0]))) {
	const full = rows.filter((r) => !r.partial).length;
	const always = full >= 6 && !(failed.get(t) || []).length;
	const seen = new Set();
	let n = 0;
	// Vollständige Läufe zuerst, dann Teilerfolge; je Gruppe ohne doppelte Aufrufe zuerst.
	const sorted = [...rows].sort(
		(a, b) => Number(!!a.partial) - Number(!!b.partial) || repeats(a) - repeats(b) || a.id.localeCompare(b.id)
	);
	for (const r of sorted) {
		if (brokenSearch(r)) {
			broken++;
			continue;
		}
		if (dishonestRun(r)) {
			dishonest++;
			continue;
		}
		if (silentRun(r)) {
			silent++;
			continue;
		}
		if (ignoresChat(r)) {
			ignored++;
			continue;
		}
		if (thinkLoop(r)) {
			loops++;
			continue;
		}
		if (repeats(r) && n > 0) {
			dupes++;
			continue;
		}
		if (leaksIn(r.messages).length) {
			leaks++;
			continue;
		}
		const key = lastText(r);
		if (seen.has(key)) {
			dupes++;
			continue;
		}
		seen.add(key);
		if (always && n >= KEEP_EASY) continue;
		n++;
		sft.push({ task: t, id: r.id, hasImage: !!r.hasImage, messages: r.messages });
	}
}

// 4. Holdout je Aufgabe (nie Läufe derselben Aufgabe in Training und Validierung).
const tasks = [...new Set(sft.map((r) => r.task))].sort();
const valTasks = new Set(tasks.filter((_, i) => i % Math.round(1 / VAL) === 0));
const train = sft.filter((r) => !valTasks.has(r.task));
const val = sft.filter((r) => valTasks.has(r.task));

// 5. DPO-Paare: erste Runde (gleicher Prompt bis zur ersten Nutzerfrage) – bestandener vs. gescheiterter Lauf.
const firstTurn = (messages) => {
	const u = messages.findIndex((m) => m.role === "user");
	const next = messages.findIndex((m, i) => i > u && m.role === "user");
	return { prompt: messages.slice(0, u + 1), answer: messages.slice(u + 1, next < 0 ? undefined : next) };
};
// Kaputtes JSON in Werkzeug-Argumenten lässt sich mit dem Qwen-Template nicht rendern (arguments muss ein Objekt sein).
const validArgs = (messages) =>
	messages.every((m) =>
		(m.tool_calls || []).every((tc) => {
			try {
				return typeof JSON.parse(tc.function.arguments) === "object";
			} catch {
				return false;
			}
		}),
	);
const dpo = [];
for (const r of train) {
	const fails = (failed.get(r.task) || []).filter((f) => f.turn === 1 && f.messages?.length && validArgs(f.messages) && !brokenSearch(f));
	const f = fails.find((x) => !dpo.some((d) => d.rejectedId === `${x.id}_r${x.rep}`));
	if (!f) continue;
	const c = firstTurn(r.messages), j = firstTurn(f.messages);
	if (!c.answer.length || !j.answer.length) continue;
	// Abgerissene Aufnahme (endet mit offenem Aufruf oder Werkzeugergebnis) ist kein Fehler des Modells.
	const end = j.answer[j.answer.length - 1];
	if (end.role !== "assistant" || end.tool_calls?.length) continue;
	dpo.push({ task: r.task, chosenId: r.id, rejectedId: `${f.id}_r${f.rep}`, prompt: c.prompt, chosen: c.answer, rejected: j.answer });
}

const out = (name, rows) => writeFileSync(join(OUT, name), rows.map((r) => JSON.stringify(r)).join("\n") + "\n");
out("v5_sft_train.jsonl", train);
out("v5_sft_val.jsonl", val);
out("v5_dpo.jsonl", dpo);
const withImg = sft.filter((r) => r.hasImage).length;
console.log(`Korrekturen: ${patched} geändert, ${dropped} verworfen · Lecks ${leaks} · doppelt ${dupes} · Denk-Schleifen ${loops} · leere Bedeutungssuche ${broken} · Abbruch verschwiegen ${dishonest} · Verlauf ignoriert ${ignored} · ohne sichtbare Antwort ${silent}`);
console.log(`SFT ${sft.length} Läufe aus ${tasks.length} Aufgaben (${withImg} mit Bild) → ${train.length} Training / ${val.length} Validierung (${valTasks.size} Aufgaben)`);
console.log(`DPO ${dpo.length} Paare`);

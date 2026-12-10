"use strict";
// util.js — kleine Helfer und der gemeinsame Zugang `U`. Größere Themen liegen in eigenen Modulen
// (Lader, DOM-Angleich, Overlay, Markdown, Formeln/Code/Diagramme, Dateien, Scroll/Animation);
// `U` bündelt sie, damit Aufrufer weiter `U.md(…)`, `U.toast(…)` … schreiben.
import { escapeHtml } from "./html-escape.js";
import { CORE } from "./rust-core.js";
import * as LOADER from "./asset-loader.js";
import * as MORPH from "./dom-morph.js";
import * as OVERLAY from "./overlay.js";
import * as MD from "./md-html.js";
import * as RICH from "./rich-content.js";
import * as FILES from "./file-io.js";
import * as SCROLL from "./scroll-anchor.js";

// PERF (Audit 21. Juli): toLocaleDateString baut bei jedem Aufruf intern einen neuen
// Intl-Formatter (teuer, läuft in jedem Listen-Render pro Zeile). Einen Formatter
// wiederverwenden — identisches Format, ungültige Daten liefern wie bisher "Invalid Date".
const DATE_FMT = new Intl.DateTimeFormat("de-DE", { day: "2-digit", month: "2-digit", year: "2-digit" });

export const U = {
	...LOADER,
	...MORPH,
	...OVERLAY,
	...MD,
	...RICH,
	...FILES,
	...SCROLL,

	uid: () => crypto.randomUUID(),

	// Fehlertolerante Ablage für reine Geräte-Einstellungen.
	storage: {
		get(key, fallback = null) {
			try { return localStorage.getItem(key) ?? fallback; } catch { return fallback; }
		},
		set(key, value) {
			try { localStorage.setItem(key, String(value)); return true; } catch { return false; }
		},
		remove(key) {
			try { localStorage.removeItem(key); return true; } catch { return false; }
		},
		getJson(key, fallback) {
			const raw = U.storage.get(key);
			if (raw == null) return fallback;
			try { return JSON.parse(raw) ?? fallback; } catch { return fallback; }
		},
		setJson(key, value) {
			try { return U.storage.set(key, JSON.stringify(value)); } catch { return false; }
		},
	},

	// Zeitquelle aller Event-Zeitstempel — eine HYBRIDE LOGISCHE UHR (HLC).
	// Der Log-Merge entscheidet Konflikte per Zeitstempel (LWW); eine falsch gehende
	// Geräteuhr würde sonst systematisch und still „gewinnen“. Drei Schichten:
	// 1. Physisch: der Drive-Kern (core/impala-drive) misst den Versatz gegen den Date-Header der Drive-Antworten
	//    (NTP-artig über die kleinste Round-Trip-Zeit) und meldet ihn über setClockOffset().
	// 2. Monoton: now() liefert nie denselben oder einen früheren Wert als zuvor — die
	//    deterministische Replay-Reihenfolge kann lokal nie kippen.
	// 3. Logisch (Audit 25. Juli): observeTime() zieht die Uhr auf jeden GESEHENEN fremden
	//    Zeitstempel hoch. Wer ein Event aus der „Zukunft“ importiert, vergibt danach
	//    garantiert größere Zeitstempel — eine Bearbeitung, die nachweislich NACH einer
	//    fremden Änderung passiert ist, gewinnt damit auch dann, wenn die eigene Uhr
	//    nachgeht. Genau diese Happens-before-Garantie fehlt reinem Wall-Clock-LWW.
	// Der Wert bleibt ein normaler ISO-String: kein Schema-Wechsel, alte Events und
	// ältere App-Versionen bleiben vollständig kompatibel. Fremde Zeitstempel mehr als 24 h in
	// der Zukunft gelten als kaputte Uhr und werden nicht übernommen.
	// Die Uhr selbst lebt im Kern (impala_model::clock) – dieselbe Regel wie in den Apps.
	setClockOffset(ms) { CORE.clockSetOffset(Number(ms) || 0); },
	now: () => CORE.clockNow(Date.now()),
	// Vor dem Verarbeiten importierter Events aufrufen. true = Zeitstempel übernommen.
	observeTime: (iso) => typeof iso === "string" && CORE.clockObserve(iso, Date.now()),
	observeTimes(list) {
		let n = 0;
		for (const ev of list || []) if (ev && ev.t && U.observeTime(ev.t)) n++;
		return n;
	},

	// Heißeste Funktion der UI; Fast-Path und einzige Implementierung in html-escape.js.
	esc: escapeHtml,

	debounce(fn, ms) {
		let timer;
		return (...args) => { clearTimeout(timer); timer = setTimeout(() => fn(...args), ms); };
	},

	clamp: (v, lo, hi) => Math.min(hi, Math.max(lo, v)),

	el: (id) => document.getElementById(id),

	// PERF: localeCompare(x, "de") sucht bei jedem Vergleich die Sortierregeln neu heraus —
	// in sort() also tausendfach. Ein Collator liefert exakt dasselbe Ergebnis.
	cmpDe: new Intl.Collator("de").compare,
	// Neueste Seite zuerst (ISO-Zeitstempel in "updated"). Direkter String-Vergleich statt
	// localeCompare: bei ISO-Daten dieselbe Reihenfolge, aber ohne Collator-Aufwand.
	byNewest: (a, b) => { const x = String(a.updated || ""), y = String(b.updated || ""); return x < y ? 1 : x > y ? -1 : 0; },
	fmtDate: (iso) => { const d = new Date(iso); return isNaN(d) ? "Invalid Date" : DATE_FMT.format(d); },

	// Letzte n nicht-leere Zeilen eines Texts (für die Thinking-Mini-Ansicht)
	lastLines(text, n) {
		const lines = String(text ?? "").split("\n").filter((l) => l.trim() !== "");
		return lines.slice(-n).join("\n");
	},

	// Lokaler Tagesschlüssel "YYYY-MM-DD" (bewusst NICHT toISOString – Zeitzone!); ohne Wert: heute.
	dayKey(value) {
		const d = new Date(value || Date.now());
		return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0");
	},
};

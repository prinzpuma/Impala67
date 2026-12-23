"use strict";

// Schlanker Performance-Profiler:
// Erfasst jeden spürbaren Ruckler und Framedrop (ab 50 ms) sowie echte Fehler und
// Vordergrund-Abstürze — jeweils direkt mit lesbarem Grund (`reason`) und ohne Rauschen.

const ENABLE_KEY = "impala67PerformanceProfiler";
const MODE_KEY = "impala67PerformanceProfilerMode";
const DATA_KEY = "impala67PerformanceTraceV3";
const LEGACY_KEYS = ["impala67PerformanceTrace", "impala67PerformanceTraceV2", "impala67PerformanceTraceVersion"];
const ALIVE_KEY = "impala67PerformanceAlive";

const MODE_ANOMALIES = "anomalies";
const MODE_ALL = "all";

const MAX_RECORDS = 150;
const FRAME_DROP_MS = 50;          // >= 50 ms = ~3 übersprungene 60-Hz-Frames (spürbarer Ruckler)
const MAX_PLAUSIBLE_STALL_MS = 5000;
const RAF_BURST_MS = 1200;         // rAF-Überwachung läuft nur kurz nach Nutzer-Interaktion (0 % Idle-Last)
const SLOW_UI_OP_MS = 250;         // spürbare Wartezeit bei asynchronen UI-Aktionen ohne Main-Thread-Block
const SLOW_BOOT_MS = 3000;
const MEMORY_HIGH_MB = 150;
const MEMORY_STEP_MB = 25;
const ALIVE_INTERVAL_MS = 2000;
const OP_HISTORY_MS = 10000;

const INTERACTIVE_OP_RE = /^(ui\.|editor\.|heft\.(load|mount|render)|search\.|anki\.)/;
const NOISY_INPUT_EVENTS = new Set([
	"pointerover", "pointerout", "pointerenter", "pointerleave",
	"mouseover", "mouseout", "mouseenter", "mouseleave", "contextmenu",
]);

let records = [];
let active = new Map();
let recentOperations = [];
let recentFrameDrops = [];
let idleFrames = [];               // verspätete Bilder, bei denen die App nicht blockiert war
let observers = [];
let initialized = false;
let loafSupported = false;
let unloading = false;
let lastVisibleAt = 0;

let persistTimer = 0;
let aliveTimer = 0;
let rafId = 0;
let rafPrevTs = 0;
let rafStopAt = 0;
let nextOperationId = 1;
let peakMemoryMb = 0;

let contextProvider = null;
let memoryProvider = null;
let lastAction = null;
let lastInput = null;
let lifecycleInstalled = false;

const storage = () => typeof localStorage !== "undefined" ? localStorage : null;
const now = () => typeof performance !== "undefined" && performance.now ? performance.now() : Date.now();
const wallTime = () => new Date().toISOString();
const round = (v) => Math.round(Number(v || 0) * 10) / 10;
const appVersion = () => (typeof window !== "undefined" && window.APP_VERSION) || "";
const isVisible = () => typeof document === "undefined" || document.visibilityState === "visible";

function isEnabled() {
	try { return storage()?.getItem(ENABLE_KEY) === "1"; } catch { return false; }
}

function getMode() {
	try { return storage()?.getItem(MODE_KEY) === MODE_ALL ? MODE_ALL : MODE_ANOMALIES; } catch { return MODE_ANOMALIES; }
}

function setMode(mode) {
	const normalized = mode === MODE_ALL ? MODE_ALL : MODE_ANOMALIES;
	try { storage()?.setItem(MODE_KEY, normalized); } catch { /* ignore */ }
	return normalized;
}

function safeMeta(meta) {
	if (!meta || typeof meta !== "object") return {};
	const out = {};
	for (const [key, value] of Object.entries(meta)) {
		if (value == null || typeof value === "boolean" || typeof value === "number") out[key] = value;
		else if (typeof value === "string") out[key] = value.slice(0, 240);
	}
	return out;
}

function load() {
	try {
		const saved = JSON.parse(storage()?.getItem(DATA_KEY) || "[]");
		records = Array.isArray(saved) ? saved.slice(-MAX_RECORDS) : [];
		for (const key of LEGACY_KEYS) storage()?.removeItem(key);
	} catch { records = []; }
}

function persistSoon() {
	if (persistTimer || !isEnabled()) return;
	persistTimer = setTimeout(() => {
		persistTimer = 0;
		const write = () => {
			try { storage()?.setItem(DATA_KEY, JSON.stringify(records.slice(-MAX_RECORDS))); } catch { /* ignore */ }
		};
		if (typeof requestIdleCallback === "function") requestIdleCallback(write, { timeout: 1500 });
		else write();
	}, 2500);
	if (typeof persistTimer?.unref === "function") persistTimer.unref();
}

function currentView() {
	try { return String(contextProvider?.()?.view || ""); } catch { return ""; }
}

function formatAction(action) {
	if (!action) return "";
	return `${action.type}:${action.tag}${action.id ? "#" + action.id : ""}`;
}

function operationsDuring(startMs, endMs) {
	const t = now();
	recentOperations = recentOperations.filter((o) => t - o.ended <= OP_HISTORY_MS);
	const all = [
		...recentOperations,
		...[...active.values()].map((o) => ({ ...o, ended: t })),
	];
	return all
		.filter((o) => o.started < endMs && o.ended > startMs)
		.map((o) => ({ name: o.name, overlapMs: round(Math.max(0, Math.min(endMs, o.ended) - Math.max(startMs, o.started))) }))
		.sort((a, b) => b.overlapMs - a.overlapMs)
		.slice(0, 5);
}

function noteFrameDropWindow(startMs, endMs) {
	const t = now();
	recentFrameDrops.push({ startMs, endMs });
	if (recentFrameDrops.length > 40) recentFrameDrops = recentFrameDrops.filter((w) => t - w.endMs <= OP_HISTORY_MS);
}

function coveredByFrameDrop(startMs, endMs, padMs = 20) {
	return recentFrameDrops.some((w) => w.startMs <= endMs + padMs && w.endMs >= startMs - padMs);
}

function isErrorKind(kind, meta) {
	return kind === "uncaught-error" || kind === "unhandled-rejection" || kind === "core-crash" || kind === "app-crash" || kind.includes("error") || !!meta?.failed;
}

function isAnomaly(kind, durationMs, meta = {}) {
	if (isErrorKind(kind, meta)) return true;
	if (kind === "framedrop") return durationMs >= FRAME_DROP_MS;
	if (kind === "memory-high") return true;
	if (kind === "boot-ready") return durationMs >= SLOW_BOOT_MS;
	if (kind === "operation") {
		const threshold = Number.isFinite(meta.anomalyThresholdMs) ? meta.anomalyThresholdMs : null;
		if (threshold !== null) return durationMs >= threshold;
		const name = String(meta.name || "");
		return INTERACTIVE_OP_RE.test(name) && durationMs >= SLOW_UI_OP_MS;
	}
	return false;
}

function buildReason(kind, durationMs, meta = {}) {
	if (meta.reason) return String(meta.reason);
	if (kind === "core-crash") {
		return `Rust-Kern abgestürzt${meta.via ? ` (${meta.via})` : ""}: ${meta.errorMessage || "WASM-Fehler"}`.slice(0, 220);
	}
	if (isErrorKind(kind, meta)) {
		const prefix = meta.name ? `${meta.name} · ` : "";
		const errName = meta.errorName && meta.errorName !== "Error" ? `${meta.errorName}: ` : "";
		return `${prefix}${errName}${meta.errorMessage || kind}`.slice(0, 220);
	}
	if (kind === "boot-ready") return `Langsamer App-Start (${Math.round(durationMs)} ms)`;
	if (kind === "memory-high") {
		return `Hoher Grafikspeicher: ${Math.round(durationMs)} MB (Canvas ${meta.canvasMb || 0} MB, Bilder ${meta.imageMb || 0} MB)`;
	}
	if (kind === "operation") return `Wartezeit bei ${meta.name || "Aktion"} (${Math.round(durationMs)} ms)`;
	return `${kind} (${Math.round(durationMs)} ms)`;
}

function signature(kind, meta = {}) {
	if (isErrorKind(kind, meta)) {
		const who = meta.errorName || meta.name || "";
		const msg = String(meta.errorMessage || "").replace(/[\r\n:;]+/g, " ").trim().slice(0, 50);
		return `error:${kind}${who ? ":" + who : ""}${msg ? ":" + msg : ""}`;
	}
	if (kind === "framedrop") {
		return `framedrop:${meta.causeKey || "unknown"}`;
	}
	if (kind === "operation") return `op:${meta.name || "unknown"}:slow`;
	return `${kind}:${meta.name || "default"}`;
}

function recordAt(kind, durationMs, meta = {}, at = wallTime()) {
	if (!isEnabled()) return;
	try {
		const mode = getMode();
		if (mode === MODE_ANOMALIES && !isAnomaly(kind, durationMs, meta)) return;

		const dur = round(durationMs);
		const version = appVersion();
		const reason = buildReason(kind, dur, meta);
		const view = meta.view ?? currentView();
		const action = meta.lastAction ?? formatAction(lastAction);

		if (mode === MODE_ANOMALIES) {
			const sig = signature(kind, meta);
			const idx = records.findIndex((r) => r.sig === sig && (r.version || "") === version);
			if (idx >= 0) {
				const prev = records[idx];
				const count = (prev.count || 1) + 1;
				const total = round((prev.totalDurationMs ?? prev.durationMs * (prev.count || 1)) + dur);
				const max = round(Math.max(prev.maxDurationMs ?? prev.durationMs, dur));
				prev.count = count;
				prev.lastAt = at;
				prev.at = at;
				prev.durationMs = max;
				prev.maxDurationMs = max;
				prev.avgDurationMs = round(total / count);
				prev.totalDurationMs = total;
				if (meta.droppedFrames) prev.droppedFrames = Math.max(prev.droppedFrames || 0, meta.droppedFrames);
				if (dur >= max) {
					prev.reason = reason;
					if (meta.scripts) prev.scripts = meta.scripts;
					if (meta.forcedLayoutMs) prev.forcedLayoutMs = meta.forcedLayoutMs;
					if (meta.renderMs) prev.renderMs = meta.renderMs;
					if (meta.operations) prev.operations = meta.operations;
					if (meta.frameMs) prev.frameMs = meta.frameMs; else delete prev.frameMs;
					if (kind === "memory-high") Object.assign(prev, safeMeta(meta));
					if (view) prev.view = view;
					if (action) prev.lastAction = action;
				}
				records.splice(idx, 1);
				records.push(prev);
				persistSoon();
				return;
			}

			const clean = safeMeta(meta);
			delete clean.minMs;
			delete clean.causeKey;
			delete clean.anomalyThresholdMs;
			const entry = {
				at,
				kind,
				reason,
				durationMs: dur,
				avgDurationMs: dur,
				maxDurationMs: dur,
				totalDurationMs: dur,
				count: 1,
				firstAt: at,
				lastAt: at,
				sig,
				...(version ? { version } : {}),
				...(view ? { view } : {}),
				...(action ? { lastAction: action } : {}),
				...clean,
				...(Array.isArray(meta.operations) && meta.operations.length ? { operations: meta.operations } : {}),
			};
			records.push(entry);
			if (records.length > MAX_RECORDS) records.splice(0, records.length - MAX_RECORDS);
			persistSoon();
			return;
		}

		const clean = safeMeta(meta);
		delete clean.minMs;
		delete clean.causeKey;
		records.push({
			at,
			kind,
			reason,
			durationMs: dur,
			...(version ? { version } : {}),
			...(view ? { view } : {}),
			...clean,
		});
		if (records.length > MAX_RECORDS) records.splice(0, records.length - MAX_RECORDS);
		persistSoon();
	} catch (err) {
		console.warn("[profiler] record failed:", err);
	}
}

function record(kind, durationMs, meta = {}) { recordAt(kind, durationMs, meta); }

// --- Fehler & Rust-Kern-Absturz ---

function isCoreCrash(err) {
	const text = String(err?.message || "");
	if (/recursive use of an object detected|null pointer passed to rust/.test(text)) return true;
	if (typeof WebAssembly === "undefined" || !(err instanceof WebAssembly.RuntimeError)) return false;
	return !err.stack || String(err.stack).includes("impala_core");
}

function errorMeta(err) {
	const status = Number(err?.status);
	return {
		failed: true,
		errorName: err?.name || "Error",
		errorMessage: err?.message || String(err || "Fehler"),
		errorStack: err?.stack ? String(err.stack).slice(0, 600) : undefined,
		...(Number.isFinite(status) && status > 0 ? { status } : {}),
		...(isCoreCrash(err) ? { coreCrash: true } : {}),
	};
}

function failure(name, err) {
	const meta = errorMeta(err);
	if (meta.coreCrash) record("core-crash", 0, { ...meta, via: name });
	return meta;
}

function error(kind, errorValue, meta = {}) {
	let errObj = errorValue;
	if (errorValue?.target?.error) {
		errObj = errorValue.target.error;
	} else if (!(errorValue instanceof Error)) {
		if (errorValue && typeof errorValue === "object") {
			errObj = new Error(errorValue.message || errorValue.errorMessage || "Fehler");
			errObj.name = errorValue.name || errorValue.errorName || "Error";
			if (errorValue.stack) errObj.stack = errorValue.stack;
		} else {
			errObj = new Error(String(errorValue || "Fehler"));
		}
	}
	const failed = errorMeta(errObj);
	const name = String(kind || "error");
	if (failed.coreCrash) record("core-crash", 0, { ...failed, ...safeMeta(meta), via: name });
	else record(name, 0, { ...failed, ...safeMeta(meta) });
}

// --- Operationen (start / run / measure) ---

function start(name, meta = {}, minMs = 25) {
	if (!isEnabled()) return () => 0;
	const id = nextOperationId++;
	const started = now();
	active.set(id, { name: String(name), started });
	let finished = false;
	return (extra = {}) => {
		if (finished) return 0;
		finished = true;
		const ended = now();
		const entry = active.get(id);
		active.delete(id);
		if (entry) {
			recentOperations.push({ name: entry.name, started: entry.started, ended });
			if (recentOperations.length > 64) recentOperations.splice(0, recentOperations.length - 64);
		}
		const duration = ended - started;
		const failed = !!(extra.failed || meta.failed);
		// Im Anomalie-Modus nicht doppelt melden, wenn derselbe Zeitraum bereits als Framedrop erfasst wurde.
		if (!failed && getMode() === MODE_ANOMALIES && coveredByFrameDrop(started, ended, 15)) {
			return duration;
		}
		if (failed || duration >= minMs) {
			record("operation", duration, { name, minMs, ...safeMeta(meta), ...safeMeta(extra) });
		}
		return duration;
	};
}

async function run(name, fn, meta = {}, minMs = 25) {
	const finish = start(name, meta, minMs);
	try { return await fn(); }
	catch (err) { finish(failure(name, err)); throw err; }
	finally { finish(); }
}

function measure(name, fn, meta = {}, minMs = 16) {
	const finish = start(name, meta, minMs);
	try { return fn(); }
	catch (err) { finish(failure(name, err)); throw err; }
	finally { finish(); }
}

// --- Ruckler & Framedrop-Erkennung (direkt mit Grund) ---

function perfWallTime(startMs) {
	const origin = typeof performance !== "undefined" && Number.isFinite(performance.timeOrigin)
		? performance.timeOrigin
		: Date.now() - now();
	return new Date(origin + startMs).toISOString();
}

function summarizeLoaf(entry) {
	const scripts = [];
	let forcedLayoutMs = 0;
	for (const s of entry.scripts || []) {
		forcedLayoutMs += Number(s.forcedStyleAndLayoutDuration || 0);
		if (!(s.duration >= 8)) continue;
		const file = String(s.sourceURL || "").split("/").pop().split("?")[0];
		const fn = s.sourceFunctionName || "";
		const pos = file ? `${file}${s.sourceCharPosition >= 0 ? "@" + s.sourceCharPosition : ""}` : "";
		const invoker = s.invoker ? `[${String(s.invoker).slice(0, 36)}]` : "";
		const label = [fn || (pos ? "(anonym)" : "Skript"), pos, invoker].filter(Boolean).join(" ");
		const shortKey = fn && file ? `${fn} ${file}` : (pos ? `${pos}${invoker ? " " + invoker : ""}` : label);
		scripts.push({ label, shortKey, ms: Math.round(s.duration), named: !!fn, startMs: s.startTime });
	}
	scripts.sort((a, b) => b.ms - a.ms);
	const renderStart = entry.renderStart || entry.styleAndLayoutStart || 0;
	const renderMs = renderStart > 0 ? Math.max(0, Math.round(entry.startTime + entry.duration - renderStart)) : 0;
	return {
		scripts,
		scriptsText: scripts.slice(0, 3).map((s) => `${s.label} (${s.ms} ms)`).join("; ").slice(0, 240),
		forcedLayoutMs: Math.round(forcedLayoutMs),
		renderMs,
	};
}

// Längste echte Blockade in einem Frame: [Beginn, Dauer]. entry.duration ist nur der Abstand bis zum
// nächsten gezeichneten Bild. Zeichnet der Browser nicht (Fenster verdeckt, nichts zu tun), wächst er
// auf Sekunden bis Stunden, obwohl die App frei ist – und verdeckt umgekehrt echte Hänger darin.
function longestBlock(entry, scripts, renderMs) {
	const { startTime, duration, blockingDuration } = entry;
	// blockingDuration zählt je langer Aufgabe nur den Teil über 50 ms: Eine Aufgabe füllt den Frame.
	if (!Number.isFinite(blockingDuration) || duration - blockingDuration <= 60) return [startTime, duration];
	const top = scripts[0];
	if (top && top.ms >= renderMs) return [top.startMs, top.ms];
	if (renderMs >= FRAME_DROP_MS) return [startTime + duration - renderMs, renderMs];
	return [startTime, blockingDuration > 0 ? Math.min(duration, blockingDuration + 50) : 0];
}

function reportLoaf(entry) {
	if (!isVisible() || !(entry.duration >= FRAME_DROP_MS)) return;
	const { scripts, scriptsText, forcedLayoutMs, renderMs } = summarizeLoaf(entry);
	const [startMs, dur] = longestBlock(entry, scripts, renderMs);
	if (startMs < lastVisibleAt) return;
	const endMs = startMs + dur;
	if (dur < FRAME_DROP_MS) {
		idleFrames.push({ start: entry.startTime, end: entry.startTime + entry.duration });
		if (idleFrames.length > 20) idleFrames.shift();
		return;
	}
	noteFrameDropWindow(startMs, endMs);

	const ops = operationsDuring(startMs, endMs);
	const topOp = ops[0];
	const topScript = scripts[0];
	const droppedFrames = Math.max(1, Math.round(dur / 16.67) - 1);
	const hadInput = entry.firstUIEventTimestamp > 0;
	const inputName = hadInput && lastInput && Math.abs(lastInput.ts - entry.firstUIEventTimestamp) < 500 ? lastInput.type : (hadInput ? "Eingabe" : "");

	// Lesbaren Grund und Gruppierungs-Schlüssel direkt aus der dominanten Ursache bilden.
	const parts = [];
	let causeKey = "";
	if (inputName) parts.push(`Eingabe (${inputName})`);
	if (topScript && (topScript.named || topScript.ms >= dur * 0.45)) {
		parts.push(`Skript: ${topScript.label} (${topScript.ms} ms)`);
		causeKey = (inputName ? `${inputName}:` : "") + topScript.shortKey;
	}
	if (topOp && (!causeKey || topOp.overlapMs >= dur * 0.35)) {
		parts.push(`Aktion: ${topOp.name}`);
		if (!causeKey) causeKey = (inputName ? `${inputName}:` : "") + topOp.name;
	}
	if (forcedLayoutMs >= 10) parts.push(`erzw. Layout ${forcedLayoutMs} ms`);
	if (renderMs >= 15 && (!topScript || renderMs >= dur * 0.3)) {
		parts.push(`Rendern/Layout ${renderMs} ms`);
		if (!causeKey) causeKey = "render-layout";
	}
	if (!parts.length) parts.push(`Hauptthread blockiert (${Math.round(dur)} ms)`);
	if (!causeKey) causeKey = inputName ? `input:${inputName}` : "main-thread";

	const reason = `${parts.join(" · ")} (${droppedFrames} ${droppedFrames === 1 ? "Frame" : "Frames"} übersprungen)`;

	recordAt("framedrop", dur, {
		reason,
		causeKey: causeKey.slice(0, 70),
		source: "loaf",
		droppedFrames,
		...(entry.duration - dur > 100 ? { frameMs: Math.round(entry.duration) } : {}),
		...(scriptsText ? { scripts: scriptsText } : {}),
		...(forcedLayoutMs >= 10 ? { forcedLayoutMs } : {}),
		...(renderMs >= 15 ? { renderMs } : {}),
		...(inputName ? { input: inputName } : {}),
		operations: ops,
	}, perfWallTime(startMs));
}

function reportFallbackStall(source, startMs, dur, inputName = "") {
	if (!isVisible() || !(dur >= FRAME_DROP_MS) || dur >= MAX_PLAUSIBLE_STALL_MS) return;
	if (startMs < lastVisibleAt) return;
	const endMs = startMs + dur;
	if (coveredByFrameDrop(startMs, endMs)) return;
	noteFrameDropWindow(startMs, endMs);

	const appIdle = source === "raf" && idleFrames.some((f) => f.start <= startMs + 50 && f.end >= endMs - 50);
	const ops = appIdle ? [] : operationsDuring(startMs, endMs);
	const topOp = ops[0];
	const droppedFrames = Math.max(1, Math.round(dur / 16.67) - 1);
	const interaction = inputName || (lastInput && now() - lastInput.ts < 1500 ? lastInput.type : "");

	let reason;
	let causeKey;
	if (appIdle) {
		reason = `Bild ${Math.round(dur)} ms verspätet, App war frei (Browser/Fenster)${interaction ? ` bei ${interaction}` : ""}`;
		causeKey = "raf:app-idle";
	} else if (source === "input") {
		reason = `Verzögerte Eingabe (${interaction || "Interaktion"}, ${Math.round(dur)} ms)${topOp ? ` · ${topOp.name}` : ""}`;
		causeKey = `input:${interaction || "ui"}${topOp ? ":" + topOp.name : ""}`;
	} else if (topOp) {
		reason = `Framedrop (${Math.round(dur)} ms, ${droppedFrames} Frames) während ${topOp.name}`;
		causeKey = `op:${topOp.name}`;
	} else if (source === "raf") {
		reason = `Framedrop (${Math.round(dur)} ms, ${droppedFrames} Frames)${interaction ? ` bei ${interaction}` : ""} · Grafik/Compositor`;
		causeKey = `raf:${interaction || "compositor"}`;
	} else {
		reason = `Hauptthread blockiert (${Math.round(dur)} ms, ${droppedFrames} Frames)${interaction ? ` bei ${interaction}` : ""}`;
		causeKey = `task:${interaction || "unknown"}`;
	}

	recordAt("framedrop", dur, {
		reason,
		causeKey: causeKey.slice(0, 70),
		source,
		droppedFrames,
		...(interaction ? { input: interaction } : {}),
		operations: ops,
	}, perfWallTime(startMs));
}

function watchObservers() {
	if (typeof PerformanceObserver === "undefined") return;
	const supported = PerformanceObserver.supportedEntryTypes || [];

	if (supported.includes("long-animation-frame")) {
		try {
			const obs = new PerformanceObserver((list) => {
				for (const entry of list.getEntries()) reportLoaf(entry);
			});
			obs.observe({ type: "long-animation-frame" });
			observers.push(obs);
			loafSupported = true;
		} catch { /* fallback below */ }
	}

	if (!loafSupported && supported.includes("longtask")) {
		try {
			const obs = new PerformanceObserver((list) => {
				for (const entry of list.getEntries()) {
					reportFallbackStall("longtask", entry.startTime, entry.duration);
				}
			});
			obs.observe({ type: "longtask" });
			observers.push(obs);
		} catch { /* ignore */ }
	}

	if (supported.includes("event")) {
		try {
			const obs = new PerformanceObserver((list) => {
				for (const entry of list.getEntries()) {
					if (NOISY_INPUT_EVENTS.has(entry.name)) continue;
					const dur = entry.processingEnd > 0
						? Math.min(entry.duration, entry.processingEnd - entry.startTime)
						: entry.duration;
					if (dur < FRAME_DROP_MS) continue;
					const startMs = entry.startTime;
					const name = entry.name || "input";
					if (loafSupported) {
						// Kurz warten, damit LoAF denselben Hänger samt Skript-Grund zuerst erfassen kann.
						setTimeout(() => reportFallbackStall("input", startMs, dur, name), 40);
					} else {
						reportFallbackStall("input", startMs, dur, name);
					}
				}
			});
			obs.observe({ type: "event", durationThreshold: 40 });
			observers.push(obs);
		} catch { /* ignore */ }
	}
}

// Interaktiver rAF-Framedrop-Wächter: erkennt auch Grafik-/Compositor-Drops ohne JS-Longtask
// (und alle Ruckler in Safari/iOS). Läuft nur 1,2 s nach Nutzer-Eingaben/Scrollen.
function pumpRaf() {
	if (!initialized || !isEnabled() || !isVisible()) {
		rafId = 0;
		rafPrevTs = 0;
		return;
	}
	rafId = requestAnimationFrame((ts) => {
		const prev = rafPrevTs;
		rafPrevTs = ts;
		if (prev > 0) {
			const dt = ts - prev;
			if (dt >= FRAME_DROP_MS && dt < MAX_PLAUSIBLE_STALL_MS && prev >= lastVisibleAt) {
				if (loafSupported) {
					setTimeout(() => reportFallbackStall("raf", prev, dt), 40);
				} else {
					reportFallbackStall("raf", prev, dt);
				}
			}
		}
		if (now() < rafStopAt) pumpRaf();
		else { rafId = 0; rafPrevTs = 0; }
	});
}

function kickRaf(eventType) {
	if (!initialized || !isEnabled() || !isVisible()) return;
	lastInput = { type: eventType, ts: now() };
	rafStopAt = now() + RAF_BURST_MS;
	if (!rafId && typeof requestAnimationFrame === "function") {
		rafPrevTs = 0;
		pumpRaf();
	}
}

// --- Grafikspeicher & Vordergrund-Absturz ---

function memoryStats() {
	const out = {};
	try {
		if (typeof document !== "undefined" && document.querySelectorAll) {
			let px = 0, n = 0;
			for (const cv of document.querySelectorAll("canvas")) {
				const p = cv.width * cv.height;
				if (p > 1) { px += p; n++; }
			}
			out.canvasCount = n;
			out.canvasMb = round(px * 4 / 1048576);
		}
		Object.assign(out, safeMeta(memoryProvider?.() || {}));
	} catch { /* ignore */ }
	const totalMb = round((out.canvasMb || 0) + (out.imageMb || 0));
	out.totalMb = totalMb;
	if (totalMb >= MEMORY_HIGH_MB && totalMb >= peakMemoryMb + MEMORY_STEP_MB) {
		peakMemoryMb = totalMb;
		record("memory-high", totalMb, { name: "canvas+images", ...out });
	}
	out.peakMb = Math.max(peakMemoryMb, totalMb);
	return out;
}

function writeAlive() {
	if (unloading) return;
	try {
		storage()?.setItem(ALIVE_KEY, JSON.stringify({
			at: wallTime(),
			version: appVersion(),
			visibility: isVisible() ? "visible" : "hidden",
			view: currentView(),
			active: [...active.values()].map((e) => e.name).slice(-5).join(","),
			lastAction: formatAction(lastAction),
			heapMb: typeof performance !== "undefined" && performance.memory ? round(performance.memory.usedJSHeapSize / 1048576) : null,
			memory: memoryStats(),
		}));
	} catch { /* ignore */ }
}

function clearAlive() {
	try { storage()?.removeItem(ALIVE_KEY); } catch { /* ignore */ }
}

function noteForegroundCrash() {
	let last = null;
	try { last = JSON.parse(storage()?.getItem(ALIVE_KEY) || "null"); } catch { /* ignore */ }
	if (!last || last.visibility !== "visible") return;
	const memory = {};
	for (const [k, v] of Object.entries(last.memory || {})) memory["last" + k[0].toUpperCase() + k.slice(1)] = v;
	record("app-crash", 0, {
		failed: true,
		reason: `App im Vordergrund unerwartet beendet${last.view ? ` (${last.view})` : ""}${last.lastAction ? ` nach ${last.lastAction}` : ""}`,
		lastSeenAt: last.at,
		lastVersion: last.version,
		view: last.view,
		lastActive: last.active,
		lastAction: last.lastAction,
		lastHeapMb: last.heapMb,
		...memory,
	});
}

// --- Lebenszyklus & öffentliche API ---

function installLifecycle() {
	if (lifecycleInstalled || typeof window === "undefined") return;
	lifecycleInstalled = true;

	const rememberAction = (e) => {
		const target = e.target;
		lastAction = { type: e.type, tag: target?.tagName || "", id: String(target?.id || "").slice(0, 60) };
		kickRaf(e.type);
	};
	document.addEventListener("pointerdown", rememberAction, { capture: true, passive: true });
	document.addEventListener("keydown", rememberAction, { capture: true, passive: true });
	document.addEventListener("wheel", () => kickRaf("scroll"), { capture: true, passive: true });
	document.addEventListener("scroll", () => kickRaf("scroll"), { capture: true, passive: true });
	document.addEventListener("touchmove", () => kickRaf("touchmove"), { capture: true, passive: true });
	document.addEventListener("pointermove", (e) => { if (e.buttons) kickRaf("drag"); }, { capture: true, passive: true });

	window.addEventListener("pagehide", () => {
		unloading = true;
		flush();
		clearAlive();
	});
	window.addEventListener("pageshow", () => {
		unloading = false;
		lastVisibleAt = now();
		if (initialized) writeAlive();
	});
	document.addEventListener("visibilitychange", () => {
		if (isVisible()) lastVisibleAt = now();
		else if (rafId) { cancelAnimationFrame(rafId); rafId = 0; rafPrevTs = 0; }
		if (initialized && !unloading) writeAlive();
	});
	window.addEventListener("error", (e) => {
		if (!isEnabled()) return;
		error("uncaught-error", e.error || e.message || "Uncaught Error", {
			source: e.filename,
			position: e.lineno ? `${e.lineno}:${e.colno || 0}` : undefined,
		});
	});
	window.addEventListener("unhandledrejection", (e) => {
		if (!isEnabled()) return;
		error("unhandled-rejection", e.reason || "Unhandled Promise Rejection");
	});
}

function init() {
	if (initialized || !isEnabled()) return;
	initialized = true;
	unloading = false;
	lastVisibleAt = 0;
	installLifecycle();
	watchObservers();
	noteForegroundCrash();
	writeAlive();
	clearInterval(aliveTimer);
	aliveTimer = setInterval(writeAlive, ALIVE_INTERVAL_MS);
	if (typeof aliveTimer?.unref === "function") aliveTimer.unref();
}

function stop() {
	for (const obs of observers) obs.disconnect();
	observers = [];
	loafSupported = false;
	if (rafId && typeof cancelAnimationFrame === "function") cancelAnimationFrame(rafId);
	rafId = 0;
	rafPrevTs = 0;
	clearInterval(aliveTimer);
	aliveTimer = 0;
	clearAlive();
	active.clear();
	recentOperations = [];
	recentFrameDrops = [];
	idleFrames = [];
	initialized = false;
}

function setEnabled(enabled) {
	if (!enabled) flush();
	try { storage()?.setItem(ENABLE_KEY, enabled ? "1" : "0"); } catch { /* ignore */ }
	if (enabled) init();
	else stop();
	return isEnabled();
}

function flush() {
	clearTimeout(persistTimer);
	persistTimer = 0;
	try { storage()?.setItem(DATA_KEY, JSON.stringify(records.slice(-MAX_RECORDS))); } catch { /* ignore */ }
}

function clear() {
	records = [];
	recentOperations = [];
	recentFrameDrops = [];
	try {
		storage()?.removeItem(DATA_KEY);
		for (const key of LEGACY_KEYS) storage()?.removeItem(key);
	} catch { /* ignore */ }
}

function report() {
	flush();
	const memory = typeof performance !== "undefined" && performance.memory ? {
		usedJsHeapMb: round(performance.memory.usedJSHeapSize / 1048576),
		limitJsHeapMb: round(performance.memory.jsHeapSizeLimit / 1048576),
	} : null;
	return JSON.stringify({
		app: "Impala67 performance trace",
		formatVersion: 3,
		mode: getMode(),
		exportedAt: wallTime(),
		version: appVersion() || "unknown",
		recordsByVersion: records.reduce((acc, r) => { const v = r.version || "unknown"; acc[v] = (acc[v] || 0) + 1; return acc; }, {}),
		environment: {
			userAgent: typeof navigator !== "undefined" ? navigator.userAgent : "unknown",
			hardwareConcurrency: typeof navigator !== "undefined" ? navigator.hardwareConcurrency || null : null,
			deviceMemoryGb: typeof navigator !== "undefined" ? navigator.deviceMemory || null : null,
			memory,
			canvasAndImages: memoryStats(),
		},
		records,
	}, null, 2);
}

function setContextProvider(provider) { contextProvider = typeof provider === "function" ? provider : null; }
function setMemoryProvider(provider) { memoryProvider = typeof provider === "function" ? provider : null; }
function status() {
	return { enabled: isEnabled(), mode: getMode(), records: records.length, active: active.size };
}

function drainEarlyErrors() {
	if (typeof window !== "undefined" && Array.isArray(window.__earlyErrors)) {
		for (const err of window.__earlyErrors.splice(0)) record("uncaught-error", 0, err);
	}
}

load();
drainEarlyErrors();

export const PERF_PROFILER = {
	init,
	setEnabled,
	isEnabled,
	getMode,
	setMode,
	start,
	run,
	measure,
	record,
	error,
	report,
	clear,
	flush,
	status,
	setContextProvider,
	setMemoryProvider,
	MODE_ANOMALIES,
	MODE_ALL,
};

"use strict";

// KI-Anbindung. Anfragen, Wiederholungen, Stream-Parser, Prompt-Bau und die Agent-Schleife
// laufen im Rust-Kern (core/impala-ai, Anbindung impala-wasm/src/ai.rs). Hier bleiben Netz
// (fetch mit Abbruch und Zeitlimits), Werkzeuge, Rückfragen und die Chat-Oberfläche.

import { S, STATE } from "./state.js";
import { TOOLS } from "./tools.js";
import { U } from "./util.js";
import { BUS } from "./event-bus.js";
import { HEFT } from "./heft.js";
import { CHATS } from "./chats.js";
import { RAG } from "./rag.js";
import { EMBEDDINGS, LOCAL_EMBEDDING_MODELS } from "./embedding.js";
import { CLOUDFLARE_SYNC, DEFAULT_WORKER_URL } from "./sync-cloudflare.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { CORE } from "./rust-core.js";

export const AI = (() => {
	const MODEL_PRESETS = CORE.aiModelPresets();
	const LIMIT = { debug: 40, modelsMs: 5000, modelCacheMs: 30000, requestMs: 60000, streamIdleMs: 30000, embedMs: 30000 };
	const PATH_LIMITS = Object.assign(Object.create(null), { models: LIMIT.modelsMs, embeddings: LIMIT.embedMs });
	const PROFILER_ERRORS = new Set(["Embedding-Netzwerkfehler", "Embedding-Fehler", "Lokaler-Embedding-Fehler"]);
	const CHAT_CONFIG = {
		side: { listKey: "sideChat", idKey: "sideChatId" },
		main: { listKey: "chat", idKey: "currentChatId" },
	};
	const DRAFT_KEYS = Object.assign(Object.create(null), { draft: "aiDraft", thinking: "aiThinkingDraft" });
	const ITEM_HANDLERS = Object.assign(Object.create(null), {
		thought(it, target) {
			target.push({ mid: U.uid(), role: "thought", reasoning: it.reasoning, reasoningExpanded: false });
		},
		assistant(it, target) {
			target.push({ mid: U.uid(), role: "assistant", content: it.content, model: it.model || undefined, reasoning: null, reasoningExpanded: false });
		},
		tool(it, target, _edits, persist) {
			target.push({ mid: U.uid(), role: "tool", name: it.name, detail: it.detail, error: Boolean(it.error) });
			persist();
		},
		change(it, _target, edits) {
			edits.push({ mid: U.uid(), role: "edit", summary: it.summary, undo: it.undo, undone: false });
		},
	});
	const NO_ATTACHMENT = Object.freeze({ image: null, textFile: null, pdfFile: null });
	const UTF8 = new TextDecoder();
	const ABORTED = Symbol("aborted");
	const SAFETY_ID_KEY = "impala67AiSafetyId";

	const pendingChoices = new Map();
	// Je Chat: Zusammenfassung älterer Nachrichten und freigeschaltete Werkzeuge (überdauern Läufe).
	const chatSessions = new Map();
	const activeControllers = new Set();
	const activeRuns = new Set();
	const debugLog = [];
	// Zählt ⏹-Klicks: Ein Klick, solange noch kein Kern-Lauf existiert (Notizsuche,
	// Arbeitsbereich), lief sonst ins Leere und die Antwort kam trotzdem.
	let abortCount = 0;
	let modelCache = null;
	let cachedSafetyId;

	const providers = () => S.settings.aiProviders || [];
	const currentPage = () => (S.currentPageId ? S.pages[S.currentPageId] : null);
	const errorText = (error) => String(error?.message || error);
	const settings = () => ({
		providers: providers(),
		activeProviderId: S.settings.aiProviderId || "",
		model: S.settings.aiModel || "",
		thinkingEnabled: S.settings.thinkingEnabled !== false,
	});
	const cfg = () => CORE.aiChatConfig(settings());
	const syncUrl = () => String(CLOUDFLARE_SYNC.status?.()?.url || "");

	function safetyIdentifier() {
		if (cachedSafetyId !== undefined) return cachedSafetyId;
		try {
			let id = localStorage.getItem(SAFETY_ID_KEY);
			if (!id) {
				id = "install_" + U.uid();
				localStorage.setItem(SAFETY_ID_KEY, id);
			}
			return (cachedSafetyId = id);
		} catch {
			return (cachedSafetyId = "");
		}
	}

	// Zugang zum Cloudflare-Worker („Impala AI“) aus dem Sync-Schlüssel.
	function requestOptions() {
		const sync = CLOUDFLARE_SYNC.status?.() || {};
		let cloudflare = null;
		if (sync.syncKey) {
			try {
				const { userId, authToken } = CORE.syncAuth(sync.syncKey);
				cloudflare = { userId, authToken, fallbackBase: sync.url || DEFAULT_WORKER_URL };
			} catch {}
		}
		return { cloudflare, safetyId: safetyIdentifier() };
	}

	function now() {
		const d = new Date();
		return {
			year: d.getFullYear(), month: d.getMonth() + 1, day: d.getDate(),
			weekday: d.getDay(), hour: d.getHours(), minute: d.getMinutes(),
		};
	}

	const baseInput = () => ({
		settings: settings(),
		options: requestOptions(),
		customInstructions: String(S.settings.customInstructions || "").trim(),
		now: now(),
	});

	// Fehler zusätzlich in den Performance-Profiler (Einstellungen → Diagnose) — nur Metadaten,
	// keine Antworttexte; bei HTTP-Fehlern höchstens die Fehlermeldung des Providers.
	function providerErrorMessage(text) {
		try {
			const e = JSON.parse(text)?.error;
			return String(e?.message || e || "").slice(0, 160);
		} catch {
			return "";
		}
	}

	function debugEvent(kind, detail) {
		if (debugLog.length >= LIMIT.debug) debugLog.shift();
		debugLog.push({ at: new Date().toISOString(), kind, detail });
		if (!PROFILER_ERRORS.has(kind)) return;
		const { response, error, ...meta } = detail || {};
		const status = meta.status ? "HTTP " + meta.status : "";
		const providerMsg = providerErrorMessage(response);
		const message = error || (status && providerMsg ? `${status}: ${providerMsg}` : status || providerMsg || kind);
		PERF_PROFILER.error("ai-error", { name: kind, message }, meta);
	}

	function debugClear() { debugLog.length = 0; }

	function debugReport() {
		const { base, model, providerId } = cfg();
		const body = debugLog.length
			? debugLog.map((e) => `[${e.at}] ${e.kind}\n${JSON.stringify(e.detail, null, 2)}`).join("\n\n")
			: "Noch keine KI-Anfrage in dieser Sitzung protokolliert.";
		return [
			"Impala67 KI-Debugprotokoll",
			"Erstellt: " + new Date().toISOString(),
			"Provider: " + (providerId || "—"),
			"Modell: " + (model || "—"),
			"Endpoint: " + (base || "—"),
			"Hinweis: API-Schlüssel und Nutzereingaben sind nicht enthalten. Gekürzte Modellantworten können jedoch Inhalte daraus wiedergeben.",
			"",
			body,
		].join("\n");
	}

	// ---------- Netz für den Kern ----------
	function urlPath(url) {
		const q = url.indexOf("?");
		const clean = q >= 0 ? url.slice(0, q) : url;
		if (clean.startsWith("http://") || clean.startsWith("https://")) {
			const slash = clean.indexOf("/", clean.indexOf("://") + 3);
			return slash >= 0 ? clean.slice(slash) : "";
		}
		return clean;
	}

	function limitForPath(path) {
		const slash = path.lastIndexOf("/");
		return (slash >= 0 && PATH_LIMITS[path.slice(slash + 1)]) || LIMIT.requestMs;
	}

	// Metadaten einer Chat-Anfrage fürs Debugprotokoll (ohne Inhalte und Schlüssel).
	function requestMeta(path, body) {
		if (!body) return { path };
		try {
			const json = JSON.parse(UTF8.decode(body));
			return {
				path,
				model: json.model || "—",
				stream: Boolean(json.stream),
				messageCount: json.messages?.length || 0,
				toolCount: json.tools?.length || 0,
				toolChoice: json.tool_choice || null,
				thinkingExtras: Boolean(json.extra_body || json.reasoning_effort),
				reasoningEffort: json.reasoning_effort || null,
			};
		} catch {
			return { path, bytes: body.byteLength };
		}
	}

	function timeoutError(phase, ms) {
		const error = new Error(`Zeitüberschreitung: Der KI-Server hat ${phase} nicht innerhalb von ${Math.round(ms / 1000)} Sekunden abgeschlossen.`);
		error.name = "AiTimeoutError";
		return error;
	}

	// fetch mit Abbruch (⏹) und Zeitlimit bis zum Antwortkopf; liefert die Response.
	async function fetchTracked({ method, url, headers, body }) {
		const controller = new AbortController();
		const path = urlPath(url);
		const ms = limitForPath(path);
		const meta = requestMeta(path, body);
		const started = performance.now();
		activeControllers.add(controller);
		debugEvent("HTTP-Anfrage", meta);
		let timedOut = false;
		const timer = setTimeout(() => { timedOut = true; controller.abort(); }, ms);
		const cleanup = () => { clearTimeout(timer); activeControllers.delete(controller); };
		try {
			const res = await fetch(url, { method, headers: Object.fromEntries(headers), body, signal: controller.signal });
			debugEvent(res.ok ? "HTTP-Erfolg" : "HTTP-Fehler", {
				...meta,
				status: res.status,
				ms: Math.round(performance.now() - started),
				requestId: res.headers.get("x-request-id") || res.headers.get("x-goog-request-id") || null,
			});
			return { res, controller, headersDone: () => clearTimeout(timer), done: cleanup };
		} catch (error) {
			cleanup();
			const err = timedOut ? timeoutError("die Verbindung", ms) : error;
			debugEvent(
				timedOut ? "KI-Timeout" : error?.name === "AbortError" ? "Abgebrochen" : "Netzwerkfehler",
				{ ...meta, ms: Math.round(performance.now() - started), error: errorText(err) },
			);
			throw err;
		}
	}

	const http = {
		async send(req) {
			const { res, done } = await fetchTracked(req);
			try {
				return { status: res.status, headers: [...res.headers], body: new Uint8Array(await res.arrayBuffer()) };
			} finally {
				done();
			}
		},
		// Stückweise (SSE): read() liefert das nächste Stück oder null; 30 s ohne Daten brechen ab.
		async open(req) {
			const { res, controller, headersDone, done } = await fetchTracked(req);
			// Ab dem Antwortkopf wacht nur noch die Stream-Pause (30 s) – lange Antworten laufen durch.
			headersDone();
			const reader = res.body?.getReader?.();
			let finished = false;
			let idleTimedOut = false;
			const finish = () => { if (!finished) { finished = true; done(); } };
			const onIdle = () => { idleTimedOut = true; controller.abort(); };
			return {
				status: res.status,
				headers: [...res.headers],
				async read() {
					if (!reader) { finish(); return null; }
					const timer = setTimeout(onIdle, LIMIT.streamIdleMs);
					try {
						const { value, done: end } = await reader.read();
						if (end) { finish(); return null; }
						return value;
					} catch (error) {
						finish();
						throw idleTimedOut ? timeoutError("den Datenstrom", LIMIT.streamIdleMs) : error;
					} finally {
						clearTimeout(timer);
					}
				},
				cancel() { try { reader?.cancel(); } catch {} controller.abort(); finish(); },
			};
		},
	};

	// Ein Kern-Lauf, der mit ⏹ abgebrochen werden kann.
	async function withRun(task) {
		// ⏹ während einer Wartezeit zwischen zwei Versuchen: keine neue Anfrage mehr beginnen.
		const aborts = abortCount;
		const guarded = (send) => async (req) => {
			if (abortCount !== aborts) throw new DOMException("The run was aborted.", "AbortError");
			return send(req);
		};
		const run = new CORE.AiRun({ send: guarded(http.send), open: guarded(http.open) });
		activeRuns.add(run);
		try { return await task(run); } finally { activeRuns.delete(run); run.free(); }
	}

	// ---------- Modelle, Verbindung, Thinking ----------
	function providerCacheKey(list) {
		let key = "";
		for (let i = 0; i < list.length; i++) {
			const p = list[i];
			key += `${p.id ?? ""}\0${p.base ?? ""}\0${p.key ?? ""}\x01`;
		}
		return key;
	}

	async function listModels({ force = false } = {}) {
		const list = providers();
		const key = providerCacheKey(list);
		const nowMs = Date.now();
		if (!force && modelCache && modelCache.key === key && nowMs - modelCache.at < LIMIT.modelCacheMs) {
			return modelCache.list.slice();
		}
		const models = await CORE.aiListModels(http, list, syncUrl());
		modelCache = { key, at: Date.now(), list: models };
		return models.slice();
	}

	async function pingProvider(provider) {
		const started = performance.now();
		const result = await CORE.aiPingProvider(http, provider || {}, providers(), syncUrl());
		const out = { ok: result.ok, ms: Math.round(performance.now() - started) };
		if (result.ok) out.models = result.models;
		if (result.status != null) out.status = result.status;
		if (result.suggestedBase) out.suggestedBase = result.suggestedBase;
		if (result.error) out.error = result.error;
		return out;
	}

	async function ping() {
		const list = providers();
		const active = list.find((p) => p.id === S.settings.aiProviderId) || list[0];
		if (!active?.base) return false;
		try { return (await CORE.aiPingProvider(http, active, list, syncUrl())).ok; } catch { return false; }
	}

	async function detectThinkingCapabilities() {
		const st = settings();
		const c = CORE.aiChatConfig(st);
		const store = S.thinkingCapabilities || (S.thinkingCapabilities = Object.create(null));
		const key = `${c.providerId ?? ""}::${c.base ?? ""}::${c.model ?? ""}`;
		if (store[key]) return store[key];
		const d = CORE.aiThinkingCapabilities(st);
		const cap = (store[key] = {
			state: "ready",
			...d,
			error: c.model && !d.levels.length ? "Für dieses Modell ist über den aktuellen Chat-Adapter keine steuerbare Thinking-Stufe dokumentiert." : "",
		});
		debugEvent("Thinking-Fähigkeiten", { provider: c.providerId, model: c.model, state: cap.state, levels: cap.levels, source: cap.source, passive: true });
		return cap;
	}

	// ---------- Embeddings ----------
	async function embed(texts, options = {}) {
		if (!Array.isArray(texts)) throw new TypeError("Embedding-Texte müssen als Array übergeben werden.");
		const model = String(S.settings.embedModel || "");
		if (!model) throw new Error("Kein Embedding-Modell konfiguriert.");
		if (S.settings.embedProviderId !== "local" && !model.startsWith("local:")) {
			throw new Error("Cloud-Embeddings werden nicht mehr unterstützt (Einstellungen → KI).");
		}
		const started = performance.now();
		try {
			return await EMBEDDINGS.embedLocal(texts, { modelId: model, priority: options.priority || "foreground" });
		} catch (err) {
			debugEvent("Lokaler-Embedding-Fehler", { model, error: errorText(err), ms: Math.round(performance.now() - started) });
			throw err;
		}
	}

	// ---------- Einfache Anfragen ----------
	const complete = (prompt, system) =>
		withRun((run) => run.complete(baseInput(), String(prompt), system ? String(system) : undefined));

	const refine = (historyMessages, instruction, onDelta, onReasoning) =>
		withRun((run) => run.refine(baseInput(), historyMessages, String(instruction), (ev) => {
			(ev.type === "content" ? onDelta : onReasoning)?.(ev.text);
		}));

	// ---------- Agent ----------
	function takeAttachment(type) {
		if (S.pendingAttachmentTarget !== type) return NO_ATTACHMENT;
		const data = { image: S.pendingImage, textFile: S.pendingTextFile, pdfFile: S.pendingPdf };
		S.pendingImage = S.pendingTextFile = S.pendingPdf = S.pendingAttachmentTarget = null;
		BUS.emit("ui:render-pending-chip", type);
		return data;
	}

	function fullToolDefs() {
		const extra = BUS.call("exp:extra-tool-defs");
		// Flache Werkzeuge (search, read_pages, edit_page …): im KI-Benchmark klar besser als inspect/change
		// (9B: 21 statt 13 von 35 Punkten, weniger Token, schneller); der Kern führt sie als inspect/change aus.
		const list = S.settings.experiments?.zeitstrahl
			? [...TOOLS.flatDefs, ...TOOLS.lehrerDefs]
			: [...TOOLS.flatDefs];
		if (Array.isArray(extra) && extra.length) list.push(...extra);
		return list;
	}

	function heftPageData(id, index) {
		const pg = HEFT?.openDoc?.(id)?.pages?.[index] ?? STATE.heftPage(id, index);
		const texts = [];
		if (Array.isArray(pg?.texts)) {
			for (let i = 0; i < pg.texts.length; i++) {
				const text = String(pg.texts[i]?.text || "");
				if (text) texts.push(text);
			}
		}
		return { texts, ocrText: String(pg?.ocrText || "") };
	}

	const WORKSPACE_BY_VIEW = Object.assign(Object.create(null), {
		anki() {
			const snapshot = STATE.studySnapshot(S.ankiDeck);
			const { neu, learn, review } = snapshot.counts;
			const card = S.ankiTab === "study"
				? S.cards[S.reviewCardId] || snapshot.dueNow[0]
				: null;
			return {
				kind: "anki",
				anki: {
					tab: S.ankiTab || "", deck: S.ankiDeck || "", new: neu, learn, review,
					card: card ? { front: String(card.front || ""), back: S.reviewShowBack ? String(card.back || "") : null } : null,
				},
			};
		},
		// KI-Zeitstrahl: aktuelle Lektion bzw. Überblick als Textkontext (Lehrer-Datenbank, zeitstrahl.js).
		zeitstrahl() {
			const ctx = BUS.call("zs:workspace");
			return ctx ? { kind: "page", title: ctx.title, context: { kind: "text", content: ctx.content } } : null;
		},
	});

	// Was der Nutzer gerade sieht, für die Arbeitsunterlagen des Kerns.
	async function workspaceOf() {
		const viewWorkspace = WORKSPACE_BY_VIEW[S.view]?.();
		if (viewWorkspace) return viewWorkspace;
		const page = currentPage();
		if (!page) return { kind: "empty" };
		if (S.sideContextOff === page.id) return { kind: "page", title: page.title, context: null };
		const heftId = page.kind === "heft" ? page.id : HEFT?.activeId || null;
		const heft = heftId ? S.pages[heftId] : null;
		if (heft?.kind === "heft") {
			const idx = HEFT?.activeId === heftId ? HEFT.activeIndex || 0 : 0;
			let imageUrl;
			try { if (typeof HEFT?.pageAsDataUrl === "function") imageUrl = await HEFT.pageAsDataUrl(heftId, idx); } catch {}
			return {
				kind: "page",
				title: page.title,
				context: { kind: "heft", title: heft.title, pageIndex: idx, imageUrl, ...heftPageData(heftId, idx) },
			};
		}
		return { kind: "page", title: page.title, context: { kind: "text", content: String(page.content || "") } };
	}

	// Automatische Notizsuche, wenn die Nachricht danach aussieht (Regel im Kern).
	async function ragHitsFor(text) {
		try {
			const query = CORE.aiRagQuery(String(text || ""));
			if (!query || !RAG.enabled()) return [];
			return (await RAG.search(query, 4)) || [];
		} catch (error) {
			if (error?.name === "AbortError") throw error;
			debugEvent("Auto-RAG übersprungen", { error: errorText(error).slice(0, 200) });
			return [];
		}
	}

	// Heftseite für view_heft_page: Titel leer = aktuelles Heft; Seite ab 1, leer = aktuelle.
	async function heftPageTool(title, pageNoArg) {
		let pageNo = 0;
		try {
			if (typeof HEFT?.pageAsDataUrl !== "function") throw new Error("Heft-Modul nicht verfügbar.");
			let id = HEFT.activeId;
			if (title) {
				const page = STATE.findPage(title);
				if (!page) throw new Error(`Keine Seite mit Titel „${title}“ gefunden.`);
				if (page.kind !== "heft") throw new Error(`„${page.title}“ ist kein Handschrift-Heft.`);
				id = page.id;
			} else if (!id) {
				throw new Error("Es ist gerade kein Heft geöffnet — bitte page_title angeben.");
			}
			const index = pageNoArg ? Math.max(0, Math.floor(pageNoArg) - 1) : HEFT.activeId === id ? HEFT.activeIndex || 0 : 0;
			pageNo = index + 1;
			return { pageNo, ...heftPageData(id, index), imageUrl: await HEFT.pageAsDataUrl(id, index) };
		} catch (error) {
			return { pageNo, error: errorText(error) };
		}
	}

	const profileOutcome = (error) => (
		error?.name === "AbortError"
			? { aborted: true }
			: { failed: true, status: error?.status || 0, errorName: error?.name || "Error", errorMessage: errorText(error).slice(0, 160) }
	);

	async function agent(userText, type, onStep, runContext) {
		type = type || "side";
		const current = cfg();
		const chatCfg = type === "side" ? CHAT_CONFIG.side : CHAT_CONFIG.main;
		const target = runContext?.target || S[chatCfg.listKey];
		const runId = runContext?.id || S[chatCfg.idKey];
		const sessionKey = String(runId || "");
		const finishRun = PERF_PROFILER.start("ai.agent", { provider: current.providerId, model: current.model, anomalyThresholdMs: 45000 }, 0);

		let steps = 0;
		let renderTimer = 0;
		let renderRaf = 0;
		let lastRender = 0;
		let persistTimer = 0;
		let lastPersist = -1500;
		const pendingEdits = [];

		const cancelRender = () => {
			if (renderTimer) { clearTimeout(renderTimer); renderTimer = 0; }
			if (renderRaf) { cancelAnimationFrame(renderRaf); renderRaf = 0; }
		};
		const renderNow = () => {
			cancelRender();
			lastRender = performance.now();
			// In der Fläche, die den Chat gerade zeigt (Panel-Chat als Tab geöffnet).
			if (S.sideChatId === runId) BUS.emit("ui:render-chat");
			if (S.currentChatId === runId) BUS.emit("ui:render-main-chat-log");
		};
		const scheduleRender = () => {
			if (renderTimer || renderRaf) return;
			const wait = 80 - (performance.now() - lastRender);
			const enqueueFrame = () => {
				renderTimer = 0;
				renderRaf = requestAnimationFrame(() => { renderRaf = 0; renderNow(); });
			};
			if (wait <= 16) enqueueFrame();
			else renderTimer = setTimeout(enqueueFrame, wait);
		};
		// Zwischenstände nur lokal (Schutz vor Neuladen); ins Log und damit in den Sync geht der Chat
		// mit final = true (Antwort, Fehler, Rückfrage).
		const persist = (final = false) => {
			if (final) {
				if (persistTimer) { clearTimeout(persistTimer); persistTimer = 0; }
			} else {
				const elapsed = performance.now() - lastPersist;
				if (elapsed < 1500) {
					if (!persistTimer) persistTimer = setTimeout(() => { persistTimer = 0; persist(); }, 1500 - elapsed);
					return;
				}
			}
			lastPersist = performance.now();
			try {
				CHATS.persist(target, chatCfg.idKey, runId, { localOnly: !final });
			} catch (error) {
				console.warn("Chat speichern:", error);
			}
		};
		const finalize = () => {
			const dirty = Boolean(pendingEdits.length || renderTimer || renderRaf || S.aiDraft || S.aiThinkingDraft);
			S.aiDraft = "";
			S.aiThinkingDraft = "";
			if (pendingEdits.length) target.push(...pendingEdits.splice(0));
			if (dirty) renderNow();
			else cancelRender();
			persist(true);
		};

		target.push({ mid: U.uid(), role: "user", content: userText, ...takeAttachment(type) });
		renderNow();
		CHATS.persist(target, chatCfg.idKey, runId);

		async function waitForAnswer(question, options, status) {
			const mid = U.uid();
			if (type === "side") {
				document.body.classList.remove("panel-collapsed");
				BUS.emit("ui:render-tabs");
			}
			S.aiStatus = status;
			S.aiDraft = "";
			S.aiThinkingDraft = "";
			const answer = await new Promise((resolve) => {
				pendingChoices.set(mid, resolve);
				target.push({ mid, role: "question", question, options, answered: false });
				renderNow();
				persist(true);
			});
			for (let i = target.length - 1; i >= 0; i--) {
				if (target[i].mid === mid) {
					target[i].answered = true;
					target[i].answer = answer === ABORTED ? "Abgebrochen" : answer;
					break;
				}
			}
			if (answer === ABORTED) { renderNow(); return null; }
			S.aiStatus = "…denkt nach…";
			return answer;
		}

		const executor = {
			async run(name, args) {
				let out;
				try { out = await TOOLS.run(name, args); } catch (error) { out = { error: String(error) }; }
				return { json: JSON.stringify(out ?? {}), undo: out?._undo };
			},
			ask: (question, options) => waitForAnswer(
				question,
				options,
				options.length === 2 && String(options[0] || "").startsWith("Ja") ? "Warte auf Bestätigung…" : "Warte auf deine Auswahl…",
			),
			heftPage: heftPageTool,
			// set_cover mit Bildmotiv: Suche im Kern, Download + Bildspeicher hier → { blobId } oder { error }.
			async coverImage(query) {
				const { coverImageFor } = await import("./cover-search.js");
				try { return await coverImageFor(query); } catch (e) { return { error: String(e?.message || e) }; }
			},
		};

		const onEvent = (ev) => {
			const draftKey = DRAFT_KEYS[ev.type];
			if (draftKey) { S[draftKey] = ev.text; scheduleRender(); return; }
			if (ev.type === "tool") { steps++; onStep?.(ev.name); return; }
			ITEM_HANDLERS[ev.item?.kind]?.(ev.item, target, pendingEdits, persist);
			scheduleRender();
		};

		try {
			const finishContext = PERF_PROFILER.start("ai.context", { anomalyThresholdMs: 1500 }, 0);
			const aborts = abortCount;
			const [ragHits, workspace] = await Promise.all([ragHitsFor(userText), workspaceOf()]);
			finishContext({ rag: ragHits.length > 0, image: Boolean(workspace.context?.imageUrl) });
			if (abortCount !== aborts) throw Object.assign(new Error("Abgebrochen."), { name: "AbortError" });
			const page = currentPage();
			const session = chatSessions.get(sessionKey) || { summary: null, toolsUnlocked: false };
			const out = await withRun((run) => run.agent({
				...baseInput(),
				chat: target,
				workspace,
				ragHits,
				activePage: page ? { id: page.id, title: page.title } : null,
				tools: fullToolDefs(),
				alwaysSendTools: S.settings.alwaysSendTools !== false,
				embedModel: String(S.settings.embedModel || ""),
				session,
				unlimitedSteps: S.view === "zeitstrahl",
			}, executor, onEvent));
			if (sessionKey) chatSessions.set(sessionKey, out.session);
			if (out.pageContext && page) S.pageCtxInfo = { id: page.id, ...out.pageContext };
			finalize();
			finishRun({ steps });
			return out.text;
		} catch (error) {
			if (error && typeof error === "object") {
				error.reasoning = String(S.aiThinkingDraft || "").trim();
				error.draft = String(S.aiDraft || "").trim();
			}
			finalize();
			finishRun({ steps, ...profileOutcome(error) });
			throw error;
		}
	}

	// Der Chat wurde gekürzt (Nachricht bearbeitet): Die Zusammenfassung kennt noch die alten Nachrichten.
	const forgetSession = (runId) => chatSessions.delete(String(runId));

	function abortActive() {
		abortCount++;
		for (const run of activeRuns) run.cancel();
		for (const controller of activeControllers) controller.abort();
		activeControllers.clear();
		if (pendingChoices.size) {
			const resolvers = [...pendingChoices.values()];
			pendingChoices.clear();
			for (let i = 0; i < resolvers.length; i++) resolvers[i](ABORTED);
		}
	}

	function resolveChoice(mid, answer) {
		const resolve = pendingChoices.get(mid);
		if (!resolve) return false;
		pendingChoices.delete(mid);
		resolve(answer);
		return true;
	}

	const undo = (changeSet) => TOOLS.undo(changeSet);

	// Der lokale Embedding-Worker liegt direkt in embedding.js; ai.js liefert den
	// kombinierten embed()-Einstieg (lokal oder Remote-Provider).
	EMBEDDINGS.setAdapter({ embed });

	return {
		complete, agent, undo, abortActive, forgetSession, resolveChoice, refine, http,
		ping, pingProvider, embed, listModels,
		LOCAL_EMBEDDING_MODELS,
		detectThinkingCapabilities, debugReport, debugClear, MODEL_PRESETS,
	};
})();

BUS.provide("ai:complete", (prompt, sys) => AI.complete(prompt, sys));

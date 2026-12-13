"use strict";

// web/embedding-worker.js — Web Worker für lokale Inferenz mit Transformers.js v4.
// Führt die Bekko-a8m-Inferenz komplett abseits des UI-Threads aus.
// Nutzt WebGPU, wenn ein Adapter verfügbar ist, sonst WASM-CPU; Matryoshka-Kürzung (z.B. 256d)
// und L2-Normalisierung. Geraeteabhaengiges Auto-Unload begrenzt den RAM, ohne
// bei jeder kurzen Arbeitspause die teure Pipeline erneut aufzubauen.

let pipeline = null;
let env = null;
let extractor = null;
let currentModel = null;
let currentDevice = null;
let idleTimer = null;
let isInitializing = false;
let initPromise = null;

const idleTimeoutMs = () => {
	const memory = Number(typeof navigator !== "undefined" && navigator.deviceMemory) || 0;
	if (isAppleTouchDevice() || (memory && memory <= 4)) return 3 * 60000;
	return 10 * 60000;
};

function resetIdleTimer() {
	if (idleTimer) clearTimeout(idleTimer);
	idleTimer = setTimeout(() => {
		unloadModel();
	}, idleTimeoutMs());
}

function unloadModel() {
	if (extractor) {
		try {
			if (typeof extractor.dispose === "function") extractor.dispose();
		} catch (e) { console.warn("Fehler beim Entladen des Modells:", e); }
		extractor = null;
	}
	currentModel = null;
	currentDevice = null;
	try {
		self.postMessage({ type: "unloaded" });
	} catch {}
}

// L2-Normalisierung für exakte Kosinus-Ähnlichkeit via Skalarprodukt
function normalizeVec(vec) {
	let sum = 0;
	for (let i = 0; i < vec.length; i++) sum += vec[i] * vec[i];
	const norm = Math.sqrt(sum) || 1;
	const out = new Array(vec.length);
	for (let i = 0; i < vec.length; i++) out[i] = vec[i] / norm;
	return out;
}

const TRANSFORMERS_VERSION = "4.3.1";
// Ladeinfo des zuletzt gestarteten Modells; geht einmal mit der nächsten Antwort an den
// Hauptthread (ai.js → Profiler „embedding.model-load“).
let pendingLoadInfo = null;

async function loadTransformers() {
	if (!pipeline) {
		const tf = await import(`https://cdn.jsdelivr.net/npm/@huggingface/transformers@${TRANSFORMERS_VERSION}`);
		pipeline = tf.pipeline;
		env = tf.env;
		if (env) {
			env.allowLocalModels = false;
			env.useBrowserCache = true;
		}
	}
	return { pipeline, env };
}


function isAppleTouchDevice() {
	if (typeof navigator === "undefined") return false;
	const ua = String(navigator.userAgent || "");
	const platform = String(navigator.platform || "");
	// iPadOS can report a desktop Mac user agent, and WorkerNavigator may not
	// expose maxTouchPoints. Treating Mac-like Apple user agents conservatively
	// also keeps Safari/WebKit on the safer WASM path.
	return /iPad|iPhone|iPod|Macintosh/i.test(ua) || (platform === "MacIntel" && Number(navigator.maxTouchPoints || 0) > 1);
}

async function chooseDevice() {
	if (isAppleTouchDevice()) {
		console.info("Apple-Touch-Gerät erkannt, verwende speicherschonendes WASM statt WebGPU.");
		return "wasm";
	}
	try {
		if (typeof navigator !== "undefined" && navigator.gpu && typeof navigator.gpu.requestAdapter === "function") {
			const adapter = await navigator.gpu.requestAdapter();
			if (adapter) return "webgpu";
		}
	} catch (e) {
		console.info("WebGPU nicht verfügbar, verwende WASM:", e?.message || e);
	}
	return "wasm";
}

const DOWNLOAD_FILE_BYTES = new Map([
	["onnx/model.onnx", 130000000],
	["tokenizer.json", 34400000],
	["tokenizer_config.json", 46600],
	["config.json", 1210],
]);
let downloadProgress = null;

function resetDownloadProgress(modelId) {
	downloadProgress = {
		modelId,
		maxPercent: 0,
		files: new Map(Array.from(DOWNLOAD_FILE_BYTES, ([file, total]) => [file, { loaded: 0, total }])),
	};
}

function downloadFileKey(file) {
	const value = String(file || "");
	return Array.from(DOWNLOAD_FILE_BYTES.keys()).find((key) => value.endsWith(key)) || value;
}

function overallDownloadPercent(modelId, p) {
	if (!downloadProgress || downloadProgress.modelId !== modelId) return Number(p.progress) || 0;
	const key = downloadFileKey(p.file);
	if (key) {
		const fallbackTotal = DOWNLOAD_FILE_BYTES.get(key) || 0;
		const previous = downloadProgress.files.get(key) || { loaded: 0, total: fallbackTotal };
		const total = Number(p.total) > 0 ? Number(p.total) : previous.total || fallbackTotal;
		let loaded = Number(p.loaded);
		if (!Number.isFinite(loaded) && Number.isFinite(Number(p.progress)) && total) loaded = total * Number(p.progress) / 100;
		if (p.status === "done" && total) loaded = total;
		downloadProgress.files.set(key, {
			loaded: Math.max(previous.loaded || 0, Number.isFinite(loaded) ? loaded : 0),
			total,
		});
	}
	let loaded = 0, total = 0;
	for (const file of downloadProgress.files.values()) {
		loaded += Math.min(file.loaded || 0, file.total || 0);
		total += file.total || 0;
	}
	const percent = total ? loaded / total * 100 : 0;
	downloadProgress.maxPercent = Math.max(downloadProgress.maxPercent, Math.min(99, percent));
	return downloadProgress.maxPercent;
}

function postProgress(modelId, p) {
	try {
		self.postMessage({
			type: "progress",
			model: modelId,
			status: p.status,
			file: p.file,
			progress: overallDownloadPercent(modelId, p),
			fileProgress: p.progress,
			loaded: p.loaded,
			total: p.total,
		});
	} catch {}
}

async function initExtractor(modelId = "hotchpotch/bekko-embedding-v1-a8m", dim = 256, onProgress = null) {
	if (extractor && currentModel === modelId) {
		resetIdleTimer();
		return extractor;
	}
	if (isInitializing && initPromise) return initPromise;

	isInitializing = true;
	initPromise = (async () => {
		const started = performance.now();
		try {
			await loadTransformers();
			const device = await chooseDevice();
			let usedDevice = device;
			const options = {
				device,
				// Bekko veröffentlicht die browseroptimierte Datei als onnx/model.onnx.
				// Transformers.js wählt genau diese Datei mit dtype "fp32"; die Datei
				// selbst enthält bereits die kompakte int8-Embedding-Tabelle.
				dtype: "fp32",
				progress_callback: (p) => onProgress?.(p),
			};
			try {
				extractor = await pipeline("feature-extraction", modelId, options);
			} catch (err) {
				if (device !== "webgpu") throw err;
				console.warn("WebGPU-Modellstart fehlgeschlagen, wechsle auf WASM:", err?.message || err);
				usedDevice = "wasm";
				extractor = await pipeline("feature-extraction", modelId, { ...options, device: "wasm" });
			}
			currentModel = modelId;
			currentDevice = usedDevice;
			pendingLoadInfo = { loadMs: Math.round(performance.now() - started), device: usedDevice, fallback: usedDevice !== device, runtime: TRANSFORMERS_VERSION };
			resetIdleTimer();
			return extractor;
		} finally {
			isInitializing = false;
			initPromise = null;
		}
	})();

	return initPromise;
}

function belongsToModel(url, modelId) {
	const raw = String(url || "");
	let decoded = raw;
	try { decoded = decodeURIComponent(raw); } catch {}
	return decoded.includes(modelId) || raw.includes(modelId.replace(/\//g, "%2F"));
}

const REQUIRED_MODEL_FILES = ["/config.json", "/tokenizer.json", "/tokenizer_config.json", "/onnx/model.onnx"];

function cachedModelFile(url) {
	let path;
	try {
		path = decodeURIComponent(new URL(url).pathname);
	} catch {
		path = String(url || "").split(/[?#]/, 1)[0];
	}
	return REQUIRED_MODEL_FILES.find((file) => path.endsWith(file)) || null;
}

async function modelCacheStatus(modelId = "hotchpotch/bekko-embedding-v1-a8m") {
	try {
		if (typeof caches === "undefined") return { cached: false, partial: false };
		const cacheNames = await caches.keys();
		const missing = new Set(REQUIRED_MODEL_FILES);
		let partial = false;
		for (const name of cacheNames) {
			if (name.includes("transformers") || name.includes("impala67")) {
				const cache = await caches.open(name);
				const requests = await cache.keys();
				for (const request of requests) {
					if (!belongsToModel(request.url, modelId)) continue;
					partial = true;
					const file = cachedModelFile(request.url);
					if (file) missing.delete(file);
				}
			}
		}
		return { cached: missing.size === 0, partial: partial && missing.size > 0 };
	} catch {
		return { cached: false, partial: false };
	}
}

async function deleteModelCache(modelId = "hotchpotch/bekko-embedding-v1-a8m") {
	unloadModel();
	try {
		if (typeof caches === "undefined") return false;
		const cacheNames = await caches.keys();
		let deletedCount = 0;
		for (const name of cacheNames) {
			if (name.includes("transformers") || name.includes("impala67")) {
				const cache = await caches.open(name);
				const requests = await cache.keys();
				for (const r of requests) {
					if (belongsToModel(r.url, modelId)) {
						await cache.delete(r);
						deletedCount++;
					}
				}
			}
		}
		return deletedCount > 0;
	} catch (e) {
		console.warn("Fehler beim Löschen des Modell-Caches:", e);
		return false;
	}
}

const MAX_EMBED_CHARS = 2000;
const foregroundEmbeds = [], backgroundEmbeds = [];
let processingEmbeds = false;

function takeLoadInfo() {
	const info = pendingLoadInfo;
	pendingLoadInfo = null;
	return info;
}

async function runEmbed(msg) {
	const { texts, model = "hotchpotch/bekko-embedding-v1-a8m", dim = 256, id } = msg;
	if (!Array.isArray(texts)) {
		self.postMessage({ type: "error", id, error: "texts muss ein Array sein." });
		return;
	}
	try {
		const ext = await initExtractor(model, dim, (p) => postProgress(model, p));
		resetIdleTimer();
		// Rechenspeicher wächst quadratisch mit der Textlänge: Ein 6 800-Zeichen-Abschnitt (Batch
		// von 4) verlangte über 2 GB WebGPU-Puffer und scheiterte. Der Kern liefert Abschnitte bis
		// ~1 700 Zeichen; die Grenze fängt alles andere ab (z. B. eine lang eingefügte Chat-Frage).
		const output = await ext(texts.map((t) => String(t).slice(0, MAX_EMBED_CHARS)), { pooling: "mean", normalize: false });
		const rawVectors = typeof output.tolist === "function" ? output.tolist() : Array.from(output);
		const vectors = rawVectors.map((v) => {
			const arr = Array.isArray(v) ? v : Array.from(v);
			const sliced = dim && dim < arr.length ? arr.slice(0, dim) : arr;
			return normalizeVec(sliced);
		});
		self.postMessage({ type: "embed-result", id, vectors, loadInfo: takeLoadInfo() });
	} catch (err) {
		self.postMessage({ type: "error", id, error: String(err?.message || err) });
	}
}

async function processEmbedQueue() {
	if (processingEmbeds) return;
	processingEmbeds = true;
	try {
		while (foregroundEmbeds.length || backgroundEmbeds.length) {
			await runEmbed(foregroundEmbeds.shift() || backgroundEmbeds.shift());
		}
	} finally { processingEmbeds = false; }
}

self.addEventListener("message", async (e) => {
	const msg = e.data;
	if (!msg || !msg.type) return;

	switch (msg.type) {
		case "ping":
			self.postMessage({ type: "pong" });
			break;

		case "status": {
			const model = msg.model || "hotchpotch/bekko-embedding-v1-a8m";
			const cacheStatus = await modelCacheStatus(model);
			self.postMessage({
				type: "status-result",
				model,
				cached: cacheStatus.cached,
				partial: cacheStatus.partial,
				loadedInRam: !!extractor && currentModel === model,
				device: currentModel === model ? currentDevice : null,
				id: msg.id,
			});
			break;
		}

		case "download": {
			const model = msg.model || "hotchpotch/bekko-embedding-v1-a8m";
			const dim = msg.dim || 256;
			try {
				resetDownloadProgress(model);
				await initExtractor(model, dim, (p) => postProgress(model, p));
				self.postMessage({
					type: "download-complete",
					model,
					device: currentDevice,
					loadInfo: takeLoadInfo(),
					id: msg.id,
				});
			} catch (err) {
				self.postMessage({
					type: "error",
					id: msg.id,
					error: String(err?.message || err),
				});
			}
			break;
		}

		case "embed": {
			(msg.priority === "background" ? backgroundEmbeds : foregroundEmbeds).push(msg);
			processEmbedQueue();
			break;
		}

		case "delete": {
			const model = msg.model || "hotchpotch/bekko-embedding-v1-a8m";
			const success = await deleteModelCache(model);
			self.postMessage({
				type: "delete-result",
				model,
				success,
				id: msg.id,
			});
			break;
		}

		case "unload": {
			unloadModel();
			break;
		}
	}
});

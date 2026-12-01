"use strict";
// Service-Worker: versionierte App-Dateien cache-first (atomar, sofort, offline),
// CDN-Bibliotheken cache-first (URLs sind versionsgepinnt, Inhalt aendert sich nie).
// Neue App-Version veroeffentlichen = Dateien auf GitHub Pages pushen.
// config.local.js (geraetespezifisch, optional) wird grundsaetzlich NICHT behandelt.
// Versions-Changelog: siehe Projekt-Doku. Hier nur der aktuelle Cache-Schluessel.
const CACHE = "impala67-v2.2.87"; // Release-Workflow ersetzt diesen Wert im veröffentlichten Build.

// Geteilte PDFs & nachgeladene Zusatz-Module liegen in EIGENEN, versionsübergreifenden Caches.
// Sie bleiben auch bei einem App-Update (Wechsel von CACHE) vollständig erhalten.
const SHARE_CACHE = "impala67-pdf-share";
const OPTIONAL_CACHE = "impala67-optional-modules";
// Lokaler Dev-Server: App-Dateien Netz zuerst, Cache nur als Offline-Fallback. Die Version
// ändert sich beim Entwickeln nicht — cache-first lieferte sonst den Stand der Installation,
// gemischt mit frisch geladenen Modulen, und Live-Prüfungen sahen alten Code.
const DEV_HOST = /^(localhost|127\.0\.0\.1|\[::1\])$/.test(self.location.hostname);

const APP_FILES = [
	"./",
	"./index.html",
	"./styles.css",
	"./css/variables.css",
	"./css/base.css",
	"./css/layout.css",
	"./css/components.css",
	"./css/editor.css",
	"./css/heft.css",
	"./css/chat-start.css",
	"./css/library.css",
	"./css/zeitstrahl.css",
	"./css/shelf.css",
	"./manifest.json",
	// Der Update-Check fragt version.json mit no-store an. Der Fetch-Handler nimmt
	// daher online immer den Serverstand, kann bei Netz-/Pages-Fehlern aber auf
	// diese gecachte Kopie zurückfallen, statt den ganzen Check abzubrechen.
	"./version.json",
	// icon.svg wird direkt aus dem Netz geladen; ein Favicon darf den Offline-
	// Cache niemals als Pflichtdatei blockieren.
	"./icon.svg",
	"./main.js",
	"./app-badge.js",
	"./home-view.js",
	"./home-article.js",
	"./chat-start.js",
	"./icons.js",
	"./html-escape.js",
	"./icons.svg",
	"./anki-stats.js",
	"./lernanalyse.js",
	"./home.css",
	"./design.css",
	"./beta-ui.css",
	"./motion.js",
	"./platform.js",
	"./collapse.js",
	"./chats.js",
	"./util.js",
	"./optional-modules.js",
	"./db.js",
	"./cooperative.js",
	"./checkpoint-scheduler.js",
	"./srs.js",
	"./event-bus.js",
	"./state.js",
	"./state-views.js",
	"./tools.js",
	"./ai.js",
	"./embedding.js",
	"./handschrift.js",
	"./handwriting-model-version.js",
	"./handwriting-worker.js",
	"./rag.js",
	"./rag-ranking.js",
	"./vector-math.js",
	"./rag-worker.js",
	"./embedding-worker.js",
	"./compact-events.js",
	"./compact-worker.js",
	"./log-scan.js",
	"./log-scan-worker.js",
	"./drive.js",
	"./drive-status.js",
	"./backup-status.js",
	"./drive-sync-policy.js",
	"./sync-core.js",
	"./sync-crypto.js",
	"./sync-transfer.js",
	"./sync-cloudflare.js",
	"./sync-key-worker.js",
	"./sync-maintenance.js",
	"./rust-core.js",
	"./core/impala_core.js",
	"./core/impala_core_bg.wasm",
	"./storage-tools.js",
	"./mcp-bridge.js",
	"./heft-label.js",
	"./qrcode.js",
	"./qr-scanner.js",
	"./pdfs.js",
	"./pdfpaste.js",
	"./lernzeit.js",
	"./lernzeit-context.js",
	"./lernzeit-tier.js",
	"./telemetrie.js",
	"./fach.js",
	"./schulnoten.js",
	"./experimente.js",
	"./graph.js",
	"./graph-worker.js",
	"./lernmuster.js",
	"./controller.js",
	"./editor.js",
	"./editor-inline.js",
	"./editor-keys.js",
	"./editor-markdown.js",
	"./editor-menus.js",
	"./diagram.js",
	"./render.js",
	"./conflict-flow.js",
	"./conflict-ui.js",
	"./library.js",
	"./export-media.js",
	"./settings.js",
	"./settings-schema.js",
	"./settings-ui.js",
	"./settings-action-state.js",
	"./settings-renderer.js",
	"./settings-sync.js",
	"./performance-profiler.js",
	"./performance-profiler-settings.js",
	"./perf-hint.js",
	"./mcp-bridge-flag.js",
	"./sandbox.js",
	"./tabs.js",
	"./nav-history.js",
	"./search.js",
	"./related-pages.js",
	"./db-view.js",
	"./shortcuts.js",
	"./chat-fullscreen.js",
	"./popovers.js",
	"./boot.js",
	"./app.js",
	"./app-dialogs.js",
	"./app-sidebar-events.js",
	"./app-ui.js",
	"./sidebar-toggle.js",
	"./app-click-chat.js",
	"./app-click-anki.js",
	"./app-click-pages.js",
	"./app-click-buttons.js",
	"./updater.js",
	"./voice.js",
	"./render-anki.js",
	"./extras.js",
	"./heft.js",
	"./worksheet.js",
	"./zeitstrahl.js",
	"./zeitstrahl-dialogs.js",
	"./zeitstrahl-edit.js",
	"./zeitstrahl-graph.js",
	"./zeitstrahl-lesson.js",
	"./zeitstrahl-onboarding.js",
	"./zeitstrahl-refresh.js",
	"./zeitstrahl-store.js",
	"./zeitstrahl-tools.js",
	"./heft-viewport.js",
	"./heft-stroke-draw.js",
	"./heft-ink-render.js",
	"./heft-ink-worker.js",
	"./heft-input.js",
	"./heft-document-core.js",
	"./heft-storage.js",
	"./heft-geometry.js",
	"./heft-lasso.js",
	"./heft-pages-core.js",
	"./heft-scan.js",
	"./heft-scan-pixels.js",
	"./heft-scan-detect.js",
	"./heft-scan-enhance.js",
	"./heft-scan-worker.js",
	"./heft-scanner-ui.js",
	"./scan-ocr.js",
	"./heft-tools.js",
	"./heft-toolbar-ui.js",
	"./heft-pages-ui.js",
	"./heft-import.js",
	"./heft-export.js",
	"./heft-indexer.js",
	"./heft-index-progress.js",
];

// Leichtgewichtige Basis-CDN-Bibliotheken beim Installieren vorab cachen.
// Fest versionierte Zusatzmodule werden nach dem App-Start im Leerlauf in den
// OPTIONAL_CACHE geladen, aber weiterhin erst bei ihrer Nutzung ausgefuehrt.
// Nutzerabhaengige OCR-/Transformers-Dateien bleiben echtes On-Demand-Material.
const CDN_FILES = [
	"https://cdn.jsdelivr.net/npm/dompurify@3.4.16/dist/purify.min.js",
	"https://cdn.jsdelivr.net/npm/marked@18.1.1/lib/marked.umd.js",
];

// Installation: App-Dateien verpflichtend, CDN-Dateien best effort vorab cachen.
// Der neue Worker bleibt danach bewusst in "waiting", solange noch die alte App
// läuft. Erst updater.js sendet nach dem ausdrücklichen Update-Klick SKIP_WAITING.
// Dadurch bedient niemals ein neues Cache-Bundle eine noch laufende alte UI.
// Jede Datei mit ?v=<Version> laden: so kann kein CDN-/Browser-Cache kurz nach
// dem Deploy noch alte Dateien in den neuen Cache mischen. Gespeichert wird ohne
// Query, passend zum Fetch-Handler. updater.js muss genau diese Version melden —
// sonst schlägt die Installation fehl und der Updater versucht es erneut, statt
// die App mit altem Code unter neuer Cache-Version zu starten.
const VERSION = CACHE.replace(/^impala67-v/, "");

async function cacheAppFile(cache, path) {
	const url = new URL(path, self.location.href);
	url.searchParams.set("v", VERSION);
	const res = await fetch(url, { cache: "reload" });
	if (!res.ok || isHtmlFallback(url.pathname, res)) throw new Error("App-Datei nicht ladbar: " + path + " (" + res.status + ")");
	await cache.put(path, res);
}

async function installApp() {
	const cache = await caches.open(CACHE);
	await Promise.all(APP_FILES.map((path) => cacheAppFile(cache, path)));
	const updater = await (await cache.match("./updater.js"))?.text();
	if (!updater?.includes('const BUILD_VERSION = "' + VERSION + '"')) {
		throw new Error("updater.js passt nicht zu Version " + VERSION);
	}
	await Promise.allSettled(CDN_FILES.map((u) => cache.add(u)));
}

self.addEventListener("install", (e) => {
	e.waitUntil(installApp());
});

self.addEventListener("message", (e) => {
	if (e.data?.type === "SKIP_WAITING") e.waitUntil(self.skipWaiting());
	if (e.data?.type === "GET_VERSION" && e.ports?.[0]) {
		e.ports[0].postMessage({ type: "VERSION", version: CACHE.replace(/^impala67-v/, "") });
	}
});

// Aktivierung: alte Cache-Versionen aufräumen, versionsübergreifende Caches bewahren (OPTIONAL_CACHE,
// SHARE_CACHE, Embedding-Modelle, Handschrift-Modell – dessen Worker räumt alte Versionen selbst auf).
const keepsAcrossVersions = (k) => k === SHARE_CACHE || k === OPTIONAL_CACHE || k.includes("transformers") ||
	k.includes("impala67-models") || k.startsWith("impala67-handwriting-model-");
self.addEventListener("activate", (e) => {
	e.waitUntil(
		caches.keys()
			.then((keys) => Promise.all(keys.filter((k) => k !== CACHE && !keepsAcrossVersions(k)).map((k) => caches.delete(k))))
			.then(() => dropOptionalDuplicates().catch(() => {}))
			.then(() => self.clients.claim())
	);
});

// Transformers.js legt seine Laufzeit (onnxruntime-WASM, ~27 MB) selbst in "transformers-cache" ab.
// Holte sie der erste Abruf am Service Worker vorbei, lag sie zusätzlich im OPTIONAL_CACHE. Doppelte
// dort beim Update entfernen; der Fetch-Handler liefert sie dann aus dem anderen Cache.
async function dropOptionalDuplicates() {
	const others = (await caches.keys()).filter((k) => k !== OPTIONAL_CACHE && keepsAcrossVersions(k) && k !== SHARE_CACHE);
	if (!others.length) return;
	const opt = await caches.open(OPTIONAL_CACHE);
	for (const req of await opt.keys()) {
		for (const name of others) {
			if (await (await caches.open(name)).match(req)) { await opt.delete(req); break; }
		}
	}
}

// Web Share Target: unterstützte installierte PWAs (vor allem Android/ChromeOS)
// senden ein PDF als POST. iPadOS registriert eine reine PWA derzeit nicht als
// Share Target; dort führt die Dateiauswahl in denselben Import-Screen.
// App-URL weiter. pdfpaste.js löscht den temporären Eintrag nach dem Import.
// FIX: Scheiterte formData() (abgebrochene Freigabe, fremder Inhalt), wurde die
// Antwort abgelehnt und das Gerät zeigte eine Browser-Fehlerseite statt der App.
async function handleShare(req) {
	try {
		const file = (await req.formData()).get("pdf");
		if (file && file.type === "application/pdf") {
			const shareCache = await caches.open(SHARE_CACHE);
			await shareCache.put("/share-target-payload", new Response(file, { headers: {
				"content-type": "application/pdf",
				"x-impala-file-name": encodeURIComponent(file.name || "shared.pdf"),
			} }));
		}
	} catch { /* ohne Nutzdaten trotzdem zurück in die App */ }
	return Response.redirect(new URL("./index.html?share-target=1", self.location.href).href, 303);
}

// Nur GET-Anfragen an die eigene Domain oder die genutzten CDNs behandeln -
// API-Aufrufe (OpenAI, Google Drive, ...) gehen unverändert ins Netz.
function shouldHandle(req, url) {
	if (req.method !== "GET") return false;
	// config.local.js ist gerätespezifisch & optional - niemals abfangen oder cachen.
	if (url.origin === self.location.origin && url.pathname.endsWith("/config.local.js")) return false;
	return url.origin === self.location.origin ||
		url.hostname === "cdn.jsdelivr.net" ||
		url.hostname === "cdnjs.cloudflare.com";
}

// Cache-Vergiftung verhindern: niemals HTML-Fallbacks unter Skript-/Asset-Pfaden
// speichern (SPA-/404-Fallbacks liefern HTML mit Status 200 - einmal gecacht,
// wirft z.B. ein .js-Pfad beim nächsten Start "SyntaxError: Unexpected token '<'").
// Gilt jetzt auch für die CDNs (Captive-Portal-/Fehlerseiten) und für .wasm.
function isHtmlFallback(path, res) {
	const ct = (res.headers.get("content-type") || "").toLowerCase();
	return /\.(js|css|json|svg|wasm)$/.test(path) && ct.includes("text/html");
}

// EIN Fetch-Handler für alles: vorher prüften zwei Listener JEDE Anfrage doppelt
// und parsten die URL bis zu dreimal.
self.addEventListener("fetch", (e) => {
	const req = e.request;
	const url = new URL(req.url);
	const sameOrigin = url.origin === self.location.origin;
	if (req.method === "POST") {
		if (sameOrigin && url.pathname.endsWith("/share-target")) e.respondWith(handleShare(req));
		return;
	}
	if (!shouldHandle(req, url)) return;
	// Cache-Schlüssel OHNE Query: "?share-target=1" & Co. trafen keinen Eintrag —
	// offline blieb die App danach weiß. Ein Eintrag je Pfad statt je Query-Variante.
	const key = sameOrigin ? url.pathname : req;
	e.respondWith(
		(async () => {
			if (sameOrigin) {
				const cache = await caches.open(CACHE);
				const cached = await cache.match(key);
				// Installierte PWA: App-Shell atomar aus dem versionierten Cache starten.
				// Vorher warteten index.html + rund 40 ES-Module bei JEDEM Start erneut auf
				// das Netz. Updates bleiben sicher: ein neuer Worker befüllt CACHE erst
				// vollständig und aktiviert ihn danach. Explizite no-store-Abfragen
				// (insbesondere updater.js -> version.json) bleiben netzaktuell.
				if (cached && req.cache !== "no-store" && !DEV_HOST) return cached;
				try {
					const res = await fetch(new Request(req, { cache: "no-store" }));
					// Das Handschrift-Modell (~10 MB) liegt im eigenen, versionierten Modell-Cache.
					if (res && res.ok && !isHtmlFallback(url.pathname, res) && !url.pathname.endsWith(".onnx")) cache.put(key, res.clone());
					return res;
				} catch {
					return cached || Response.error();
				}
			}
			// CDN-Bibliotheken & Zusatzmodule: versionsübergreifenden OPTIONAL_CACHE zuerst prüfen
			const optCache = await caches.open(OPTIONAL_CACHE);
			let cached = await optCache.match(key);
			if (!cached) {
				const mainCache = await caches.open(CACHE);
				cached = await mainCache.match(key);
			}
			// Liegt die Datei schon in einem anderen dauerhaften Cache (Transformers.js), nicht doppelt speichern.
			if (!cached) cached = await caches.match(key, { cacheName: "transformers-cache" });
			if (cached) return cached;
			const res = await fetch(req);
			if (res && res.ok && !isHtmlFallback(url.pathname, res)) {
				optCache.put(key, res.clone());
			}
			return res;
		})()
	);
});

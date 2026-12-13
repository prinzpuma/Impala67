"use strict";

// Einstellungen: jede Seite entsteht hier aus Daten. Bausteine in settings-ui.js (Aussehen aus
// css/ui.css), Verhalten in settings.js. IDs und data-*-Attribute sind die Schnittstelle zu
// settings.js, app-click-*.js und weiteren Modulen – beim Umbenennen alle Aufrufer prüfen.

import { S, STATE } from "./state.js";
import { FACH } from "./fach.js";
import { U } from "./util.js";
import { DRIVE } from "./drive.js";
import { BACKUP } from "./backup-status.js";
import { CHATS } from "./chats.js";
import { SETTINGS_SYNC } from "./settings-sync.js";
import { DRIVE_SYNC_INTERVAL_OPTIONS, driveSyncAfterChange, normalizeDriveSyncMinutes } from "./drive-sync-policy.js";
import { SETTINGS_SECTIONS, searchSettings } from "./settings-schema.js";
import { PERF_PROFILER } from "./performance-profiler.js";
import { isLocalDev, mcpBridgeEnabled } from "./mcp-bridge-flag.js";
import { backupActionState, backupOverviewState, cloudflareActionState, driveActionState, updateActionState } from "./settings-action-state.js";
import * as UI from "./settings-ui.js";
import { menuItem, iconButton } from "./ui.js";
import { LOCAL_EMBED_MODEL_ID } from "./embedding.js";
import { icon } from "./icons.js";
import { CLOUDFLARE_SYNC } from "./sync-cloudflare.js";
import { BUS } from "./event-bus.js";
import { DB } from "./db.js";
import { isBlobAlive } from "./sync-core.js";
import { CORE } from "./rust-core.js";
import { shortcutsHtml } from "./settings-shortcuts.js";

const e = (value) => U.esc(String(value ?? ""));
const plainVersion = (version) => String(version).replace(/^v/i, "");
const updateButton = () => {
	const state = updateActionState();
	return UI.button(state.label, { id: "btnPwaUpdateAction", data: 'data-update-action="' + e(state.mode) + '"', live: true });
};
const option = (value, label, current) => '<option value="' + e(value) + '"' + (value === current ? " selected" : "") + ">" + e(label) + "</option>";

const hasDriveClient = () => !!((window.APP_CONFIG && window.APP_CONFIG.GOOGLE_WEB_CLIENT_ID) || S.settings.driveClientId);
const driveSession = () => DRIVE.status?.() || { connected: !!DRIVE.isConnected?.(), needsLogin: false, email: null };
const cloudflareSession = () => (CLOUDFLARE_SYNC?.status?.()
	?? (typeof window !== "undefined" && window.CLOUDFLARE_SYNC?.status ? window.CLOUDFLARE_SYNC.status() : null)
	?? { status: "disconnected", url: S.settings.cfUrl || "", syncKey: S.settings.cfSyncKey || "" });
const hasCloudflareConfig = (cf = cloudflareSession()) => !!((cf.url || S.settings.cfUrl) && (cf.syncKey || S.settings.cfSyncKey));
const hasSyncKey = () => !!(cloudflareSession().syncKey || S.settings.cfSyncKey);

// Abgelaufene Google-Anmeldung ist der Normalfall (Web-Token hält eine Stunde). Gewarnt wird erst,
// wenn backup-status.js wirklich Ungesichertes meldet, das älter als einen Tag ist.
const backupTone = () => (BACKUP.view().level === "stale" ? "warn" : "idle");
const driveLastOk = (session) => (session.lastOkAt ? "Zuletzt gesichert " + U.fmtDate(session.lastOkAt) : "Pausiert");
const cfLive = (cf = cloudflareSession()) => ["connected", "syncing", "connecting"].includes(cf.status);


// ---------- KI-Zustand (Anzeige) ----------
// Regeln im Kern (`impala_ai::status`, gleich für Android und iPad): Zustand einer Quelle
// ({ tone, text, fix }) und der Status „KI bereit?“ mit genau einem nächsten Schritt.
const providerState = (provider, syncKey = false) => CORE.aiProviderState(provider || null, !!syncKey);
const aiStatusView = ({ online, provider, model, syncKey }) =>
	CORE.aiStatusView({ provider: provider || null, model: model || "", online: typeof online === "boolean" ? online : null, syncKey: !!syncKey });

const modelLabel = (model) => (model === "impala-ai" ? "Impala AI" : model);

function aiStatusInput() {
	const providers = S.settings.aiProviders || [];
	const provider = providers.find((p) => p.id === S.settings.aiProviderId) || providers[0] || null;
	return { online: S.aiOnline, provider, model: S.settings.aiModel || "", syncKey: hasSyncKey() };
}

function aiStatusHtml(view) {
	const act = !view.action ? ""
		: view.action.go ? UI.button(view.action.label, { variant: "primary", data: 'data-settings-go="' + e(view.action.go) + '" data-settings-anchor-target="' + e(view.action.anchor || "") + '"' })
			: UI.button(view.action.label, { variant: "primary", data: 'data-provopen="' + e(view.action.provider) + '"' });
	return UI.statusDot(view.tone) + '<span class="settings-row-copy"><b>' + e(view.title) + "</b><small>" + e(view.detail) + "</small></span>" +
		'<span class="settings-row-control">' + act + UI.button("Erneut prüfen", { id: "btnRecheckAI", variant: "quiet" }) + "</span>";
}

function aiOverviewRow(view) {
	return UI.row({ id: "overview-ai", title: "KI", description: view.tone === "ok" ? view.detail : view.title, leading: UI.statusDot(view.tone), trailing: UI.link(view.tone === "ok" ? "Verwalten" : "Einrichten", "ai") });
}

// Hält Status-Kopf (KI-Seite) und KI-Kachel (Übersicht) aktuell; render.js ruft das bei jedem
// Status-Wechsel. Unveränderte Anzeigen werden nicht neu geschrieben (Klicks gehen nicht verloren).
export function refreshAiStatusUi() {
	const hero = document.getElementById("aiStatusSettings");
	const tile = document.getElementById("overview-ai");
	if (!hero && !tile) return;
	const view = aiStatusView(aiStatusInput());
	const key = JSON.stringify(view);
	if (hero && hero._key !== key) {
		hero._key = key;
		hero.className = "settings-hero is-" + view.tone;
		hero.innerHTML = aiStatusHtml(view);
	}
	if (tile && tile._key !== key) {
		const tmp = document.createElement("div");
		tmp.innerHTML = aiOverviewRow(view);
		const next = tmp.firstElementChild;
		next._key = key;
		tile.replaceWith(next);
	}
}

// ---------- Übersicht: eine Kachel je Bereich, jede mit genau einer Aktion ----------
// Cloudflare hat Vorrang vor Drive, weil es live synchronisiert.
function syncOverviewRow() {
	const cf = cloudflareSession();
	const drive = driveSession();
	const [tone, description] = cfLive(cf) ? ["ok", "Cloudflare Live-Sync aktiv"]
		: drive.connected ? ["ok", drive.email ? "Google Drive · " + drive.email : "Google Drive verbunden"]
			: drive.needsLogin ? [backupTone(), "Google Drive · " + driveLastOk(drive)]
				: ["idle", "Noch nicht eingerichtet"];
	return UI.row({ id: "sync-overview-status", title: "Sync", description, leading: UI.statusDot(tone), trailing: UI.link(description.startsWith("Noch") ? "Einrichten" : "Verwalten", "sync") });
}

// Kachel „Backup“: Liegt Ungesichertes nur hier (backup-status.js), und wie alt ist die letzte
// eigenständige Sicherung? „Jetzt sichern“ nutzt denselben Weg wie der Hinweis auf der Startseite.
function backupOverviewRow() {
	const view = BACKUP.view();
	const drive = driveSession();
	const state = backupOverviewState({
		level: view.level, since: view.since, cloudflare: cfLive(), drive: !!(drive.connected || drive.needsLogin),
		lastDrive: drive.lastOkAt, lastExport: localStorage.getItem("impala67LastBackup"), fmt: U.fmtDate,
	});
	const trailing = state.action === "manage" ? UI.link("Verwalten", "sync", "backup")
		: UI.button(state.label, state.action === "now" ? { data: 'data-homeaction="backup-now"' } : { id: "btnExport" });
	return UI.row({ id: "overview-backup", title: "Backup", description: state.text, leading: UI.statusDot(state.tone), trailing });
}

function overviewTiles(vm) {
	const storageMeter = '<span class="progress settings-meter" aria-hidden="true"><span id="settingsStorageBar"></span></span>';
	return [
		aiOverviewRow(aiStatusView(aiStatusInput())),
		syncOverviewRow(),
		backupOverviewRow(),
		UI.row({ title: "Speicher", description: "Wird berechnet …", descriptionId: "settingsStorageOverview", extra: storageMeter, leading: UI.statusDot("idle"), trailing: UI.link("Verwalten", "app", "storage") }),
		UI.row({ title: "App-Version", description: "v" + plainVersion(vm.version) + " · Offline-App", leading: UI.statusDot("ok"), trailing: updateButton() }),
	].join("");
}

function renderOverview(vm) {
	return UI.page("Übersicht", "Alles Wichtige auf einen Blick.", UI.group("", overviewTiles(vm), { id: "overview-status", plain: true }));
}

// ---------- KI ----------
function aiModelsGroup() {
	const providers = S.settings.aiProviders || [];
	const activeId = S.settings.aiProviderId || providers[0]?.id || "";
	const head = '<div class="settings-model-head"><label class="search-field">' + icon("search") +
		'<input id="inpModelSearch" type="search" placeholder="Modell suchen …" autocomplete="off" aria-label="Modelle durchsuchen" value="' + e(S.modelQuery || "") + '"></label>' +
		'<span id="aiModelCount" class="settings-value"></span>' + iconButton("sync", "Modell-Liste neu laden", { id: "btnRefreshModels" }) + "</div>";
	const list = '<div id="settingsModelList" class="settings-model-list"><div class="menu-note">Lädt …</div></div><p id="settingsModelHint" class="settings-footnote" hidden></p>';
	const manual = '<div class="settings-inline-fields"><input id="inpCustomModel" type="text" placeholder="Modell-ID, z. B. gpt-5.6-luna" aria-label="Modell-ID" value="' + e(S.settings.aiModel || "") + '">' +
		'<select id="inpCustomModelProv" aria-label="Quelle">' + providers.map((p) => option(p.id, p.name || p.id, activeId)).join("") + "</select>" +
		UI.button("Übernehmen", { id: "btnApplyCustomModel", variant: "primary" }) + "</div>";
	return UI.group("Modell", head + list, { id: "ai-models", footnote: "Mit dem Stern heftest du ein Modell an – Favoriten stehen auch im Modell-Menü des Chats ganz oben." }) +
		UI.disclosure("Modell nicht in der Liste?", "Modell-ID von Hand eintragen", manual);
}

// Fertige Anbieter zum Hinzufügen (Impala AI = eigener Cloudflare-Worker über den Sync-Schlüssel).
export const PROVIDER_PRESETS = [
	{ id: "cloudflare", name: "Impala AI" },
	{ id: "google", name: "Google Gemini", base: "https://generativelanguage.googleapis.com/v1beta/openai" },
	{ id: "openai", name: "OpenAI", base: "https://api.openai.com/v1" },
	{ id: "local", name: "Lokal (LM Studio)", base: "http://localhost:1234/v1" },
];

function providerCard(provider, activeId, openId) {
	const id = provider.id;
	const name = provider.name || id;
	const state = providerState(provider, hasSyncKey());
	const isCf = id === "cloudflare";
	const keyNote = SETTINGS_SYNC.allowsSecrets(S.settings) ? "Reist verschlüsselt mit auf deine eigenen Geräte (Sync & Backup)" : "Bleibt nur auf diesem Gerät";
	const fields =
		UI.field("Name", "prov-name-" + id, provider.name, { explicit: true, attrs: 'data-provname="' + e(id) + '"' }) +
		UI.field("Server-URL", "prov-base-" + id, provider.base, { explicit: true, placeholder: "https://…/v1", attrs: 'data-provbase="' + e(id) + '"', description: isCf ? "Dein Impala-Sync-Server" : "OpenAI-kompatibler Endpunkt" }) +
		(isCf ? "" : UI.field("API-Schlüssel", "prov-key-" + id, provider.key, { explicit: true, type: "password", autocomplete: "off", placeholder: "Leer lassen, wenn keiner nötig ist", attrs: 'data-provkey="' + e(id) + '"', description: keyNote }));
	const acts = UI.actions([
		{ label: "Entfernen", variant: "danger", data: 'data-provdel="' + e(id) + '"' }, "spacer",
		{ label: "Verbindung testen", data: 'data-provtest="' + e(id) + '"' },
		{ label: "Speichern & testen", variant: "primary", data: 'data-provsave="' + e(id) + '"' },
	]);
	const badge = id === activeId ? ' <span class="badge accent">Aktiv</span>' : "";
	return '<details class="settings-provider" data-provcard="' + e(id) + '"' + (id === openId ? " open" : "") + ">" +
		'<summary><span class="settings-provider-mark" aria-hidden="true">' + e(name.trim().charAt(0).toUpperCase() || "?") + "</span>" +
		'<span class="settings-row-copy"><b>' + e(name) + badge + "</b><small>" + UI.statusDot(state.tone) + e(state.text) + "</small></span>" + UI.icon("chevron") + "</summary>" +
		'<div class="settings-provider-body" data-provrow="' + e(id) + '">' + fields + acts + '<p class="settings-provider-status" data-provstatus="' + e(id) + '" aria-live="polite"></p></div></details>';
}

function aiSourcesGroup(openId) {
	const providers = S.settings.aiProviders || [];
	const activeId = S.settings.aiProviderId || providers[0]?.id || "";
	const missing = PROVIDER_PRESETS.filter((p) => !providers.some((x) => x.id === p.id));
	const add = '<div class="settings-provider-add"><span>Hinzufügen</span>' +
		missing.map((p) => '<button type="button" class="chip" data-provpreset="' + e(p.id) + '">' + icon("plus") + e(p.name) + "</button>").join("") +
		'<button type="button" class="chip" id="btnAddProvider">' + icon("plus") + "Eigene Quelle</button></div>";
	const empty = providers.length ? "" : '<div class="settings-empty">Noch keine Quelle – wähle unten eine aus.</div>';
	return UI.group("Quellen", empty + providers.map((p) => providerCard(p, activeId, openId)).join("") + add, { id: "ai-sources" });
}

export function localEmbeddingStatusView({ configured, cached, partial, sizeMb = 165, checking = false }) {
	const download = UI.button(partial ? "Download fortsetzen" : `Herunterladen (ca. ${sizeMb} MB)`, { id: "btnDownloadLocalEmbedding", variant: "primary", icon: "download" });
	const remove = UI.button("Modell löschen", { id: "btnDeleteLocalEmbedding", variant: "danger" });
	if (checking) {
		return {
			tone: configured ? "ok" : "idle",
			msg: configured ? "Aktiviert · prüfe den lokalen Modell-Cache …" : `Einmaliger Download (ca. ${sizeMb} MB), danach offline im Browser nutzbar`,
			actionHtml: configured ? remove : download,
		};
	}
	if (cached) {
		return {
			tone: configured ? "ok" : "idle",
			msg: configured
				? `Bereit für die Offline-Suche · ca. ${sizeMb} MB im Browser-Cache · wird im Leerlauf aus dem Arbeitsspeicher entladen`
				: "Im Browser-Cache vorhanden, aber noch nicht aktiviert",
			actionHtml: configured ? remove : UI.button("Für Suche aktivieren", { id: "btnEnableLocalEmbedding", variant: "primary" }),
		};
	}
	return {
		tone: configured || partial ? "warn" : "idle",
		msg: partial
			? "Der letzte Download war unvollständig · vorhandene Teile werden weiterverwendet"
			: configured
				? `Download nötig (ca. ${sizeMb} MB), danach ist die Offline-Suche wieder da`
				: `Einmaliger Download (ca. ${sizeMb} MB), danach offline im Browser nutzbar`,
		actionHtml: download,
	};
}

function localAiGroup() {
	const isConfigured = S.settings.embedProviderId === "local" && S.settings.embedModel === LOCAL_EMBED_MODEL_ID;
	const view = localEmbeddingStatusView({ configured: isConfigured, cached: false, partial: false, checking: true });
	const embed = '<div id="ai-embedding" class="settings-stack" data-settings-anchor>' +
		'<input type="hidden" id="inpEmbed" value="' + (isConfigured ? "local::" + LOCAL_EMBED_MODEL_ID : "") + '">' +
		UI.status(view.tone, "Semantische Suche (Bekko a8m)", view.msg, view.actionHtml, {
			id: "localEmbeddingStatus", descriptionId: "localEmbeddingMsg", actionsId: "localEmbeddingActions",
			extra: UI.progress("localEmbeddingProgress", 0, true),
		}) + "</div>";
	return UI.group("Lokale KI", embed, { footnote: "Findet Notizen nach Bedeutung statt nur nach Wörtern und liefert die „Verwandten Seiten“. Läuft im Browser – deine Inhalte verlassen dafür das Gerät nicht." });
}

function renderAi() {
	const view = aiStatusView(aiStatusInput());
	const hero = '<div id="aiStatusSettings" class="settings-hero is-' + view.tone + '" role="status">' + aiStatusHtml(view) + "</div>";
	const behavior = UI.toggle("inpAlwaysTools", "App-Werkzeuge erlauben", "Die KI darf Notizen suchen, lesen und auf Wunsch ändern", S.settings.alwaysSendTools !== false, { anchor: "ai-tools" }) +
		UI.field("Eigene Anweisungen", "inpCustomInstructions", S.settings.customInstructions || "", { anchor: "ai-instructions", explicit: true, multiline: true, rows: 4, stacked: true, description: "Tonfall, Fach und dauerhafte Vorlieben – gilt für jeden Chat", placeholder: "z. B. Antworte kurz und auf Deutsch." });
	return UI.page("KI", "Wähle ein Modell und richte die Quellen ein, über die es läuft.",
		hero + aiModelsGroup() + aiSourcesGroup(S.settingsOpenProvider || "") + UI.group("Verhalten", behavior) + localAiGroup() + UI.saveBar());
}

// ---------- Darstellung ----------
function renderAppearance(vm) {
	const theme = vm.followSystemTheme ? "system" : vm.theme;
	const darkStyles = [
		["graphit", "Graphit"], ["oled", "OLED"], ["schiefer", "Schiefer"], ["charcoal", "Charcoal"],
	];
	const darkStyleButtons = '<div class="settings-dark-styles" role="group" aria-label="Dunkel-Stil">' + darkStyles.map(([value, label]) =>
		'<button type="button" data-darkstyle="' + value + '" class="dark-style-' + value + (vm.darkStyle === value ? " active" : "") + '" aria-pressed="' + (vm.darkStyle === value) + '"><span class="dark-style-preview" aria-hidden="true"></span><span>' + label + "</span></button>").join("") + "</div>";
	const accents = [["blue", "Blau"], ["violet", "Violett"], ["green", "Grün"], ["orange", "Orange"]];
	const accentButtons = '<div class="settings-accents" role="group" aria-label="Akzentfarbe">' + accents.map(([value, label]) =>
		'<button type="button" data-accent="' + value + '" class="accent-' + value + (vm.accent === value ? " active" : "") + '" aria-pressed="' + (vm.accent === value) + '" aria-label="' + label + '" title="' + label + '"></button>').join("") + "</div>";
	const design = UI.row({ id: "theme", title: "Erscheinungsbild", description: theme === "system" ? "Folgt automatisch deinem Gerät" : "Manuell festgelegt", trailing: UI.segmented("themeSegments", [
		{ value: "system", label: "System", id: "btnThemeSystem" }, { value: "light", label: "Hell", id: "btnThemeLight" }, { value: "dark", label: "Dunkel", id: "btnThemeDark" },
	], theme, "Erscheinungsbild") }) +
		UI.row({ id: "dark-style", title: "Dunkel-Stil", description: "Farbpalette für den dunklen Modus", trailing: darkStyleButtons }) +
		UI.row({ id: "accent", title: "Akzentfarbe", description: "Für Auswahl, Fokus und wichtige Aktionen", trailing: accentButtons });
	const layout = UI.row({ id: "density", title: "Darstellungsdichte", description: "Komfortabel ist der Standard, Kompakt zeigt mehr auf einmal", trailing: UI.segmented("densitySegments", [
		{ value: "comfortable", label: "Komfortabel", id: "btnDensityComfortable" }, { value: "compact", label: "Kompakt", id: "btnDensityCompact" },
	], vm.density, "Darstellungsdichte", "density-cards") }) +
		UI.row({ id: "font-size", title: "Schriftgröße", description: "Gilt appweit", trailing: UI.segmented("fontSegments", [
		{ value: "s", label: "Klein", id: "btnFontS" }, { value: "m", label: "Normal", id: "btnFontM" }, { value: "l", label: "Groß", id: "btnFontL" },
	], vm.fontSize, "Schriftgröße") });
	const motion = UI.toggle("inpReduceMotion", "Performance-Modus", "Für ältere Geräte: ohne Animationen, Milchglas-Effekte und Scan-Texterkennung", vm.motion === "reduced", { anchor: "motion" });
	const tabs = UI.row({ id: "tabs-position", title: "Tab-Anordnung", description: vm.tabsPosition === "sidebar" ? "Vertikale Tabs in der Seitenleiste, offene Seiten im Baum markiert" : "Horizontale Leiste über dem Inhalt", trailing: UI.segmented("tabsSegments", [
		{ value: "top", label: "Oben", id: "btnTabsTop" }, { value: "sidebar", label: "Seitenleiste", id: "btnTabsSidebar" },
	], vm.tabsPosition || "top", "Tab-Anordnung") }) +
		UI.row({ id: "tab-style", title: "Tab-Stil", description: vm.tabStyle === "reiter" ? "Reiter, die am Inhalt hängen (Komfortabel, Tabs oben)" : "Erste Zeile im Inhaltsbereich", trailing: UI.segmented("tabStyleSegments", [
			{ value: "kopf", label: "Kopfzeile", id: "btnTabStyleKopf" }, { value: "reiter", label: "Reiter", id: "btnTabStyleReiter" },
		], vm.tabStyle, "Tab-Stil") });
	return UI.page("Darstellung", "Farben, Layout und Bewegung der Oberfläche.",
		UI.group("Design", design) + UI.group("Layout", layout) + UI.group("Tabs", tabs) + UI.group("Bewegung", motion));
}

// ---------- Allgemein ----------
// Verhalten statt Aussehen: was beim Start erscheint, was die Startseite zeigt und was unter Notizen steht.
function renderGeneral() {
	const start = UI.toggle("inpStartLibrary", "In der Heft-Bibliothek starten", "Öffnet beim Start das Regal statt der zuletzt offenen Seite – nur auf diesem Gerät", localStorage.getItem("impala67StartLibrary") === "on", { anchor: "start-library" });
	const notes = UI.toggle("inpRelatedPages", "Verwandte Seiten", "Bis zu drei inhaltlich ähnliche Seiten unter jeder Notiz (braucht die lokale KI)", S.settings.relatedPages !== false, { anchor: "related-pages" });
	const home = UI.field("Begrüßungsname", "inpHomeName", S.settings.homeUserName || "", { anchor: "home-name", description: "Erscheint in der Begrüßung auf der Startseite. Auch der Betreiber des Sync-Servers sieht ihn.", placeholder: "Optional" }) +
		UI.toggle("inpHomeArticle", "Tagesartikel", "Die KI fasst deine Notizen einmal am Tag als kurzen Artikel auf der Startseite zusammen", S.settings.homeArticle !== false, { anchor: "home-article" }) +
		UI.field("Themen für den Tagesartikel", "inpHomeTopics", S.settings.homeArticleTopics || "", { anchor: "home-topics", description: "Kommagetrennt, wechseln täglich. Leer = eines deiner aktiven Fächer", placeholder: "Automatisch" }) +
		topicSuggestions();
	return UI.page("Allgemein", "Was beim Start erscheint und was die Startseite zeigt.",
		UI.group("Beim Start", start) + UI.group("Startseite", home) + UI.group("Notizen", notes));
}

// ---------- Tastenkürzel ----------
function renderShortcuts() {
	return UI.page("Tastenkürzel", "Alle Tastenkürzel zum Nachschlagen.",
		UI.group("", '<div class="settings-sc-grid">' + shortcutsHtml() + "</div>", { id: "shortcuts", plain: true, footnote: "Auf macOS ersetzt Cmd die Strg-Taste." }));
}

// Erkannte Fächer der aktiven Notizen als Vorschläge zum Antippen (settings.js hängt sie an)
function topicSuggestions() {
	const own = String(S.settings.homeArticleTopics || "").toLowerCase().split(/[,;\n]/).map((t) => t.trim());
	const subjects = FACH.subjectsOf(STATE.activePages()).filter((s) => !own.includes(s.toLowerCase())).slice(0, 8);
	return subjects.length ? '<div class="settings-chips">' + subjects.map((s) => '<button type="button" class="chip" data-topicadd="' + e(s) + '">' + icon("plus") + e(s) + "</button>").join("") + "</div>" : "";
}

// ---------- Lernen ----------
function renderLearning(vm) {
	const overlearn = localStorage.getItem("impala67Overlearn") === "on";
	const conf = localStorage.getItem("impala67Confidence");
	const confidence = !!conf && conf !== "off";
	const telemetry = localStorage.getItem("impala67Telemetry") !== "off";
	const options = UI.toggle("inpOverlearn", "Overlearning-Sperre", "Verhindert sofortiges Wiederholen frisch bewerteter Karten", overlearn) +
		UI.toggle("inpConfidence", "Selbsteinschätzung abfragen", confidence ? "Du bewertest deine Sicherheit bewusst" : "Die App schätzt Sicherheit aus der Antwortzeit", confidence) +
		UI.toggle("inpTelemetry", "Lernanalyse aufzeichnen", "Speichert Lernzeiten und Bewertungen für Statistik und Lernanalyse – nur auf deinen eigenen Geräten", telemetry) +
		UI.toggle("inpBreakReminder", "Pausen-Erinnerung", "Erinnert nach 40 Minuten Lernen an eine kurze Pause", vm.breakReminder, { anchor: "break-reminder" });
	const beta = BUS.call("exp:settings-html") ?? "";
	const controller = BUS.call("controller:settings-html") ?? "";
	return UI.page("Lernen", "Wie Karteikarten abgefragt werden und welche Lernhilfen dich unterstützen.",
		UI.group("Lernverhalten", options, { id: "learning-options" }) +
		UI.group("Beta-Lernfunktionen", beta, { id: "learning-beta", footnote: "Beta-Funktionen sind anfangs aus und lassen sich einzeln einschalten." }) +
		UI.disclosure("Mit Controller lernen", "Gamepad, Tastenhinweise, Vibration und Tastenbelegung", controller));
}

// ---------- Sync & Backup ----------
function driveContent() {
	const session = driveSession();
	const action = driveActionState({ hasClient: hasDriveClient(), ...session });
	const tone = session.connected ? "ok" : session.needsLogin ? backupTone() : !hasDriveClient() ? "warn" : "idle";
	const title = session.connected ? "Verbunden" : session.needsLogin ? "Pausiert" : hasDriveClient() ? "Nicht verbunden" : "Einrichtung erforderlich";
	const lastOk = session.lastOkAt ? "Zuletzt gesichert " + U.fmtDate(session.lastOkAt) : "";
	const description = session.connected ? [session.email || "Google Drive", lastOk].filter(Boolean).join(" · ")
		: session.needsLogin ? [lastOk, "Google meldet dich nach einer Stunde ab – ein Tipp sichert weiter"].filter(Boolean).join(" · ")
			: hasDriveClient() ? "Google öffnet erst nach deinem Klick ein Anmeldefenster" : "Hinterlege unter Erweitert eine Google Client-ID";
	const storage = session.connected ? '<small id="driveStorageInfo">Speicher wird ermittelt …</small>' : "";
	return UI.status(tone, title, description,
		UI.button(action.label, { id: "btnDrivePrimaryAction", variant: session.connected ? "" : "primary" }) + (session.connected || session.needsLogin ? UI.button("Abmelden", { id: "btnDriveLogout", variant: "quiet" }) : ""),
		{ extra: storage });
}

function cloudflareContent() {
	const cf = cloudflareSession();
	const primary = cloudflareActionState({ status: cf.status, configured: hasCloudflareConfig(cf) });
	const tone = cf.status === "connected" ? "ok" : cf.status === "syncing" || cf.status === "connecting" ? "busy" : cf.status === "error" ? "bad" : "idle";
	const progress = cf.status === "syncing" && cf.progress && cf.progress.total > 0
		? '<span class="settings-progress-label"><span>' + e(cf.progress.label || "Synchronisiere …") + "</span><span>" + cf.progress.percent + " %</span></span>" + UI.progress("", cf.progress.percent)
		: "";
	const key = cf.syncKey || S.settings.cfSyncKey;
	return UI.status(tone, cf.label || "Nicht verbunden", cf.detail || "Echtzeit-Sync über WebSockets mit Ende-zu-Ende-Verschlüsselung",
		UI.button(primary.label, { id: "btnCfPrimaryAction", variant: cf.status === "connected" ? "" : "primary", disabled: primary.disabled, live: true }) +
		(cf.status === "connected" || cf.status === "connecting" ? UI.button("Trennen", { id: "btnCfDisconnect", variant: "quiet" }) : ""),
		{ extra: progress }) +
		UI.field("Worker-URL", "inpCfUrl", cf.url || "", { explicit: true, placeholder: "https://impala67-sync.<account>.workers.dev" }) +
		UI.field("Sync-Schlüssel (E2EE)", "inpCfKey", key || "", { explicit: true, type: "password", placeholder: "impala-xxxx-xxxx-xxxx-xxxx" }) +
		UI.actions([
			{ label: "QR-Code scannen", icon: "camera", id: "btnCfScanPairing" },
			{ label: "Gerät koppeln", icon: "phone", id: "btnCfPairing", hidden: !hasCloudflareConfig(cf) },
			{ label: "Schlüssel erzeugen", id: "btnCfGenKey", hidden: !!key },
			{ label: "Schlüssel kopieren", icon: "copy", id: "btnCfCopyKey", hidden: !key },
		]) +
		UI.row({ title: "Cloud-Speicher", description: "Belegt auf deinem Sync-Server (Limit " + (cf.usage?.mbLimit || 1000) + " MB)", trailing: '<span id="cfStorageValue" class="settings-value">' + e(cf.usage?.formatted || ("0.0 MB / " + (cf.usage?.mbLimit || 1000) + " MB (0 %)")) + "</span>" }) +
		(hasCloudflareConfig(cf) ? UI.row({ title: "Cloud-Daten löschen", description: "Löscht den synchronisierten Stand auf dem Server; deine Geräte behalten ihre Daten", trailing: UI.button("Cloud-Stand leeren", { id: "btnCfPurge", variant: "danger" }) }) : "");
}

function renderSync() {
	const syncMinutes = normalizeDriveSyncMinutes(S.settings);
	const intervalOptions = DRIVE_SYNC_INTERVAL_OPTIONS.map(({ value, label }) => option(value, label, syncMinutes)).join("");
	// Mit Cloudflare-Schlüssel sichert Drive nur (fest); ohne ist „Sync“ wählbar.
	const driveMode = DRIVE.mode(), modeLocked = !DRIVE.modeSelectable();
	const modeOptions = [["backup", "Nur sichern"], ["sync", "Synchronisieren"]].map(([value, label]) => option(value, label, driveMode)).join("");
	const modeDescription = modeLocked
		? "Cloudflare synchronisiert deine Geräte; Drive lädt nur hoch"
		: driveMode === "sync" ? "Drive holt auch Änderungen anderer Geräte" : "Drive lädt nur hoch; Wiederherstellen unter Backup";
	const automation = '<div id="drive-automation" class="settings-stack" data-settings-anchor>' +
		UI.row({ title: "Drive-Modus", description: modeDescription, trailing: '<select id="inpDriveMode" aria-label="Drive-Modus"' + (modeLocked ? " disabled" : "") + ">" + modeOptions + "</select>" }) +
		UI.row({ title: "Intervall", description: "Holt und sichert Daten regelmäßig, solange die App geöffnet ist", trailing: '<select id="inpDriveAutoSyncMinutes" aria-label="Intervall für automatische Synchronisierung">' + intervalOptions + "</select>" }) +
		UI.toggle("inpDriveSyncAfterChange", "Nach jeder Änderung sichern", "Sichert Änderungen nach kurzer Bündelung zusätzlich zum Intervall", driveSyncAfterChange(S.settings)) + "</div>";
	const secrets = SETTINGS_SYNC.allowsSecrets(S.settings);
	const privacy = UI.toggle("inpSyncSecrets", "KI-Schlüssel mitsynchronisieren", secrets ? "API-Schlüssel reisen verschlüsselt mit auf deine eigenen Geräte" : "API-Schlüssel bleiben nur auf diesem Gerät", secrets, { anchor: "token-sync" });
	const lastBackup = localStorage.getItem("impala67LastBackup");
	const backupAction = backupActionState({ hasBackup: !!lastBackup });
	const backup = UI.row({ title: "Vollständiges Backup", description: (lastBackup ? "Zuletzt " + U.fmtDate(lastBackup) + " · " : "") + "Alles als JSON-Datei; Importe werden konfliktfrei zusammengeführt",
		trailing: UI.button(backupAction.label, { id: "btnExport", variant: "primary", live: true }) + UI.button("Importieren", { id: "btnImport" }) }) +
		UI.row({ title: "Aus Drive wiederherstellen", description: "Holt aus dem Drive-Backup, was diesem Gerät fehlt. Löscht nichts.", trailing: UI.button("Wiederherstellen", { id: "btnDriveRestore" }) });
	const exports = UI.row({ title: "Lerndaten", description: "Lernanalyse als JSON", trailing: UI.button("Exportieren", { id: "btnTeleExport" }) }) +
		UI.row({ title: "Bereich als Markdown", description: "Seitenbaum als ZIP mit Markdown-Dateien", trailing: '<span class="settings-chips">' + Object.values(S.workspaces).map((workspace) => '<button type="button" class="chip" data-zipws="' + e(workspace.id) + '">' + icon("download") + e(workspace.name) + "</button>").join("") + "</span>" });
	const advanced = UI.field("Google Client-ID", "inpDrive", S.settings.driveClientId || "", { explicit: true, placeholder: "OAuth-Webclient-ID" });
	return UI.page("Sync & Backup", "Halte deine Geräte synchron und sichere deine Daten.",
		UI.group("Cloudflare Live-Sync", '<div id="cf-connection-status" class="settings-stack">' + cloudflareContent() + "</div>", { id: "cf-sync", footnote: "Ende-zu-Ende verschlüsselt (AES-GCM, 256 Bit). Der Server sieht nie Klartext." }) +
		UI.group("Google Drive", '<div id="drive-connection-status" class="settings-stack">' + driveContent() + "</div>" + automation, { id: "drive", footnote: "Drive nutzt den privaten App-Speicher. Anmelde-Tokens bleiben immer auf dem Gerät." }) +
		UI.group("Privatsphäre", privacy) +
		UI.group("Backup & Wiederherstellung", backup, { id: "backup" }) +
		UI.group("Weitere Exporte", exports, { id: "data-export" }) +
		UI.disclosure("Erweitert", "Google Client-ID", '<div id="sync-advanced" class="settings-stack" data-settings-anchor>' + advanced + "</div>") +
		UI.saveBar());
}

function refreshSyncOverview() {
	const overview = document.getElementById("sync-overview-status");
	if (overview) overview.outerHTML = syncOverviewRow();
	const backup = document.getElementById("overview-backup");
	if (backup) backup.outerHTML = backupOverviewRow();
}
if (typeof window !== "undefined") window.addEventListener("impala67:backup-status", refreshSyncOverview);

export function refreshDriveStatusUi() {
	refreshSyncOverview();
	const connection = document.getElementById("drive-connection-status");
	if (connection) { connection.innerHTML = driveContent(); hydrateDriveStorage(); }
}

export function refreshCloudflareStatusUi() {
	refreshSyncOverview();
	const connection = document.getElementById("cf-connection-status");
	if (connection) connection.innerHTML = cloudflareContent();
}

// ---------- App & Speicher ----------
function renderApp(vm) {
	// Lokaler Speicher, gleich aufgebaut wie in den Apps: Belegung + Speicher-Kontrolle mit „Aufräumen“.
	// Wortlaut der Kontrolle und der Rückmeldung kommt aus dem Kern (CORE.storageCheckText/compactText).
	const storage = UI.row({
		title: "Belegter Speicher",
		description: "Datenbank, Hefte, PDFs und Offline-Daten",
		extra: '<span class="progress settings-meter" aria-hidden="true"><span id="settingsStorageBar"' + (lastStorageUi ? ' style="width:' + Math.max(lastStorageUi.percent, 1).toFixed(1) + '%"' : "") + '></span></span>',
		trailing: '<span id="settingsStorageValue" class="settings-value">' + e(lastStorageUi?.value || "Wird berechnet …") + '</span>',
	}) + UI.row({
		title: "Speicher-Kontrolle",
		description: lastStorageUi?.checkText || "Wird geprüft …",
		descriptionId: "settingsStorageCheck",
		descriptionLive: true,
		trailing: UI.button("Aufräumen", { id: "btnStorageCompact" }),
	});
	const updateValues = '<span class="settings-version-values"><span>Installiert <b id="updateLocalVer">v' + e(plainVersion(vm.version)) + '</b></span><span>Verfügbar <b id="updateRemoteVer">—</b></span></span>';
	const update = UI.row({ title: "App-Version", description: "Updates werden nur auf Wunsch geprüft", descriptionId: "updateStatus", descriptionLive: true, trailing: updateValues + updateButton(), className: "settings-update-row" });
	const chats = CHATS.load();
	const cardCount = Object.keys(S.cards || {}).length;
	const deckCount = Object.keys(S.decks || {}).length;
	const synced = " · wird per Sync auch auf deinen anderen Geräten gelöscht";
	const cardsDescription = cardCount ? cardCount + (cardCount === 1 ? " Karteikarte" : " Karteikarten") + synced : deckCount ? deckCount + " Stapel" + synced : "Keine Karteikarten vorhanden";
	const danger = UI.row({ title: "Alle lokalen Seiten löschen", description: "Einstellungen, API-Schlüssel, Chats und Karteikarten bleiben erhalten", trailing: UI.button("Seiten löschen", { id: "btnResetAll", variant: "danger" }) }) +
		UI.row({ id: "danger-chats", title: "Alle Chats löschen", description: chats.length ? chats.length + (chats.length === 1 ? " Chat" : " Chats") + synced : "Keine gespeicherten Chats vorhanden", trailing: UI.button("Chats löschen", { id: "btnResetChats", variant: "danger", disabled: !chats.length }) }) +
		UI.row({ id: "danger-cards", title: "Alle Karteikarten löschen", description: cardsDescription, trailing: UI.button("Karten löschen", { id: "btnResetCards", variant: "danger", disabled: !cardCount && !deckCount }) });
	const perf = PERF_PROFILER.status();
	const isAnomalies = perf.mode !== "all";
	const countPrefix = perf.enabled
		? perf.records + (isAnomalies ? (perf.records === 1 ? " Auffälligkeit · " : " Auffälligkeiten · ") : (perf.records === 1 ? " Messpunkt · " : " Messpunkte · "))
		: "";
	const developer = '<div id="performance-profiler" class="settings-stack" data-settings-anchor>' +
		UI.toggle("inpPerformanceProfiler", "Performance-Profiler", countPrefix + "Erfasst lokal Ruckler, Framedrops und echte Fehler samt Ursache – nie Inhalte oder Zugangsdaten", perf.enabled) +
		(perf.records ? UI.actions([{ label: "Diagnose kopieren", id: "btnPerfCopy", icon: "copy" }, { label: "JSON exportieren", id: "btnPerfExport" }, { label: "Protokoll löschen", id: "btnPerfClear", variant: "quiet" }]) : "") + "</div>" +
		UI.toggle("inpMcpBridge", "MCP-Live-Bridge", isLocalDev() ? "Auf dem lokalen Dev-Server immer aktiv" : "Verbindet die App mit einem KI-Assistenten auf diesem Rechner (ws://127.0.0.1:8765). Chrome fragt einmal nach Zugriff aufs lokale Netzwerk.", mcpBridgeEnabled(), { anchor: "mcp-bridge" });
	// Gefahrenzone bewusst ganz unten, damit niemand beim Scrollen hineinläuft.
	return UI.page("App & Speicher", "Speicher im Blick behalten und die App aktuell halten.",
		UI.group("Lokaler Speicher", storage, { id: "storage" }) +
		UI.group("App-Updates", update, { id: "updates" }) +
		UI.disclosure("Für Entwickler", "Performance-Profiler und MCP-Live-Bridge", developer) +
		UI.group("Gefahrenzone", danger, { id: "danger-zone", danger: true }));
}

const PAGES = { general: renderGeneral, appearance: renderAppearance, ai: renderAi, learning: renderLearning, sync: renderSync, shortcuts: renderShortcuts, app: renderApp };

export function renderSettingsPage(section, vm) {
	if (PAGES[section]) return PAGES[section](vm);
	return renderOverview(vm);
}

export function renderSettingsShell(section, body, query = "", vm = {}) {
	const nav = SETTINGS_SECTIONS.map((entry) => '<button type="button" class="settings-nav-item' + (entry.id === section ? " active" : "") + '" data-settings-go="' + entry.id + '" aria-current="' + (entry.id === section ? "page" : "false") + '">' + UI.icon(entry.icon) + "<span>" + e(entry.label) + "</span></button>").join("");
	const search = '<label class="search-field settings-search">' + UI.icon("search") + '<input id="settingsSearch" type="search" autocomplete="off" placeholder="Suchen" value="' + e(query) + '" aria-label="Einstellungen durchsuchen"><kbd>Strg K</kbd></label>';
	return '<div class="modal settings-modal-v2" role="dialog" aria-modal="true" aria-label="Einstellungen" data-sec="' + e(section) + '">' +
		iconButton("x", "Einstellungen schließen", { cls: "modal-x", id: "btnCloseSettings" }) +
		'<aside class="settings-sidebar"><h2 class="settings-sidebar-title">Einstellungen</h2>' + search +
		'<div id="settingsSearchResults" class="menu settings-search-results" hidden></div><nav aria-label="Einstellungsbereiche">' + nav + "</nav>" +
		(vm.version ? '<p class="settings-sidebar-version">Impala67 v' + e(plainVersion(vm.version)) + "</p>" : "") +
		'</aside><main class="settings-main" tabindex="-1">' + body + "</main></div>";
}

export function renderSearchResults(query) {
	const results = searchSettings(query, 8);
	if (!query.trim()) return "";
	if (!results.length) return '<div class="menu-note">Keine Einstellung gefunden</div>';
	return results.map((item) => menuItem({ label: item.label, desc: item.sectionLabel + " · " + item.description, arrow: true, attrs: { "data-settings-go": item.section, "data-settings-anchor-target": item.id } })).join("");
}

const fmtBytes = (b) => (b >= 1073741824 ? (b / 1073741824).toFixed(1).replace(".", ",") + " GB" : b >= 1048576 ? (b / 1048576).toFixed(b < 10485760 ? 1 : 0).replace(".", ",") + " MB" : Math.max(1, Math.round(b / 1024)) + " KB");
let driveStorageCache = null; // { at, text } — Drive-Abfrage höchstens alle 5 Minuten
let lastStorageUi = null; // { value, percent, checkText } — verhindert „Wird geprüft …“-Flackern beim Wiederöffnen

export async function hydrateDriveStorage() {
	const target = document.getElementById("driveStorageInfo");
	if (!target) return;
	if (driveStorageCache && Date.now() - driveStorageCache.at < 300000) { target.textContent = driveStorageCache.text; return; }
	let text = "";
	try {
		const info = await DRIVE.storageInfo?.();
		if (info) {
			text = "Impala67 belegt " + fmtBytes(info.appBytes) + " in Drive";
			if (info.limitBytes) text += " · Google-Speicher: " + fmtBytes(info.usedBytes) + " von " + fmtBytes(info.limitBytes);
			driveStorageCache = { at: Date.now(), text };
		}
	} catch { /* Anzeige ist optional */ }
	const el = document.getElementById("driveStorageInfo");
	if (!el) return;
	if (text) el.textContent = text; else el.remove();
}

// Belegung (Browser-Schätzung) und Speicher-Kontrolle (db.js storageCheck) eintragen.
export async function hydrateStorageUsage() {
	let text = "Nicht verfügbar";
	let percent = 0;
	try {
		const { usage = 0, quota = 0 } = (await navigator.storage?.estimate?.()) || {};
		text = CORE.formatMb(usage) + (quota ? " von " + CORE.formatMb(quota) : "");
		if (quota) percent = Math.min(100, (usage / quota) * 100);
	} catch { /* Anzeige bleibt neutral */ }
	for (const id of ["settingsStorageValue", "settingsStorageOverview"]) {
		const target = document.getElementById(id);
		if (target) target.textContent = text;
	}
	const bar = document.getElementById("settingsStorageBar");
	if (bar) bar.style.width = Math.max(percent, 1).toFixed(1) + "%";
	const check = document.getElementById("settingsStorageCheck");
	if (!check) return;
	try {
		const c = await DB.storageCheck();
		const checkText = CORE.storageCheckText(c.checkpointCopies, c.checkpointCopiesBytes, c.deadPointers,
			c.orphanImages, c.orphanImagesBytes, c.duplicateCache || 0, c.duplicateCacheBytes || 0);
		lastStorageUi = { value: text, percent, checkText };
		check.textContent = checkText;
	} catch (err) {
		console.warn("Speicher-Kontrolle fehlgeschlagen:", err);
		check.textContent = "Speicher konnte nicht geprüft werden.";
	}
}

// Modell-Liste der KI-Seite: Favoriten oben, dann je Anbieter. Gleiche Zeilen wie das
// Modell-Menü im Chat (render.js): Eintrag + Stern.
export function renderSettingsModelList({ favSet = new Set(), presets = [] } = {}) {
	const host = U.el("settingsModelList");
	if (!host) return;
	const providers = S.settings.aiProviders || [];
	const nameOf = (id) => ((providers.find((p) => p.id === id) || {}).name) || id || "";
	const curPr = S.settings.aiProviderId || "";
	const curModel = S.settings.aiModel || "";
	const live = Array.isArray(S.availableModels) ? S.availableModels : [];
	// Suche filtert NUR die Anzeige; Favoriten, aktives Modell und Gruppen bleiben, wie sie sind.
	const q = String(S.modelQuery || "").trim().toLowerCase();
	const hit = (m) => !q || (String(m.id) + " " + nameOf(m.providerId)).toLowerCase().includes(q);
	const count = U.el("aiModelCount");
	if (count) count.textContent = q ? live.filter(hit).length + " von " + live.length : live.length ? live.length + " Modelle" : "";
	const row = (m, showSource) => {
		const favKey = m.providerId + "::" + m.id;
		const fav = favSet.has(favKey);
		return '<div class="menu-row">' +
			menuItem({ label: modelLabel(m.id), desc: showSource ? nameOf(m.providerId) : "", active: m.providerId === curPr && m.id === curModel, attrs: { "data-modelset": favKey } }) +
			iconButton("star", fav ? "Favorit entfernen" : "Als Favorit anheften", { cls: "model-fav" + (fav ? " on" : ""), iconCls: fav ? "i-fill" : "", attrs: { "data-modelfav": favKey } }) + "</div>";
	};
	const heading = (text) => '<div class="menu-label">' + e(text) + "</div>";
	let body = "";
	const favLive = live.filter((m) => favSet.has(m.providerId + "::" + m.id) && hit(m));
	if (favLive.length) body += heading("Favoriten") + favLive.map((m) => row(m, true)).join("");
	for (const pr of providers) {
		const rest = live.filter((m) => m.providerId === pr.id && !favSet.has(pr.id + "::" + m.id) && hit(m));
		if (rest.length) body += heading(pr.name || pr.id) + rest.map((m) => row(m, false)).join("");
	}
	// Favoriten / aktuelles Modell ohne Live-Treffer trotzdem anbieten (nur für vorhandene Quellen)
	const knownProviders = new Set(providers.map((p) => p.id));
	const seen = new Set(live.map((m) => m.providerId + "::" + m.id));
	const orphans = [];
	favSet.forEach((k) => {
		const sep = k.indexOf("::");
		const pId = sep === -1 ? curPr : k.slice(0, sep);
		if (!seen.has(k) && knownProviders.has(pId)) orphans.push(k);
	});
	if (curModel && !seen.has(curPr + "::" + curModel) && !favSet.has(curPr + "::" + curModel) && knownProviders.has(curPr)) orphans.push(curPr + "::" + curModel);
	const orphanRows = orphans.map((k) => {
		const sep = k.indexOf("::");
		return { providerId: sep === -1 ? curPr : k.slice(0, sep), id: sep === -1 ? k : k.slice(sep + 2) };
	}).filter(hit);
	if (orphanRows.length) body += heading("Gespeichert") + orphanRows.map((m) => row(m, true)).join("");
	// Offline / keine Live-Liste: feste Vorschläge für eingerichtete Anbieter
	if (!body && !q && presets.length) {
		const usable = presets.filter((p) => knownProviders.has(p.provider));
		if (usable.length) body = heading("Vorschläge") + usable.map((p) => row({ id: p.value, providerId: p.provider }, true)).join("");
	}
	host.innerHTML = body || (q
		? '<div class="menu-note">Kein Modell passt zu „' + e(q) + "“.</div>"
		: '<div class="menu-note">Keine Modelle erreichbar. Richte unten eine Quelle ein oder trag die Modell-ID von Hand ein.</div>');
}

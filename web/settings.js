"use strict";

import { S, STATE, favModels, removeProviderFavorites } from "./state.js";
import { U } from "./util.js";
import { DB } from "./db.js";
import { CORE } from "./rust-core.js";
import { AI } from "./ai.js";
import { RAG } from "./rag.js";
import { BUS } from "./event-bus.js";
import { DRIVE } from "./drive.js";
import { BACKUP } from "./backup-status.js";
import { SETTINGS_SYNC } from "./settings-sync.js";
import { DRIVE_SYNC_INTERVAL_OPTIONS, normalizeDriveSyncMinutes } from "./drive-sync-policy.js";
import { SETTINGS_LAST_SECTION_KEY, SETTINGS_SECTIONS, resolveSettingsSection, BREAK_REMINDER_KEY } from "./settings-schema.js";
import { renderSettingsPage, renderSettingsShell, renderSearchResults, hydrateStorageUsage, hydrateDriveStorage, hydrateTopicSuggestions, refreshDriveStatusUi, refreshCloudflareStatusUi as renderCloudflareStatusUi, renderSettingsModelList, localEmbeddingStatusView, refreshAiStatusUi, PROVIDER_PRESETS } from "./settings-renderer.js";
import { backupActionState, updateActionState } from "./settings-action-state.js";
import { CLOUDFLARE_SYNC, DEFAULT_WORKER_URL } from "./sync-cloudflare.js";
import { EMBEDDINGS, LOCAL_EMBED_MODEL_ID } from "./embedding.js";
import { openStackDialog, confirmStack } from "./ui.js";

const byId = (id) => document.getElementById(id);
const renderStatusDot = () => BUS.emit("ui:render-status-dot");
const render = (opts) => BUS.emit("ui:render", opts);
const closeOverlay = (el) => BUS.emit("ui:close-overlay", el);
const getAppVersion = () => (typeof window.getAppVersion === "function" ? window.getAppVersion() : null) || window.APP_VERSION || "unbekannt";
const rowVal = (row, sel) => { const el = row.querySelector(sel); return el ? el.value.trim() : ""; };

// Darstellungsoptionen sind Gerätewahl in localStorage, damit Theme, Akzent, Dichte und
// Bewegung nicht durch den Sync überschrieben werden. Akzent als RGB-Tripel je Theme; Hell ist
// kräftiger, damit Weiß darauf mind. 4,5:1 Kontrast hat.
const ACCENT_THEMES = {
	blue:   { dark: "92 162 246", light: "38 104 176" },
	orange: { dark: "244 138 72", light: "196 84 32" },
	violet: { dark: "168 136 248", light: "112 84 170" },
	green:  { dark: "74 202 128", light: "52 120 78" },
};

const DARK_STYLE_BG = {
	graphit: "#0c0d0f",
	oled: "#050506",
	schiefer: "#090d14",
	charcoal: "#0f0e0d",
};
const DEFAULT_DARK_STYLE = "graphit";

const LEGACY_ANCHORS = {
	ki: "ai-models", home: "home-name", look: "theme", backup: "backup", update: "updates", shortcuts: "shortcuts", tastenkurzel: "shortcuts",
	controller: "controller-status", devices: "controller-status", experimente: "learning-beta",
	pause: "break-reminder", lernzeit: "break-reminder",
};

const APPEARANCE_KEYS = {
	accent: "impala67Accent", darkstyle: "impala67DarkStyle", density: "impala67Density", motion: "impala67Motion",
	fontsize: "impala67FontSize", telemetry: "impala67Telemetry",
	breakReminder: BREAK_REMINDER_KEY, impala67BreakReminder: BREAK_REMINDER_KEY,
};

// Standard: Theme vom Betriebssystem übernehmen. Nur ein explizites "0" schaltet das ab, so
// bekommen auch Installationen ohne gespeicherten Schlüssel den sinnvollen Standard.
const SYSTEM_THEME_KEY = "impala67FollowSystemTheme";
const TRAILING_SLASH_RE = /\/+$/;
const ENDPOINT_SUFFIX_RE = /\/(chat\/completions|completions|responses|models|embeddings)$/i;
const PROV_ACTION_SEL = "[data-provopen],[data-provpreset],[data-provtest],[data-provsave],[data-provdel],[data-provfixbase]";

// FIX: Intervall, visibilitychange und „Speichern“ können sich bei checkAI() überlappen; ein
// spät eintreffendes, veraltetes Ping-Ergebnis überschrieb dann ein neueres. Das Lauf-Token
// lässt nur das Ergebnis des jüngsten Aufrufs zählen.
let _checkAiRun = 0;
let systemThemeQuery = null;
let systemThemeListenerInstalled = false;
let settingsSearchQuery = "";
let isDownloadingLocalEmbedding = false;

// Standard-Darstellungsdichte (auch inline in index.html, Android `Density.DEFAULT`,
// iPad `AppDensity.standard`) — nur gemeinsam ändern.
export const DEFAULT_DENSITY = "comfortable";
export { BREAK_REMINDER_KEY };

export async function checkAI() {
	const run = ++_checkAiRun;
	S.aiOnline = null;
	renderStatusDot();
	const online = await AI.ping();
	if (run !== _checkAiRun) return;
	S.aiOnline = online;
	renderStatusDot();
}

function followsSystemTheme() {
	return localStorage.getItem(SYSTEM_THEME_KEY) !== "0";
}

function resolvedTheme() {
	if (followsSystemTheme() && window.matchMedia) {
		return window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
	}
	return localStorage.getItem("impala67Theme") || localStorage.getItem("notionTheme") || "dark";
}

function installSystemThemeListener() {
	if (systemThemeListenerInstalled || !window.matchMedia) return;
	systemThemeQuery = window.matchMedia("(prefers-color-scheme: light)");
	const onThemeChange = () => { if (followsSystemTheme()) applyAppearance(); };
	if (systemThemeQuery.addEventListener) systemThemeQuery.addEventListener("change", onThemeChange);
	else if (systemThemeQuery.addListener) systemThemeQuery.addListener(onThemeChange);
	systemThemeListenerInstalled = true;
}

export function applyAppearance() {
	installSystemThemeListener();
	const ls = localStorage;
	const isLight = resolvedTheme() === "light";
	const rawDark = ls.getItem("impala67DarkStyle") || DEFAULT_DARK_STYLE;
	const darkStyle = DARK_STYLE_BG[rawDark] ? rawDark : DEFAULT_DARK_STYLE;
	const density = ls.getItem("impala67Density") || DEFAULT_DENSITY;
	const motion = ls.getItem("impala67Motion") || "full";
	const accent = ACCENT_THEMES[ls.getItem("impala67Accent") || "blue"] || ACCENT_THEMES.blue;
	const tabsPos = ls.getItem("impala67TabsPosition") || "top";
	const fontSize = ls.getItem("impala67FontSize") || "m";
	const { classList, style } = document.body;

	classList.toggle("light", isLight);
	document.body.dataset.dark = darkStyle;
	for (const m of document.querySelectorAll('meta[name="theme-color"]')) {
		m.content = isLight ? "#e4e1da" : DARK_STYLE_BG[darkStyle];
	}
	classList.toggle("density-compact", density === "compact");
	classList.toggle("perf-mode", motion === "reduced");
	classList.toggle("tabs-in-sidebar", tabsPos === "sidebar");
	classList.toggle("tabs-reiter", ls.getItem("impala67TabStyle") === "reiter");
	classList.toggle("font-s", fontSize === "s");
	classList.toggle("font-l", fontSize === "l");

	// Alle vier Werte inline am body: --accent aus :root wäre sonst auf den Dunkel-Akzent fixiert.
	const rgb = isLight ? accent.light : accent.dark;
	style.setProperty("--accent-rgb", rgb);
	style.setProperty("--accent", `rgb(${rgb})`);
	style.setProperty("--accent-soft", isLight ? `color-mix(in srgb, rgb(${rgb}) 14%, var(--panel-solid))` : `rgb(${rgb} / .15)`);
	style.setProperty("--accent-border", `rgb(${rgb} / ${isLight ? ".36" : ".32"})`);
}

export function applyTheme() { applyAppearance(); }

// Standardmäßig aus: nur ein ausdrückliches Einschalten zählt.
export function getBreakReminder() {
	const val = localStorage.getItem(BREAK_REMINDER_KEY);
	return val === "on" || val === "true" || val === "1";
}

export function setBreakReminder(enabled) {
	const on = typeof enabled === "boolean" ? enabled : enabled !== "off" && enabled !== "false" && enabled !== "0";
	localStorage.setItem(BREAK_REMINDER_KEY, on ? "on" : "off");
	return on;
}

export const isBreakReminderEnabled = getBreakReminder;

// Ungespeichert ist, was vom gezeichneten Stand (`defaultValue`) abweicht. Ein gemeinsamer Schnappschuss
// veraltete, sobald ein Teil der Seite neu gezeichnet wurde: Nach „Verbinden“ galt der Sync-Schlüssel weiter
// als ungespeichert, und das Schließen fragte „Änderungen verwerfen?“.
const explicitFields = () => Array.from(document.querySelectorAll("[data-settings-explicit]"));
const isEdited = (el) => el.value !== el.defaultValue.replace(/\r\n?/g, "\n");

export function hasUnsavedSettings() {
	return explicitFields().some(isEdited);
}

export function refreshSettingsDirtyState() {
	const dirty = hasUnsavedSettings();
	const bar = document.querySelector("[data-settings-savebar]");
	if (bar) bar.hidden = !dirty;
	const modal = document.querySelector(".settings-modal-v2");
	if (modal) modal.classList.toggle("is-dirty", dirty);
	return dirty;
}

// Ohne offenes Fenster gibt es nichts zu verwerfen. Vorher galt der Schnappschuss eines
// geschlossenen Fensters weiter als „ungespeichert“ — jeder Einstellungs-Knopf tat dann nichts.
async function allowDiscardSettings() {
	if (!document.querySelector(".settings-modal-v2") || !hasUnsavedSettings()) return true;
	return confirmStack({
		title: "Änderungen verwerfen?",
		hint: "Du hast Änderungen noch nicht gespeichert.",
		ok: "Verwerfen",
		cancel: "Weiter bearbeiten",
		danger: true,
		alert: true,
	});
}

function settingsViewModel() {
	const ls = localStorage;
	return {
		version: getAppVersion(),
		followSystemTheme: followsSystemTheme(),
		theme: resolvedTheme(),
		darkStyle: DARK_STYLE_BG[ls.getItem("impala67DarkStyle")] ? ls.getItem("impala67DarkStyle") : DEFAULT_DARK_STYLE,
		accent: ls.getItem("impala67Accent") || "blue",
		density: ls.getItem("impala67Density") || DEFAULT_DENSITY,
		motion: ls.getItem("impala67Motion") || "full",
		fontSize: ls.getItem("impala67FontSize") || "m",
		// Eine Auswahl für zwei Gerätewerte; ein altes „inline“ zählt als „top“.
		tabs: ls.getItem("impala67TabsPosition") === "sidebar" ? "sidebar" : ls.getItem("impala67TabStyle") === "reiter" ? "reiter" : "kopf",
		breakReminder: getBreakReminder(),
	};
}

function focusSettingsAnchor(anchor) {
	if (!anchor) return;
	queueMicrotask(() => {
		const target = byId(anchor);
		if (!target) return;
		target.closest("details")?.setAttribute("open", "");
		target.scrollIntoView({ block: "center", behavior: "smooth" });
		target.classList.add("settings-highlight");
		setTimeout(() => target.classList.remove("settings-highlight"), 1800);
	});
}

export function openSettings(section, anchor) {
	const resolved = resolveSettingsSection(section || localStorage.getItem(SETTINGS_LAST_SECTION_KEY) || "general");
	const legacyAnchor = LEGACY_ANCHORS[section];
	const previousSec = S.settingsSection;
	S.settingsSection = resolved;
	localStorage.setItem(SETTINGS_LAST_SECTION_KEY, resolved);
	const overlay = U.el("overlay");
	if (!overlay) return;
	const existingModal = !overlay.hidden ? overlay.querySelector(".settings-modal-v2") : null;

	if (existingModal) {
		const main = existingModal.querySelector(".settings-main");
		const sameSec = previousSec === resolved;
		const keepScroll = main ? main.scrollTop : 0;
		// Aufgeklappte Abschnitte bleiben beim Neuzeichnen desselben Bereichs offen.
		const openDisclosures = sameSec && main
			? new Set(Array.from(main.querySelectorAll("details[open] > summary b"), (b) => b.textContent))
			: null;

		existingModal.setAttribute("data-sec", resolved);
		for (const btn of existingModal.querySelectorAll(".settings-nav-item")) {
			const active = btn.dataset.settingsGo === resolved;
			btn.classList.toggle("active", active);
			btn.setAttribute("aria-current", active ? "page" : "false");
		}
		if (main) {
			main.innerHTML = renderSettingsPage(resolved, settingsViewModel());
			if (openDisclosures?.size) {
				for (const b of main.querySelectorAll("details > summary b")) {
					if (openDisclosures.has(b.textContent)) b.closest("details").open = true;
				}
			}
			if (keepScroll && sameSec) main.scrollTop = keepScroll;
			else if (!anchor && !legacyAnchor) main.scrollTop = 0;
		}
	} else {
		overlay.hidden = false;
		const vm = settingsViewModel();
		overlay.innerHTML = renderSettingsShell(resolved, renderSettingsPage(resolved, vm), settingsSearchQuery, vm);
	}

	refreshSettingsDirtyState();
	focusSettingsAnchor(anchor || legacyAnchor);
	hydrateStorageUsage();
	hydrateTopicSuggestions();
	hydrateDriveStorage();
	refreshAiStatusUi();
	if (resolved === "sync") BACKUP.refresh();
	if (resolved === "ai") {
		renderStatusDot();
		queueMicrotask(() => {
			refreshChatModels();
			if (U.el("inpEmbed")) refreshEmbeddingModels();
		});
	}
}

export async function navigateSettings(section, anchor) {
	if (!(await allowDiscardSettings())) return false;
	openSettings(section, anchor);
	return true;
}

export function refreshCloudflareStatusUi(options) {
	renderCloudflareStatusUi(options);
	refreshSettingsDirtyState();
}

export async function requestCloseSettings() {
	// Felder, die beim Verlassen speichern (Name, Themen): Escape entfernte sie sonst ohne `change`.
	if (document.activeElement?.closest?.(".settings-modal-v2")) document.activeElement.blur();
	if (!(await allowDiscardSettings())) return false;
	closeOverlay();
	return true;
}

export function discardSettingsDraft() {
	openSettings(S.settingsSection || "general");
}

export function updateSettingsSearch(value) {
	settingsSearchQuery = String(value || "");
	const host = U.el("settingsSearchResults");
	if (!host) return;
	host.innerHTML = renderSearchResults(settingsSearchQuery);
	host.hidden = !settingsSearchQuery.trim();
}

export async function handleSyncSecretsToggle(enabled) {
	if (SETTINGS_SYNC.allowsSecrets(S.settings) === enabled) return;
	await STATE.dispatch("settingsSet", { syncSecrets: enabled });
	// An: Der neue Event-Zeitpunkt sorgt dafür, dass ein zurückgehaltener lokaler Schlüsselstand
	// beim nächsten Sync angeboten wird. Aus: Drive bereinigt alte Kopien beim nächsten
	// manuellen Sync; offline wirkt die Einstellung lokal sofort.
	if (enabled) await STATE.dispatch("settingsSet", SETTINGS_SYNC.secretSnapshot(S.settings));
	else localStorage.setItem("impala67_drive_secret_scrub", "1");
	U.toast(enabled ? "KI-Schlüssel werden mitsynchronisiert." : "KI-Schlüssel bleiben nur auf diesem Gerät.", "success");
	openSettings("ai");
}

/** „Automatisch sichern“: „change“ = nach jeder Änderung (zusätzlich zum Intervall), sonst Minuten. */
export async function handleDriveAutomation(value) {
	const afterChange = value === "change";
	const minutes = normalizeDriveSyncMinutes({ driveAutoSyncMinutes: value });
	await STATE.dispatch("settingsSet", afterChange ? { driveSyncAfterChange: true } : { driveSyncAfterChange: false, driveAutoSyncMinutes: minutes });
	U.toast(afterChange ? "Drive sichert nach jeder Änderung." : "Drive sichert automatisch: " + DRIVE_SYNC_INTERVAL_OPTIONS.find((o) => o.value === minutes).label + ".", "success");
}

export async function handleCfConnect(t) {
	const urlEl = byId("inpCfUrl");
	const keyEl = byId("inpCfKey");
	const url = (urlEl ? urlEl.value : String(S.settings.cfUrl || "")).trim();
	const syncKey = (keyEl ? keyEl.value : String(S.settings.cfSyncKey || "")).trim();

	if (!url) return void U.toast("Bitte gib eine Cloudflare Worker URL ein.", "warn");
	if (!syncKey) return void U.toast("Bitte gib einen Sync-Schlüssel ein oder generiere einen neuen.", "warn");

	if (t) { t.disabled = true; t.textContent = "Verbinde…"; }
	const success = await CLOUDFLARE_SYNC.configure(url, syncKey);
	if (t) { t.disabled = false; t.textContent = "Verbinden & Synchronisieren"; }

	if (success) {
		await STATE.dispatch("settingsSet", { cfUrl: url, cfSyncKey: syncKey });
		U.toast("Cloudflare Echtzeit-Sync erfolgreich verbunden!", "success");
	} else {
		U.toast("Verbindung fehlgeschlagen. Prüfe URL und Konfiguration.", "error");
	}
	refreshCloudflareStatusUi();
}

export async function handleCfPrimaryAction(t) {
	const cf = CLOUDFLARE_SYNC.status();
	if (cf.status === "connected") return void (await handleCfSyncNow(t));
	const url = byId("inpCfUrl")?.value.trim() || cf.url || S.settings.cfUrl;
	const key = byId("inpCfKey")?.value.trim() || cf.syncKey || S.settings.cfSyncKey;
	if (!url || !key) {
		const missing = byId(url ? "inpCfKey" : "inpCfUrl");
		if (missing) {
			missing.focus();
			U.toast(url ? "Bitte Sync-Schlüssel eintragen oder generieren." : "Bitte Cloudflare Worker URL eintragen.", "warn");
			return;
		}
		openSettings("sync", "cf-sync");
		return;
	}
	await handleCfConnect(t);
}

export async function handleCfDisconnect() {
	CLOUDFLARE_SYNC.disconnect();
	await STATE.dispatch("settingsSet", { cfUrl: "", cfSyncKey: "" });
	U.toast("Cloudflare-Sync getrennt.", "neutral");
	refreshCloudflareStatusUi();
}

export async function handleCfPairing() {
	const cf = CLOUDFLARE_SYNC.status();
	const url = cf.url || byId("inpCfUrl")?.value.trim();
	const key = cf.syncKey || byId("inpCfKey")?.value.trim();
	if (!url || !key) return void U.toast("Bitte zuerst eine Worker-URL und einen Sync-Schlüssel eintragen.", "warn");

	const payload = btoa(unescape(encodeURIComponent(JSON.stringify({ url, key }))));
	const pairingLink = `${location.origin}${location.pathname}#cf-pair=${payload}`;
	// PERF: QR-Erzeugung/-Scanner (~25 KB) erst beim Koppeln laden, nicht bei jedem Start.
	const { generateQrSvg } = await import("./qrcode.js");
	const dlg = openStackDialog({
		id: "cfPairModal", icon: "phone", title: "Gerät koppeln", center: true, stackActions: true,
		hint: "Scanne den QR-Code mit Impala67 auf dem anderen Gerät (Einstellungen → Sync & Backup → QR-Code scannen).",
		body: '<div class="qr-code">' + generateQrSvg(pairingLink, 220) + "</div>",
		actions: [{ label: "Kopplungs-Link kopieren", icon: "link", variant: "primary", id: "btnCopyPairLink" }, { label: "Schließen", close: true }],
	});
	dlg.box.querySelector("#btnCopyPairLink").addEventListener("click", async () => {
		try {
			await navigator.clipboard.writeText(pairingLink);
			U.toast("Kopplungs-Link kopiert – schick ihn an dein anderes Gerät (z. B. per Notiz oder Mail).", "success");
		} catch {
			U.toast("Kopieren nicht möglich. Bitte manuell teilen.", "warn");
		}
	});
}

export async function handleCfScanPairing() {
	const { openQrScanner } = await import("./qr-scanner.js");
	await openQrScanner(async (data) => {
		if (!data?.url || !data?.key) return void U.toast("Ungültige Verbindungsdaten im QR-Code.", "error");
		const urlEl = byId("inpCfUrl");
		const keyEl = byId("inpCfKey");
		if (urlEl) urlEl.value = data.url;
		if (keyEl) keyEl.value = data.key;

		U.toast("Kopplungscode erkannt. Verbinde…", "neutral");
		if (await CLOUDFLARE_SYNC.configure(data.url, data.key)) {
			await STATE.dispatch("settingsSet", { cfUrl: data.url, cfSyncKey: data.key });
			U.toast("Cloudflare-Sync erfolgreich gekoppelt!", "success");
		} else {
			U.toast("Verbindung fehlgeschlagen. Bitte URL und Schlüssel prüfen.", "error");
		}
		refreshCloudflareStatusUi();
	});
}

export async function handleCfSyncNow(t) {
	if (t) { t.disabled = true; t.textContent = "Synchronisiere…"; }
	try {
		await CLOUDFLARE_SYNC.syncNow();
		U.toast("Cloudflare-Sync abgeschlossen.", "success");
	} catch (e) {
		U.toast("Sync-Fehler: " + ((e && e.message) ? e.message : String(e || "Unbekannter Fehler")), "error");
	} finally {
		if (t) { t.disabled = false; t.textContent = "Jetzt synchronisieren"; }
		refreshCloudflareStatusUi();
	}
}

export async function handleCfGenKey() {
	const keyEl = byId("inpCfKey");
	const newKey = await CLOUDFLARE_SYNC.generateSyncKey();
	if (keyEl) {
		keyEl.value = newKey;
		keyEl.type = "text";
		setTimeout(() => { keyEl.type = "password"; }, 5000);
	}
	const generate = byId("btnCfGenKey");
	const copy = byId("btnCfCopyKey");
	const pairing = byId("btnCfPairing");
	if (generate) generate.hidden = true;
	if (copy) copy.hidden = false;
	if (pairing) pairing.hidden = !byId("inpCfUrl")?.value.trim();
	U.toast("Neuer Sync-Schlüssel generiert. Kopiere ihn auf deine anderen Geräte!", "success");
}

export async function handleCfCopyKey() {
	const keyEl = byId("inpCfKey");
	const key = keyEl ? keyEl.value.trim() : (CLOUDFLARE_SYNC.status().syncKey || "");
	if (!key) return void U.toast("Kein Schlüssel zum Kopieren vorhanden.", "warn");
	try {
		await navigator.clipboard.writeText(key);
		U.toast("Sync-Schlüssel in die Zwischenablage kopiert.", "success");
	} catch {
		U.toast("Kopieren nicht möglich. Bitte manuell markieren.", "warn");
	}
}

export async function handleCfPurge() {
	const ok = await U.confirm(
		"Möchtest du wirklich alle synchronisierten Daten auf dem Cloudflare-Server löschen?\n\nDeine lokalen Daten auf diesem Gerät bleiben vollständig erhalten.",
		{ title: "Cloud-Daten löschen", ok: "Cloud leeren", danger: true }
	);
	if (!ok) return;
	let success = false, reason = "";
	try { success = await CLOUDFLARE_SYNC.purgeCloudData(); }
	catch (e) { reason = " " + (e?.message || e); }
	U.toast(success ? "Cloud-Daten wurden erfolgreich gelöscht." : "Löschen fehlgeschlagen." + reason, success ? "success" : "error");
	refreshCloudflareStatusUi();
}

export async function handleDriveLogin(t) {
	t.disabled = true;
	const old = t.textContent;
	t.textContent = "Verbinde…";
	try {
		await DRIVE.login();
		openSettings("sync");
	} catch (err) {
		U.toast("Anmeldung fehlgeschlagen: " + err.message, "error");
		t.disabled = false;
		t.textContent = old;
	}
}

export function handleDriveLogout() {
	DRIVE.logout();
	openSettings("sync");
}

// Nach Drive-Sync: Konfliktdetails merken, Popup öffnen. drive.js hat importierte Events schon
// deterministisch eingespielt — kein location.reload(), Editor, Tabs und Scroll bleiben.
function finishDriveSync({ imported, conflicts, conflictDetails }) {
	const details = conflictDetails || [];
	if (details.length) BUS.emit("ui:merge-pending-conflicts", details);
	const n = details.length || conflicts || 0;
	if (n > 0) {
		U.toast("Sync fertig — " + imported + " Änderungen, " + n + " Konflikt(e).", "error");
		BUS.emit("ui:open-conflict-resolver", 0);
	} else if (imported > 0) {
		U.toast(imported + " Änderungen von einem anderen Gerät übernommen.", "success");
		render();
	} else {
		U.toast("Sync abgeschlossen — alles aktuell.", "success");
	}
}

// Der Seitenleisten-Knopf enthält ein SVG-Icon, der Einstellungen-Knopf nur Text — innerHTML
// sichert die Beschriftung in beiden Fällen verlustfrei.
async function runDriveSync(t, prefix, options = {}) {
	t.disabled = true;
	const old = t.innerHTML;
	try {
		if (!DRIVE.isConnected()) {
			t.textContent = prefix + "Google-Verbindung…";
			await DRIVE.renewFromUserGesture();
		}
		finishDriveSync(await DRIVE.sync((st) => { t.textContent = prefix + st; }, options));
	} catch (err) {
		U.toast("Sync fehlgeschlagen: " + err.message, "error");
	}
	t.disabled = false;
	t.innerHTML = old;
	refreshDriveStatusUi();
}

export async function handleDriveSyncSettings(t) {
	await runDriveSync(t, "");
}

// „Aus Drive wiederherstellen“: holt Fehlendes auch im Backup-Modus; löscht nichts.
export async function handleDriveRestore(t) {
	await runDriveSync(t, "", { restore: true });
}

export async function handleDriveMode(value) {
	await STATE.dispatch("settingsSet", { driveMode: value === "sync" ? "sync" : "backup" });
	U.toast(DRIVE.mode() === "sync" ? "Drive synchronisiert jetzt mit anderen Geräten." : "Drive sichert jetzt nur.", "success");
	openSettings("sync");
}

export async function handleDrivePrimaryAction(t) {
	if (!((window.APP_CONFIG && window.APP_CONFIG.GOOGLE_WEB_CLIENT_ID) || S.settings.driveClientId)) {
		openSettings("sync", "sync-advanced");
		return;
	}
	await runDriveSync(t, "");
}

// Automatische Syncs zeigen keine Toasts; nur bei echten neuen Änderungen oder Konflikten wird
// gezielt neu gerendert, ohne den Nutzer aus Editor, Heft oder Tab zu werfen.
function handleAutomaticDriveSync(result) {
	if (!result) return;
	const details = result.conflictDetails || [];
	if (details.length) BUS.emit("ui:merge-pending-conflicts", details);
	if (details.length || result.conflicts) BUS.emit("ui:open-conflict-resolver", 0);
	else if (result.imported > 0) render();
}

// Einmal beim App-Start: Der erste Lauf zieht den Drive-Stand; danach sichern Intervall,
// Sichtbarkeitswechsel und pagehide automatisch.
export function startAutoDriveSync() {
	return DRIVE.startAutoSync(handleAutomaticDriveSync);
}

function paintUpdateAction(button, mode, version = "") {
	if (!button) return;
	const state = updateActionState(mode, version);
	button.dataset.updateAction = state.mode;
	button.textContent = state.label;
	button.disabled = !!state.disabled;
}

export async function handleUpdateAction(button) {
	const mode = button?.dataset.updateAction || "check";
	return mode === "install" || mode === "reload" ? handleApplyPwaUpdate(button) : handleCheckUpdate(button);
}

export async function handleCheckUpdate(button = U.el("btnPwaUpdateAction")) {
	const status = U.el("updateStatus");
	const localEl = U.el("updateLocalVer");
	const remoteEl = U.el("updateRemoteVer");
	paintUpdateAction(button, "checking");
	if (status) status.textContent = "Prüfe…";
	// Lokal = laufendes Bundle (nie den Remote-Stand darüber schreiben).
	if (localEl) localEl.textContent = "v" + String(getAppVersion()).replace(/^v/i, "");
	try {
		if (typeof window.checkAppUpdate !== "function") throw new Error("Update-Modul nicht geladen (updater.js)");
		const r = await window.checkAppUpdate();
		if (localEl && r.current) localEl.textContent = "v" + r.current;
		if (remoteEl) remoteEl.textContent = r.latest ? ("v" + r.latest + (r.source ? " · " + r.source : "")) : "—";
		if (r.hasUpdate) {
			if (status) status.textContent = "Update v" + r.latest + " verfügbar (du: v" + r.current + "). Tippe „Update laden“.";
			paintUpdateAction(button, "install", r.latest);
			U.toast("Update v" + r.latest + " verfügbar.", "success");
		} else if (r.remoteOlder) {
			if (status) status.textContent = "Bundle v" + r.current + " · Server v" + r.latest + " (Server älter — version.json beim Deploy mitbumpen).";
			U.toast("Lokal neuer als Server-Stand.", "success");
			paintUpdateAction(button, "check");
		} else {
			if (status) status.textContent = "Aktuell: v" + (r.current || "?") + (r.latest ? " · Server v" + r.latest : "") + ".";
			U.toast("Kein Update nötig.", "success");
			paintUpdateAction(button, "check");
		}
	} catch (e) {
		// FIX iPad: früher window.open(GitHub) → Safari. Nie extern öffnen, nur Neuladen anbieten.
		const msg = (e && e.message) ? e.message : String(e);
		if (status) status.textContent = "Check fehlgeschlagen: " + msg + " — du kannst die App trotzdem neu laden.";
		if (remoteEl) remoteEl.textContent = "nicht erreichbar";
		paintUpdateAction(button, "reload");
		U.toast("Update-Check fehlgeschlagen.", "error");
	}
}

export async function handleApplyPwaUpdate(button = U.el("btnPwaUpdateAction")) {
	const status = U.el("updateStatus");
	paintUpdateAction(button, "installing");
	if (status) status.textContent = "Update wird geladen…";
	try {
		if (typeof window.installAppUpdate === "function") await window.installAppUpdate((st) => { if (status) status.textContent = st; });
		else if (typeof window.applyPwaUpdate === "function") await window.applyPwaUpdate();
		else location.reload();
	} catch (e) {
		if (status) status.textContent = "Update fehlgeschlagen: " + (e.message || e);
		U.toast("Update fehlgeschlagen.", "error");
		paintUpdateAction(button, "reload");
	}
}

export function paintSettingsModels() {
	renderSettingsModelList({ favSet: favModels(), presets: AI.MODEL_PRESETS || [] });
}

export async function refreshChatModels(force = false) {
	const host = U.el("settingsModelList");
	const hint = U.el("settingsModelHint");
	const btn = U.el("btnRefreshModels");
	if (!host) return;
	if (btn) btn.disabled = true;
	// Sofort aus dem Cache zeichnen: früher blinkte die bekannte Liste bei jedem Öffnen leer.
	if (Array.isArray(S.availableModels) && S.availableModels.length) paintSettingsModels();
	else host.innerHTML = '<div class="menu-note">Modelle werden geladen…</div>';
	try {
		const found = await AI.listModels({ force });
		S.availableModels = found;
		paintSettingsModels();
		if (hint) {
			hint.hidden = !!found.length;
			hint.textContent = found.length ? "" : "Keine Modelle erreichbar — Quelle prüfen.";
		}
	} catch {
		paintSettingsModels();
		// FIX: Der Hinweis startet versteckt — ohne hidden=false sah ein Ladefehler aus wie
		// „keine Modelle da“.
		if (hint) {
			hint.hidden = false;
			hint.textContent = "Modelle konnten nicht geladen werden; die letzte Liste bleibt verfügbar.";
		}
	} finally {
		if (btn) btn.disabled = false;
	}
}

export async function handleApplyCustomModel() {
	const model = (U.el("inpCustomModel") || {}).value?.trim() || "";
	const providerId = (U.el("inpCustomModelProv") || {}).value || S.settings.aiProviderId || "";
	if (!model) return void U.toast("Bitte eine Modell-ID eintragen.", "error");
	await STATE.dispatch("settingsSet", { aiProviderId: providerId, aiModel: model });
	paintSettingsModels();
	renderStatusDot();
	BUS.emit("ui:render-model-bar");
	AI.detectThinkingCapabilities().catch(() => {});
	checkAI();
	U.toast("Modell übernommen: " + model, "success");
}

// Verbindungstest für EINE Anbieter-Karte mit den aktuellen (auch ungespeicherten) Feldwerten.
// Liefert ggf. einen Lösungsvorschlag (z. B. fehlendes /v1), den ein Klick übernimmt.
export async function testProviderRow(id, btn) {
	const row = document.querySelector('[data-provrow="' + id + '"]');
	if (!row) return null;
	const box = row.querySelector("[data-provstatus]");
	const label = btn ? btn.textContent : "";
	if (btn) { btn.disabled = true; btn.textContent = "Prüfe …"; }
	if (box) { box.className = "settings-provider-status"; box.textContent = "Verbindung wird geprüft …"; }
	const r = await AI.pingProvider({
		id,
		name: rowVal(row, "[data-provname]") || id,
		base: cleanBase(rowVal(row, "[data-provbase]")),
		key: rowVal(row, "[data-provkey]"),
	});
	if (btn) { btn.disabled = false; btn.textContent = label; }
	const live = document.querySelector('[data-provrow="' + id + '"] [data-provstatus]');
	if (!live) return r;
	if (r.ok) {
		live.className = "settings-provider-status is-ok";
		live.textContent = "Verbunden · " + r.models + " Modelle · " + r.ms + " ms";
	} else if (r.suggestedBase) {
		live.className = "settings-provider-status is-warn";
		live.innerHTML = U.esc(r.error || "URL unvollständig") + ' <button type="button" class="link-btn" data-provfixbase="' + U.esc(id) + '" data-base="' + U.esc(r.suggestedBase) + '">Vorschlag übernehmen</button>';
	} else {
		live.className = "settings-provider-status is-bad";
		live.textContent = r.error || "Keine Verbindung";
	}
	return r;
}

function providersFromForm() {
	const rows = document.querySelectorAll("[data-provrow]");
	const saved = S.settings.aiProviders || [];
	if (!rows.length) return saved.slice();
	return Array.from(rows, (row) => {
		const id = row.dataset.provrow;
		const keyEl = row.querySelector("[data-provkey]");
		const known = saved.find((p) => p.id === id) || {};
		return {
			id,
			name: rowVal(row, "[data-provname]") || id,
			base: rowVal(row, "[data-provbase]"),
			key: keyEl ? keyEl.value.trim() : known.key || "",
		};
	});
}

export function openProviderCard(id) {
	const card = document.querySelector('[data-provcard="' + id + '"]');
	if (!card) return;
	card.open = true;
	card.scrollIntoView({ block: "center", behavior: "smooth" });
	const base = card.querySelector("[data-provbase]");
	const field = card.querySelector("[data-provkey]") || base;
	const empty = [base, field].find((el) => el && !el.value.trim());
	(empty || field)?.focus({ preventScroll: true });
}

export async function handleAddProvider(presetId) {
	const providers = providersFromForm();
	const preset = PROVIDER_PRESETS.find((p) => p.id === presetId);
	if (preset && providers.some((p) => p.id === preset.id)) return void openProviderCard(preset.id);
	const entry = preset
		? { id: preset.id, name: preset.name, base: preset.base || DEFAULT_WORKER_URL, key: "" }
		: { id: U.uid(), name: "Neue Quelle", base: "", key: "" };
	providers.push(entry);
	await STATE.dispatch("settingsSet", { aiProviders: providers, ...(entry.id === "local" ? { aiProviderId: "local" } : {}) });
	S.settingsOpenProvider = entry.id;
	openSettings("ai");
	S.settingsOpenProvider = "";
	queueMicrotask(() => openProviderCard(entry.id));
	if (entry.id !== "cloudflare") refreshChatModels(true);
}

async function handleRemoveProvider(id) {
	const providers = providersFromForm().filter((p) => p.id !== id);
	const patch = { aiProviders: providers };
	// War der entfernte Anbieter aktiv, zeigten aiProviderId/aiModel sonst ins Leere.
	if (S.settings.aiProviderId === id) {
		patch.aiProviderId = providers[0] ? providers[0].id : "";
		patch.aiModel = "";
	}
	if (S.settings.embedProviderId === id) patch.embedProviderId = "";
	removeProviderFavorites(id);
	await STATE.dispatch("settingsSet", patch);
	openSettings("ai");
	checkAI();
}

async function handleSaveProvider(id, btn) {
	await handleSaveSettings();
	const r = await testProviderRow(id, btn);
	if (r?.ok) refreshChatModels(true);
}

async function handleProviderClick(t) {
	const d = t.dataset;
	if (d.provopen) openProviderCard(d.provopen);
	else if (d.provpreset) await handleAddProvider(d.provpreset);
	else if (d.provtest) await testProviderRow(d.provtest, t);
	else if (d.provsave) await handleSaveProvider(d.provsave, t);
	else if (d.provdel) {
		const name = (S.settings.aiProviders || []).find((p) => p.id === d.provdel)?.name || "diese Quelle";
		if (await confirmStack({ title: "Quelle entfernen?", hint: "„" + name + "“ und seine Zugangsdaten werden entfernt.", ok: "Entfernen", danger: true })) {
			await handleRemoveProvider(d.provdel);
		}
	} else if (d.provfixbase) {
		const base = document.querySelector('[data-provrow="' + d.provfixbase + '"] [data-provbase]');
		if (base) { base.value = d.base || ""; refreshSettingsDirtyState(); }
		await testProviderRow(d.provfixbase);
	}
}

// Bewusst nur das geprüfte lokale Bekko-Modell (a8m) für die semantische Suche.
export async function refreshEmbeddingModels() {
	await updateLocalEmbeddingManagerUi();
}

function embeddingUi() {
	const status = U.el("localEmbeddingStatus");
	const progress = U.el("localEmbeddingProgress");
	return {
		status,
		msg: U.el("localEmbeddingMsg"),
		actions: U.el("localEmbeddingActions"),
		progress,
		fill: progress?.firstElementChild,
		tone(tone) { const dot = status?.querySelector(".status-dot"); if (dot) dot.className = "status-dot is-" + tone; },
	};
}

export async function updateLocalEmbeddingManagerUi() {
	const ui = embeddingUi();
	if (!ui.status) return;
	const configured = U.el("inpEmbed")?.value === "local::" + LOCAL_EMBED_MODEL_ID;
	try {
		const status = await EMBEDDINGS.getLocalStatus(LOCAL_EMBED_MODEL_ID);
		const view = localEmbeddingStatusView({ configured, cached: !!status.cached, partial: !!status.partial, sizeMb: status.sizeMb || 165 });
		ui.tone(view.tone);
		if (ui.msg) ui.msg.textContent = view.msg;
		if (ui.actions) ui.actions.innerHTML = view.actionHtml;
		if (ui.progress) ui.progress.hidden = true;
	} catch (err) {
		ui.tone("warn");
		if (ui.msg) ui.msg.textContent = "Status konnte nicht ermittelt werden: " + (err.message || err);
	}
}

export async function handleEnableLocalEmbedding() {
	const inpEmbed = U.el("inpEmbed");
	try {
		await STATE.dispatch("settingsSet", { embedProviderId: "local", embedModel: LOCAL_EMBED_MODEL_ID });
		if (inpEmbed) inpEmbed.value = "local::" + LOCAL_EMBED_MODEL_ID;
		U.toast("Semantische Suche aktiviert.", "success");
		await updateLocalEmbeddingManagerUi();
		RAG.reindexStale();
	} catch (err) {
		U.toast("Aktivieren fehlgeschlagen: " + (err.message || err), "error");
	}
}

export async function handleDownloadLocalEmbedding() {
	if (isDownloadingLocalEmbedding) return;
	const ui = embeddingUi();
	const inpEmbed = U.el("inpEmbed");
	const modelId = LOCAL_EMBED_MODEL_ID;

	isDownloadingLocalEmbedding = true;
	ui.tone("busy");
	if (ui.actions) ui.actions.innerHTML = '<button type="button" id="btnDownloadLocalEmbedding" class="btn-sm" disabled>Lädt …</button>';
	if (ui.progress) ui.progress.hidden = false;
	if (ui.fill) ui.fill.style.width = "0%";
	if (ui.msg) ui.msg.textContent = "Lade Modell-Dateien herunter …";

	const unsub = EMBEDDINGS.onProgress((p) => {
		if (p.progress === undefined) return;
		const pct = Math.min(100, Math.max(0, Math.round(p.progress)));
		if (ui.fill) ui.fill.style.width = pct + "%";
		ui.progress?.setAttribute("aria-valuenow", String(pct));
		const btn = ui.actions?.querySelector("button");
		if (btn) btn.textContent = "Lädt … " + pct + " %";
		if (ui.msg) ui.msg.textContent = "Fortschritt " + pct + " %" + (p.file ? " (" + p.file + ")" : "");
	});

	try {
		await EMBEDDINGS.downloadLocal(modelId);
		unsub();
		if (ui.fill) ui.fill.style.width = "100%";
		U.toast("Lokales Modell heruntergeladen.", "success");
		await STATE.dispatch("settingsSet", { embedProviderId: "local", embedModel: modelId });
		if (inpEmbed) inpEmbed.value = "local::" + modelId;
		await updateLocalEmbeddingManagerUi();
		RAG.reindexStale();
	} catch (err) {
		unsub();
		U.toast("Fehler beim Herunterladen: " + (err.message || err), "error");
		if (ui.msg) ui.msg.textContent = "Fehler: " + (err.message || err);
		ui.tone("warn");
		if (ui.actions) ui.actions.innerHTML = '<button type="button" id="btnDownloadLocalEmbedding" class="btn-sm primary">Erneut versuchen</button>';
	} finally {
		isDownloadingLocalEmbedding = false;
		if (ui.progress) ui.progress.hidden = true;
	}
}

export async function handleDeleteLocalEmbedding() {
	const inpEmbed = U.el("inpEmbed");
	try {
		await EMBEDDINGS.deleteLocal(LOCAL_EMBED_MODEL_ID);
		await STATE.dispatch("settingsSet", { embedProviderId: "", embedModel: "" });
		if (inpEmbed) inpEmbed.value = "";
		U.toast("Lokales Modell aus dem Cache gelöscht.", "success");
		await updateLocalEmbeddingManagerUi();
	} catch (err) {
		U.toast("Fehler beim Löschen: " + (err.message || err), "error");
	}
}

// FIX: Server-URL normalisieren — Nutzer kleben oft komplette Endpunkt-Pfade (…/chat/completions,
// …/models) oder Slash-Enden ein; ai.js hängt bewusst nichts an und schneidet nichts ab.
const cleanBase = (raw) => String(raw || "").trim().replace(TRAILING_SLASH_RE, "").replace(ENDPOINT_SUFFIX_RE, "");

export async function handleSaveSettings() {
	// Server und Schlüssel des Live-Syncs gelten erst mit der Verbindung. „Speichern“ meldete hier Erfolg und
	// übernahm sie nicht.
	const connectCloudflare = [byId("inpCfUrl"), byId("inpCfKey")].some((el) => el && isEdited(el));
	const patch = {};
	const provRows = document.querySelectorAll("[data-provrow]");
	if (provRows.length) {
		patch.aiProviders = Array.from(provRows, (row) => {
			const id = row.dataset.provrow;
			const baseEl = row.querySelector("[data-provbase]");
			const keyEl = row.querySelector("[data-provkey]");
			return {
				id,
				name: rowVal(row, "[data-provname]") || id,
				base: baseEl ? cleanBase(baseEl.value) : "",
				// Geleertes Feld = Schlüssel entfernen (null; der Reducer im Kern führt Schlüssel zusammen).
				key: keyEl ? (keyEl.value.trim() || null) : "",
			};
		});
	}
	const embedEl = byId("inpEmbed");
	if (embedEl) {
		// "quelleId::modell" → Quelle und Modell getrennt; Embeddings laufen unabhängig von der
		// im Chat aktiven Quelle.
		const raw = embedEl.value;
		const sep = raw.indexOf("::");
		patch.embedProviderId = sep === -1 ? "" : raw.slice(0, sep);
		patch.embedModel = (sep === -1 ? raw : raw.slice(sep + 2)).trim();
	}
	const driveEl = byId("inpDrive");
	if (driveEl) patch.driveClientId = driveEl.value.trim();
	const instrEl = byId("inpCustomInstructions");
	if (instrEl) patch.customInstructions = instrEl.value;
	const toolsEl = byId("inpAlwaysTools");
	if (toolsEl) patch.alwaysSendTools = toolsEl.checked;

	if (Object.keys(patch).length) await STATE.dispatch("settingsSet", patch);
	for (const el of explicitFields()) {
		if (el.id === "inpCfUrl" || el.id === "inpCfKey") continue;
		if (el.dataset.provbase) el.value = cleanBase(el.value);
		el.defaultValue = el.value;
	}
	refreshSettingsDirtyState();
	if (connectCloudflare) {
		await handleCfConnect();
		if (!provRows.length) return;
	}
	U.toast("Einstellungen gespeichert.", "success");
	checkAI();
	RAG.reindexStale();
	// Endpoint, Zugang oder Modell können sich geändert haben — alte Capability-Ergebnisse dürfen
	// das Thinking-Menü nicht überleben.
	S.availableModels = [];
	S.thinkingCapabilities = Object.create(null);
	AI.detectThinkingCapabilities().catch(() => {});
}

// „Aufräumen“ (Einstellungen → Lokaler Speicher): Log verdichten und verwaiste Dateien entfernen.
export async function handleStorageCompact(t) {
	const used = async () => (await navigator.storage?.estimate?.().catch(() => null))?.usage || 0;
	if (t) t.disabled = true;
	const before = await used();
	try {
		const dropped = await DB.compactLocalIfDue(true);
		try {
			const { purgeOrphanBlobs } = await import("./boot.js");
			await purgeOrphanBlobs(true);
		} catch {}
		STATE.scheduleCheckpoint();
		U.toast(CORE.compactText(dropped, before - await used()), "success");
	} catch (e) {
		U.toast("Aufräumen fehlgeschlagen: " + (e?.message || e), "error");
	} finally {
		if (t) t.disabled = false;
		await hydrateStorageUsage();
	}
}

export async function handleResetAll(t) {
	const ok = await U.confirm(
		"Möchtest du wirklich alle lokalen Seiten unwiderruflich löschen?\n\nDeine Einstellungen, API-Schlüssel, Karteikarten und Stapel bleiben erhalten.",
		{ title: "Alle Seiten löschen", ok: "Alles löschen", danger: true }
	);
	if (!ok) return;
	t.disabled = true;
	t.textContent = "Lösche Seiten...";
	try {
		await DB.clearPages();
		U.toast("Alle Seiten wurden gelöscht — die App lädt neu.", "success");
		setTimeout(() => location.reload(), 900);
	} catch (err) {
		U.toast("Fehler beim Löschen der Seiten: " + err.message, "error");
		t.disabled = false;
		t.textContent = "Alle Seiten löschen";
	}
}

export async function handleDeleteAllCards(t) {
	const cardIds = Object.keys(S.cards || {});
	const deckNames = Object.keys(S.decks || {});
	const count = cardIds.length;
	if (!count && !deckNames.length) {
		U.toast("Keine Karteikarten vorhanden.", "info");
		return false;
	}
	const msg = count
		? "Möchtest du wirklich alle " + count + (count === 1 ? " Karteikarte" : " Karteikarten") + " unwiderruflich löschen?\n\nAlle Karten, Stapel und Lernfortschritte werden gelöscht. Die Löschung wird auch mit deinen anderen Geräten synchronisiert."
		: "Möchtest du wirklich alle Stapel unwiderruflich löschen? Die Löschung wird auch mit deinen anderen Geräten synchronisiert.";
	if (!(await U.confirm(msg, { title: "Alle Karteikarten löschen", ok: "Alle löschen", danger: true }))) return false;

	if (t) { t.disabled = true; t.textContent = "Lösche Karten…"; }
	try {
		await STATE.dispatchMany([
			...deckNames.filter((name) => !name.includes("::")).map((name) => ["deckDelete", { name }]),
			...cardIds.map((id) => ["cardDelete", { id }]),
		]);
		if (S.ankiDeck) S.ankiDeck = null;
		S.reviewShowBack = false;
		S.reviewCardId = null;

		U.toast(count ? count + (count === 1 ? " Karteikarte gelöscht." : " Karteikarten gelöscht.") : "Stapel gelöscht.", "success");
		render();
		return true;
	} catch (err) {
		U.toast("Fehler beim Löschen der Karteikarten: " + err.message, "error");
		if (t) { t.disabled = false; t.textContent = "Karten löschen"; }
		return false;
	}
}

export async function handleBackupNow(button) {
	const old = button?.textContent || "";
	if (button) {
		button.textContent = backupActionState({ busy: true }).label;
		button.disabled = true;
	}
	try {
		const filename = "impala67-export-" + new Date().toISOString().slice(0, 10) + ".json";
		const saved = (await U.download(filename, await DB.exportAll())).success;
		if (saved) localStorage.setItem("impala67LastBackup", new Date().toISOString());
		if (button) button.textContent = saved ? backupActionState({ hasBackup: true }).label : old;
	} catch (error) {
		if (button) button.textContent = old;
		throw error;
	} finally {
		if (button) button.disabled = false;
	}
	if (S.view === "home") render();
	if (document.querySelector(".settings-modal-v2")) openSettings(S.settingsSection);
}

/** Tabs: „kopf“ und „reiter“ stehen oben, „sidebar“ in der Seitenleiste (der Stil bleibt dann gemerkt). */
export function handleTabsSelect(value) {
	localStorage.setItem("impala67TabsPosition", value === "sidebar" ? "sidebar" : "top");
	if (value !== "sidebar") localStorage.setItem("impala67TabStyle", value);
	applyAppearance();
	render();
	openSettings("appearance");
}

export function handleAppearanceSelect(kind, value) {
	if (!APPEARANCE_KEYS[kind]) return;
	localStorage.setItem(APPEARANCE_KEYS[kind], value);
	applyAppearance();
	render();
	openSettings(S.settingsSection || "appearance");
}

// Beim Ausschalten den gerade sichtbaren Modus als manuelle Auswahl behalten.
export function handleSystemThemeToggle(enabled) {
	if (!enabled) localStorage.setItem("impala67Theme", resolvedTheme());
	localStorage.setItem(SYSTEM_THEME_KEY, enabled ? "1" : "0");
	applyAppearance();
	openSettings("look");
}

// Fester Modus „light“/„dark“ schaltet „System folgen“ ab, sonst bliebe die Wahl wirkungslos.
export function setTheme(theme) {
	localStorage.setItem(SYSTEM_THEME_KEY, "0");
	localStorage.setItem("impala67Theme", theme);
	localStorage.removeItem("notionTheme");
	applyAppearance();
}

export function handleThemeSelect(theme) {
	setTheme(theme);
	openSettings("look");
}

export async function handleImportChange(e) {
	const file = e.target.files[0];
	if (!file) return;
	e.target.value = "";
	try {
		const { added, importedEvents } = await DB.importAll(await U.readAsText(file));
		STATE.announceImported(importedEvents);
		U.toast(added + " Änderungen importiert — die App lädt neu.", "success");
		setTimeout(() => location.reload(), 900);
	} catch (err) {
		U.toast("Import fehlgeschlagen: " + err.message, "error");
	}
}

export const SETTINGS = {
	checkAI,
	applyTheme,
	applyAppearance,
	openSettings,
	navigateSettings,
	requestCloseSettings,
	discardSettingsDraft,
	updateSettingsSearch,
	refreshSettingsDirtyState,
	refreshDriveStatusUi,
	refreshCloudflareStatusUi,
	refreshAiStatusUi,
	hasUnsavedSettings,
	SETTINGS_SECTIONS,
	handleDriveLogin,
	handleDriveLogout,
	handleDriveSyncSettings,
	handleDrivePrimaryAction,
	startAutoDriveSync,
	handleCfConnect,
	handleCfPrimaryAction,
	handleCfDisconnect,
	handleCfPairing,
	handleCfScanPairing,
	handleCfSyncNow,
	handleCfGenKey,
	handleCfCopyKey,
	handleCfPurge,
	handleAddProvider,
	refreshEmbeddingModels,
	refreshChatModels,
	paintSettingsModels,
	handleApplyCustomModel,
	testProviderRow,
	handleCheckUpdate,
	handleApplyPwaUpdate,
	handleUpdateAction,
	handleSaveSettings,
	handleSyncSecretsToggle,
	handleDriveAutomation,
	handleTabsSelect,
	handleDriveMode,
	handleDriveRestore,
	handleResetAll,
	handleStorageCompact,
	handleBackupNow,
	setTheme,
	handleThemeSelect,
	handleSystemThemeToggle,
	handleAppearanceSelect,
	handleEnableLocalEmbedding,
	handleDownloadLocalEmbedding,
	handleDeleteLocalEmbedding,
	handleDeleteAllCards,
	handleImportChange,
	BREAK_REMINDER_KEY,
	getBreakReminder,
	setBreakReminder,
	isBreakReminderEnabled,
};

// Capture: Klicks der Anbieter-Karten (Einstellungen → KI) und Sprünge zu Bereichen/Suchtreffern.
document.addEventListener("click", (e) => {
	const provBtn = e.target?.closest?.(PROV_ACTION_SEL);
	if (provBtn && provBtn.closest(".settings-modal-v2")) {
		e.preventDefault();
		e.stopPropagation();
		void handleProviderClick(provBtn);
	}
	const navBtn = e.target?.closest?.("[data-settings-go]");
	if (navBtn) {
		e.preventDefault();
		e.stopPropagation();
		const search = U.el("settingsSearch");
		if (search) search.value = "";
		updateSettingsSearch("");
		navigateSettings(navBtn.dataset.settingsGo, navBtn.dataset.settingsAnchorTarget || "");
	}
}, true);

document.addEventListener("click", (e) => {
	const b = e.target?.closest?.("[data-topicadd]");
	const input = b && byId("inpHomeTopics");
	if (!input) return;
	input.value = [input.value.trim(), b.dataset.topicadd].filter(Boolean).join(", ");
	b.remove();
	STATE.dispatch("settingsSet", { homeArticleTopics: input.value }).then(() => U.toast("Themen gespeichert.", "success"));
});

// Startseiten-Felder speichern sich selbst und syncen als normale Einstellung — unabhängig von
// der Speichern-Leiste.
document.addEventListener("change", (e) => {
	const t = e.target;
	switch (t?.id) {
		case "inpHomeName":
			STATE.dispatch("settingsSet", { homeUserName: t.value.trim() }).then(() => U.toast("Name gespeichert.", "success"));
			break;
		case "inpHomeArticle":
			// Das Themenfeld steht nur bei eingeschaltetem Artikel.
			STATE.dispatch("settingsSet", { homeArticle: t.checked }).then(() => openSettings("general"));
			break;
		case "inpRelatedPages":
			STATE.dispatch("settingsSet", { relatedPages: t.checked });
			break;
		case "inpStartLibrary":
			localStorage.setItem("impala67StartLibrary", t.checked ? "on" : "off");
			break;
		case "inpHomeTopics":
			STATE.dispatch("settingsSet", { homeArticleTopics: t.value.trim() }).then(() => U.toast("Themen gespeichert.", "success"));
			break;
		case "inpEmbed":
			updateLocalEmbeddingManagerUi();
			break;
	}
});

document.addEventListener("keydown", (e) => {
	if (!document.querySelector(".settings-modal-v2")) return;
	// Ein Dialog über den Einstellungen (Rückfrage, QR-Code, Experiment) regelt Escape selbst.
	if (document.querySelector(".stack-dialog, .exp-modal-backdrop")) return;
	if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
		e.preventDefault();
		U.el("settingsSearch")?.focus();
	} else if (e.key === "Escape") {
		e.preventDefault();
		requestCloseSettings();
	}
}, true);

BUS.on("ui:open-settings", (arg) => typeof arg === "string" ? openSettings(arg) : openSettings(arg?.section || arg?.tab, arg?.focusKey));

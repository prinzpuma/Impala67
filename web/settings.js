"use strict";

import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { DB } from "./db.js";
import { CORE } from "./rust-core.js";
import { AI } from "./ai.js";
import { RAG } from "./rag.js";
import { BUS } from "./event-bus.js";
import { BACKUP } from "./backup-status.js";
import { SETTINGS_LAST_SECTION_KEY, SETTINGS_SECTIONS, resolveSettingsSection, BREAK_REMINDER_KEY } from "./settings-schema.js";
import { renderSettingsPage, renderSettingsShell, renderSearchResults, hydrateStorageUsage, hydrateDriveStorage, hydrateTopicSuggestions, refreshDriveStatusUi, refreshCloudflareStatusUi as renderCloudflareStatusUi, refreshAiStatusUi } from "./settings-renderer.js";
import { backupActionState } from "./settings-action-state.js";
import { confirmStack } from "./ui.js";
import {
	bindSettingsCloud,
	handleSyncSecretsToggle, handleDriveAutomation,
	handleCfConnect, handleCfPrimaryAction, handleCfDisconnect, handleCfPairing, handleCfScanPairing,
	handleCfSyncNow, handleCfGenKey, handleCfCopyKey, handleCfPurge,
	handleDriveLogin, handleDriveLogout, handleDriveSyncSettings, handleDriveRestore,
	handleDriveMode, handleDrivePrimaryAction, startAutoDriveSync,
} from "./settings-cloud.js";
import { getAppVersion, handleUpdateAction, handleCheckUpdate, handleApplyPwaUpdate } from "./settings-update.js";
import {
	bindSettingsAi, rowVal, cleanBase, PROV_ACTION_SEL, checkAI,
	paintSettingsModels, refreshChatModels, handleApplyCustomModel, testProviderRow,
	openProviderCard, handleAddProvider, handleProviderClick,
	refreshEmbeddingModels, updateLocalEmbeddingManagerUi,
	handleEnableLocalEmbedding, handleDownloadLocalEmbedding, handleDeleteLocalEmbedding,
} from "./settings-ai.js";

const byId = (id) => document.getElementById(id);
const renderStatusDot = () => BUS.emit("ui:render-status-dot");
const render = (opts) => BUS.emit("ui:render", opts);
const closeOverlay = (el) => BUS.emit("ui:close-overlay", el);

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

let systemThemeQuery = null;
let systemThemeListenerInstalled = false;
let settingsSearchQuery = "";

// Standard-Darstellungsdichte (auch inline in index.html, Android `Density.DEFAULT`,
// iPad `AppDensity.standard`) — nur gemeinsam ändern.
export const DEFAULT_DENSITY = "comfortable";
// Standard-Tab-Stil (auch inline in index.html, Android `TabStyle.DEFAULT`, iPad `AppTabStyle.standard`).
const DEFAULT_TAB_STYLE = "reiter";
const tabStyle = () => localStorage.getItem("impala67TabStyle") || DEFAULT_TAB_STYLE;
export {
	BREAK_REMINDER_KEY, checkAI,
	handleSyncSecretsToggle, handleDriveAutomation,
	handleCfConnect, handleCfPrimaryAction, handleCfDisconnect, handleCfPairing, handleCfScanPairing,
	handleCfSyncNow, handleCfGenKey, handleCfCopyKey, handleCfPurge,
	handleDriveLogin, handleDriveLogout, handleDriveSyncSettings, handleDriveRestore,
	handleDriveMode, handleDrivePrimaryAction, startAutoDriveSync,
	handleUpdateAction, handleCheckUpdate, handleApplyPwaUpdate,
	paintSettingsModels, refreshChatModels, handleApplyCustomModel, testProviderRow,
	openProviderCard, handleAddProvider,
	refreshEmbeddingModels, updateLocalEmbeddingManagerUi,
	handleEnableLocalEmbedding, handleDownloadLocalEmbedding, handleDeleteLocalEmbedding,
};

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
	classList.toggle("tabs-reiter", tabStyle() === "reiter");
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
		tabs: ls.getItem("impala67TabsPosition") === "sidebar" ? "sidebar" : tabStyle() === "reiter" ? "reiter" : "kopf",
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

bindSettingsCloud({ openSettings, refreshCloudflareStatusUi });
bindSettingsAi({ openSettings, refreshSettingsDirtyState, saveSettings: handleSaveSettings });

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

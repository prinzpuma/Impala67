"use strict";

// KI-Verbindungsprüfung, Modell-/Anbieter-Verwaltung und lokales Embedding-Modell für Einstellungen.
// UI-Rückrufe werden beim Laden von settings.js gebunden, damit keine Zyklus-Imports entstehen.

import { S, STATE, favModels, removeProviderFavorites } from "./state.js";
import { U } from "./util.js";
import { CORE } from "./rust-core.js";
import { AI } from "./ai.js";
import { RAG } from "./rag.js";
import { BUS } from "./event-bus.js";
import { renderSettingsModelList, localEmbeddingStatusView, PROVIDER_PRESETS } from "./settings-renderer.js";
import { EMBEDDINGS, LOCAL_EMBED_MODEL_ID } from "./embedding.js";
import { confirmStack } from "./ui.js";

const renderStatusDot = () => BUS.emit("ui:render-status-dot");

export const rowVal = (row, sel) => { const el = row.querySelector(sel); return el ? el.value.trim() : ""; };
export const cleanBase = (raw) => CORE.aiCleanBase(String(raw || ""));
export const PROV_ACTION_SEL = "[data-provopen],[data-provpreset],[data-provtest],[data-provsave],[data-provdel],[data-provfixbase]";

// FIX: Intervall, visibilitychange und „Speichern“ können sich bei checkAI() überlappen; ein
// spät eintreffendes, veraltetes Ping-Ergebnis überschrieb dann ein neueres. Das Lauf-Token
// lässt nur das Ergebnis des jüngsten Aufrufs zählen.
let _checkAiRun = 0;
let isDownloadingLocalEmbedding = false;

let openSettings = () => {};
let refreshSettingsDirtyState = () => false;
let saveSettings = async () => {};

export function bindSettingsAi(hooks) {
	if (hooks.openSettings) openSettings = hooks.openSettings;
	if (hooks.refreshSettingsDirtyState) refreshSettingsDirtyState = hooks.refreshSettingsDirtyState;
	if (hooks.saveSettings) saveSettings = hooks.saveSettings;
}

export async function checkAI() {
	const run = ++_checkAiRun;
	S.aiOnline = null;
	renderStatusDot();
	const online = await AI.ping();
	if (run !== _checkAiRun) return;
	S.aiOnline = online;
	renderStatusDot();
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
		? { id: preset.id, name: preset.name, base: preset.base, key: "" }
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
	await saveSettings();
	const r = await testProviderRow(id, btn);
	if (r?.ok) refreshChatModels(true);
}

export async function handleProviderClick(t) {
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

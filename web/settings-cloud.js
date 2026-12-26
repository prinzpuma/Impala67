"use strict";

// Cloudflare Live-Sync, Google Drive Backup/Sync und Sync-Schlüssel-Optionen für Einstellungen.
// UI-Rückrufe werden beim Laden von settings.js gebunden, damit keine Zyklus-Imports entstehen.

import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { CORE } from "./rust-core.js";
import { BUS } from "./event-bus.js";
import { DRIVE } from "./drive.js";
import { SETTINGS_SYNC } from "./settings-sync.js";
import { DRIVE_SYNC_INTERVAL_OPTIONS, normalizeDriveSyncMinutes } from "./drive-sync-policy.js";
import { refreshDriveStatusUi } from "./settings-renderer.js";
import { CLOUDFLARE_SYNC } from "./sync-cloudflare.js";
import { openStackDialog } from "./ui.js";

const byId = (id) => document.getElementById(id);
const render = (opts) => BUS.emit("ui:render", opts);

let openSettings = () => {};
let refreshCloudflareStatusUi = () => {};

export function bindSettingsCloud(hooks) {
	if (hooks.openSettings) openSettings = hooks.openSettings;
	if (hooks.refreshCloudflareStatusUi) refreshCloudflareStatusUi = hooks.refreshCloudflareStatusUi;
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

	const pairingLink = CORE.pairingLink(location.origin + location.pathname, url, key);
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

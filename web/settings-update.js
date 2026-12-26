"use strict";

// PWA-Update-Prüfung und -Installation für die Einstellungen.

import { U } from "./util.js";
import { updateActionState } from "./settings-action-state.js";

export const getAppVersion = () => (typeof window.getAppVersion === "function" ? window.getAppVersion() : null) || window.APP_VERSION || "unbekannt";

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

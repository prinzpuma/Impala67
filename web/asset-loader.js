"use strict";
// Dynamisches Nachladen von Skripten & Stylesheets für bedarfsgerechte Modulnutzung (über U.loadScript/U.loadStyle).
// Wichtig: Speichern im versionsübergreifenden Cache (impala67-optional-modules) wird
// abgewartet (await). Schlägt das Cachen fehl, schlägt das Laden fehl (strikte Offline-Garantie).
import { OPTIONAL_MODULE_INTEGRITY } from "./optional-modules.js";

const OPTIONAL_LOAD_TIMEOUT_MS = 15000;
const pendingLoads = new Map();

function withLoadTimeout(task, label) {
	let timer = 0;
	const timeout = new Promise((_, reject) => {
		timer = setTimeout(() => reject(new Error(`Zusatzmodul konnte nicht innerhalb von ${Math.round(OPTIONAL_LOAD_TIMEOUT_MS / 1000)} Sekunden geladen werden: ${label}`)), OPTIONAL_LOAD_TIMEOUT_MS);
	});
	return Promise.race([task, timeout]).finally(() => clearTimeout(timer));
}

async function cacheOptionalAsset(url, label) {
	if (typeof caches === "undefined") return;
	try {
		const cache = await caches.open("impala67-optional-modules");
		const match = await cache.match(url);
		if (!match) {
			await cache.add(url);
		}
	} catch (e) {
		throw new Error(label + " " + url + " geladen, aber Offline-Speicherung fehlgeschlagen: " + ((e && e.message) || e));
	}
}

export function loadScript(src, testGlobal) {
	if (testGlobal && typeof window !== "undefined" && window[testGlobal]) {
		return Promise.resolve(true);
	}
	if (pendingLoads.has(src)) return pendingLoads.get(src);
	const p = withLoadTimeout((async () => {
		const existing = document.querySelector(`script[src="${src}"]`);
		if (!existing) {
			const s = document.createElement("script");
			s.src = src;
			s.crossOrigin = "anonymous";
			if (OPTIONAL_MODULE_INTEGRITY[src]) s.integrity = OPTIONAL_MODULE_INTEGRITY[src];
			document.head.appendChild(s);
			await new Promise((resolve, reject) => {
				s.onload = () => { s.dataset.loaded = "1"; resolve(); };
				// Entfernen: Ein gescheitertes Element feuert nie wieder „load“. Jeder weitere Versuch (etwa wieder
				// online) wartete sonst 15 s darauf und scheiterte bis zum Neuladen der App.
				s.onerror = () => { s.remove(); reject(new Error("Netzwerk- oder Integritätsfehler beim Laden von " + src)); };
			});
		} else if (existing.dataset.loaded !== "1" && !(testGlobal && window[testGlobal])) {
			await new Promise((resolve, reject) => {
				existing.addEventListener("load", () => resolve(), { once: true });
				existing.addEventListener("error", (e) => reject(e), { once: true });
			});
		}
		// Strikte Garantie: Speichern im versionsübergreifenden Offline-Cache MUSS erfolgreich sein
		await cacheOptionalAsset(src, "Modul");
		return true;
	})(), src).catch((err) => {
		pendingLoads.delete(src);
		throw err;
	});
	pendingLoads.set(src, p);
	return p;
}

export function loadStyle(href) {
	const existing = document.querySelector(`link[href="${href}"]`);
	if (existing?.dataset.loaded === "1") return Promise.resolve(true);
	// Gleichzeitige Aufrufe teilen sich einen Ladevorgang: Ein zweiter Aufruf überschrieb
	// sonst l.onload des ersten, der dann 15 s in den Timeout lief und einen Fehler meldete.
	if (pendingLoads.has(href)) return pendingLoads.get(href);
	const p = withLoadTimeout((async () => {
		const l = existing || document.createElement("link");
		if (!existing) {
			l.rel = "stylesheet";
			l.href = href;
			l.crossOrigin = "anonymous";
			if (OPTIONAL_MODULE_INTEGRITY[href]) l.integrity = OPTIONAL_MODULE_INTEGRITY[href];
			document.head.appendChild(l);
		}
		await new Promise((resolve, reject) => {
			l.onload = () => { l.dataset.loaded = "1"; resolve(); };
			l.onerror = () => { l.remove(); reject(new Error("Netzwerkfehler beim Laden von " + href)); };
		});
		await cacheOptionalAsset(href, "Stylesheet");
		return true;
	})(), href).finally(() => pendingLoads.delete(href));
	pendingLoads.set(href, p);
	return p;
}

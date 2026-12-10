"use strict";
// Meldungen und Bestätigungen im #overlay (über U.toast/U.confirm/U.closeOverlay/U.takeOverlay).
import { icon } from "./icons.js";
import { dialog } from "./ui.js";

const byId = (id) => document.getElementById(id);

// In-App-Toast statt alert(): kleine Meldung unten mittig, verschwindet von selbst.
// type: "info" (Standard), "success", "error" — Fehler bleiben etwas länger stehen.
// Styles: css/ui.css (#toasts/.toast). Blockiert nichts — anders als alert().
export function toast(msg, type) {
	let wrap = byId("toasts");
	if (!wrap) {
		wrap = document.createElement("div");
		wrap.id = "toasts";
		document.body.appendChild(wrap);
	}
	const t = document.createElement("div");
	t.className = "toast" + (type ? " " + type : "");
	t.textContent = String(msg ?? "");
	// Erfolg/Fehler mit einheitlichem Status-Icon statt Emoji im Text
	if (type === "success" || type === "error") t.insertAdjacentHTML("afterbegin", icon(type === "error" ? "alert" : "check-circle", "i-lead"));
	wrap.appendChild(t);
	setTimeout(() => {
		t.classList.add("hide");
		setTimeout(() => t.remove(), 350);
	}, type === "error" ? 7000 : 4000);
	return t;
}

// EIN Schließweg für #overlay. Wer es belegt, kann o._close hinterlegen (confirm erfüllt
// darüber sein Promise und löst den Tasten-Listener). Wer das Overlay einfach leerte (Handy-
// Zurück, Escape), ließ einen wartenden Dialog unsichtbar weiterlaufen: Das nächste Enter
// irgendwo bestätigte ihn — z. B. „Papierkorb leeren“.
export function closeOverlay() {
	const o = takeOverlay();
	if (!o) return;
	o.hidden = true;
	o.classList.remove("change-overlay");
	o.innerHTML = "";
}

// Wer einen neuen Dialog ins #overlay schreibt, holt es sich hierüber: Ein noch offener
// Dialog mit Schließweg (confirm) wird vorher beendet. Überschrieb ein Dialog ihn einfach
// (Pausen-Erinnerung, Timer-Ende), blieb sein Promise offen — die Aktion dahinter hing.
export function takeOverlay() {
	const o = byId("overlay");
	if (o && typeof o._close === "function") {
		const close = o._close;
		delete o._close;
		close();
	}
	return o;
}

// In-App-Bestätigung statt window.confirm() — gleiches #overlay wie alle Dialoge.
// opts: { title?, ok?, cancel?, danger? } — danger färbt den OK-Button rot (Löschen).
export function confirm(message, opts) {
	opts = opts || {};
	const o = byId("overlay");
	if (!o) return Promise.resolve(window.confirm(String(message ?? "")));
	return new Promise((resolve) => {
		const title = opts.title || "Bestätigen";
		const okLabel = opts.ok || "OK";
		const cancelLabel = opts.cancel || "Abbrechen";
		const danger = !!opts.danger;
		// Einheitlicher Dialog (UI.dialog escaped alle Texte). Kein Kreuz: Schließen läuft
		// über „Abbrechen“, Escape oder den Hintergrund (o._close unten).
		closeOverlay();
		o.innerHTML = dialog({
			title, hint: String(message ?? ""), closeButton: false, attrs: danger ? { role: "alertdialog" } : null,
			actions: [{ label: cancelLabel, id: "dlgConfirmCancel" }, { label: okLabel, id: "dlgConfirmOk", variant: danger ? "primary danger" : "primary" }],
		});
		const box = o.firstElementChild;
		o.hidden = false;
		let done = false;
		const onKey = (e) => {
			// Ein anderer Dialog hat das Overlay übernommen: abbrechen, Taste nicht schlucken.
			if (!box.isConnected) return finish(false);
			if (e.key === "Escape") { e.preventDefault(); finish(false); }
			// FIX: Enter bestätigte bisher IMMER — auch wenn „Abbrechen“ (per Tab) fokussiert
			// war. Bei destruktiven Dialogen fatal. Jetzt entscheidet der fokussierte Button.
			else if (e.key === "Enter") {
				e.preventDefault();
				finish(document.activeElement !== byId("dlgConfirmCancel"));
			}
		};
		const finish = (ok) => {
			if (done) return;
			done = true;
			document.removeEventListener("keydown", onKey, true);
			if (o._close === close) delete o._close;
			if (box.isConnected) { o.hidden = true; o.innerHTML = ""; }
			resolve(ok);
		};
		// VERTRAG mit dem Hintergrund-Klick in popovers.js: wer das #overlay belegt,
		// hinterlegt hier seinen EINEN Schließweg. Vorher riss der Backdrop-Handler den
		// Dialog aus dem DOM, ohne finish() zu erreichen (dieser Dialog hat kein
		// #btnCloseOverlay) — das Promise wurde nie erfüllt und jedes `await U.confirm(…)`
		// hing für immer: Löschen & Co. taten danach lautlos nichts mehr.
		const close = () => finish(false);
		o._close = close;
		byId("dlgConfirmOk").addEventListener("click", () => finish(true));
		byId("dlgConfirmCancel").addEventListener("click", () => finish(false));
		document.addEventListener("keydown", onKey, true);
		// Bei destruktiven Dialogen (danger) startet der Fokus auf „Abbrechen“ —
		// ein reflexhaftes Enter bestätigt so nie versehentlich das Löschen.
		const focusBtn = byId(danger ? "dlgConfirmCancel" : "dlgConfirmOk");
		if (focusBtn) focusBtn.focus();
	});
}

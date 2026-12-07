"use strict";

// ui.js — Markup-Bausteine zum Baukasten in css/ui.css.
// Menüs, Knöpfe und Dialoge entstehen hier aus Daten, damit jede Ansicht gleich aussieht und
// sich gleich bedienen lässt. Verhalten (Position, Schließen, Untermenüs, Tastatur) liegt in
// popovers.js; die Aktionen selbst hängen wie bisher an data-*-Attributen (app-click-*.js).

import { escapeHtml as esc } from "./html-escape.js";
import { icon } from "./icons.js";

// { "data-x": "1", hidden: true, title: "…" } → ' data-x="1" hidden title="…"' (Werte escaped)
export function attrs(obj) {
	if (!obj) return "";
	let out = "";
	for (const [key, value] of Object.entries(obj)) {
		if (value === false || value === null || value === undefined) continue;
		out += value === true ? " " + key : " " + key + '="' + esc(String(value)) + '"';
	}
	return out;
}

// ---------- Menüs ----------
// Ein Eintrag ist eines von:
//   "-"                                   Trennlinie
//   { heading: "Text" }                   kleine Überschrift
//   { note: "Text" }                      erklärender Text
//   { back: "Titel", to: "root" }         Kopf eines Untermenüs (führt zurück; attrs ersetzt das Ziel)
//   { html: "…" }                         eigenes Markup (selten)
//   { label, icon?, hint?, desc?, danger?, active?, checked?, disabled?, attrs?, id?, title?,
//     submenu?, arrow? }                  Eintrag; submenu = Name des Untermenüs (zeigt Pfeil),
//                                         arrow = Pfeil, wenn das Untermenü anders geöffnet wird
// label/hint/desc sind Text (werden escaped), icon ist ein Name aus icons.svg oder "" .
export function menuItem(item) {
	if (!item) return "";
	if (item === "-") return '<div class="menu-sep" role="separator"></div>';
	if (item.heading) return '<div class="menu-label">' + esc(item.heading) + "</div>";
	if (item.note) return '<div class="menu-note">' + esc(item.note) + "</div>";
	if (item.html) return item.html;
	if (item.back) return "<button" + attrs(Object.assign({ type: "button", class: "menu-back" }, item.attrs || { "data-menu-open": item.to || "root" })) + ">" + icon("chevron-left") + "<span>" + esc(item.back) + "</span></button>";
	const cls = "menu-item" + (item.danger ? " danger" : "") + (item.active ? " active" : "") + (item.cls ? " " + item.cls : "");
	const lead = item.icon ? icon(item.icon) : item.glyph ? '<span class="menu-ic" aria-hidden="true">' + esc(item.glyph) + "</span>" : "";
	const text = item.desc
		? '<span class="menu-text"><span>' + esc(item.label) + "</span><small>" + esc(item.desc) + "</small></span>"
		: '<span class="menu-item-label">' + esc(item.label) + "</span>";
	const trail = item.submenu || item.arrow ? '<span class="menu-hint">' + (item.hint ? esc(item.hint) : "") + "</span>" + icon("chevron-right", "menu-arrow")
		: item.active || item.checked ? '<span class="menu-check" aria-hidden="true">✓</span>'
		: item.hint ? '<span class="menu-hint">' + esc(item.hint) + "</span>" : "";
	const a = Object.assign({ type: "button", class: cls, role: item.checked !== undefined || item.active !== undefined ? "menuitemradio" : "menuitem", id: item.id, title: item.title, disabled: item.disabled }, item.attrs);
	if (a.role === "menuitemradio") a["aria-checked"] = String(!!(item.active || item.checked));
	if (item.submenu) { a["data-menu-open"] = item.submenu; a["aria-haspopup"] = "menu"; }
	return "<button" + attrs(a) + ">" + lead + text + trail + "</button>";
}

export function menuItems(items) {
	return (items || []).filter((x) => x !== null && x !== undefined && x !== false).map(menuItem).join("");
}

// Menü-Hülle. panels: { root: [...], name: [...] } für Untermenüs (nur root ist anfangs sichtbar);
// sonst items. opts.cls: zusätzliche Klassen (z. B. "page-menu top-menu"), opts.attrs: Attribute.
export function menu(itemsOrPanels, opts = {}) {
	const panels = Array.isArray(itemsOrPanels) ? null : itemsOrPanels;
	const inner = panels
		? Object.entries(panels).map(([name, items]) => '<div class="menu-panel" data-menu-panel="' + esc(name) + '"' + (name === "root" ? "" : " hidden") + ">" + menuItems(items) + "</div>").join("")
		: menuItems(itemsOrPanels);
	return '<div' + attrs(Object.assign({ class: ("menu " + (opts.cls || "")).trim(), role: "menu" }, opts.attrs)) + ">" + inner + "</div>";
}

// ---------- Knöpfe ----------
// variant: "" (neutral) | "primary" | "danger" | "quiet" | "link-btn"; size: "sm"
export function button(label, opts = {}) {
	const cls = [opts.variant, opts.size === "sm" ? "btn-sm" : "", opts.cls].filter(Boolean).join(" ");
	const a = Object.assign({ type: "button", class: cls || null, id: opts.id, title: opts.title, disabled: opts.disabled }, opts.attrs);
	return "<button" + attrs(a) + ">" + (opts.icon ? icon(opts.icon, "i-lead") : "") + esc(label) + "</button>";
}

// Symbolknopf (rund, ohne Fläche). name: Icon aus icons.svg; label: Tooltip + Screenreader.
export function iconButton(name, label, opts = {}) {
	const a = Object.assign({ type: "button", class: ("icon-btn " + (opts.cls || "")).trim(), id: opts.id, title: label, "aria-label": label, disabled: opts.disabled }, opts.attrs);
	return "<button" + attrs(a) + ">" + icon(name, opts.iconCls || "") + "</button>";
}

// ---------- Dialoge ----------
// Einheitlicher Dialog im #overlay: Titel, optionaler Hinweis, eigener Inhalt (HTML), Aktionen.
// actions: [{ label, variant?, id?, attrs?, close? }] – close: true schließt nur (id btnCloseOverlay).
// Liefert HTML; openDialog() schreibt es ins Overlay.
export function dialog({ title, hint = "", body = "", actions = [], size = "sm", cls = "", closeButton = true } = {}) {
	const acts = actions.length
		? '<div class="modal-actions">' + actions.map((a) => a === "spacer" ? '<span class="spacer"></span>'
			: button(a.label, { variant: a.variant, id: a.close ? "btnCloseOverlay" : a.id, attrs: a.attrs, icon: a.icon, disabled: a.disabled })).join("") + "</div>"
		: "";
	return '<div class="' + ["modal", size ? "modal-" + size : "", cls].filter(Boolean).join(" ") + '" role="dialog" aria-modal="true"' + (title ? ' aria-label="' + esc(title) + '"' : "") + ">" +
		(closeButton ? iconButton("x", "Schließen", { cls: "modal-x", id: "btnCloseOverlay" }) : "") +
		(title ? "<h3>" + esc(title) + "</h3>" : "") +
		(hint ? '<p class="hint">' + esc(hint) + "</p>" : "") +
		body + acts + "</div>";
}

// Öffnet einen Dialog im #overlay (beendet vorher einen offenen, siehe U.takeOverlay) und
// fokussiert das erste Eingabefeld. Gibt die Dialog-Box zurück (oder null ohne #overlay).
export function openDialog(overlay, opts) {
	if (!overlay) return null;
	overlay.innerHTML = dialog(opts);
	overlay.hidden = false;
	const box = overlay.firstElementChild;
	const field = box && box.querySelector("input:not([type=hidden]):not([type=checkbox]), textarea, select");
	if (field && opts.focus !== false) {
		field.focus();
		if (opts.select && typeof field.select === "function") field.select();
	}
	return box;
}

export const UI = { attrs, menu, menuItem, menuItems, button, iconButton, dialog, openDialog };

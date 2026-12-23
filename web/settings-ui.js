"use strict";

// Bausteine der Einstellungen. Alles Aussehen kommt aus dem Baukasten (css/ui.css: Knöpfe,
// .switch, .seg, .status-dot, .chip); css/settings.css regelt nur Lage und Abstände.
// Knopf-Varianten: "" (neutral) · "primary" (empfohlener Schritt) · "danger" · "quiet".

import { U } from "./util.js";
import { icon as spriteIcon, lead } from "./icons.js";
import { settingsItem, settingsSection } from "./settings-schema.js";

const e = (value) => U.esc(String(value ?? ""));

export function icon(name, className = "") {
	return spriteIcon(name === "chevron" ? "chevron-right" : name, ("settings-icon " + className).trim());
}

// Seite eines Bereichs: Titel und Untertitel aus dem Katalog
export function page(sectionId, content) {
	const { label, description } = settingsSection(sectionId);
	return '<header class="settings-page-head"><h2>' + e(label) + "</h2><p>" + e(description) + '</p></header><div class="settings-page-content">' + content + "</div>";
}

export function group(title, content, options = {}) {
	const id = options.id ? ' id="' + e(options.id) + '" data-settings-anchor' : "";
	const danger = options.danger ? " is-danger" : "";
	const card = options.plain ? content : '<div class="settings-group-card">' + content + "</div>";
	return '<section class="settings-group' + danger + '"' + id + ">" + (title ? "<h3>" + e(title) + "</h3>" : "") + card + (options.footnote ? '<p class="settings-footnote">' + e(options.footnote) + "</p>" : "") + "</section>";
}

export function row({ id, title, description = "", descriptionId = "", descriptionLive = false, leading = "", trailing = "", extra = "", className = "", tag = "div" }) {
	const descriptionAttrs = (descriptionId ? ' id="' + e(descriptionId) + '"' : "") + (descriptionLive ? ' aria-live="polite"' : "");
	return "<" + tag + (id ? ' id="' + e(id) + '" data-settings-anchor' : "") + ' class="settings-row ' + e(className) + '">' +
		(leading ? '<span class="settings-row-leading">' + leading + "</span>" : "") +
		'<span class="settings-row-copy"><b>' + e(title) + "</b>" + (description ? "<small" + descriptionAttrs + ">" + e(description) + "</small>" : "") + extra + "</span>" +
		(trailing ? '<span class="settings-row-control">' + trailing + "</span>" : "") + "</" + tag + ">";
}

// Zeile, Schalter und Feld einer Einstellung aus dem Katalog: Name, Erklärung und Sprungziel kommen über
// die ID; `description` nur für Texte, die den aktuellen Zustand nennen.
export function item(id, options = {}) {
	const { label, description } = settingsItem(id);
	return row({ id, title: label, description, ...options });
}

export function itemToggle(id, inputId, checked, options = {}) {
	return item(id, { ...options, trailing: switchControl(inputId, settingsItem(id).label, checked) });
}

export function itemField(id, inputId, value, options = {}) {
	const { label, description } = settingsItem(id);
	return field(label, inputId, value, { anchor: id, description, ...options });
}

// Schalter aus dem Baukasten (.switch)
export function switchControl(id, label, checked, attrs = "") {
	return '<label class="switch"><input id="' + e(id) + '" type="checkbox"' + (checked ? " checked" : "") + (attrs ? " " + attrs : "") + ' aria-label="' + e(label) + '"><span aria-hidden="true"></span></label>';
}

// Schalter für Unterpunkte, die nicht im Katalog stehen (Controller, Beta-Funktionen)
export function toggle(id, title, description, checked, options = {}) {
	return row({ id: options.anchor, title, description, trailing: switchControl(id, title, checked, options.attrs || "") });
}

export function statusDot(tone) {
	return '<span class="status-dot is-' + e(tone || "idle") + '" aria-hidden="true"></span>';
}

// cls: "seg" = Segmentschalter aus ui.css; andere Klasse für eigene Darstellungen (z. B. Vorschaukarten)
export function segmented(id, options, current, label, cls = "seg") {
	return '<div id="' + e(id) + '" class="' + cls + '" role="group" aria-label="' + e(label) + '">' + options.map((option) =>
		'<button type="button"' + (option.id ? ' id="' + e(option.id) + '"' : "") + (option.data ? " " + option.data : "") + ' class="' + (option.value === current ? "active" : "") + '" aria-pressed="' + (option.value === current ? "true" : "false") + '">' + e(option.label) + "</button>"
	).join("") + "</div>";
}

// Eingabefeld mit Beschriftung links (breit) bzw. darüber (schmal).
// options.attrs: zusätzliche Attribute am Feld (z. B. data-provkey="…").
export function field(label, id, value, options = {}) {
	const tag = options.multiline ? "textarea" : "input";
	const attrs = [options.type && 'type="' + e(options.type) + '"', options.placeholder && 'placeholder="' + e(options.placeholder) + '"', options.autocomplete && 'autocomplete="' + e(options.autocomplete) + '"', options.explicit && "data-settings-explicit", options.attrs].filter(Boolean).join(" ");
	const control = tag === "textarea"
		? '<textarea id="' + e(id) + '" rows="' + (options.rows || 4) + '" ' + attrs + ">" + e(value) + "</textarea>"
		: '<input id="' + e(id) + '" value="' + e(value) + '" ' + attrs + ">";
	const anchor = options.anchor ? ' id="' + e(options.anchor) + '" data-settings-anchor' : "";
	return '<label class="settings-input-row' + (options.stacked ? " is-stacked" : "") + '"' + anchor + ' for="' + e(id) + '"><span><b>' + e(label) + "</b>" + (options.description ? "<small>" + e(options.description) + "</small>" : "") + "</span>" + control + "</label>";
}

// Ein Knopf im Baukasten-Stil (immer .btn-sm in den Einstellungen).
// variant: "" | "primary" | "danger" | "quiet"; data: rohe data-*-Attribute
export function button(label, { id = "", variant = "", icon: ic = "", data = "", disabled = false, hidden = false, live = false } = {}) {
	return '<button type="button"' + (id ? ' id="' + e(id) + '"' : "") + (data ? " " + data : "") + ' class="' + ("btn-sm " + variant).trim() + '"' + (hidden ? " hidden" : "") + (disabled ? " disabled" : "") + (live ? ' aria-live="polite"' : "") + ">" + (ic ? lead(ic) : "") + e(label) + "</button>";
}

// Knopfreihe; "spacer" schiebt die folgenden Knöpfe nach rechts
export function actions(buttons, className = "") {
	return '<div class="settings-actions ' + e(className) + '">' + buttons.filter(Boolean).map((b) => b === "spacer" ? '<span class="spacer"></span>' : button(b.label, b)).join("") + "</div>";
}

// Navigation zu einem anderen Bereich/Anker der Einstellungen
export function link(label, section, anchor = "") {
	return '<button type="button" class="link-btn" data-settings-go="' + e(section) + '"' + (anchor ? ' data-settings-anchor-target="' + e(anchor) + '"' : "") + ">" + e(label) + icon("chevron") + "</button>";
}

export function status(tone, title, description, action = "", options = {}) {
	return '<div class="settings-status"' + (options.id ? ' id="' + e(options.id) + '"' : "") + ">" + statusDot(tone) + '<span class="settings-row-copy"><b>' + e(title) + "</b>" + (description ? "<small" + (options.descriptionId ? ' id="' + e(options.descriptionId) + '"' : "") + ">" + e(description) + "</small>" : "") + (options.extra || "") + "</span>" + (action ? '<span class="settings-row-control"' + (options.actionsId ? ' id="' + e(options.actionsId) + '"' : "") + ">" + action + "</span>" : "") + "</div>";
}

// Fortschrittsbalken aus dem Baukasten (.progress); width in Prozent
export function progress(id, percent = 0, hidden = false) {
	return '<div class="progress settings-progress"' + (id ? ' id="' + e(id) + '"' : "") + (hidden ? " hidden" : "") + ' role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="' + Math.round(percent) + '"><span style="width:' + Math.max(0, Math.min(100, percent)).toFixed(1) + '%"></span></div>';
}

export function disclosure(title, summary, content, open = false, attrs = "") {
	return '<details class="settings-disclosure"' + (open ? " open" : "") + (attrs ? " " + attrs : "") + "><summary><span><b>" + e(title) + "</b>" + (summary ? "<small>" + e(summary) + "</small>" : "") + "</span>" + icon("chevron") + '</summary><div class="settings-disclosure-body">' + content + "</div></details>";
}

export function saveBar() {
	return '<div class="settings-savebar" data-settings-savebar hidden><span>Nicht gespeicherte Änderungen</span><div>' + button("Verwerfen", { id: "btnDiscardSettings", variant: "quiet" }) + button("Speichern", { id: "btnSaveSettings", variant: "primary" }) + "</div></div>";
}

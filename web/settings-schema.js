"use strict";

// Einstellungs-Katalog der PWA. Bereiche, Einträge, Texte, Suchwörter und Alias-Namen stehen für alle
// drei Versionen im Kern (core/impala-search/src/settings_catalog.rs); hier nur der Zugriff darauf.

import { CORE } from "./rust-core.js";

export const SETTINGS_LAST_SECTION_KEY = "impala67SettingsLastSection";
export const BREAK_REMINDER_KEY = "impala67BreakReminder";

const CATALOG = JSON.parse(CORE.settingsCatalog("web"));
export const SETTINGS_SECTIONS = CATALOG.sections;
const ITEMS_BY_ID = new Map(CATALOG.items.map((item) => [item.id, item]));
const SECTIONS_BY_ID = new Map(SETTINGS_SECTIONS.map((s) => [s.id, s]));

export const settingsSection = (id) => SECTIONS_BY_ID.get(id);
export const resolveSettingsSection = (name) => CORE.resolveSettingsSection(String(name || ""));

export function settingsItem(id) {
	const item = ITEMS_BY_ID.get(id);
	if (!item) throw new Error("Unbekannte Einstellung: " + id);
	return item;
}

export function searchSettings(query, limit = 8) {
	return JSON.parse(CORE.searchSettings(String(query || ""), limit)).map((id) => {
		const item = settingsItem(id);
		return { ...item, sectionLabel: settingsSection(item.section).label };
	});
}

export function valuesSnapshot(entries) {
	return JSON.stringify(entries.map(({ key, value }) => [key, String(value ?? "")]));
}

export function valuesAreDirty(initial, entries) {
	return initial !== valuesSnapshot(entries);
}

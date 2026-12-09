"use strict";

import { CORE } from "./rust-core.js";

export const SETTINGS_LAST_SECTION_KEY = "impala67SettingsLastSection";

export const SETTINGS_SECTIONS = [
	{ id: "overview", label: "Übersicht", icon: "home", description: "KI, Sync, Backup, Speicher und Version auf einen Blick" },
	{ id: "ai", label: "KI", icon: "sparkles", description: "Modell, Anbieter und lokale KI" },
	{ id: "appearance", label: "Darstellung", icon: "appearance", description: "Design, Lesbarkeit und Startseite" },
	{ id: "learning", label: "Lernen", icon: "graduation", description: "Lernverhalten, Pausen und Controller" },
	{ id: "sync", label: "Sync & Backup", icon: "sync", description: "Live-Sync, Google Drive und Backups" },
	{ id: "app", label: "App & Speicher", icon: "gear", description: "Speicher und Updates" },
];

export const BREAK_REMINDER_KEY = "impala67BreakReminder";

// Katalog und Suche liegen im Rust-Kern (impala_search::settings_catalog) und gelten für alle Versionen.
export const SETTINGS_ITEMS = JSON.parse(CORE.settingsCatalog("web"));

const ITEMS_BY_ID = new Map(SETTINGS_ITEMS.map((item) => [item.id, item]));
const SECTIONS_BY_ID = new Map(SETTINGS_SECTIONS.map((s) => [s.id, s]));

export const resolveSettingsSection = (section) => CORE.resolveSettingsSection(String(section || ""));

export function searchSettings(query, limit = 8) {
	return JSON.parse(CORE.searchSettingsCatalog(String(query || ""), limit, "web"))
		.map((hit) => {
			const item = ITEMS_BY_ID.get(hit.id);
			if (!item) return null;
			return { ...item, sectionLabel: SECTIONS_BY_ID.get(item.section)?.label || item.section, score: hit.score };
		})
		.filter(Boolean);
}

export function valuesSnapshot(entries) {
	return JSON.stringify(entries.map(({ key, value }) => [key, String(value ?? "")]));
}

export function valuesAreDirty(initial, entries) {
	return initial !== valuesSnapshot(entries);
}

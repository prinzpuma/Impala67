"use strict";

import { CORE } from "./rust-core.js";

export const SETTINGS_LAST_SECTION_KEY = "impala67SettingsLastSection";

export const SETTINGS_SECTIONS = [
	{ id: "overview", label: "Übersicht", icon: "home", description: "KI, Sync, Backup, Speicher und Version auf einen Blick" },
	{ id: "ai", label: "KI", icon: "sparkles", description: "Modell, Anbieter und lokale KI" },
	{ id: "appearance", label: "Darstellung", icon: "appearance", description: "Design, Lesbarkeit und Startseite" },
	{ id: "learning", label: "Lernen", icon: "graduation", description: "Lernverhalten, Pausen und Controller" },
	{ id: "sync", label: "Sync & Backup", icon: "sync", description: "Live-Sync, Google Drive und Backups" },
	{ id: "app", label: "App & Speicher", icon: "gear", description: "Speicher, Updates und Experimente" },
];

// Frühere Bereichs-IDs und Kurzformen führen weiter an die passende Stelle.
export const SETTINGS_ALIASES = Object.freeze({
	ki: "ai", look: "appearance", home: "appearance", general: "appearance",
	notion: "sync", cloudflare: "sync", drive: "sync", backup: "sync",
	data: "app", update: "app", storage: "app",
	devices: "learning", controller: "learning", experimente: "learning", pause: "learning", lernzeit: "learning",
});

export const BREAK_REMINDER_KEY = "impala67BreakReminder";

// Das Schema ist zugleich Informationsarchitektur und Suchindex. Renderer lesen
// dieselben IDs, Titel und Beschreibungen; dadurch driften Navigation und Inhalt nicht auseinander.
export const SETTINGS_ITEMS = [
	{ id: "overview-status", section: "overview", group: "Status", label: "App-Status", description: "KI, Sync, Backup, Speicher und Version auf einen Blick", keywords: "zustand start dashboard diagnose" },
	{ id: "theme", section: "appearance", group: "Design", label: "Erscheinungsbild", description: "System, Hell oder Dunkel", keywords: "theme modus mode dark light gerätemodus" },
	{ id: "accent", section: "appearance", group: "Design", label: "Akzentfarbe", description: "Farbe für aktive Elemente", keywords: "blau violett grün orange farbe" },
	{ id: "density", section: "appearance", group: "Design", label: "Darstellungsdichte", description: "Kompakt oder komfortabel", keywords: "abstand platz layout" },
	{ id: "font-size", section: "appearance", group: "Lesbarkeit", label: "Schriftgröße", description: "Klein, normal oder groß", keywords: "text schrift lesbar zoom" },
	{ id: "motion", section: "appearance", group: "Lesbarkeit", label: "Performance-Modus", description: "Für ältere Geräte: ohne Animationen, Milchglas-Effekte und Scan-Texterkennung", keywords: "bewegung reduzieren animation motion barrierefreiheit langsam scan erkennung speicher" },
	{ id: "tabs-position", section: "appearance", group: "Oberfläche", label: "Tab-Anordnung", description: "Horizontale Leiste oben oder vertikale Tabs in der Seitenleiste", keywords: "tabs leiste vertikal horizontal seitenleiste navigation anordnung" },
	{ id: "home-name", section: "appearance", group: "Startseite", label: "Begrüßungsname", description: "Name in der Begrüßung auf der Startseite", keywords: "anzeigename profil startseite home" },
	{ id: "home-article", section: "appearance", group: "Startseite", label: "Tagesartikel", description: "KI-Zusammenfassung deiner Notizen auf der Startseite", keywords: "artikel zusammenfassung ki startseite home täglich" },
	{ id: "start-library", section: "appearance", group: "Oberfläche", label: "In der Heft-Bibliothek starten", description: "Beim Start das Regal statt der zuletzt offenen Seite zeigen", keywords: "start startansicht bibliothek regal hefte öffnen" },
	{ id: "related-pages", section: "appearance", group: "Oberfläche", label: "Verwandte Seiten", description: "Inhaltlich ähnliche Seiten unter jeder Notiz", keywords: "ähnlich verwandt vorschläge embedding notiz verknüpfung" },
	{ id: "home-topics", section: "appearance", group: "Startseite", label: "Themen für den Tagesartikel", description: "Themen, über die der Tagesartikel schreibt", keywords: "artikel themen fächer startseite" },
	{ id: "ai-models", section: "ai", group: "Modell", label: "Chat-Modell", description: "Modell suchen, wählen und als Favorit anheften", keywords: "llm modell provider quelle favorit stern status erreichbar online offline" },
	{ id: "ai-sources", section: "ai", group: "Anbieter", label: "KI-Anbieter", description: "Impala AI, Gemini, OpenAI, LM Studio und eigene Endpunkte", keywords: "api key schlüssel token url endpoint anbieter quelle zugang verbindung testen" },
	{ id: "ai-embedding", section: "ai", group: "Lokale KI", label: "Semantische Suche", description: "Lokales Modell für die Suche nach Bedeutung", keywords: "rag vektor suche bekko embedding offline" },
	{ id: "ai-tools", section: "ai", group: "Verhalten", label: "App-Werkzeuge erlauben", description: "Die KI darf Notizen suchen, lesen und ändern", keywords: "werkzeuge tools funktionen mitsenden" },
	{ id: "ai-instructions", section: "ai", group: "Verhalten", label: "Eigene Anweisungen", description: "Tonfall und dauerhafte Vorgaben", keywords: "prompt system text" },
	{ id: "learning-options", section: "learning", group: "Lernverhalten", label: "Lernverhalten", description: "Overlearning, Selbsteinschätzung und Lernanalyse", keywords: "karten telemetrie sicherheit confidence statistik" },
	{ id: "break-reminder", section: "learning", group: "Lernverhalten", label: "Pausen-Erinnerung", description: "Erinnert nach 40 Minuten Lernen an eine kurze Pause", keywords: "pause karten lernzeit timer 40 min break reminder" },
	{ id: "learning-beta", section: "learning", group: "Beta-Lernfunktionen", label: "Beta-Lernfunktionen", description: "Optionale KI-gestützte Lernmodi", keywords: "experimente feynman fehler hinweise multiple choice" },
	{ id: "controller-status", section: "learning", group: "Controller", label: "Mit Controller lernen", description: "Gamepad verbinden, Tastenhinweise und Vibration", keywords: "gamepad pad xbox playstation stadia controller" },
	{ id: "controller-map", section: "learning", group: "Controller", label: "Tastenbelegung", description: "Aktionen an Controller-Tasten binden", keywords: "mapping anlernen taste button gamepad" },
	{ id: "controller-advanced", section: "learning", group: "Controller", label: "Deadzone & HID", description: "Rohe Achsen und nicht standardisierte Controller", keywords: "hid achse trigger deadzone technisch gamepad" },
	{ id: "cf-sync", section: "sync", group: "Cloudflare Live-Sync", label: "Cloudflare Live-Sync", description: "Echtzeit-Synchronisierung mit Ende-zu-Ende-Verschlüsselung", keywords: "cloudflare echtzeit sync websocket live server speicher quota e2ee koppeln qr" },
	{ id: "drive", section: "sync", group: "Google Drive", label: "Google Drive", description: "Backup und Sync über den privaten App-Speicher", keywords: "google login konto cloud verbinden" },
	{ id: "drive-automation", section: "sync", group: "Google Drive", label: "Automatische Synchronisierung", description: "Intervall und Sync nach Änderungen festlegen", keywords: "automatisch intervall minuten häufigkeit jede änderung" },
	{ id: "token-sync", section: "sync", group: "Privatsphäre", label: "KI-Schlüssel mitsynchronisieren", description: "API-Schlüssel lokal behalten oder auf eigene Geräte übertragen", keywords: "secrets api schlüssel tokens privat sicherheit datenschutz drive cloudflare" },
	{ id: "sync-advanced", section: "sync", group: "Erweitert", label: "Google Client-ID", description: "OAuth-Webclient für Google Drive", keywords: "oauth client id technisch verbindungsdetails" },
	{ id: "backup", section: "sync", group: "Backup", label: "Backup & Wiederherstellung", description: "Event-Log und Dateien exportieren oder importieren", keywords: "json sichern wiederherstellen import export" },
	{ id: "data-export", section: "sync", group: "Backup", label: "Weitere Exporte", description: "Lerndaten und Markdown-Workspace exportieren", keywords: "telemetrie zip markdown rohdatei" },
	{ id: "storage", section: "app", group: "Speicher", label: "Lokaler Speicher", description: "Verwendeten Gerätespeicher anzeigen", keywords: "indexeddb quota größe" },
	{ id: "updates", section: "app", group: "App", label: "App-Updates", description: "Version prüfen und Update installieren", keywords: "pwa version neu laden cache" },
	{ id: "beta-ui", section: "app", group: "Experimente", label: "Beta-Design", description: "Neues Aussehen zum Ausprobieren: Leseschrift, warme Papierfarben, Komfortabel rund und Kompakt eckig", keywords: "beta ui design modern experimentell oberfläche layout aussehen papier farben leseschrift serif rund eckig pillen tabs reiter kopfzeile" },
	{ id: "danger-zone", section: "app", group: "Gefahrenzone", label: "Lokale Seiten löschen", description: "Alle lokalen Seiten unwiderruflich entfernen", keywords: "reset löschen zurücksetzen" },
	{ id: "danger-chats", section: "app", group: "Gefahrenzone", label: "Alle Chats löschen", description: "Gespeicherte Chats auf diesem und synchronisierten Geräten entfernen", keywords: "chat verlauf unterhaltung löschen zurücksetzen" },
	{ id: "danger-cards", section: "app", group: "Gefahrenzone", label: "Alle Karteikarten löschen", description: "Alle Karteikarten, Stapel und Lernfortschritte entfernen", keywords: "karteikarten anki karten stapel deck löschen zurücksetzen" },
	{ id: "performance-profiler", section: "app", group: "Für Entwickler", label: "Performance-Profiler", description: "Hänger, App- und KI-Fehler lokal protokollieren", keywords: "langsam hänger profiler long task diagnose ruckeln fehler ki debug protokoll entwickler" },
	{ id: "mcp-bridge", section: "app", group: "Für Entwickler", label: "MCP-Live-Bridge", description: "App mit einem KI-Assistenten auf diesem Rechner verbinden", keywords: "mcp claude agent bridge websocket entwickler live" },
];

const ITEMS_BY_ID = new Map(SETTINGS_ITEMS.map((item) => [item.id, item]));
const SECTIONS_BY_ID = new Map(SETTINGS_SECTIONS.map((s) => [s.id, s]));

export function resolveSettingsSection(section) {
	const id = CORE.normalizeSettingsText(String(section || "")).replace(/ /g, "");
	const resolved = SETTINGS_ALIASES[id] || id;
	return SECTIONS_BY_ID.has(resolved) ? resolved : "overview";
}

export function searchSettings(query, limit = 8) {
	const hits = JSON.parse(CORE.searchSettingsCatalog(String(query || ""), limit, undefined));
	return hits
		.map((hit) => {
			const item = ITEMS_BY_ID.get(hit.id);
			if (!item) return null;
			const section = SECTIONS_BY_ID.get(item.section);
			return { ...item, sectionLabel: section?.label || item.section, score: hit.score };
		})
		.filter(Boolean);
}

export function valuesSnapshot(entries) {
	return JSON.stringify(entries.map(({ key, value }) => [key, String(value ?? "")]));
}

export function valuesAreDirty(initial, entries) {
	return initial !== valuesSnapshot(entries);
}

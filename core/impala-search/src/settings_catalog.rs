//! Der eine Katalog der Einstellungen für PWA, Android und iPad: Bereiche, Einträge, Reihenfolge,
//! Namen, Erklärtexte, Suchwörter und auf welcher Plattform es sie gibt. Navigation, Zeilen und Suche
//! der drei Oberflächen lesen von hier; Bedienelemente, Symbole und Zustände bleiben in den Apps.

use crate::settings::SettingsPlatform;

const WEB: u8 = SettingsPlatform::Web.bit();
const ANDROID: u8 = SettingsPlatform::Android.bit();
const IOS: u8 = SettingsPlatform::Ios.bit();
const ALL: u8 = WEB | ANDROID | IOS;

/// Ein Bereich der Einstellungen (Eintrag in der Navigation und Kopf der Seite).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct SettingsSection {
    pub id: &'static str,
    pub label: &'static str,
    /// Name des Symbols in `web/icons.svg`.
    pub icon: &'static str,
    pub description: &'static str,
    #[serde(skip)]
    pub(crate) platforms: u8,
}

/// Eine Einstellung: Zeile auf der Seite und Treffer der Suche.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct SettingsItem {
    pub id: &'static str,
    pub section: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    #[serde(skip)]
    pub(crate) keywords: &'static str,
    #[serde(skip)]
    pub(crate) platforms: u8,
}

const fn section(
    id: &'static str,
    label: &'static str,
    icon: &'static str,
    description: &'static str,
    platforms: u8,
) -> SettingsSection {
    SettingsSection { id, label, icon, description, platforms }
}

const fn item(
    path: (&'static str, &'static str, &'static str),
    label: &'static str,
    description: &'static str,
    keywords: &'static str,
    platforms: u8,
) -> SettingsItem {
    SettingsItem { section: path.0, group: path.1, id: path.2, label, description, keywords, platforms }
}

pub(crate) static SECTIONS: &[SettingsSection] = &[
    section("general", "Allgemein", "sliders", "Start und Notizen", ALL),
    section("appearance", "Darstellung", "palette", "Farben und Layout", ALL),
    section("ai", "KI", "sparkles", "Modell, Quellen und lokale KI", ALL),
    section("learning", "Lernen", "graduation", "Pausen, Analyse und Lernhilfen", ALL),
    section("sync", "Sync & Backup", "sync", "Geräte synchron halten und Daten sichern", ALL),
    section("app", "App", "gear", "Speicher, Version und Löschen", ALL),
];

/// Frühere Bereichs-IDs und Kurzformen (normalisiert) führen weiter an die passende Stelle.
pub(crate) static ALIASES: &[(&str, &str)] = &[
    ("ki", "ai"),
    ("look", "appearance"),
    ("home", "general"),
    ("start", "general"),
    ("allgemein", "general"),
    ("overview", "general"),
    ("shortcuts", "app"),
    ("tastenkurzel", "app"),
    ("keys", "app"),
    ("kurzbefehle", "app"),
    ("notion", "sync"),
    ("cloudflare", "sync"),
    ("drive", "sync"),
    ("backup", "sync"),
    ("data", "app"),
    ("update", "app"),
    ("storage", "app"),
    ("devices", "learning"),
    ("controller", "learning"),
    ("experimente", "learning"),
    ("pause", "learning"),
    ("lernzeit", "learning"),
];

/// Reihenfolge = Reihenfolge auf den Seiten.
#[rustfmt::skip]
pub(crate) static ITEMS: &[SettingsItem] = &[
    item(("general", "Start", "start-library"), "Mit der Heft-Bibliothek starten", "Statt der zuletzt offenen Seite – nur auf diesem Gerät", "startansicht regal hefte öffnen", ALL),
    item(("general", "Start", "home-name"), "Dein Name", "Für die Begrüßung; auch der Betreiber des Sync-Servers sieht ihn", "begrüßungsname anzeigename profil home startseite", ALL),
    item(("general", "Start", "home-article"), "Tagesartikel", "Die KI fasst deine Notizen einmal am Tag zusammen", "zusammenfassung home startseite täglich", ALL),
    item(("general", "Start", "home-topics"), "Themen für den Tagesartikel", "Mit Komma getrennt; leer: deine aktiven Fächer", "artikel fächer home startseite", ALL),
    item(("general", "Notizen", "related-pages"), "Verwandte Seiten", "Ähnliche Notizen unter jeder Seite (braucht die lokale KI)", "vorschläge embedding verknüpfung", ALL),

    item(("appearance", "Farben", "theme"), "Erscheinungsbild", "", "theme modus mode dark light hell dunkel system design", ALL),
    item(("appearance", "Farben", "dark-style"), "Dunkel-Stil", "", "dark graphit oled schiefer charcoal farbe palette", ALL),
    item(("appearance", "Farben", "accent"), "Akzentfarbe", "", "blau violett grün orange farbe", ALL),
    item(("appearance", "Layout", "density"), "Dichte", "Kompakt zeigt mehr auf einmal", "darstellungsdichte komfortabel abstand platz", ALL),
    item(("appearance", "Layout", "font-size"), "Schriftgröße", "", "text klein normal groß lesbar zoom", ALL),
    item(("appearance", "Layout", "tabs-position"), "Tabs", "Oben als Kopfzeile oder Reiter, oder in der Seitenleiste", "tab-anordnung tab-stil vertikal horizontal navigation oben karteikarte", ALL),
    item(("appearance", "Layout", "fullscreen"), "Vollbild", "Blendet die Systemleiste aus", "statusleiste navigationsleiste uhrzeit akku ausblenden", ANDROID | IOS),
    item(("appearance", "Layout", "motion"), "Weniger Effekte", "Für ältere Geräte: ohne Animationen, Milchglas und Texterkennung im Hintergrund", "performance-modus reduzieren animation motion bewegung barrierefreiheit langsam scan handschrift", ALL),

    item(("ai", "Modell", "ai-models"), "Chat-Modell", "Modell suchen und wählen", "llm provider favorit stern status erreichbar online offline", ALL),
    item(("ai", "Quellen", "ai-sources"), "KI-Quellen", "Impala AI, Gemini, OpenAI, LM Studio und eigene Endpunkte", "api key schlüssel token url endpoint anbieter zugang verbindung testen", ALL),
    item(("ai", "Quellen", "token-sync"), "Schlüssel mitsynchronisieren", "Verschlüsselt auf deine eigenen Geräte; aus: nur auf diesem Gerät", "ki-schlüssel api secrets tokens sicherheit datenschutz privatsphäre drive cloudflare", WEB),
    item(("ai", "Verhalten", "ai-instructions"), "Eigene Anweisungen", "Tonfall, Fach und Vorlieben – gilt für jeden Chat", "prompt system text vorgaben", ALL),
    item(("ai", "Verhalten", "ai-tools"), "Zugriff auf Notizen", "Die KI darf Notizen suchen, lesen und auf Wunsch ändern", "app-werkzeuge erlauben tools funktionen mitsenden", ALL),
    item(("ai", "Lokale KI", "ai-embedding"), "Semantische Suche", "Findet Notizen nach Bedeutung statt nur nach Wörtern", "rag vektor bekko embedding offline modell", ALL),

    item(("learning", "Beim Lernen", "break-reminder"), "Pausen-Erinnerung", "Nach 40 Minuten Lernen", "karten lernzeit timer 40 min break reminder", ALL),
    item(("learning", "Beim Lernen", "week-goal"), "Wochenziel", "Lernzeit pro Woche – nur auf diesem Gerät", "stunden ziel", ANDROID | IOS),
    item(("learning", "Beim Lernen", "telemetry"), "Lernanalyse", "Zeichnet Lernzeiten und Bewertungen für die Statistik auf – nur auf deinen Geräten", "telemetrie aufzeichnen karten daten privatsphäre", ALL),
    item(("learning", "Beta-Lernfunktionen", "learning-beta"), "Beta-Lernfunktionen", "Optionale KI-gestützte Lernmodi", "experimente feynman fehler hinweise multiple choice", WEB),
    item(("learning", "Controller", "controller-status"), "Mit Controller lernen", "Gamepad, Tastenbelegung und Vibration", "pad xbox playstation stadia mapping anlernen taste button deadzone hid achse trigger", WEB | IOS),

    item(("sync", "Cloudflare Live-Sync", "cf-sync"), "Cloudflare Live-Sync", "Hält deine Geräte live synchron, Ende-zu-Ende-verschlüsselt", "websocket server speicher quota e2ee koppeln qr echtzeit", ALL),
    item(("sync", "Google Drive", "drive"), "Google Drive", "Backup im privaten App-Speicher", "login konto cloud verbinden", ALL),
    item(("sync", "Google Drive", "drive-mode"), "Drive-Modus", "Nur sichern oder auch Änderungen anderer Geräte holen", "synchronisieren", ALL),
    item(("sync", "Google Drive", "drive-automation"), "Automatisch sichern", "Solange die App geöffnet ist", "intervall minuten häufigkeit synchronisierung nach jeder änderung sofort", ALL),
    item(("sync", "Google Drive", "drive-restore"), "Aus Drive wiederherstellen", "Holt, was diesem Gerät fehlt. Löscht nichts.", "google laden backup", ALL),
    item(("sync", "Google Drive", "sync-advanced"), "Google Client-ID", "OAuth-Webclient für Google Drive", "technisch verbindungsdetails erweitert", WEB),
    item(("sync", "Dateien", "backup"), "Vollständiges Backup", "Alles in einer Datei; beim Import wird zusammengeführt", "sichern wiederherstellen export json event-log", ALL),
    item(("sync", "Dateien", "export-markdown"), "Als Markdown exportieren", "Notizen eines Arbeitsbereichs", "zip workspace bereich", ALL),

    item(("app", "Speicher & Version", "storage"), "Belegter Speicher", "Datenbank, Hefte, PDFs und Offline-Daten", "speicher-kontrolle aufräumen bereinigen platz indexeddb quota größe", ALL),
    item(("app", "Speicher & Version", "updates"), "Version", "Installierte Version und Updates", "app-version pwa apk neu laden cache aktualisieren", ALL),
    item(("app", "Speicher & Version", "scanner"), "Impala-Scanner", "Mit Auto-Scan, Ecken und Filtern; aus: Google-Scanner", "scannen kamera dokument foto", ANDROID),
    item(("app", "Tastenkürzel", "shortcuts"), "Tastenkürzel", "Alle Kürzel zum Nachschlagen", "tastatur shortcut hotkey strg alt kurzbefehl", WEB),
    item(("app", "Für Entwickler", "performance-profiler"), "Performance-Profiler", "Protokolliert Hänger und Fehler lokal – nie Inhalte oder Zugangsdaten", "langsam ruckeln long task diagnose ki debug", ALL),
    item(("app", "Für Entwickler", "mcp-bridge"), "MCP-Live-Bridge", "App mit einem KI-Assistenten im eigenen Netz verbinden", "claude agent websocket", WEB | IOS),
    item(("app", "Für Entwickler", "export-learning"), "Lerndaten exportieren", "Lernanalyse als JSON", "telemetrie rohdatei", ALL),
    item(("app", "Daten löschen", "danger-zone"), "Alle lokalen Seiten löschen", "Einstellungen, API-Schlüssel, Chats und Karteikarten bleiben erhalten", "gefahrenzone reset zurücksetzen", ALL),
    item(("app", "Daten löschen", "danger-chats"), "Alle Chats löschen", "Auch auf synchronisierten Geräten", "gefahrenzone verlauf unterhaltung zurücksetzen", ALL),
    item(("app", "Daten löschen", "danger-cards"), "Alle Karteikarten löschen", "Samt Stapeln und Lernfortschritt, auch auf synchronisierten Geräten", "gefahrenzone anki deck zurücksetzen", ALL),
];

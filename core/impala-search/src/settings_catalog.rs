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
    section("overview", "Übersicht", "home", "Alles Wichtige auf einen Blick", ALL),
    section("general", "Allgemein", "sliders", "Start, Startseite und Notizen", ALL),
    section("appearance", "Darstellung", "palette", "Farben, Layout und Bewegung", ALL),
    section("ai", "KI", "sparkles", "Modell, Quellen und lokale KI", ALL),
    section("learning", "Lernen", "graduation", "Karten abfragen, Pausen und Lernhilfen", ALL),
    section("sync", "Sync & Backup", "sync", "Geräte synchron halten und Daten sichern", ALL),
    section("shortcuts", "Tastenkürzel", "keyboard", "Alle Tastenkürzel zum Nachschlagen", WEB),
    section("app", "App & Speicher", "gear", "Speicher, Version und Löschen", ALL),
];

/// Frühere Bereichs-IDs und Kurzformen (normalisiert) führen weiter an die passende Stelle.
pub(crate) static ALIASES: &[(&str, &str)] = &[
    ("ki", "ai"),
    ("look", "appearance"),
    ("home", "general"),
    ("start", "general"),
    ("allgemein", "general"),
    ("tastenkurzel", "shortcuts"),
    ("keys", "shortcuts"),
    ("kurzbefehle", "shortcuts"),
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
    item(("overview", "Status", "overview-status"), "App-Status", "KI, Sync, Backup, Speicher und Version auf einen Blick", "zustand start dashboard diagnose", ALL),

    item(("general", "Beim Start", "start-library"), "In der Heft-Bibliothek starten", "Zeigt beim Start das Regal statt der zuletzt offenen Seite – nur auf diesem Gerät", "startansicht bibliothek regal hefte öffnen", ALL),
    item(("general", "Startseite", "home-name"), "Begrüßungsname", "Name in der Begrüßung auf der Startseite. Auch der Betreiber des Sync-Servers sieht ihn.", "anzeigename profil home", ALL),
    item(("general", "Startseite", "home-article"), "Tagesartikel", "Die KI fasst deine Notizen einmal am Tag als kurzen Artikel zusammen", "zusammenfassung home täglich", ALL),
    item(("general", "Startseite", "home-topics"), "Themen für den Tagesartikel", "Kommagetrennt, wechseln täglich. Leer = eines deiner aktiven Fächer", "artikel themen fächer home", ALL),
    item(("general", "Notizen", "related-pages"), "Verwandte Seiten", "Bis zu drei inhaltlich ähnliche Seiten unter jeder Notiz (braucht die lokale KI)", "verwandt vorschläge embedding verknüpfung", ALL),

    item(("appearance", "Design", "theme"), "Erscheinungsbild", "System folgt automatisch deinem Gerät", "theme modus mode dark light hell dunkel design", ALL),
    item(("appearance", "Design", "dark-style"), "Dunkel-Stil", "Farbpalette für den dunklen Modus", "dark graphit oled schiefer charcoal farbe", ALL),
    item(("appearance", "Design", "accent"), "Akzentfarbe", "Für Auswahl, Fokus und wichtige Aktionen", "blau violett grün orange farbe", ALL),
    item(("appearance", "Layout", "density"), "Darstellungsdichte", "Kompakt zeigt mehr auf einmal", "komfortabel abstand platz", ALL),
    item(("appearance", "Layout", "font-size"), "Schriftgröße", "Gilt in der ganzen App", "text klein normal groß lesbar zoom", ALL),
    item(("appearance", "Layout", "tabs-position"), "Tab-Anordnung", "Leiste über dem Inhalt oder senkrecht in der Seitenleiste", "tabs vertikal horizontal navigation oben", ALL),
    item(("appearance", "Layout", "tab-style"), "Tab-Stil", "Erste Zeile im Inhalt oder Reiter, die am Inhalt hängen (Komfortabel, Tabs oben)", "tabs kopfzeile karteikarte aussehen", ALL),
    item(("appearance", "Layout", "fullscreen"), "Vollbild", "Blendet die Systemleiste aus – mehr Platz für Notizen", "statusleiste navigationsleiste uhrzeit akku ausblenden", ANDROID | IOS),
    item(("appearance", "Bewegung", "motion"), "Performance-Modus", "Für ältere Geräte: ohne Animationen, Milchglas-Effekte und Texterkennung im Hintergrund", "reduzieren animation motion barrierefreiheit langsam scan handschrift", ALL),
    item(("appearance", "Bewegung", "haptics"), "Haptisches Feedback", "Kurze Vibration bei Aktionen, Werkzeugwechsel und Bewertungen", "haptik touch motor", ANDROID | IOS),

    item(("ai", "Modell", "ai-models"), "Chat-Modell", "Modell suchen und wählen", "llm provider favorit stern status erreichbar online offline", ALL),
    item(("ai", "Quellen", "ai-sources"), "KI-Quellen", "Impala AI, Gemini, OpenAI, LM Studio und eigene Endpunkte", "api key schlüssel token url endpoint anbieter zugang verbindung testen", ALL),
    item(("ai", "Verhalten", "ai-tools"), "App-Werkzeuge erlauben", "Die KI darf Notizen suchen, lesen und auf Wunsch ändern", "tools funktionen mitsenden", ALL),
    item(("ai", "Verhalten", "ai-thinking"), "Gedankengang anzeigen", "Zeigt, wie Modelle mit Denkaufwand zur Antwort kommen", "denkaufwand thinking reasoning", IOS),
    item(("ai", "Verhalten", "ai-instructions"), "Eigene Anweisungen", "Tonfall, Fach und dauerhafte Vorlieben – gilt für jeden Chat", "prompt system text vorgaben", ALL),
    item(("ai", "Lokale KI", "ai-embedding"), "Semantische Suche", "Findet Notizen nach Bedeutung statt nur nach Wörtern", "rag vektor bekko embedding offline modell", ALL),

    item(("learning", "Lernverhalten", "overlearn"), "Overlearning-Sperre", "Verhindert sofortiges Wiederholen frisch bewerteter Karten", "overlearning karten", ALL),
    item(("learning", "Lernverhalten", "confidence"), "Selbsteinschätzung abfragen", "Aus: Die App schätzt deine Sicherheit aus der Antwortzeit", "confidence karten bewerten", ALL),
    item(("learning", "Lernverhalten", "telemetry"), "Lernanalyse aufzeichnen", "Lernzeiten und Bewertungen für die Statistik – nur auf deinen eigenen Geräten", "telemetrie karten daten", ALL),
    item(("learning", "Lernverhalten", "break-reminder"), "Pausen-Erinnerung", "Erinnert nach 40 Minuten Lernen an eine kurze Pause", "karten lernzeit timer 40 min break reminder", ALL),
    item(("learning", "Lernverhalten", "week-goal"), "Wochenziel", "Lernzeit pro Woche – nur auf diesem Gerät", "stunden ziel", ANDROID | IOS),
    item(("learning", "Beta-Lernfunktionen", "learning-beta"), "Beta-Lernfunktionen", "Optionale KI-gestützte Lernmodi", "experimente feynman fehler hinweise multiple choice", WEB),
    item(("learning", "Controller", "controller-status"), "Mit Controller lernen", "Gamepad, Tastenhinweise, Vibration und Tastenbelegung", "pad xbox playstation stadia", WEB | IOS),
    item(("learning", "Controller", "controller-map"), "Tastenbelegung", "Aktionen an Controller-Tasten binden", "mapping anlernen taste button gamepad", WEB),
    item(("learning", "Controller", "controller-advanced"), "Deadzone & HID", "Rohe Achsen und nicht standardisierte Controller", "achse trigger technisch gamepad", WEB),

    item(("sync", "Cloudflare Live-Sync", "cf-sync"), "Cloudflare Live-Sync", "Echtzeit-Synchronisierung mit Ende-zu-Ende-Verschlüsselung", "websocket server speicher quota e2ee koppeln qr", ALL),
    item(("sync", "Google Drive", "drive"), "Google Drive", "Backup und Sync über den privaten App-Speicher", "login konto cloud verbinden", ALL),
    item(("sync", "Google Drive", "drive-mode"), "Drive-Modus", "Nur sichern oder auch Änderungen anderer Geräte holen", "synchronisieren", ALL),
    item(("sync", "Google Drive", "drive-automation"), "Intervall", "Holt und sichert Daten regelmäßig, solange die App geöffnet ist", "automatisch minuten häufigkeit synchronisierung", ALL),
    item(("sync", "Google Drive", "drive-after-change"), "Nach jeder Änderung sichern", "Zusätzlich zum Intervall, kurz gebündelt", "automatisch sofort", ALL),
    item(("sync", "Privatsphäre", "token-sync"), "KI-Schlüssel mitsynchronisieren", "API-Schlüssel verschlüsselt auf deine eigenen Geräte übertragen; aus: nur auf diesem Gerät", "secrets tokens sicherheit datenschutz drive cloudflare", WEB | IOS),
    item(("sync", "Backup", "backup"), "Vollständiges Backup", "Alles als JSON-Datei; Importe werden konfliktfrei zusammengeführt", "sichern wiederherstellen export event-log", ALL),
    item(("sync", "Backup", "drive-restore"), "Aus Drive wiederherstellen", "Holt aus dem Drive-Backup, was diesem Gerät fehlt. Löscht nichts.", "google laden", ALL),
    item(("sync", "Backup", "export-learning"), "Lerndaten exportieren", "Lernanalyse als JSON", "telemetrie rohdatei", ALL),
    item(("sync", "Backup", "export-markdown"), "Bereich als Markdown", "Notizen eines Arbeitsbereichs exportieren", "zip workspace", ALL),
    item(("sync", "Erweitert", "sync-advanced"), "Google Client-ID", "OAuth-Webclient für Google Drive", "technisch verbindungsdetails", WEB | IOS),

    item(("shortcuts", "Tastenkürzel", "shortcuts"), "Tastenkürzel", "Alle Tastenkürzel zum Nachschlagen", "tastatur shortcut hotkey strg alt kurzbefehl", WEB),

    item(("app", "Lokaler Speicher", "storage"), "Belegter Speicher", "Datenbank, Hefte, PDFs und Offline-Daten", "indexeddb quota größe", ALL),
    item(("app", "Lokaler Speicher", "storage-check"), "Speicher-Kontrolle", "Nicht mehr Gebrauchtes finden und aufräumen", "bereinigen platz", ALL),
    item(("app", "App", "updates"), "App-Version", "Installierte Version und Updates", "pwa apk neu laden cache aktualisieren", ALL),
    item(("app", "App", "scanner"), "Impala-Scanner", "Eigener Scanner mit Auto-Scan, Ecken und Filtern; aus: Google-Scanner", "scannen kamera dokument foto", ANDROID),
    item(("app", "Für Entwickler", "performance-profiler"), "Performance-Profiler", "Protokolliert Hänger und Fehler lokal – nie Inhalte oder Zugangsdaten", "langsam ruckeln long task diagnose ki debug", ALL),
    item(("app", "Für Entwickler", "mcp-bridge"), "MCP-Live-Bridge", "App mit einem KI-Assistenten im eigenen Netz verbinden", "claude agent websocket", WEB | IOS),
    item(("app", "Gefahrenzone", "danger-zone"), "Alle lokalen Seiten löschen", "Einstellungen, API-Schlüssel, Chats und Karteikarten bleiben erhalten", "reset zurücksetzen", ALL),
    item(("app", "Gefahrenzone", "danger-chats"), "Alle Chats löschen", "Auch auf synchronisierten Geräten", "verlauf unterhaltung zurücksetzen", ALL),
    item(("app", "Gefahrenzone", "danger-cards"), "Alle Karteikarten löschen", "Samt Stapeln und Lernfortschritt, auch auf synchronisierten Geräten", "anki deck zurücksetzen", ALL),
];

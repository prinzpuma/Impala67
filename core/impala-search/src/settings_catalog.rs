//! Einstellungs-Katalog für alle Versionen (früher `SETTINGS_ITEMS` in `web/settings-schema.js` und je eine
//! Kopie in iPad und Android). Er ist zugleich Informationsarchitektur und Suchindex: Die Apps zeigen dieselben
//! Titel und Beschreibungen, die die Suche durchsucht.

/// Version, in der es eine Einstellung gibt (Bitmaske).
pub const WEB: u8 = 1;
pub const ANDROID: u8 = 2;
pub const IOS: u8 = 4;
const NATIVE: u8 = ANDROID | IOS;
const ALL: u8 = WEB | NATIVE;

/// Ein Eintrag der Einstellungen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct SettingsItem {
    pub id: &'static str,
    pub section: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub keywords: &'static str,
    #[serde(skip)]
    pub platforms: u8,
}

/// Bereichs-IDs und ihre Namen (`SETTINGS_SECTIONS`); der Name gehört zum Suchtext jedes Eintrags.
pub(crate) const SECTION_LABELS: &[(&str, &str)] = &[
    ("overview", "Übersicht"),
    ("ai", "KI"),
    ("appearance", "Darstellung"),
    ("learning", "Lernen"),
    ("sync", "Sync & Backup"),
    ("app", "App & Speicher"),
];

/// Frühere Bereichs-IDs und Kurzformen (`SETTINGS_ALIASES`).
pub(crate) const SECTION_ALIASES: &[(&str, &str)] = &[
    ("ki", "ai"),
    ("look", "appearance"),
    ("home", "appearance"),
    ("general", "appearance"),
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

const fn item(
    id: &'static str,
    section: &'static str,
    group: &'static str,
    label: &'static str,
    description: &'static str,
    keywords: &'static str,
    platforms: u8,
) -> SettingsItem {
    SettingsItem { id, section, group, label, description, keywords, platforms }
}

/// Alle Einträge in Anzeigereihenfolge. Eine ID darf zweimal vorkommen, wenn sich der Text je Version
/// unterscheidet (Plattformen dann disjunkt).
#[rustfmt::skip]
pub static SETTINGS_ITEMS: &[SettingsItem] = &[
    item("overview-status", "overview", "Status", "App-Status", "KI, Sync, Backup, Speicher und Version auf einen Blick", "zustand start dashboard diagnose", ALL),
    item("theme", "appearance", "Design", "Erscheinungsbild", "System, Hell oder Dunkel", "theme modus mode dark light gerätemodus", ALL),
    item("accent", "appearance", "Design", "Akzentfarbe", "Farbe für aktive Elemente", "blau violett grün orange farbe", ALL),
    item("density", "appearance", "Design", "Darstellungsdichte", "Kompakt oder komfortabel", "abstand platz layout", ALL),
    item("font-size", "appearance", "Lesbarkeit", "Schriftgröße", "Klein, normal oder groß", "text schrift lesbar zoom", ALL),
    item("motion", "appearance", "Lesbarkeit", "Performance-Modus", "Für ältere Geräte: ohne Animationen, Milchglas-Effekte und Scan-Texterkennung", "bewegung reduzieren animation motion barrierefreiheit langsam scan erkennung speicher", WEB),
    item("motion", "appearance", "Lesbarkeit", "Performance-Modus", "Für ältere Geräte: ohne Animationen, Milchglas-Effekte und Handschrift-Erkennung", "bewegung reduzieren animation motion barrierefreiheit langsam handschrift erkennung speicher", NATIVE),
    item("native-haptics", "appearance", "Lesbarkeit", "Haptisches Feedback", "Taktile Vibrationen bei Aktionen, Werkzeugwechsel und Bewertungen", "vibration haptik feedback touch motor", NATIVE),
    item("tabs-position", "appearance", "Oberfläche", "Tab-Anordnung", "Horizontale Leiste oben oder vertikale Tabs in der Seitenleiste", "tabs leiste vertikal horizontal seitenleiste navigation anordnung", ALL),
    item("tab-style", "appearance", "Oberfläche", "Tab-Stil", "Tabs als erste Zeile im Inhalt oder als Reiter, die am Inhalt hängen", "tabs reiter kopfzeile karteikarte leiste aussehen", WEB),
    item("home-name", "appearance", "Startseite", "Begrüßungsname", "Name in der Begrüßung auf der Startseite", "anzeigename profil startseite home", ALL),
    item("home-article", "appearance", "Startseite", "Tagesartikel", "KI-Zusammenfassung deiner Notizen auf der Startseite", "artikel zusammenfassung ki startseite home täglich", ALL),
    item("start-library", "appearance", "Oberfläche", "In der Heft-Bibliothek starten", "Beim Start das Regal statt der zuletzt offenen Seite zeigen", "start startansicht bibliothek regal hefte öffnen", ALL),
    item("related-pages", "appearance", "Oberfläche", "Verwandte Seiten", "Inhaltlich ähnliche Seiten unter jeder Notiz", "ähnlich verwandt vorschläge embedding notiz verknüpfung", ALL),
    item("home-topics", "appearance", "Startseite", "Themen für den Tagesartikel", "Themen, über die der Tagesartikel schreibt", "artikel themen fächer startseite", ALL),
    item("ai-models", "ai", "Modell", "Chat-Modell", "Modell suchen, wählen und als Favorit anheften", "llm modell provider quelle favorit stern status erreichbar online offline", ALL),
    item("ai-sources", "ai", "Anbieter", "KI-Anbieter", "Impala AI, Gemini, OpenAI, LM Studio und eigene Endpunkte", "api key schlüssel token url endpoint anbieter quelle zugang verbindung testen", ALL),
    item("ai-handwriting", "ai", "Lokale KI", "Handschrifterkennung", "Lokale Handschrift-Erkennung mit Apple Vision, Trainingsbeispiele und Status", "handschrift ink stift heft vision apple ocr", IOS),
    item("ai-embedding", "ai", "Lokale KI", "Semantische Suche", "Lokales Modell für die Suche nach Bedeutung", "rag vektor suche bekko embedding offline", ALL),
    item("ai-tools", "ai", "Verhalten", "App-Werkzeuge erlauben", "Die KI darf Notizen suchen, lesen und ändern", "werkzeuge tools funktionen mitsenden", ALL),
    item("ai-instructions", "ai", "Verhalten", "Eigene Anweisungen", "Tonfall und dauerhafte Vorgaben", "prompt system text", ALL),
    item("learning-options", "learning", "Lernverhalten", "Lernverhalten", "Overlearning, Selbsteinschätzung und Lernanalyse", "karten telemetrie sicherheit confidence statistik", ALL),
    item("break-reminder", "learning", "Lernverhalten", "Pausen-Erinnerung", "Erinnert nach 40 Minuten Lernen an eine kurze Pause", "pause karten lernzeit timer 40 min break reminder", ALL),
    item("week-goal", "learning", "Lernzeit", "Wochenziel", "Lernzeit pro Woche", "woche ziel zeit dauer stunden lernzeit", NATIVE),
    item("learning-beta", "learning", "Beta-Lernfunktionen", "Beta-Lernfunktionen", "Optionale KI-gestützte Lernmodi", "experimente feynman fehler hinweise multiple choice", WEB | IOS),
    item("controller-status", "learning", "Controller", "Mit Controller lernen", "Gamepad verbinden, Tastenhinweise und Vibration", "gamepad pad xbox playstation stadia controller", WEB | IOS),
    item("controller-map", "learning", "Controller", "Tastenbelegung", "Aktionen an Controller-Tasten binden", "mapping anlernen taste button gamepad", WEB),
    item("controller-advanced", "learning", "Controller", "Deadzone & HID", "Rohe Achsen und nicht standardisierte Controller", "hid achse trigger deadzone technisch gamepad", WEB),
    item("cf-sync", "sync", "Cloudflare Live-Sync", "Cloudflare Live-Sync", "Echtzeit-Synchronisierung mit Ende-zu-Ende-Verschlüsselung", "cloudflare echtzeit sync websocket live server speicher quota e2ee koppeln qr", ALL),
    item("drive", "sync", "Google Drive", "Google Drive", "Backup und Sync über den privaten App-Speicher", "google login konto cloud verbinden", ALL),
    item("drive-automation", "sync", "Google Drive", "Automatische Synchronisierung", "Intervall und Sync nach Änderungen festlegen", "automatisch intervall minuten häufigkeit jede änderung", ALL),
    item("token-sync", "sync", "Privatsphäre", "KI-Schlüssel mitsynchronisieren", "API-Schlüssel lokal behalten oder auf eigene Geräte übertragen", "secrets api schlüssel tokens privat sicherheit datenschutz drive cloudflare", WEB | IOS),
    item("sync-advanced", "sync", "Erweitert", "Google Client-ID", "OAuth-Webclient für Google Drive", "oauth client id technisch verbindungsdetails", WEB | IOS),
    item("backup", "sync", "Backup", "Backup & Wiederherstellung", "Event-Log und Dateien exportieren oder importieren", "json sichern wiederherstellen import export", ALL),
    item("data-export", "sync", "Backup", "Weitere Exporte", "Lerndaten und Markdown-Workspace exportieren", "telemetrie zip markdown rohdatei", ALL),
    item("storage", "app", "Speicher", "Lokaler Speicher", "Verwendeten Gerätespeicher anzeigen", "indexeddb quota größe", ALL),
    item("updates", "app", "App", "App-Updates", "Version prüfen und Update installieren", "pwa version neu laden cache", ALL),
    item("scanner", "app", "Gerät", "Dokumenten-Scanner", "Google-Scanner oder Impala-Scanner verwenden", "scanner scannen kamera dokument google ml kit impala foto", ANDROID),
    item("beta-ui", "app", "Experimente", "Beta-Design", "Platz zum Testen neuer Design-Ideen", "beta ui design modern experimentell oberfläche layout heft stift werkzeugleiste", NATIVE),
    item("danger-zone", "app", "Gefahrenzone", "Lokale Seiten löschen", "Alle lokalen Seiten unwiderruflich entfernen", "reset löschen zurücksetzen", ALL),
    item("danger-chats", "app", "Gefahrenzone", "Alle Chats löschen", "Gespeicherte Chats auf diesem und synchronisierten Geräten entfernen", "chat verlauf unterhaltung löschen zurücksetzen", ALL),
    item("danger-cards", "app", "Gefahrenzone", "Alle Karteikarten löschen", "Alle Karteikarten, Stapel und Lernfortschritte entfernen", "karteikarten anki karten stapel deck löschen zurücksetzen", ALL),
    item("performance-profiler", "app", "Für Entwickler", "Performance-Profiler", "Hänger, App- und KI-Fehler lokal protokollieren", "langsam hänger profiler long task diagnose ruckeln fehler ki debug protokoll entwickler", ALL),
    item("mcp-bridge", "app", "Für Entwickler", "MCP-Live-Bridge", "App mit einem KI-Assistenten auf diesem Rechner verbinden", "mcp claude agent bridge websocket entwickler live", WEB),
];

/// Bitmaske zu einem Plattform-Namen: `web`, `android`, `ios`, `native` (beide Apps); leer/unbekannt = alle.
pub fn platform_mask(platform: Option<&str>) -> u8 {
    match platform.unwrap_or("") {
        "web" => WEB,
        "android" => ANDROID,
        "ios" => IOS,
        "native" => NATIVE,
        _ => ALL,
    }
}

/// Einträge, die es in `platform` gibt, in Anzeigereihenfolge.
pub fn settings_items(platform: Option<&str>) -> Vec<&'static SettingsItem> {
    let mask = platform_mask(platform);
    SETTINGS_ITEMS.iter().filter(|i| i.platforms & mask != 0).collect()
}

/// Name eines Bereichs (leer bei unbekannter ID).
pub fn section_label(section: &str) -> &'static str {
    SECTION_LABELS.iter().find(|(id, _)| *id == section).map_or("", |(_, label)| label)
}

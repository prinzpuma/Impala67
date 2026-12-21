# Parität: native Apps ↔ PWA

Die PWA (`web/`) ist die Vorlage. Hier stehen **nur die Lücken** der Android-App (`android/`) und der
iPad-App (`ios/`) – was nicht hier steht, gilt als erledigt oder bewusst anders.

**Quelle ist der Funktionskatalog `docs/funktionen.json`**, nicht diese Datei: Die Tabellen unten erzeugt
`npm run check:paritaet -- --schreiben`. Neue PWA-Funktion → Zeile im Katalog; Lücke geschlossen → Status in
der Zeile löschen und im nativen Code `// funktion: <id>` an die Umsetzung schreiben. Einstellungen gleicht das
Skript selbst ab (`web/settings-schema.js` gegen die Suchindizes der Apps). `npm run check:paritaet -- --details`
zeigt unmarkierte Funktionen und PWA-Module ohne Katalogeintrag.

Stand: 15.11.2026. Grundlage: Android-Inventar vom 01.11. und iPad-Abgleich vom 05.–12.11., gegen die
heutigen Pakete geprüft (nicht am Gerät). Die alten Einzellisten liegen in der Git-Historie
(`android/UI-INVENTAR.md`, `ios/PARITAET.md`, entfernt am 15.11.2026).

**Zeichen:** ❌ fehlt · 🟡 teilweise/abweichend · ✅ erledigt · ⚪ bewusst anders · – betrifft die App nicht

## Bewusst nicht geplant

Daily-Notizen (iPad), Abschreiben, Export „Alle Handschrift“, „x % analysiert“, Anki-`.apkg` (iPad, TXT/CSV
reicht), eigener KI-Knopf im Heft, @-Erwähnungen und eigene Modell-ID (in der PWA tote Pfade),
KI-Trainingsbeispiel aus dem Lasso, MCP-Bridge in Android, Statusband/Update-Banner (nur PWA).

**Android vorerst zurückgestellt:** Schulnoten, Fächer, Experimente, Handschrift-Einstellungen, Controller,
Heft-Kopfmenüs, eigenes Cover-Bild, Startbildschirm-Widget und die Telefon-Oberfläche (Teil 6).

## Leistung (iPad, vor allen Funktionslücken)

Am Gerät am 07.11. nachgemessen (Bericht damals: `docs/IPAD-TESTBERICHT-2026-11-07.md`, jetzt in der Git-Historie).
Offen:

| # | Problem | Fundstelle (`ios/Impala67/`) |
|---|---|---|
| P1 | Eine Sperre für den ganzen Kern; Sync-Import und Checkpoint halten sie lange (429 ms beim Karten-Sync) | `Core/ImpalaStore.swift` |
| P3/O6 | Stapelbaum und Übersicht lesen `deckOverview`/`studyQueue` bei jeder Kartenänderung doppelt auf dem Hauptthread (193 ms) | `Cards/DeckTree.swift`, `Cards/CardsScreen.swift` |
| O11 | KI-Einstellungen scannen bei jeder Änderung alle Hefte (258 ms) | `Settings/SettingsAi.swift` |
| – | Kaltstart 789 ms; Profiler-Hänger ohne Namen/Quelle | `App/`, Profiler |

Am 14.11. im Code behoben, am Gerät nachmessen: Kompaktierung aus dem Sync in `saveCheckpoint` verlegt (P1),
Handschrift-Scan nicht mehr beim Hintergrund-Sync (P6), Heft-Striche in der Lade-Warteschlange bauen (P7),
Notiz-Speichern in eigener Warteschlange (P8), ferne Heftseiten entladen (P9), Bewerten im Hintergrund.

<!-- funktionen:start (erzeugt von tools/paritaet.mjs, nicht von Hand ändern) -->

## 1. Shell & Navigation

| PWA-Funktion | Android | iPad |
|---|---|---|
| Boot-Splash mit 12-s-Hinweis „Neu laden“ | ✅ | 🟡 nur Spinner |
| Tablet 701–1024 px: KI-Panel als Overlay, Seitenleiste 220 px | 🟡 andere Schwellen | 🟡 Seitenleiste 260 px |
| Dialoge als Sheet ≤ 600 px | 🟡 Mitten-Dialoge | ⚪ System |
| Umbenennen direkt in der Zeile | ✅ Desk, 🟡 Telefon (Dialog) | 🟡 Alert |
| „Aus Archiv holen“ im Seitenmenü | 🟡 nur Archiv-Ansicht | 🟡 nur Bibliothek |
| Stapel / Tabs per Ziehen ordnen | ✅ | 🟡 Tabs ✅, Stapel ❌ |
| Chat-Verlauf: Mehrfachauswahl | ✅ | ❌ |
| Seitenleiste eingeklappt merken, Breite ziehen | ✅ | 🟡 nicht gemerkt, Systemteiler |
| Menüs (Seite, Teilen, Mehr, Modell, Stapel, Anhang) mit Untermenüs statt Zusatzdialogen, Pfeiltasten | 🟡 Seite, Teilen, Mehr (Fach-Untermenü), Modell ✅; Stapel, Anhang prüfen | 🟡 Seite, Teilen, Mehr (Fach-Untermenü) ✅; Modell anders aufgebaut; Stapel, Anhang prüfen |
| Dialoge einheitlich: Kopf mit Titel und Schließen, Aktionen unten; zerstörende Rückfragen mit Fokus auf „Abbrechen“ | prüfen | prüfen |
| Papierkorb: Filter Alle/Seiten/Stapel/Karten | ❌ nur Seiten | prüfen |
| Toasts mit Farbe und Aktion (Rückgängig) | 🟡 ohne Farbe/Aktion | ❌ Aktion, 🟡 nur im Editor |
| Escape-Kaskade, Palette mit ↑ ↓ Enter, Strg/⌘+K | 🟡 | 🟡 |
| Befehlspalette: Präfix „Archiv · “, Gruppe „Chats“ | prüfen | 🟡 Präfix fehlt |
| Befehlspalette: Gruppe „Einstellungen“ springt direkt zur gefundenen Einstellung; „Helles/Dunkles Design“ legt den Modus fest (auch bei „System folgen“) | prüfen | prüfen |
| Wissensgraph: Modi, Suche, Analyse | ✅ | 🟡 nur Erkunden |
| Performance-Hinweis „Einschalten“ | ❌ | ❌ |
| Heft-Vollbild blendet Seitenleiste und Tabs aus | 🟡 nur KI-Knopf | prüfen |

## 2. Seiten & Editor

| PWA-Funktion | Android | iPad |
|---|---|---|
| Seiten-Cover im Editor (anzeigen, ändern, eigenes Bild) | 🟡 Dialog mit eigenem Bild und Bildsuche, Cover über dem Titel fehlt | ✅ |
| Seitenmenü: Vorlesungsübersicht | ❌ | prüfen |
| Seitenmenü: „Karten aus Markierungen“ | ❌ | prüfen |
| Teilen / PDF-Druck mit Markdown, Formeln, Bildern | 🟡 nur Klartext | prüfen |
| Blöcke ziehen (⋮⋮), mit Maus über Grenzen markieren, Dateien droppen | ❌ | 🟡 |
| Blockfarbe (Bedienung), Farbe wiederholen ⇧⌘H | ❌ | 🟡 |
| Markdown-Zeichen ausblenden, sobald Muster vollständig | 🟡 sichtbar | 🟡 abgeblendet |
| Formel-Popover (Block und Inline) | 🟡 | 🟡 kein Popover |
| Code: Syntax-Hervorhebung, Sprache ändern | ❌ | ❌ |
| Spalten umbrechen bei schmaler Breite | 🟡 | 🟡 |
| Video/Audio, PDF inline im Block; PDF-Text beim Hochladen | 🟡 PDF-Viewer vorhanden, Rest prüfen | ❌ |
| Heft-Block mit Vorschaubild | 🟡 | 🟡 |
| Blockauswahl- und Toggle-Tasten | ❌ | ✅ |
| PDF aus der Zwischenablage mit Zielwahl | ❌ | prüfen |
| Markdown-ZIP mit Medien | ❌ | 🟡 nur `.md` |

## 3. Heft

| PWA-Funktion | Android | iPad |
|---|---|---|
| Radierer wie GoodNotes: präzise schneidet nur die überfahrene Stelle aus dem Strich, ganze Bahn ohne Lücken, Ring in echter Größe | ✅ | 🟡 am Gerät prüfen |
| Radierer-Menü: Präzise / Strich (ganze Striche), gemerkt | ✅ | 🟡 am Gerät prüfen |
| Gehaltener Strich wird zur Form und lässt sich noch beim Halten ziehen; Form antippen: verschieben, an Punkten ziehen, drehen, duplizieren, löschen | 🟡 am Gerät prüfen | 🟡 am Gerät prüfen |
| Entf/Rücktaste löscht Lasso-Auswahl | ✅ | 🟡 nur Leiste |
| Optionsleiste verschiebbar (⠿) | ❌ | prüfen |
| Seitenübersicht: Wischen wählt mehrere, Auto-Scroll, Export/Import aus Auswahl | 🟡 | ❌ |
| PDF-Export aus dem Seitenkopf/Teilen-Menü | 🟡 Dialog da, Kopf-Menü Stub | ✅ |
| ⋯-Menü im Heft: Favorit, Icon, Cover, Duplizieren, Verlauf | ❌ | 🟡 |
| Mausrad/Trackpad blättert, Strg/⌘ zoomt | ❌ | ❌ |
| Handballen-Rücknahme (350 ms), zweiter Finger bricht Strich ab | ❌ | prüfen |
| Seitenhintergrund (PDF-Seite, Arbeitsblatt): liegt fest, nicht auswählbar; ältere Apps zeigen „bitte aktualisieren“ | 🟡 Scans als Hintergrund, kein PDF-Import ins Heft | ✅ |
| Import-Dialog mit Ziel und Position; PDF-Text übernehmen | 🟡 | 🟡 |
| Heft öffnet mit genau dem Ausschnitt und Zoom, mit dem man es verlassen hat | ❌ | ✅ |
| „Heft-Seite als Bild an KI anhängen“ | prüfen | prüfen |
| KI-Arbeitsblätter aus Vorlagen direkt als Heftseiten erzeugen (`create_worksheet`) | ❌ | ❌ |

## 4. KI-Chat & Karteikarten

| PWA-Funktion | Android | iPad |
|---|---|---|
| KI-Zeitstrahl: verzweigte Lernwelt mit Lektionen, Quiz und Arbeitsblatt-Prüfung (Opt-in, eigene Lehrer-Datenbank) | ❌ | ❌ |
| Änderungskarte „Änderungen anzeigen“ / Seiten-Diff | 🟡 | ❌ |
| Leerer Chat: Leucht-Kugel, Eingabe mittig | ✅ | ❌ |
| Vollbild-Kopf „✦ Titel“ mit Status | 🟡 | 🟡 |
| Modellwahl: Favoriten ★, Denkaufwand Automatisch/Reduziert | prüfen | ❌ |
| Karten: Tabs Stapel/Browser/Statistik/Archiv | 🟡 | 🟡 Kopf/Menü |
| Speichern verlangt Vorderseite | 🟡 | 🟡 |
| Lernansicht: Selbsteinschätzung, Tastatur ␣/1–4 | ❌ | prüfen |
| Startseite: zuletzt bearbeitete Seiten als Blätter in einer Mappe, Wendekarte „Weißt du's noch?“, füllt das Fenster | ❌ | ❌ |
| Startseite: aufklappbare Lernzeit-Karte mit Tagesuhr (Stunden, Fächer) und 8-Wochen-Landschaft als Tagesauswahl | ❌ | ❌ |
| Lernanalyse (Statistik-Tab, Startseite), Wochenziel-Prognose | ✅ | ❌ |
| Beta-Lernfunktionen / Experimente (Hinweise, Quiz, Variation, Fehler-Detektor, Pre-Testing, Wissenslücken) | ❌ Platzhalter | ❌ teilweise |
| Pausen-Erinnerung (Logik) | prüfen | 🟡 nur Schalter |
| Fächer: Liste in den Einstellungen, „+ Fach“-Chips | ❌ | 🟡 Zuordnung da |
| Schulnoten | ❌ | ❌ (Kern-API vorhanden) |
| Controller/Gamepad-Lernen | ❌ Platzhalter | ❌ |

## 5. Einstellungen, Sync, Backup

| PWA-Funktion | Android | iPad |
|---|---|---|
| Speichern-Leiste und „Änderungen verwerfen?“ | 🟡 | ❌ |
| Cloudflare: Zustand „unterbrochen“, QR aus Foto/Screenshot | 🟡 | 🟡 / ❌ |
| Drive: Fehlertexte, Ergebnis-Toasts, Sichern beim Schließen | 🟡 | 🟡 |
| Backup-Ampel | prüfen | 🟡 nur Zeitstempel |
| Übersicht: Backup-Kachel zeigt Ungesichertes und das Alter der letzten Drive- oder Datei-Sicherung (ab 14 Tagen Warnung), „Jetzt sichern“ wie auf der Startseite | prüfen | prüfen |
| Profiler-Modus „Alle Messpunkte“ | – | ❌ |
| Abschnitte: Übersicht · Allgemein · Darstellung · KI · Lernen · Sync & Backup · Tastenkürzel · App & Speicher (Startseite, Startansicht und Verwandte Seiten unter „Allgemein“) | ❌ ohne „Allgemein“ | ❌ ohne „Allgemein“ |
| KI-Status „bereit / nicht erreichbar / Einrichtung fehlt“ mit genau einem nächsten Schritt und „Erneut prüfen“, auch in der Übersicht | 🟡 nur Modellzeile | ✅ |
| Anbieter als Liste mit Zustandspunkt; Bearbeiten klappt die Zeile auf, Entfernen fragt nach | 🟡 aufklappbar, ohne Zustandspunkt und Rückfrage | ✅ |
| Lokale KI: Semantische Suche | ❌ nicht im Suchindex | ✅ |
| Beta-Lernfunktionen | ❌ nicht im Suchindex | ✅ |
| Controller: Mit Controller lernen | ❌ nicht im Suchindex | ✅ |
| Controller: Tastenbelegung | ❌ nicht im Suchindex | ❌ nicht im Suchindex |
| Controller: Deadzone & HID | ❌ nicht im Suchindex | ❌ nicht im Suchindex |
| Privatsphäre: KI-Schlüssel mitsynchronisieren | ❌ nicht im Suchindex | ✅ |
| Erweitert: Google Client-ID | ❌ nicht im Suchindex | ✅ |
| App: App-Updates | ❌ nicht im Suchindex | ✅ |

## 6. Telefon (nur Android)

| PWA-Funktion | Android |
|---|---|
| Seitenoptionen (⋯) im Editor-Kopf mit allen Einträgen des Desk-Menüs | ❌ |
| Kopf-Untertitel „N fällig“, Badge-Kappung „99+“ | ❌ |
| „+“ im Dock legt im Kontext eine Unterseite an | 🟡 |
| Notiz-Menü: Duplizieren, Verschieben; Menüs als Bottom-Sheet | 🟡 |
| Langdruck auf Stapel, Bibliotheks-Karten, Blöcke | ❌ |
| Dock bei Tastatur/Lernmodus ausblenden | 🟡 |
| Übergänge: Morph, Hochzählen, Puls am Sync-Punkt; System-„Reduzierte Bewegung“ | 🟡 |

## Leistungsbudgets

Gleiches Ziel für alle Versionen; gemessen über den Profiler der jeweiligen App (Messpunkt). „–“ = noch kein Messpunkt.

| Funktion | Budget | PWA | Android | iPad |
|---|---|---|---|---|
| Kaltstart bis zur bedienbaren Oberfläche | ≤ 1000 ms | `state.load` | `boot:coreOpen` | `boot.core-open` |
| Seite im Editor öffnen | ≤ 100 ms | `editor.mount` | `editor:mount` | `editor.mount` |
| Heft öffnen | ≤ 300 ms | `heft.mount` | `heft:load` | `heft.load` |
| Strich zeichnen (ein Bild pro Frame) | ≤ 16 ms | `heft.stroke` | `heft:strokeLayer` | `heft.drawing-diff` |
| Heft speichern | ≤ 50 ms | `heft.save` | `heft:save` | `heft.commit` |
| Cloudflare-Sync-Durchlauf | ≤ 500 ms | `cloudflare.sync` | `cloudflare:sync` | `cloudflare.sync` |

<!-- funktionen:end -->

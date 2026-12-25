# Impala67 – Offene Punkte

Nur Offenes, nach Priorität. Erledigtes steht im Git-Log, Lücken der nativen Apps in `docs/PARITAET.md`.
Stand: 28.11.2026.

## 1. Am Gerät prüfen (gebaut, ungetestet)

- **iPad** (Wunschliste 12.11., Ziel: Heft so gut wie GoodNotes): Lasso (`Heft/HeftLasso.swift`; Bilder/Textfelder
  mitnehmen & Drehen jetzt gebaut), Text-Werkzeug „T“, Laserpointer, Notiz-Cover, Mehrfachauswahl im Editor, Aktivitäts-Heatmap,
  Kartenbrowser-Sortierung, Verlauf (Notizen und Hefte), Bridge-Inhaltswerkzeuge über `ImpalaCore.runMcpTool` auf dem Gerät prüfen, „Verwandt“ über `NLEmbedding` (Schwelle 0,5 passend?).
- **iPad-Leistung nachmessen**: Einstellungen „Darstellung“ (258 ms) und Kern-Sperre nach Sync (429 ms) seit `bf594f7`
  behoben; Kartenübersicht (193 ms) und Kaltstart (789 ms) messen;
  Hänger-Fixes vom 14.11. (Heft öffnen, Notiz speichern, ferne Heftseiten entladen) und Zwei-/Drei-Finger-Tipp
  für Rückgängig/Wiederholen im Heft prüfen. Weitere Punkte: `docs/PARITAET.md` → Leistung.
- **Android**: Module vom 2./3.11. (Graph, Bibliothek/PDF, Daily, Statistik, Import/Export, KI-Extras,
  Scanner) sind nur im Code geprüft; ein Punkt gilt erst als erledigt, wenn der Emulator-Screenshot zur PWA passt.
- **Drive**: Login und Upload großer Dateien (resumable, `Location`-Header) mit echtem Google-Konto.

## 2. Nächste Schritte

- **iPad-Semantik**: Suche nach Bedeutung, RAG-Quellen im Chat, Fach-Einordnung per Embedding; SwiftUI-Menüs barrierefrei.
- **Android-Semantik**: „Verwandt“-Leiste und RAG-Quellen (semantischer Index auf Android).

## 3. Kern und Leistung

- **Texterkennung ändert das Datum**: `HeftOp::Ocr` setzt in `core/impala-model/src/reduce.rs` das `updated` der Seite. Nur
  geöffnete Hefte rutschen so in „Zuletzt bearbeitet“ nach oben. Beim Beheben beachten: `web/rag.js` erkennt am selben Feld,
  ob eine Seite neu eingebettet werden muss.
- **Codequalität** (Rest der Liste vom 10.12., Details: `git show 3100b7ed^:docs/ALTLASTEN.md`):
  `SettingsSheet.swift` und `NoteEditor.swift` je Abschnitt in eigene Dateien; `worksheet.rs` (`render_block_svg`,
  `parse_worksheet`) aufteilen; Spiegeltypen der FFI-Hülle abbauen; denselben Stapel zweimal duplizieren verschmilzt beide Kopien
  (braucht ein neues, verträgliches Event-Feld).

- **In den Kern umziehen** (Analyse 08.12., doppelt in iPad und Android zuerst; erledigt: KI-Status, Seite duplizieren,
  Sync-Konflikt-Texte, relative Zeiten/Begrüßung, Slash-Katalog, Inline-Markdown der Apps, Dateinamen, Einstellungskatalog und typisierte Einstellungen):
  Cloudflare-Kopplungslink, Feynman-Prüfung (Prompt, JSON, Note), Inline-Markdown der PWA, Statistik-Leitsatz, Übersichtskacheln Sync/Backup, Review-Telemetrie, Datenbank-Werte/Farben; danach Android-Graph/Lernauswertung/Lern-Hinweise, Tagesartikel-Prompt, Sync-Statustexte,
  KI-Karten-Prompt.

- Bekko-Embedding mit tract Ende-zu-Ende prüfen; `ort`-Feature oder Plattform-Erkenner statt tract.

## 4. Optional / bewusst offen (gemessen unkritisch)

- `web/editor.js`: Tasten- und Klick-Tabellen (seit 10.12.) nur mit Getter/Setter-Schnittstelle in eigene Module schneiden.
- KI-Werkzeug `change` kopiert vor jeder Änderung alle Seiten/Karten fürs Undo (`tools.js` `managedSnapshot`).
- RAG `related()` liest alle Vektoren im Hauptthread (~200 Einträge).
- Verspätetes, kollidierendes Fremd-Event erscheint bis zum Neustart in Ankunftsreihenfolge.
- Android: Startbildschirm-Widget für fällige Karten.

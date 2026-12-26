# Impala67 – Offene Punkte

Nur Offenes, nach Priorität. Erledigtes steht im Git-Log, Lücken der nativen Apps in `docs/PARITAET.md`.
Stand: 26.12.2026.

## 1. Am Gerät prüfen (gebaut, ungetestet)

- **iPad** (Wunschliste 12.11., Ziel: Heft so gut wie GoodNotes): Lasso (`Heft/HeftLasso.swift`; Bilder/Textfelder
  mitnehmen & Drehen jetzt gebaut), Text-Werkzeug „T“, Laserpointer, Notiz-Cover, Mehrfachauswahl im Editor, Aktivitäts-Heatmap,
  Kartenbrowser-Sortierung, Verlauf (Notizen und Hefte), Bridge-Inhaltswerkzeuge über `ImpalaCore.runMcpTool` auf dem Gerät prüfen, „Verwandt“ über `NLEmbedding` (Schwelle 0,5 passend?).
- **iPad-Leistung nachmessen**: Einstellungen „Darstellung“ (258 ms) und Kern-Sperre nach Sync (429 ms) seit `bf594f7`
  behoben; `O11` (`SettingsAi.swift`) und `P3`/`O6` (`CardsCommon.swift` / `DeckTree.swift`) wurden in `Task.detached`
  ausgelagert und müssen am Gerät nachgemessen werden. Außerdem Kartenübersicht (193 ms), Kaltstart (789 ms),
  Hänger-Fixes vom 14.11. (Heft öffnen, Notiz speichern, ferne Heftseiten entladen) und Zwei-/Drei-Finger-Tipp
  für Rückgängig/Wiederholen im Heft prüfen. Weitere Punkte: `docs/PARITAET.md` → Leistung.
- **Android**: Module vom 2./3.11. (Graph, Bibliothek/PDF, Daily, Statistik, Import/Export, KI-Extras,
  Scanner) sind nur im Code geprüft; ein Punkt gilt erst als erledigt, wenn der Emulator-Screenshot zur PWA passt.
- **Drive**: Login und Upload großer Dateien (resumable, `Location`-Header) mit echtem Google-Konto.

## 2. Nächste Schritte

- **iPad-Semantik**: Suche nach Bedeutung, RAG-Quellen im Chat, Fach-Einordnung per Embedding; SwiftUI-Menüs barrierefrei.
  (Auf Android sind `SemanticIndex.kt`, „Verwandt“-Leiste in `PageFooter.kt` und RAG-Anbindung in `AiChatViewModel.kt` bereits verdrahtet.)

## 3. Kern und Leistung

- **Codequalität** (Rest der Liste vom 10.12., Details: `git show 3100b7ed^:docs/ALTLASTEN.md`):
  `SettingsSheet.swift` und `NoteEditor.swift` je Abschnitt in eigene Dateien; Spiegeltypen der FFI-Hülle abbauen.

- **In den Kern umziehen** (Analyse 08.12., doppelt in iPad und Android zuerst; erledigt: KI-Status, Seite duplizieren,
  Sync-Konflikt-Texte, relative Zeiten/Begrüßung, Slash-Katalog, Inline-Markdown in allen drei Versionen, Dateinamen,
  Einstellungskatalog, typisierte Einstellungen, Backup-Übersichtskachel, Tagesartikel-Prompt/Parser):
  Sync-Kachel in der Übersicht, danach Android-Graph/Lernauswertung.

- **Embeddings / Bekko** (bewusst vertagt, da es aktuell funktioniert): Grundsatzentscheidung zu Bekko-Embedding mit tract
  Ende-zu-Ende prüfen bzw. `ort`-Feature oder Plattform-Erkenner statt tract.

## 4. Optional / bewusst offen (gemessen unkritisch)

- `web/editor.js`: Tasten- und Klick-Tabellen (seit 10.12.) nur mit Getter/Setter-Schnittstelle in eigene Module schneiden.
- KI-Werkzeug `change` kopiert vor jeder Änderung alle Seiten/Karten fürs Undo (`tools.js` `managedSnapshot`).
- RAG `related()` liest alle Vektoren im Hauptthread (~200 Einträge).
- Verspätetes, kollidierendes Fremd-Event erscheint bis zum Neustart in Ankunftsreihenfolge.
- Android: Startbildschirm-Widget für fällige Karten.

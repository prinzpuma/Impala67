# Altlasten und Codequalität (Stand 10.12.2026)

Was über Monate gewachsen ist und neu geschrieben deutlich besser wäre. Ausführliche Berichte (von Agenten
erstellt, Stichproben von Hand geprüft): [FFI-Hülle](altlasten/ffi-huelle.md), [Codequalität PWA/Kern/Apps](altlasten/codequalitaet.md).
Aufwand: **S** < 1 Std., **M** ≈ halber Tag, **L** 1–2 Tage.

## Erledigt am 10.12.

- **Dateinamen**: eine Kernfunktion `safe_file_name` (`impala-heft/src/export.rs`) statt 15 Kopien in PWA
  (`export-media.js`, `extras.js`, `heft-export.js`, `library.js`), Android (6 Stellen) und iPad (`HeftExport`, `PdfScreen`,
  `NoteEditor` ×3). Regel überall gleich: `\/:*?"<>|#` → `_`, 80 Zeichen, nie mitten im Emoji gekürzt.
- **Lücken-Text und Lernmarken**: `cloze_plain`/`mark_count` (`impala-srs/src/cloze.rs`) statt Regex in PWA (`anki-stats.js`,
  `render.js`), Android (`StatsScreen.kt`, `DeskPageActions.kt`) und iPad (`NoteEditor.swift`). Behebt nebenbei: Hinweise
  `{{c1::Antwort::Hinweis}}` erschienen als „Antwort::Hinweis“, kaputte Lücken zählten als Lernmarke.
- **Slash-Menü und Menü-Auslöser**: `impala-markdown/src/slash.rs` (Katalog, Suche, `/befehl`- und `[[`-Erkennung) für alle
  drei Versionen; Kopien in `editor-menus.js`, `editor.js`, `SlashMenu.kt`, `BlockEditors.kt`, `NoteCommands.swift` entfernt.
- **Inline-Markdown der Apps**: `impala-markdown/src/inline.rs` (`inline_runs`: Läufe mit UTF-16-Bereichen) ersetzt die
  gleichen 12-teiligen Regex in `InlineMarkdown.swift` und `InlineMarkdown.kt` sowie die eigene Regex in `StudyCommon.kt`.

## Offen: neu schreiben (schlechte Codequalität)

| Fundstelle | Warum neu | Aufwand |
|---|---|---|
| `core/impala-ffi/src/` (≈ 15 000 Z.) | keine dünne Hülle, sondern zweite Fachschicht (Heft-Undo, Sync-Uhr, Notenschnitt, Review-Ablauf, Konfliktliste nur hier); ⅓ reine Spiegeltypen; zwei Sperrwege; Fehler werden still „leer“. 17 Bug-Kandidaten, s. u. | L (10–14 Tage, schrittweise) |
| `web/heft.js` + `web/heft-input.js` | ein Riesen-Abschluss mit 35 veränderlichen Variablen, geteilter Zustand über Getter/Setter, eigener Undo-Stapel in JS (Android nutzt den Kern), Timer als Reparatur (`heft.js:218-222`, `715-761`) | L |
| `ios/Impala67/Heft/HeftCanvas.swift` | ~40 veränderliche Felder, vier parallele Strichlisten (`249-263`), Änderungen werden aus einem Vergleich der ganzen Zeichnung erraten (`994-1064`), gelöschte Bilder/Textfelder nicht rückgängig zu machen (`1391-1396`) | L |
| Heft-Undo quer durch alle Versionen | drei Modelle: PWA in JS, Android über Kern, iPad nur für Striche – Hauptursache der beiden Punkte oben. Ziel: ein Undo in `impala-heft` (heute `impala-ffi/src/heft_undo.rs`), PWA und iPad darauf umstellen | M (vor den beiden L) |
| `web/app.js` `wireEvents` (Z. 85–629) | eine Funktion, ~110 Selektoren von Hand (`162-173`), Tastatur-Reset über drei Timer (`609-613`) → Aktionstabelle | M |
| `web/experimente.js` | `MutationObserver` auf `document.body` verändert fremde Ansichten (`619`, `182`), Listener drängeln sich vor `app.js` (`121`, `137`), 7 leere `catch`, nie aufgeräumte `localStorage`-Schlüssel je Karte | M |
| Wissenslandkarte `web/graph.js` + `android/.../graph/` | derselbe KI-Prompt wörtlich in JS und Kotlin (`GraphAnalysis.kt:51-56` = `graph.js:171-176`), zwei Algorithmen auf ungetyptem JSON, `saveSynth` meldet Erfolg auch bei Fehler (`GraphViewModel.kt:114-118`) → Kern-Modul | M |

## Offen: umbauen (schlecht, aber kein Neubau)

- `web/render.js`: Zustand als Zusatzfelder am DOM (`log._chatLive`, `_thinkHost`, `1265-1286`), 8 `FIX:`-Flicken nach
  `innerHTML`; Chat-Rendering (`1042-1600`) in eigene Datei. **M**
- `web/editor.js` `wire` (~300 Z.), `onKeydown` (~200 Z.): Tastenbefehle als Tabelle. **M**
- `web/util.js` (~980 Z.): Sammelbecken (Lader, Sync-Uhr, DOM-Morph, Dialoge, Markdown, Diff, ZIP) aufteilen; Uhr in den Kern. **M**
- `ios/.../Settings/SettingsSheet.swift` (~1500 Z.), `Notes/NoteEditor.swift` (~1200 Z.): ein File je Abschnitt. **M**
- `core/impala-heft/src/worksheet.rs` (2564 Z.): `render_block_svg` (~470 Z.), `parse_worksheet` (~300 Z.) aufteilen; Kern-Crates
  sonst überwiegend „groß, aber ordentlich“. **M**

## FFI-Hülle: Bug-Kandidaten (aus dem Bericht, noch nicht einzeln geprüft)

1. `heft_items.rs:1145` `trashed.is_some()` statt `is_trashed()` → wiederhergestellte Hefte bekommen keine OCR mehr.
2. `ai.rs:464/564` KI-Lauf schreibt am Ende den Chat-Stand vom Start zurück → „Rückgängig“-Markierung und Sync-Änderungen gehen verloren.
3. `ai.rs:644` `refine` ersetzt das Abbruch-Token ohne Sperre → `cancel()` stoppt einen laufenden `run` nicht.
4. `conflicts.rs:203-229` Lesefehler → leere Liste → `remember_conflicts` überschreibt alle offenen Konflikte.
5. `sync.rs:243` Lesefehler der Historie wird leere Historie → falsche Merge-Entscheidungen möglich.
6. `ai.rs:602-608` gescheiterter Thread-Start ohne `on_failed` → Oberfläche hängt.
7. `ai.rs:564`, `ai_tools.rs:114/129`, `drive.rs:368` schreiben über `crate::lock` ohne Änderungsmeldung → Änderungen erscheinen verspätet.
8. `drive.rs:368` Fehler beim Übernehmen des Cloudflare-Schlüssels verschluckt.
9. `study_records.rs:378` Note ohne Datum bekommt den UTC-Tag (nachts der Vortag).
10. `ui.rs:30-34` ab 13 Tabs schreibt jeder `set_ui_tabs` ein synchronisiertes Event.
11. `heft.rs:162` + `heft_items.rs:188` Formen werden beim Zurückschreiben mit falschen `pts` gespeichert; Punkte runden über `f32`.
12. `cards.rs:239-240` Bewertung gespeichert, aber Fehler gemeldet → doppelte Bewertung möglich.
13. `cards.rs:90` SRS-Fälligkeit mit unkorrigierter Systemzeit, Event-Zeit mit korrigierter Uhr.
14. `decks.rs:296-302` zweites Duplizieren verschmilzt mit vorhandener „(Kopie)“.
15. `rag.rs:565` eine dauerhaft scheiternde Seite blockiert weiteres Indexieren.
16. `sync.rs:518`, `drive.rs:460` `expect` beim Thread-Start → Panic über die FFI-Grenze.

**Reihenfolge der Neufassung** (Vorschlag aus dem Bericht): erst Bugs 1–8 beheben (S je Bug), dann Sperrweg vereinheitlichen
(nur `CoreGuard`), dann je Fachgebiet Logik und Typen ins Fach-Crate ziehen (Heft-Undo, Uhr, Noten, Konflikte zuerst),
Spiegeltypen durch `uniffi`-Derive am Fachtyp ersetzen. Gleichzeitig dieselben Doppelungen in `impala-wasm` abbauen
(`conflict_info`, `conflict_diff_rows`, Lasso, `heftFitShape`).

## Offen: weitere Doppelungen (Kern fehlt noch)

- Sync-Uhr (HLC) in `web/util.js:126-165` und `impala-ffi/src/clock.rs` → `impala-model`, PWA über WASM. **S–M**
- PWA-Inline-Markdown `web/editor-inline.js` `inlineHtml`: noch eigene Regex-Kette (Rundreise über `contenteditable`, Wiki-Links
  nur zu vorhandenen Seiten, `\$`-Maskierung) → auf `mdInlineRuns` umstellen, dann ist die Regel nur noch im Kern. **M**
- Kopplungslink (`web/qr-scanner.js:7`, `CloudflarePairing.kt:49`, `CloudflarePairing.swift:19`) und Feynman-Prüfung
  (`web/experimente.js:397-430`, `Feynman.kt:58-70`, `Feynman.swift:21`) dreifach – steht in TODO §3. **S–M** je
- ZIP und Anki-`.apkg` in PWA (`util.js:832-877`, `render-anki.js`) und Android (`MoreExports.kt`, `Apkg.kt`). **M**
- `web/util.js:784-812` `diffLines` neben `conflict_diff` im Kern; `telemetrie.js:41` `thinkMedian`; Tagesschlüssel fünfmal. **S** je

## Offen: tote Pfade und Altformate

- WASM-Exporte ohne Aufrufer: `heftPointInPolygon`, `heftStrokeOutline`, `heftComposePageText` (`impala-wasm/src/heft.rs`). **S**
- `web/zeitstrahl-store.js:132/134`: Rückfall für `lehrerView`/`lehrerRecordQuiz`, die es im Kern gibt. **S**
- Altformate ohne Ablaufdatum (IndexedDB „notion“ `web/db.js:66`, Heft-Tinte in `localStorage` `web/heft-storage.js:90-116`,
  `ConflictKind::Legacy`, Drive-V1 `notion-sync.json`, Android `LEGACY_BLOB`): erst zählen, ob Geräte sie noch haben, dann mit Datum entfernen.
- iPad `App/DevBridge.swift:366-374`: private Apple-API ohne `#if DEBUG` in jeder IPA; `App/Profiler.swift` und
  `impala-ffi/src/lib.rs` mit kaputt kodierten Umlauten. **S**
- Android `heft/scan/ImpalaScanner.kt:467-500`: Kamera wird nach dem Schließen trotzdem angebunden. **S**

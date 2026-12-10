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
| `core/impala-ffi/src/` (≈ 15 000 Z.) | keine dünne Hülle, sondern zweite Fachschicht (Heft-Undo, Sync-Uhr, Notenschnitt, Review-Ablauf, Konfliktliste nur hier); ⅓ reine Spiegeltypen. Phasen 1–4 erledigt, s. u.; offen: Spiegeltypen, Drive-Spiegel | L (schrittweise) |
| `web/heft.js` + `web/heft-input.js` | ein Riesen-Abschluss mit 35 veränderlichen Variablen, geteilter Zustand über Getter/Setter, eigener Undo-Stapel in JS (Android nutzt den Kern), Timer als Reparatur (`heft.js:218-222`, `715-761`) | L |
| `ios/Impala67/Heft/HeftCanvas.swift` | ~40 veränderliche Felder, vier parallele Strichlisten (`249-263`), Änderungen werden aus einem Vergleich der ganzen Zeichnung erraten (`994-1064`), gelöschte Bilder/Textfelder nicht rückgängig zu machen (`1391-1396`) | L |
| Heft-Undo quer durch alle Versionen | Kern und PWA erledigt (Phase 3, s. u.); offen: iPad (mit Phase 6) | M |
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

## FFI-Hülle: Bug-Kandidaten (Phase 1 geprüft am 10.12., Neuschreib-Auftrag)

Behoben (mit Rust-Test, wo sinnvoll belegbar):
1. ✅ `heft_ocr_jobs`: `is_trashed()` statt `trashed.is_some()` – wiederhergestellte Hefte bekommen wieder OCR (Test).
2. ✅ KI-Lauf hängt seine Nachrichten an den *aktuellen* Chat (`save_run`), Rückgängig-Markierung/Sync bleiben (Test).
3. ✅ `refine` nimmt wie `run` die Lauf-Sperre (`begin`), `cancel()` trifft den laufenden Lauf (Test).
4. ✅ `pending_conflicts` meldet Lesefehler; Vormerken/Auflösen schreiben dann nicht (nur die Anzeige fällt auf Alt-Kopien zurück).
5. ✅ Nicht lesbare Historie bricht den Import ab statt als leer zu gelten (nächster Durchgang versucht es erneut).
6. ✅ `run_async`: gescheiterter Thread-Start meldet `on_failed`.
7. ✅ Neuer Helfer `guard(shared)` (Sperre mit Änderungsmeldung) für KI-Werkzeuge, Chat-Speichern, Drive-Schlüssel. Rest → Phase 2.
8. ✅ Scheitert das Übernehmen des Cloudflare-Schlüssels, scheitert wie in der PWA der Drive-Durchgang.
10. ✅ `set_ui_tabs` kürzt vor dem Vergleich (Test).
11. ✅ Formen behalten beim Zurückschreiben Anfang/Ende (`pts`) statt kollabierter Umriss-Enden (Test). Offen: `f32`-Runden der
    Punkte (Typänderung der FFI → Phase 4).
12. ✅ Fehler beim Merken fürs Bewertungs-Rückgängig meldet die Bewertung nicht mehr als gescheitert.
15. ✅ Wie PWA: scheiternde Seite wird übersprungen (bis zur nächsten Änderung), gleicher Fehler zweimal = Abbruch (Test).

Offen bzw. verworfen:
9. ✅ (Phase 4) `add_grade` verlangt das Datum der App (Ortskalender) statt des UTC-Tags.
13. Verworfen: die PWA rechnet genauso (Fälligkeit nach Wanduhr, Event-Zeit nach Sync-Uhr).
14. Kein FFI-Fehler: Der Reducer (`impala-model` `duplicate_deck`, = PWA) verschmilzt in allen Versionen; Lösung braucht ein
    kompatibles neues Event-Feld → eigene Aufgabe.
16. ✅ (Phase 2) Kein `expect` mehr beim Thread-Start von Cloudflare- und Drive-Sync: Startet der Thread nicht, scheitert
    jeder Aufruf mit „…-Thread beendet“ (ohne Signaturänderung).

## FFI-Hülle: ein Sperrweg (Phase 2, 10.12.)

- Die rohe Sperre (`lock`/`Locked`) ist privat in `changes.rs`; alle Module nehmen `guard(&shared)` bzw.
  `ImpalaCore::lock()` (`CoreGuard`), das beim Freigeben meldet. Explizite `notify`-Aufrufe in Sync/Drive entfallen.
  Behebt nebenbei: MCP-Werkzeuge (`run_mcp_tool`) meldeten Änderungen erst beim nächsten Aufruf (Test).
- `drive_backup_view` liest nur noch das erste eigene Event über dem Wasserstand (`Storage::first_own_event_after`,
  SQLite über den Index `events_own`) statt das Log in 500er-Schritten bis dorthin.
- Suchindex: Vektoren werden nach dem Lesen ohne Kopie je Eintrag geparst.
- `lib.rs`: doppelt kodierte Umlaute repariert.
- Achtung UniFFI: Die Prüfsummen hängen auch an Doc-Kommentaren. Jede Doc-Änderung an exportierten Funktionen
  braucht neu erzeugte Bindings (`node tools/ios-core.mjs`, Kotlin wie Schritt 4 in `tools/android-core.mjs`).
  Phase 1 hatte das versäumt (Doc an `refine`); mit Phase 2 neu erzeugt.
- Noch unter der Sperre (bewusst gelassen, nur bei Bedarf angehen): `page_history` (ganzes Log, Aufruf im
  Hintergrund), Import-Historie in `import_remote` (nur bei Konfliktprüfung), `heft_ocr_jobs` (`content_key` je
  Heftseite), `conflict_count` (baut die volle Liste).

## Heft-Rückgängig im Kern (Phase 3, 10.12.)

- Umkehr-Algorithmus `impala-heft/src/undo.rs` (vorher `impala-ffi/src/heft_undo.rs`), über WASM `heftInverse`/`heftApplyOps`.
- PWA: `web/heft-undo.js` (Op-Stapel, Umkehr und Anwenden im Kern, nur berührte Elemente über die Grenze) ersetzt den
  eigenen JS-Stapel mit 13 Eintragsarten. Neue Seiten: Wiederholen bringt auch ihren Inhalt zurück.
- Android nutzte den Kern schon. iPad: `heft_commit_strokes` liefert jetzt die Umkehr (`HeftEdit`); die Umstellung von
  `HeftCanvas.swift` (heute PencilKit-`UndoManager`, Bilder/Textfelder ohne Rückgängig) gehört zu Phase 6.

## Fachlogik aus der FFI-Hülle (Phase 4, 10.12.)

- Sync-Uhr: `impala_model::clock` für alle; PWA `U.now`/`U.observeTime`/`setClockOffset` über WASM (`clockNow` …).
- Noten: `grades`/`grades_by_subject` nutzen `impala_model::kleinteile` (Regeln der PWA). Bug 9 behoben: `add_grade`
  verlangt das Datum aus dem Ortskalender der App (vorher UTC-Tag, nachts der Vortag).
- Konflikte: Entscheidungen samt Texten aus `conflict_text::labelled_choices` (FFI und WASM bauten sie je selbst).
- „Zuletzt bearbeitet“: eine Regel `Model::recent_pages` (ohne Konfliktkopien, Heft-Striche zählen) für Startseite,
  Link-Menü und Befehlspalette; Brotkrumen-Pfad in `palette.rs` einmal statt dreimal.
- Heft: ungenutzte Doppel-APIs entfernt (`heft_select_by_lasso`, `heft_strokes_bounds`, `heft_duplicate_strokes`,
  `heft_scale_strokes`, `heft_preview`); `heft_add_stroke`/`heft_remove_strokes` nur noch Testhilfen.
- Zurückgestellt: Spiegeltypen per `uniffi`-Derive am Fachtyp. UniFFI erzeugt für Typen aus anderen Crates eigene
  Binding-Module (`uniffi.impala_model` …); das ändert alle Importe in Kotlin und Swift, die lokal nicht kompilieren.
  Ebenso typisierte Ops statt `HeftEdit.undo: String` (Android reicht den Text nur durch).

## PWA-Heft neu geschnitten (Phase 5, 10.12.)

- Zustand des geöffneten Hefts ist EIN Objekt `st` (heft.js); Ansicht und Stift-Eingabe lesen und schreiben es direkt
  statt über 20 Getter/Setter bzw. `ctx.host()`-Funktionen.
- `heft.js` (1802 Zeilen) aufgeteilt: `heft-store.js` (Laden/Speichern/Fremdänderungen), `heft-paint.js` (Zeichnen),
  `heft-chrome.js` (Leiste, Menüs, Seitenübersicht), `heft-actions.js` (Bedienung, Import/Export); heft.js hält
  Zustand, Verdrahtung, mount/unmount und die öffentliche API. Querverweise laufen über `fx`.
- Reparatur-Timer entfernt: Fremdänderungen während eines Strichs wurden alle 120 ms neu versucht – jetzt stößt das
  Gestenende sie an; Menü-Schließen ohne `setTimeout(0)`; Radierer-Halten ohne Timer für die Klick-Sperre.
- Offen: `heft-input.js` (642) und `heft-viewport.js` (746) liegen noch leicht über ~600 Zeilen.

## PWA-Aufräumen (Phase 8, 10.12.)

- `web/app.js` `wireEvents`: von Einzel-Selektoren auf Aktionstabelle umgestellt.
- `web/experimente.js`: `MutationObserver` auf `document.body` durch Ereignis `anki:study-rendered` aus `web/render-anki.js` ersetzt.
- `web/render.js`: Chat-Rendering in `web/render-chat.js` ausgelagert (in `APP_FILES` im Service Worker), kein Zustand mehr am DOM.
- `web/editor-inline.js`: `inlineHtml` nutzt `CORE.mdInlineRuns` (gepackter Batch-Abruf mit `prefetchInline`, HTML-Cache, `opt-level = 3` für `impala-markdown`); Rundreise und Escaping (`\$`) verlustfrei.

## Wissenslandkarte im Kern (Phase 7, 10.12.)

- Neues Kern-Modul `core/impala-model/src/graph.rs` (über `impala-wasm/src/graph.rs` und `impala-ffi/src/graph.rs` freigegeben): FNV-1a-Hash, Fingerabdruck, Fächer-/Themen-/Titel-Normalisierung, Taxonomie-Fallback, alle KI-Prompts (Taxonomie, Cluster-/Gruppen-Benennung, Synthese-Frage), Auswertung der KI-Antworten, Zyklus-Entfernung und Brückenbau (manuell, Lücken, semantisch).
- `web/graph.js` (-155 Z.) und `android/.../graph/` (`GraphAnalysis.kt`, `GraphViewModel.kt`, `GraphModel.kt`) rufen den Kern und zeichnen/steuern nur noch.
- `saveSynth` in `GraphViewModel.kt` (und `web/graph.js`) meldet Fehler beim Speichern statt trotzdem Erfolg anzuzeigen.

## iPad HeftCanvas neu geschnitten & Kern-Undo (Phase 6, 10.12.)

- `ios/Impala67/Heft/HeftCanvas.swift` (1846 Z.) in 9 fokussierte Dateien (< 300 Z. je Datei) aufgeteilt: `HeftCanvas.swift` (287), `HeftCanvasLayout.swift` (195), `HeftCanvasViewport.swift` (209), `HeftCanvasPages.swift` (188), `HeftCanvasUndo.swift` (119), `HeftCanvasInkSync.swift` (215), `HeftCanvasErase.swift` (112), `HeftCanvasLasso.swift` (288), `HeftCanvasObjects.swift` (243).
- Rückgängig/Wiederholen komplett auf den Rust-Kern (`HeftEdit.undo` → `heftApplyOps`) umgestellt (`HeftUndoStack`, seriell über `writer`): deckt jetzt einheitlich Striche, Formen, Radierer, Lasso (inkl. `heftDeleteLasso`), Bilder und Textfelder ab; PencilKit-`UndoManager` sowie `parked`/`removed`-Zwischenlisten entfallen.
- Ink-Sync (`HeftCanvasInkSync.swift`) leitet Änderungen direkt aus den PencilKit-Delegates ab (O(1) für neue Stiftstriche am Zeichnungsende) statt aus einem Vollvergleich aller Striche samt `transform`/`renderBounds`.
- Hinweis: Swift kompiliert lokal unter Windows nicht – finale Bauprüfung beim nächsten Push über `ios-build.yml`.

**Stand Neuschreib-Auftrag** (`docs/altlasten/NEUSCHREIB-AUFTRAG.md`, 10.12.): Alle 8 Phasen (1–8) erledigt und lokal committet (noch nicht gepusht).

**Reihenfolge der Neufassung** (Vorschlag aus dem Bericht): erst Bugs 1–8 beheben (S je Bug), dann Sperrweg vereinheitlichen
(nur `CoreGuard`), dann je Fachgebiet Logik und Typen ins Fach-Crate ziehen (Heft-Undo, Uhr, Noten, Konflikte zuerst),
Spiegeltypen durch `uniffi`-Derive am Fachtyp ersetzen. Gleichzeitig dieselben Doppelungen in `impala-wasm` abbauen
(`conflict_info`, `conflict_diff_rows`, Lasso, `heftFitShape`).

## Offen: weitere Doppelungen (Kern fehlt noch)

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
- iPad `App/DevBridge.swift:366-374`: private Apple-API ohne `#if DEBUG` in jeder IPA; `App/Profiler.swift` mit
  kaputt kodierten Umlauten (`impala-ffi/src/lib.rs` erledigt). **S**
- Android `heft/scan/ImpalaScanner.kt:467-500`: Kamera wird nach dem Schließen trotzdem angebunden. **S**

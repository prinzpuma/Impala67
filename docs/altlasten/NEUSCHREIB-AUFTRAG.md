# Auftrag: Altlasten in Impala67 neu schreiben

Du arbeitest im Repo `C:\Projects\Impala67` (Impala67: Local-First-Lern- und Notiz-App, PWA in `web/`, Android in
`android/`, iPad in `ios/`, gemeinsamer Rust-Kern in `core/`). Lies zuerst `AGENTS.md`, `CLAUDE.md`,
`core/AGENT-REGELN.md` und dann die Analyse: `docs/ALTLASTEN.md`, `docs/altlasten/ffi-huelle.md`,
`docs/altlasten/codequalitaet.md`. Die Berichte stammen von Agenten. Prüfe jeden Befund im Code, bevor du handelst.

## Ziel

Die dort als „neu schreiben“ und „Bug-Kandidaten“ markierten Teile mit sauberem Code ersetzen, ohne Verhalten
zu verschlechtern und ohne Nutzerdaten zu gefährden. Leitlinie: Fachlogik gehört in die Fach-Crates, die Hüllen
(`impala-ffi`, `impala-wasm`) reichen nur durch, die Apps zeichnen nur. Die PWA ist die Vorlage für Verhalten und Texte.

## Reihenfolge (jede Phase ein eigener Commit, erst weiter, wenn sie grün ist)

1. **Bugs der FFI-Hülle** (`docs/ALTLASTEN.md`, Abschnitt „Bug-Kandidaten“, Nr. 1–8 zuerst): je Bug den Code lesen
   und bestätigen oder verwerfen. Bestätigte Bugs mit einem bestehenden oder neuen Rust-Test (im vorhandenen
   `#[cfg(test)]`-Modul) belegen und beheben. Verworfene Bugs im Dokument streichen und kurz begründen.
2. **Ein Sperrweg in `impala-ffi`**: nur noch `CoreGuard` mit Änderungsmeldung, `crate::lock` für Schreibzugriffe
   entfernen. Keine langen Log- oder Vektor-Scans unter der Sperre.
3. **Heft-Rückgängig einheitlich**: Den Algorithmus aus `impala-ffi/src/heft_undo.rs` nach `impala-heft` ziehen (auch
   für Bilder und Textfelder). Über WASM freigeben und die PWA (`web/heft.js`, eigener JS-Stapel) sowie das iPad
   (`HeftCanvas.swift`, bisher nur Striche) darauf umstellen. Android nutzt ihn schon.
4. **Fachlogik aus der FFI-Hülle in die Fach-Crates**, je Fachgebiet: Sync-Uhr (`clock.rs` → `impala-model`; PWA
   `web/util.js` `U.now/observeTime` danach über WASM), Noten (`study_records.rs` → `impala_model::kleinteile`
   nutzen), Konflikte (`conflicts.rs`, Doppelungen mit `impala-wasm/src/model.rs` `conflict_info`/`conflict_diff_rows`),
   Heft-Objekte (`heft_items.rs`: Prüfregeln, dataURL, Hintergrundseite, doppelte Lasso-APIs), „zuletzt bearbeitet“
   (`lib.rs`, `palette.rs`, eine Regel). Spiegeltypen durch `#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]`
   am Fachtyp ersetzen, wo das geht. JSON-Strings statt Typen (`HeftEdit.undo`, `settings_json` …) durch Typen ersetzen.
5. **`web/heft.js` + `web/heft-input.js` neu schneiden**: Zustand in ein klares Objekt bzw. Modul, keine
   Getter/Setter-Brücken, keine Timer als Reparatur. Undo aus Phase 3. Dateien unter ~600 Zeilen.
6. **`ios/Impala67/Heft/HeftCanvas.swift` neu schneiden**: Layout, Objekt-Ebene, Undo und Ink-Sync in eigene Dateien
   (< 300 Zeilen je Datei). Änderungen aus PencilKit-Delegates ableiten statt aus einem Vergleich der ganzen Zeichnung.
7. **Wissenslandkarte in den Kern** (`web/graph.js` + `android/.../graph/`): ein Kern-Modul mit Prompt, Taxonomie und
   Graph-Aufbau; JS und Kotlin zeichnen nur. Den Fehler in `saveSynth` beheben (meldet Erfolg auch bei Fehler).
8. **PWA-Aufräumen**: `web/app.js` `wireEvents` → Aktionstabelle; `web/experimente.js` ohne `MutationObserver` auf
   `body`; `web/render.js` Chat-Rendering auslagern, kein Zustand am DOM; `web/editor-inline.js` `inlineHtml` auf
   `CORE.mdInlineRuns` umstellen (Rundreise `inlineMarkdown` muss verlustfrei bleiben).

Schaffst du nicht alles, hör nach einer abgeschlossenen Phase auf und trag den Stand in `docs/ALTLASTEN.md` ein.

## Regeln

- **Daten**: Gespeicherte und synchronisierte Formate bleiben austauschbar; eine ältere App darf neue Daten nicht
  zerstören. Keine lokalen IndexedDB-Daten verlieren.
- **Kein Messwert darf schlechter werden.** Bei Tauschgeschäften erst fragen.
- **Bauen und testen**: Kern `cd core; cargo test -p <crate>`, `cargo clippy -p <crate> --all-targets -- -D warnings`.
  PWA: `npm run build:core`, `web/core/` + `core/wasm-build.json` committen, Einzeltests `node --test test/<name>.test.mjs`,
  Live-Prüfung über `preview_start impala67`. Kotlin-Bindings nur aus der Host-Bibliothek erzeugen
  (uniffi-bindgen, wie Schritt 4 in `tools/android-core.mjs`), **keinen** lokalen NDK/Android-Bau. iPad-Bindings:
  `node tools/ios-core.mjs`. Swift und Kotlin kompilieren lokal nicht: Jeden Aufruf gegen die erzeugten Bindings
  (`ios/Impala67/Core/Generated/impala_ffi.swift`, `android/.../uniffi/impala_ffi/impala_ffi.kt`) und gegen
  Namenskollisionen mit eigenen Typen prüfen.
- **Keine neuen Testdateien** (`test/*.test.mjs`); Rust-Tests in vorhandenen Testmodulen sind erlaubt.
- **Nur lokal committen, nicht pushen.** Ein Push auf `main` stellt die PWA sofort live und startet die iOS- und
  Android-Builds. Am Ende fragen.
- **Parität**: Ändert sich sichtbares Verhalten, `docs/funktionen.json` anpassen und
  `npm run check:paritaet -- --schreiben` ausführen.
- **Darstellungsdichte**: Jede UI-Änderung muss in „Komfortabel“ und „Kompakt“ stimmen.
- Breite Suchen an den Agenten `scout` geben, fertig geplante Mehrdatei-Änderungen an `worker`.
- Mit dem Nutzer auf Deutsch, kurz; am Ende nur die Abschluss-Box.

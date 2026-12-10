# Arbeitsplan 10.12., 21:00–22:40: FFI-Umbau fortsetzen

Ausgangsstand: `main` lokal bei `a3ae511`, Arbeitskopie sauber, **nichts gepusht**. Fertig: Phase 0, typisierte Methoden
statt `dispatch` (`357c556`), Import ohne Sperre beim Lesen, `heft_items.rs`/`drive.rs` geteilt, Testmodule ausgelagert.
Ziel und Phasen: `docs/FFI-ZIELBILD.md`, Messbasis: `docs/ffi-umbau/vorher.json`, Beleg: `docs/ffi-umbau/BELEG.md`.

## Stand nachts (bis `e3954ce`, nichts gepusht)

Phasen 2, 3, 4 erledigt; Phase 1 Grundstock (`impala-app` mit `Session`) und ein Teil von Phase 6 erledigt.
Offen und als Prompt für die nächste Session übergeben: Phase 5 (Sperrmodell, vorher/nachher messen), Phase 6 Rest
(5 Dateien über 300 Zeilen, 23 `json!`), Phase 1 Rest (Sync-Import, Konflikte, Drive-Adapter in die Sitzung).
Details und Zahlen: `BELEG.md`, Abschnitt „Nacht 10.12.“.

## Abschluss (bis `c6e6592`, nichts gepusht)

Phase 5 (`65a5a21`), Phase 6 Rest (`d1b2eb7`) und Phase 1 Rest (`c6e6592`) erledigt, jede einzeln grün und
committet. Messungen und Kennzahlen: `BELEG.md`, Abschnitt „Abschluss 10.12.“. Offen: Log-Verdichtung unter der
Schreibsperre, 13 `json!`-Ausgaben, `impala-ffi` noch 9224 Zeilen; Android-/iPad-Bau prüft die CI.

## Stand 21:05

- **Schritt 2 weitgehend erledigt** (`e8f2e91`, `fdaf9c7`, `5c68bb6`, `97a94ff`): ai, sync, rag, lib, study_records, drive,
  ai_tools, decks, markdown und heft sind in Kind-Module geteilt. Clippy ist sauber, 107 Tests grün. Noch über 300 Zeilen,
  aber alle unter 415: sync 413, lib 391, ai/assistant 387, rag 385, heft_items 381, heft_library 355, drive 334, pages 329,
  card_ops 327, heft_build 325, study_records 316, conflicts 315, chats 312, cards 303.
  - Muster: `scratchpad/split-sections.mjs`. Teile, die private Elemente des Elternmoduls nutzen, ziehen ohne Änderung
    ins Kind um. Was das Elternmodul selbst braucht, bekommt `pub(super)`.
- **Befund Phase 1**: `Inner` hat 16 `impl Inner`-Blöcke in den FFI-Modulen, dazu `impl Host for Inner` und 588 Verweise.
  Viele dieser Methoden liefern UniFFI-Typen zurück. Ein Umzug nach `impala-app` heißt also, die ganze Fachschicht
  mitzunehmen. Neue Reihenfolge: **erst Phase 2** (Befehlsschicht, die Methoden liefern Fachtypen, die Hülle wandelt um),
  danach Phase 1 Modul für Modul.

## Stand 21:32

- **Phase 2 läuft** (`949f295` … `03d232b`): `impala_model::command` mit Trait `Command` und `PageCommand`,
  `DeckCommand`, `CardCommand`, `RecordCommand`. Die Hülle führt Befehle über `commands.rs` aus. Umgestellt sind
  alle Seiten-Änderungen, Seiten-Lebenszyklus und Verschieben, Stapel, Karten (ohne Bewerten/Rückgängig), Noten
  und Lernsitzungen. Jeder Schritt: Clippy sauber, 107 FFI-Tests grün, WASM neu gebaut, Swift-Bindings
  unverändert (`build:ios-core`, kein Diff).
- Offen in Phase 2: `pageCreate` (3 Stellen), `cardReview`/`cardReviewUndo`, Massenlöschen (`empty_card_trash`,
  `delete_all_cards`), chats, Tagesartikel, `gnFolderDelete`, `settingsSet`/`ui*`, Teilbaum-Workspace
  (`move_subtree_to_workspace`).

## Vor dem Start

- **Push nur auf ausdrückliches Ja**: `main` enthält PWA-Commits (gehen sofort live) und Änderungen in `android/`/`ios/`
  (Push startet den iOS-Build).
- Nur **eine** Session arbeitet in `core/` (gleiches Checkout, gemeinsamer `target/`-Ordner).

## Reihenfolge (jeder Schritt baut grün und wird einzeln committet)

1. **Phase 1 – Crate `impala-app`** (ca. 50 min). Ersetzt das leere `core/impala-core`. Hinein kommen `Inner`/`Shared`,
   `changes.rs` (`guard`, `CoreGuard`), `storage_care`, die Adapter `SyncStore` (sync.rs), `DriveStore` mit `NativeClock`,
   `Tokens` und `Stoppable` (drive.rs), `impala_tools::Host` (ai_tools.rs) sowie die `*_workflow_tests.rs`. `impala-ffi`
   hängt davon ab, die exportierte API bleibt gleich.
   - Erst lesen: `lib.rs` (Inner/Shared), `changes.rs`, die `Cargo.toml` von Workspace und Crates.
   - Prüfen: `cargo test -p impala-app -p impala-ffi`, `cargo clippy … -- -D warnings`. Der Formatbeleg
     (`tests/golden/ffi-events.json`) muss byte-gleich bleiben. `npm run build:ios-core` darf die Bindings nicht ändern.
2. **Große Dateien teilen** (ca. 25 min, mechanisch, gut als Lückenfüller): `ai.rs` 771, `lib.rs` 714, `sync.rs` 688,
   `rag.rs` 666, `study_records.rs` 594, `drive.rs` 564 Zeilen. Aufteilen in Kind-Module `src/<datei>/<thema>.rs` mit
   `use super::*` (Muster: `ae0d562`). Signaturen und Doc-Kommentare nicht anfassen, sonst ändern sich die UniFFI-Prüfsummen.
3. **Phase 2 anfangen – `impala_model::command` für Seiten** (ca. 25 min). Ein `Command`-Enum für
   `PageSetFavorite`/`Icon`/`Cover`/`Template`/`Tags` (die Methoden aus `357c556`) mit `check` und `to_event`, dazu ein
   Golden-Test (Payload byte-gleich). Danach `pages.rs` der FFI darauf umstellen.
4. **Wenn noch Limit übrig ist**: Log-Verdichtung beim Checkpoint außerhalb der Sperre (Phase 5). Nur mit Vorher-/Nachher-Lauf
   von `core/impala-ffi/examples/bench_workflows.rs`; kein Messwert darf schlechter werden.

## Abschluss

- `node tools/ffi-bericht.mjs nachher --tests`, dann `--vergleich vorher nachher`. Ergebnis in `BELEG.md` eintragen,
  den Phasenstand in `FFI-ZIELBILD.md`.
- Kotlin-Bindings und den Android-Bau prüft erst der GitHub-Lauf. Lokal kein Android-Bau, kein ungefragter Push.

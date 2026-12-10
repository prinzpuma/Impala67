# Beleg FFI-Umbau (Stand 2026-12-10)

Vorher: Commit `4061971`. Nachher: `71070a6`. Messwerte: `vorher.json`/`nachher.json`
(`node tools/ffi-bericht.mjs --vergleich vorher nachher`), `vorher-bench.txt`/`nachher-bench.txt`
(`cargo run -p impala-ffi --example bench_workflows --profile native`).

## Geht noch alles?

- **Gespeicherte Formate unverändert**: `format_golden_tests.rs` spielt einen festen Ablauf mit
  ~100 schreibenden Methoden. Die 108 Events (44 Arten) sind Byte für Byte gleich mit
  `core/impala-ffi/tests/golden/ffi-events.json`, das vor dem Umbau erzeugt wurde.
- **Tests**: 519 bestanden, 0 fehlgeschlagen (vorher 518 und 1 Fehlschlag, der Drive-v1-Test
  nach dem Entfernen von Drive-v1). Clippy mit `-D warnings` ist sauber. PWA: `sync`/`state` 11/11.
- **Nicht lokal geprüft**: Android-Bau und iPad-Bau (laufen in der CI). Kotlin- und Swift-Code ist
  gegen die neu erzeugten Bindings abgeglichen.

## Was ist besser?

| | vorher | nachher |
|---|---|---|
| Oberfläche wartet beim Lesen während eines Imports (max) | 834 ms | 154 ms |
| … typische Lesung (p50) | 0,26 ms (9 Lesungen gelangen) | 0,09 ms (360 Lesungen) |
| … während eines Checkpoints (max) | 84 ms | 57 ms* |
| Rohe `dispatch`-Aufrufe der Apps (Event-JSON von Hand) | 23 | 0 |
| Fehler, die die App unterscheiden kann | 2 Arten | 4 (`NotFound`, `Rule` dazu) |
| Tests grün | nein (1) | ja |
| Größte Datei der Hülle | 1100 Zeilen | 901 (`drive.rs`) |

\* Den Checkpoint habe ich nicht geändert; der Unterschied liegt im Messrauschen. Die
übrigen Benchmarks (Heft, Start, Sync) liegen gleich oder leicht besser. Diese Pfade habe ich
nicht geändert, die Unterschiede sind ebenfalls Rauschen.

Fehler behoben: Auf Android entfernte „Cover-Farbe wählen“ ein eigenes Cover-Bild nicht, und
„Icon entfernen“ entfernte das Icon nicht, weil Kotlin den `null`-Wert verschluckte.

## Abend 10.12. (bis `5b51acc`, Messwerte `abend.json`)

- **Große Dateien geteilt** (ai, sync, rag, lib, study_records, drive, ai_tools, decks, markdown,
  heft; Tests nach `src/<modul>/tests.rs`): Dateien über 300 Zeilen 12 → 6, alle unter 415.
- **Befehlsschicht (Phase 2) begonnen**: `impala_model::command` mit `PageCommand`, `DeckCommand`,
  `CardCommand`, `RecordCommand`, `ShelfCommand`, `ChatCommand`. Die Fachregeln (Stapel-Namen,
  Standard-Stapel, Teilbaum-Schutz, Ordner-Zyklen, Notenprüfung, Papierkorb-Pflicht beim Löschen)
  liegen jetzt im Kern statt in der Hülle. `json_payloads` in der Hülle 85 → 49.
- **Geht noch alles?** Golden-Test der Formate grün (Events byte-gleich), dazu Tests je Befehl mit
  dem genauen JSON-Text. 528 Tests bestanden, 0 fehlgeschlagen, Clippy sauber. Erzeugte
  Swift-Bindings nach jedem Schritt ohne Diff (App-Schnittstelle unverändert). Eine bewusste
  Änderung: `trash_page` meldet jetzt wie die übrigen Seiten-Methoden `NotFound` für unbekannte Seiten.
- Der Bericht zählt ausgelagerte `src/<modul>/tests.rs` jetzt als Test (vorher als Produktion).

## Nacht 10.12. (bis `e3954ce`, Messwerte `nachher.json`)

- **Phase 2 fertig** (`0559244`): übrige Änderungen der Hülle als Befehle (Seiten anlegen, Bewerten/
  Rückgängig, Massenlöschen, Tagesseiten/-artikel, Einstellungen, ui, Telemetrie, Arbeitsbereiche,
  `ensure_deck`, `heftBlob`); Tests mit genauem JSON-Text je Event-Art.
- **Phase 3** (`de2fcce`): `impala_heft::edit` (Strich/Bild/Text bauen, Seitenregeln, Lasso,
  Hintergrundseite, dataURL); Lasso-Methoden nehmen `HeftSelection` (Android/iPad angepasst).
- **Phase 1** (`a5066f6`): Crate `impala-app` ersetzt `impala-core`. `Session` (vorher `Inner`) mit
  Änderungsmeldung, Speicherpflege, Sync-Weitergabe (`connect_sink`) und `impala_tools::Host`;
  Ablauftests ohne UniFFI. Die Hülle hält nur Session + Rückruf der App.
- **Phase 4** (`fef8b5c`): Die letzten `dispatch`-Aufrufe der Apps (PDF-Import beider Apps, 8×
  `patchPage` im iPad) laufen über `import_pdf_page` bzw. die typisierten Seiten-Methoden.
  Kotlin-Bindings waren seit Phase 3 veraltet (CI-Diff) und sind neu erzeugt (`--nur-bindings`).
- **Phase 6 (Teil)** (`e3954ce`): Drive-Intervall/Sync-nach-Änderung als Kern-Methoden.
- **Geht noch alles?** 540 Tests bestanden, 0 fehlgeschlagen, Clippy sauber, Golden-Test der Formate
  grün, WASM-Kern passt (`check:core`, `state` 5/5). Statischer Abgleich aller Kern-Aufrufe in Swift
  und Kotlin gegen die Bindings: keine veralteten Aufrufe. Android-/iPad-Bau prüft erst die CI.
- `vorher → nachher`: `json_payloads` 83 → 23, Dateien über 300 Zeilen 11 → 5,
  `too_many_arguments` 8 → 5, App-`dispatch` 23 → 0 (der Bericht zählt 2 Kommentarzeilen).

## Abschluss 10.12. (Phase 5, Rest von 6 und 1)

- **Phase 5** (`65a5a21`): `Arc<RwLock<Inner>>` – Lesen parallel, Ändern nacheinander. Dafür
  `SqliteStorage` mit eigener `Mutex<Connection>`, Heft-`Slot` mit `OnceLock`/`Mutex`, Suche
  (`NoteSearch`) mit eigener kleiner Sperre in der Sitzung, 83 Lesestellen der Hülle auf `read()`.
  `Model::save_checkpoint` geteilt: `prepare_checkpoint(&self)` serialisiert unter der Lesesperre,
  `commit_checkpoint(&mut self)` schreibt und speichert neu, falls sich Revision/`base_seq` inzwischen
  geändert haben. `busy.rs` bleibt als Diagnose (Halter je Thread).
- **Phase 6 Rest** (`d1b2eb7`): sync, rag, ai/assistant, heft_items, conflicts in Kind-Module geteilt
  (keine Datei der Hülle über 300 Zeilen). `impala_model::command::chat_message` (Nachrichten des
  KI-Assistenten) und `command::ReviewUndo` (Rückgängig-Eintrag des Lernens) mit Tests auf den
  genauen JSON-Text.
- **Phase 1 Rest** (`c6e6592`): Fremd-Import (`import_remote`/`settle_remote`), Konflikte
  (vormerken, auflisten, entscheiden) und die Drive-Ablage liegen in `impala-app`. Über den Griff
  `SessionHandle` stellt die Sitzung `SyncAdapter` (`SyncStore`) und `DriveAdapter`/`DriveClock`
  bereit; die Hülle liefert nur `CoreHandle` (ihre Sperre mit Änderungsmeldung). Ablauftests ohne
  UniFFI in `impala-app`.
- **Geht noch alles?** 546 Tests bestanden, 0 fehlgeschlagen, Clippy sauber, Golden-Test der
  Formate grün, WASM-Kern neu gebaut und passend (`check:core`, `state` 5/5). Swift- und
  Kotlin-Bindings neu erzeugt: nur die Doc-Zeile von `ImpalaCore` hat sich geändert.

### Messung Phase 5 (`bench_workflows`, Profil `native`)

Rohdaten: `p5-vorher-bench.txt` (2 Läufe), `p5-nachher-bench.txt` (4 Läufe + Gegenprobe alt/neu).

| Messwert | vorher | nachher |
|---|---|---|
| Lesen während Checkpoint, p50 | 62,7 / 0,3 ms | 0,09–0,11 ms |
| Lesen während Checkpoint, max | 62,7 / 72,1 ms | 0,9–42 ms (meist < 3 ms) |
| Lesen während Import, max | 231 / 250 ms | ~155–165 ms |
| Import | 973 / 949 ms | 777 / 806 ms |
| Kaltstart | 303 / 316 ms | ~264–281 ms |
| Warmstart | 19,2 / 19,0 ms | ~17 ms |
| Checkpoint speichern | 0,74 / 0,86 ms | 0,76–1,04 ms |
| Rückgängig/Wiederholen | 7,1 / 13,9 ms | 7,5–9,7 ms |

„Checkpoint speichern“ und „Rückgängig“ schwanken zwischen Läufen stark. Eine Gegenprobe mit
dem alten und dem neuen Stand im selben Profil zeigt keinen Unterschied (Notiz+Checkpoint p50 alt
1,38–1,74 ms, neu 1,34–1,91 ms; Rückgängig p50 alt 4,13–4,22 ms, neu 4,16–4,29 ms).

### `vorher → nachher` (`node tools/ffi-bericht.mjs --vergleich vorher nachher`)

| Kennzahl | vorher | nachher |
|---|---|---|
| Zeilen Produktion | 10055 | 9224 |
| Dateien über 300 Zeilen | 11 | 0 |
| `json!`-Payloads | 83 | 13 |
| `too_many_arguments` | 8 | 5 |
| App-`dispatch` | 23 | 2 (Kommentarzeilen) |
| Tests bestanden / fehlgeschlagen | 518 / 1 | 546 / 0 |
| `unwrap` in Produktion | 2 | 2 |

## Noch offen

- Die Log-Verdichtung (`compact_local`, bis ~300 ms, wenn fällig) läuft beim Checkpoint noch unter
  der Schreibsperre.
- 13 `json!` bleiben in der Hülle: Antworten der KI-Werkzeuge, Statistik-Ausgaben, Seiten-Meta,
  Chat-Liste. Das sind Ausgaben an die App und keine gespeicherten Formate.
- `impala-ffi` hat 9224 Zeilen (Ziel ~5.000), dazu 10 `impl Inner`-Blöcke mit Fachmethoden.
- Android- und iPad-Bau prüft erst die CI. Lokal ist nur das Erzeugen der Bindings geprüft.

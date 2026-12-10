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

## Noch offen (laut `docs/FFI-ZIELBILD.md`)

- Phase 1 (Crate `impala-app`) und Phase 2 (Befehlsschicht statt `json!`): `json_payloads` steht
  bei 85, `too_many_arguments` bei 8.
- Checkpoint außerhalb der Sperre serialisieren.
- Weitere Dateien über 300 Zeilen: 12 (u. a. `drive.rs`, `ai.rs`, `sync.rs`, `rag.rs`). Aus
  `heft_items.rs` wurden 5 Dateien, davon liegen 2 noch knapp darüber (393 und 334 Zeilen).
- `app_dispatch_aufrufe` im Bericht zählt noch 4 Kommentarzeilen mit (echte Aufrufe: 0).

# Rust-Kern: Kurzregeln

Allgemeine Regeln: `../AGENTS.md`. Neues Crate oder Neufassung aus JS: zusätzlich `AGENT-REGELN.md` lesen.

## Ablauf bei einer Änderung
1. Logik samt Test im passenden Fach-Crate ändern, nicht in den Hüllen `impala-wasm` (PWA) und `impala-ffi` (Android/iPad).
2. Neue Funktion für die Oberflächen? In **beiden** Hüllen freigeben, sofern alle Versionen sie brauchen.
3. `npm run check:changed` prüft die geänderten Crates (Clippy, Tests).
4. Erzeugtes neu bauen und mitcommitten:
   - alles, was in die PWA eingeht: `npm run build:core`
   - alles in `impala-ffi/src/`, **auch Doc-Kommentare** (sie stecken in den UniFFI-Prüfsummen): `npm run build:ios-core` und `npm run build:android-core`

## Fallen
- Nie `--workspace --all-targets` bauen: Der Speicher reicht dafür nicht. Nur betroffene Crates (`-p …`); `.cargo/config.toml` begrenzt auf 4 Jobs.
- Gespeicherte und synchronisierte Formate bleiben austauschbar. Golden-Dateien (`tests/golden/`) nicht anpassen, nur damit ein Test grün wird: Sie belegen, dass alte Daten lesbar sind.
- Kein `unsafe`, keine Panics bei fremden Eingaben.
- Sortieren in WASM-Crates über `impala_sort::SortExt` statt `sort_by` (spart je Stelle etwa 4 KB).
- Kommentare auf Deutsch, `cargo fmt -p <crate>`.

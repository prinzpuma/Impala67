# Android-App: Kurzregeln

Allgemeine Regeln: `../AGENTS.md`. Vor größeren Änderungen `PORTING.md` lesen (Aufbau, CSS → Kotlin, Daten, native Bausteine).

- **Nicht selbst mit Gradle bauen**, außer der Nutzer will es. Ohne Bau geprüft heißt: im Bericht so sagen.
- Auf Nebenzweigen baut `android-check.yml` eine Debug-APK, auf `main` läuft es nicht. Kotlin-Fehler fallen dort sonst erst beim Release auf: Größere Änderungen daher über einen Nebenzweig, oder `gh workflow run android-check.yml --ref main`.
- Daten nur über `ImpalaStore`; Logik gehört in den Kern (`../core/`), nicht nach Kotlin.
- `app/src/main/java/uniffi/` ist erzeugt: nie ändern, nie ganz lesen (rund 32.000 Zeilen), nur gezielt mit `rg` in der Datei suchen.
- Funktion aus dem Katalog umgesetzt → `// funktion: <id>` und Status in `../docs/funktionen.json` löschen.

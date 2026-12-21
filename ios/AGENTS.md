# iPad-App: Kurzregeln

Allgemeine Regeln: `../AGENTS.md`. Aufbau und Stand: `README.md`; Übernahme aus der PWA: `../android/PORTING.md` §1.

- Baut nur auf macOS. Unter Linux/Windows prüft erst `ios-build.yml` nach dem Push, ob Swift kompiliert: Typen besonders sorgfältig prüfen (z. B. `Float`/`CGFloat`/`Double`) und den Lauf danach ansehen (`gh run list --workflow ios-build.yml --limit 1`).
- Daten nur über `ImpalaStore`; Logik gehört in den Kern (`../core/`), nicht nach Swift.
- `Impala67/Core/Generated/` und `Bindings/` sind erzeugt: nie ändern, nie ganz lesen (rund 33.000 Zeilen), nur gezielt mit `rg` in der Datei suchen.
- Funktion aus dem Katalog umgesetzt → `// funktion: <id>` und Status in `../docs/funktionen.json` löschen.

@AGENTS.md

# Claude-Code-Ergänzungen

- **Sprache**: Mit dem Nutzer auf Deutsch kommunizieren.
- **Rechner**: Entwickelt wird unter Linux und Windows 11. Welches System läuft, steht in der Umgebung der Sitzung; Skripte und Doku plattformneutral halten.
- **Dev-Server** (`.claude/launch.json`): `impala67` (Port 8000) ist die App des Nutzers mit echten Daten und MCP-Bridge. `impala67-test` (Port 8011) hat eine eigene, leere Datenbank – dort darf frei ausprobiert werden.
- **Einfach machen**: Änderungen direkt umsetzen, ohne vorher um Zustimmung zu fragen (Git sichert alles ab). Jede Änderung im Code bis zu allen Aufrufern und Folgepfaden zu Ende verfolgen; Tests nur gezielt.
- **Live-Prüfung**: `impala_*`-Tools laden → `impala_targets` → falls kein Tab: `preview_start impala67`. Regeln für die App des Nutzers: `AGENTS.md` §7.
- **Bereichsregeln**: `core/`, `android/` und `ios/` haben eigene `AGENTS.md`; sie laden beim Arbeiten dort von selbst.
- **Skills**: `cloudflare-sync-v4` (Sync), `web-oberflaeche` (PWA-UI, Performance), `veroeffentlichen` (Release, Offline-Cache).
- **Delegation**: Kleine Aufgaben selbst erledigen. Breite Suchen über viele Dateien → Agent `scout`. Fertig geplante Mehrdatei-Änderungen → Agent `worker`. Kein Agent für Einzeiler.

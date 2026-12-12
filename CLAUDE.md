@AGENTS.md

# Claude-Code-Ergänzungen

- **Sprache**: Mit dem Nutzer auf Deutsch kommunizieren.
- **Shell**: Hauptrechner ist Windows 11. Bash (Git Bash) und PowerShell sind verfügbar; Befehle in Doku/Skripten plattformneutral halten (`node`-Skripte statt `.bat`/`.sh`).
- **Dev-Server**: `python -m http.server 8000 --directory web` → `http://localhost:8000` (in Claude Code über `.claude/launch.json` als `impala67` startbar). Ohne Python: `node tools/serve.mjs [port]` (`impala67-node`, Port 8011).
- **Einzeltests**: `node --test test/<name>.test.mjs` (ai, editor, heft, state, sync). Danach bei Bedarf `npm run verify`.
- **Live-Prüfung & Live-Design-Prototyping**: Der MCP-Server `impala67` (`.mcp.json`) verbindet sich mit der offenen App im Browser (Ablauf: `impala_*`-Tools laden → `impala_targets` / `impala_get_diagnostics` → falls kein Tab: `preview_start impala67`). Die iPad-App erreicht dieselbe Bridge über WLAN (`mcp/lan-setup.mjs`, Port 8766, Testauftrag: `docs/IPAD-TESTAUFTRAG.md`). Hängt die Bridge an der echten App des Nutzers, **keine ungefragten `dispatch`-Aufrufe** – aber **UI-/Design-Varianten (Farben, Layout, Animationen, Umschalt-Leisten) unbedingt zuerst live per `impala_eval` als temporäres `<style>`/Overlay direkt im Tab des Nutzers testen lassen**, bevor Dateien geändert oder gepusht werden (siehe `AGENTS.md` §7).
- **Skills**: Projekt-Skills liegen in `.claude/skills/` (z. B. `cloudflare-sync-v4` vor Sync-Arbeiten laden).
- **Einfach machen**: Änderungen direkt umsetzen, ohne vorher um Zustimmung zu fragen (Git sichert alles ab). Statt vieler Testläufe jede Änderung im Code bis zu allen Aufrufern und Folgepfaden zu Ende verfolgen; Tests nur gezielt.
- **Android-APK**: Die APK (`./gradlew assembleDebug` o. Ä.) **nur nach Rückfrage** beim Nutzer bauen.
- **Delegation**: Kleine Aufgaben selbst erledigen. Breite Suchen über viele Dateien → Agent `scout`. Fertig geplante Mehrdatei-Änderungen → Agent `worker`. Kein Agent für Einzeiler.

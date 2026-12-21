---
name: veroeffentlichen
description: Impala67 veröffentlichen – PWA-Deploy per Push, Android-Release (APK) über GitHub Actions starten, iPad-IPA, automatische Versionen, Service-Worker-Cache und APP_FILES. Laden bei „release“, „veröffentlichen“, „neue APK“, bei neuen Dateien in web/ und bei Update- oder Offline-Cache-Problemen.
---

# Veröffentlichen

| Was | Wie | Wann |
|---|---|---|
| PWA | Push auf `main` → `deploy-pwa.yml`, nach etwa einer Minute live | mit jeder fertigen Änderung |
| Android-APK + GitHub-Release | `release.yml`, **nur manuell gestartet** | nur wenn der Nutzer ein Release will |
| iPad-IPA (unsigniert) | `ios-build.yml` bei Änderungen in `ios/` oder `core/impala-ffi/` | automatisch |

## Android-Release starten

1. Alles committet und auf `main` gepusht? Der Workflow baut den Stand auf GitHub, nicht den lokalen.
2. `gh workflow run release.yml --ref main -f release_type=patch` (`minor`/`major` nur auf Wunsch; feste Nummer: `-f release_type=manual -f manual_version=2.3.0`)
3. `gh run list --workflow release.yml --limit 1` → Link zum Lauf nennen. Er dauert gut 10 Minuten; danach rollt er auch die PWA mit der Release-Version aus.

Ein von Hand gepushter Tag startet kein Release.

## Versionen und Offline-Cache

- Versionen nie von Hand ändern (`package.json`, `web/version.json`, `CACHE` im Service Worker): Die CI leitet sie aus den Release-Tags ab (`version-from-tags.mjs`, `set-version.mjs`).
- Neue Datei in `web/` → in `APP_FILES` in `web/service-worker.js` eintragen. `npm run check:pwa` findet nur fehlende statische JS-Importe – CSS, Worker und dynamische Importe selbst prüfen.
- Die App muss ganz ohne Netz starten, auch der WASM-Kern.
- `web/assets.json` (Delta-Updates) entsteht nur in der CI. Änderungen am Update-Ablauf: `node --test test/update-browser.e2e.mjs`.

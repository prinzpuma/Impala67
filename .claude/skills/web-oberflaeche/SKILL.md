---
name: web-oberflaeche
description: Regeln für die PWA-Oberfläche von Impala67 – Layout, CSS, Touch, iPad/Safari, Tippen und Scrollen ohne Ruckeln, Speicherlecks. Laden bei Änderungen an web/css/, an Rendering, Editor- oder Heft-Bedienung und bei Performance-Problemen.
---

# PWA-Oberfläche

## Layout und Touch
- CSS liegt in `web/css/` (je Bereich eine Datei, Farben und Maße in `tokens.css`).
- Jede Änderung muss in „Komfortabel“ (Standard) und „Kompakt“ (`body.density-compact`) sowie hell und dunkel stimmen.
- Keine Handy-Oberfläche: Hochformat am Telefon zeigt nur `#rotateHint`. Das Desktop-Layout muss bis etwa 640 px Breite benutzbar bleiben (Tablet-Umbruch bei 1024 px).
- Touch-Ziele mindestens 44 × 44 px; Textkontrast mindestens 4,5:1.
- iOS Safari: Safe-Area-Abstände (`env(safe-area-inset-*)`), `overscroll-behavior: contain` in Vollbild-Containern, wechselnde Höhe bei offener Tastatur.
- Beim Wechsel von Tab oder Ansicht müssen Dialoge, Paletten und Popups zugehen.

## Schnell bleiben
- Tippen und Tippziele reagieren sofort (Ziel < 50 ms); Schweres in den Rust-Kern, einen Worker oder `requestIdleCallback`.
- In Schleifen nie Layout lesen (`offsetHeight`, `getBoundingClientRect`) und Stile schreiben mischen: erst alles lesen, dann schreiben.
- Listener und Observer beim Schließen einer Ansicht wieder lösen; Animationen und Abfragen pausieren, wenn die Seite unsichtbar ist.
- Vor dem Optimieren messen: `impala_get_performance_trace`.

## Prüfen
Live im Browser über die MCP-Bridge oder den Dev-Server `impala67-test` (Port 8011: eigene, leere Datenbank). Danach `npm run check:changed`.

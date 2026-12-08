# UI-Inventar (PWA, Stand Dezember 2026)

Grundlage für das Redesign: **Wo** jedes Bedienelement sitzt, bleibt gleich – nur das **Aussehen** ändert sich.
Die PWA ist die Vorlage; Android und iPad übernehmen dieselbe Anordnung (`docs/PARITAET.md`).
Stil-Entwürfe dazu: Artifact „Impala67 – Stil-Entwürfe“ (sechs Richtungen, gleiche Anordnung).

## Grundgerüst (drei Spalten)

```
┌──────────────┬─────────────────────────────────────┬──────────────┐
│ Seitenleiste │ Tab-Leiste                          │ KI-Panel     │
│  Kopf-Tabs   ├─────────────────────────────────────┤  Kopf        │
│  Baum        │ Hauptbereich (Home / Notiz / Heft / │  Verlauf     │
│              │ PDF / Chat / Karten / …)            │              │
│  Fuß-Knöpfe  │                                     │  Composer    │
└──────────────┴─────────────────────────────────────┴──────────────┘
                                         KI-Knopf (schwebend) ◉ unten rechts
```

- Seitenleiste `#sidebar` – Breite ziehbar (`#sidebarResizer`, 200–420 px, Doppelklick = Standard), einklappbar.
- KI-Panel `#panel` – rechts, einklappbar; zu: schwebender KI-Knopf `#btnAiFab` unten rechts (in Heften ausgeblendet).
- Handy hochkant: nur Hinweis „Bitte quer halten“ (`#rotateHint`).

## 1. Seitenleiste (links)

| Element | Position | Funktion | Fundstelle |
|---|---|---|---|
| Home `#btnHome` | Kopfzeile, links (mit Text) | Startseite | `web/index.html:170` |
| Chats `#btnChatTab` | Kopfzeile, Symbol | Großer Chat | `index.html:174` |
| Karteikarten `#btnAnki` | Kopfzeile, Symbol | Decks/Lernen | `index.html:179` |
| KI-Zeitstrahl `#btnZeitstrahl` | Kopfzeile, nur mit Beta-Lernfunktionen | Zeitstrahl | `index.html:184` |
| Suchen `#btnSearchToggle` | Kopfzeile, ganz rechts | Suche | `index.html:188` |
| Baum `#tree` | Mitte, scrollt | Bereiche (z. B. „Privat“) mit Seiten/Heften, aufklappbar | `index.html:192`, `web/render.js:316` |
| Bereich-Kopf „+“ | rechts am Bereichsnamen | Neu anlegen → Auswahl Notiz-Seite / Heft | `render.js:316` |
| Zeilen-Knöpfe „+“ / „⋯“ | rechts an jeder Baumzeile (Hover) | Unterseite / Seitenmenü | `render.js:567-585` |
| Tabs in der Seitenleiste | optional statt oben (`tabs-in-sidebar`) | offene Tabs als Liste | `render.js:417-451` |
| Wissensgraph `#btnGraph` | Fuß | Graph der Verknüpfungen | `index.html:195` |
| Bibliothek `#btnLibrary` | Fuß | Regal/Bibliothek | `index.html:199` |
| Papierkorb `#btnTrash` | Fuß | Papierkorb | `index.html:203` |
| Einstellungen `#btnSettings` | Fuß, ganz unten | Einstellungen | `index.html:207` |

## 2. Tab-Leiste (oben im Hauptbereich)

| Element | Position | Funktion | Fundstelle |
|---|---|---|---|
| Seitenleiste ein/aus `#btnSidebarToggle` | ganz links | linke Spalte klappen | `render.js:615` |
| Zurück / Vor | daneben | Verlauf, deaktiviert ohne Ziel | `render.js:616-617` |
| Tabs `.tabchip` | Mitte | Symbol, Titel, ✕ | `render.js:618-630` |
| Neuer Tab `#btnTabNew` | rechts hinter den Tabs | „+“ | `render.js:633` |

## 3. Startseite

| Element | Position | Funktion | Fundstelle |
|---|---|---|---|
| Datum, Begrüßung | oben links | „Guten Abend.“ + Lernstand | `web/home-view.js:99-109` |
| „+ Neue Seite“ | oben rechts | neue Seite | `home-view.js:111` |
| Zahnrad „Startseite anpassen“ | oben rechts daneben | Einstellungen → Home | `home-view.js:112` |
| Warn-Banner | unter dem Kopf, nur bei Bedarf | Konflikte, Backup jetzt/später/einrichten | `home-view.js:116-122` |
| „Weitermachen“-Karte | große Karte | letzte Seite mit Vorschau | `home-view.js:125-127` |
| Angeheftete Seiten | darunter | Favoriten | `home-view.js:130` |
| „Heute fällig“ | Karte links unten | fällige Karten → Lernen | `home-view.js:144-147` |
| „Diese Woche gelernt“ | Karte rechts unten | Wochenziel, Tagesbalken, „Ziel ändern“ | `home-view.js:151-154` |
| Tagesartikel | ganz unten | KI-Tagesartikel / „Erneut versuchen“ | `home-view.js` |

## 4. Notiz-Seite (Editor)

| Element | Position | Funktion | Fundstelle |
|---|---|---|---|
| Brotkrumen | Kopfzeile links | Bereich / Elternseiten / Seite | `render.js:811-824` |
| „Teilen“ | Kopfzeile rechts | Menü: PDF, Markdown, Link | `render.js:771-779` |
| Stern | rechts daneben | Favorit | `render.js:772` |
| „⋯“ Seitenmenü | ganz rechts | Rückgängig/Wiederholen, Export, Verlauf, PDF, Icon/Cover, Karten aus Markierungen, Duplizieren/Vorlage, Verschieben, Papierkorb | `render.js:773-800` |
| Icon / Cover-Knöpfe | über dem Titel (Hover) | Seitensymbol, Titelbild | `render.js:705-709` |
| Titel `#pageTitle` | groß oben | Seitentitel | `render.js:714` |
| Rückverweise-Chip | unter dem Titel | „verlinkt von …“ | `render.js:804-807` |
| Block-Griff ⋮⋮ | links neben jedem Block (Hover) | ziehen; Klick → Block-Menü | `web/editor.js:563` |
| Block-Menü | am Griff | Typ ändern, Farbe, Duplizieren, Kopieren, Karte, Löschen | `web/editor-menus.js:266-292` |
| Slash-Menü | an der Schreibmarke nach „/“ | Blöcke einfügen | `editor-menus.js:99-141` |
| Link-Menü | an der Schreibmarke | Seiten verlinken | `editor-menus.js:227-241` |
| Formel-Popover | an der Formel | Formel bearbeiten | `editor-menus.js:297-307` |

Es gibt keine feste Formatierungsleiste und kein Auswahl-Menü (Formatierung über Markdown, Slash und Block-Menü).

## 5. Heft (Handschrift)

| Element | Position | Funktion | Fundstelle |
|---|---|---|---|
| Ecke oben links | links | Seitenleiste, Zurück/Vor, Seitenübersicht | `web/heft-toolbar-ui.js:118-124` |
| Werkzeug-Pille `.heft-float` | oben mittig, schwebend | Stifte 1–3 (Favoriten), Marker, Radierer, Lasso, Laserpointer, Bilder, Rückgängig/Wiederholen, Einklappen | `heft-toolbar-ui.js:26-145` |
| Schreib-Optionen | Ablage unter der Pille, verschiebbar | Farbe, Strichstärke | `heft-toolbar-ui.js:94-102` |
| Radierer-Optionen | Ablage, verschiebbar | Größe, Modus | `heft-toolbar-ui.js:107-114` |
| Ecke oben rechts | rechts | KI-Chat, Seite hinzufügen | `heft-toolbar-ui.js:150-152` |
| Seitenzahl | unter der Seite | „Seite 1“ | – |
| Eingeklappt | kleine Pille | Leiste wieder ausklappen | `heft-toolbar-ui.js:80` |

Lasso (`heft-lasso.js`), Vorlagen/Seiten (`heft-pages-ui.js`), Scanner (`heft-scanner-ui.js`) haben eigene Menüs, hier noch nicht einzeln erfasst. Die Seitenübersicht nutzt die Baukasten-Knöpfe (`icon-btn`, `link-btn`, `tonal`, `danger`); Werkzeugleiste und Popups liegen in einer Schicht in `css/heft.css` (Stifte, Ablage, Eckknöpfe, Popups, Seitenübersicht, Scanner).

## 6. PDF-Ansicht

| Element | Position | Funktion | Fundstelle |
|---|---|---|---|
| Ein-/Ausklappen, Titel, Seitenzahl | Leiste oben links | – | `web/pdfs.js:194-199` |
| Zoom-Pille − 100 % + | Leiste Mitte | Zoom | `pdfs.js:203-208` |
| An Breite anpassen, Vollbild, In Tab öffnen, Herunterladen | Leiste rechts | – | `pdfs.js:212-223` |
| Höhen-Griff | unten | Höhe ziehen (Doppelklick = Standard) | `pdfs.js:231` |

## 7. KI-Panel (rechts) und großer Chat

| Element | Position | Funktion | Fundstelle |
|---|---|---|---|
| KI-Status `#aiStatusChip` (`.chip` mit `.status-dot`) | Kopf links | erreichbar/offline | `index.html:224` |
| Titel „KI-Coach“ | Kopf links | – | `index.html:225` |
| Verlauf, Neuer Chat, Als Tab öffnen, Einklappen ✕ | Kopf rechts | – | `index.html:228-231` |
| Verlauf-Menü `#chatHistMenu` | Dropdown unter dem Kopf | alte Chats | `render.js:1329` |
| Nachrichten | Mitte | eigene rechts, KI links; Werkzeuge: Kopieren, Anpassen, Rückgängig, Bearbeiten | `render.js:995-1000, 1467-1480` |
| Kontext-Chip | im Composer oben | aktuelle Seite im Kontext | `index.html:239` |
| Eingabefeld | Composer Mitte | „Frag deinen KI-Coach…“ | `index.html:242` |
| „+“ Anhang | Composer unten links | Menü: Datei, Heftseite als Bild, Erwähnen @ | `index.html:246, 267-271` |
| Modell | daneben | Modell-Menü | `index.html:247, 254` |
| Mikrofon | unten rechts | Spracheingabe (Alt+Leertaste) | `index.html:251` |
| Senden ↑ | ganz rechts unten | – | `index.html:252` |
| Großer Chat | eigener Tab | gleicher Composer (`.composer`), Chat-Liste mit Auswahl/Löschen | `render.js:533-545, 1350-1427` |

## 8. Karteikarten

| Element | Position | Funktion | Fundstelle |
|---|---|---|---|
| Decks-Übersicht | Hauptbereich | Stapel, fällig, lernen | `web/render-anki.js` |
| „Antwort zeigen“ | unter der Karte | aufdecken | `controller.js:46` |
| Bewertung Nochmal / Schwer / Gut / Einfach | Leiste unter der Karte | FSRS-Bewertung | `render.js:1612` |
| Zurück zu den Decks | oben | Lernmodus verlassen | `render-anki.js:172` |

## 9. Einstellungen (Dialog)

Navigation links (`renderSettingsShell` in `web/settings-renderer.js`, Abschnitte `SETTINGS_SECTIONS` in `web/settings-schema.js`):
Übersicht · KI · Darstellung · Lernen · Sync & Backup · App & Speicher. Inhalt rechts, Suche oben in der Navigation (Strg K).

- **Übersicht**: je eine Statuszeile für KI (`#overview-ai`), Sync, Backup, Speicher und Version, jeweils mit Sprung in den Bereich.
- **KI**: oben der Status „KI bereit / nicht erreichbar / Einrichtung fehlt“ (`aiStatusView`, Knopf „Erneut prüfen“ `#btnRecheckAI`) mit genau einem nächsten Schritt; darunter Modell (Suche, Favoriten), Anbieter als Liste mit Zustandspunkt (Impala AI über den Sync-Schlüssel, Google, OpenAI, lokal) – Bearbeiten klappt die Zeile auf, Entfernen fragt über `UI.confirmStack`; dann Lokale KI (Semantische Suche/Embeddings) und Verhalten (App-Werkzeuge, Systemprompt).
- **Sync & Backup**: Cloudflare Live-Sync, Google Drive, Privatsphäre („KI-Schlüssel mitsynchronisieren“, gilt für beide Wege), Backup & Wiederherstellung, weitere Exporte, Erweitert.
- **App & Speicher**: Speicherbalken und Aufteilung, App-Updates, Experimente, Gefahrenzone, Für Entwickler.
- Bausteine: `web/settings-ui.js` (Zeile, Schalter, Feld, Statuszeile, Gruppe, Aufklapper) – Aussehen nur aus `ui.css`, `css/settings.css` regelt Lage und Abstände.

## 10. Weitere Ebenen

- Dialoge über `#overlay`, alle mit `UI.dialog()`: Neu anlegen (Notiz-Seite / Heft, Vorlagen), Verlauf, Icon, Cover (`render.js`), Umbenennen, Verschieben (`app-dialogs.js`), Bestätigen (`U.confirm`), Stapel-Optionen, Karten-Import/-Export (`extras.js`), Karten-Editor (`render-anki.js`), Bibliothek Neu/Ordner/Heft/Heftoptionen (`library.js`), Tagesartikel (`home-article.js`), Pausen (`lernzeit.js`), Zeitstrahl anlegen/Lektion/Assistent/Quelle (`zeitstrahl-*.js`), Heft-Import/-Export (`heft-import.js`). Über offenen Dialogen bzw. dem Heft-Scanner: `UI.openStackDialog`/`UI.confirmStack` (QR-Scanner, Gerät koppeln, „Scans verwerfen?“). Eigenes Layout behalten nur der Sync-Konflikt-Dialog (`conflict-ui.js`) und die KI-Änderungsvorschau (`openChangePreview`), nutzen aber dieselben Knöpfe.
- Papierkorb: Filter-Chips, „Papierkorb leeren“, je Zeile Wiederherstellen / Endgültig – `render.js:888-925`
- Toasts unten (`U.toast`, `web/util.js`)
- Zeitstrahl, Wissensgraph, Bibliothek: eigene Vollansichten (`zeitstrahl*.js`, `graph.js`, `library.js`), noch nicht einzeln erfasst

## Für das Redesign festhalten

- Anordnung bleibt: Kopf-Tabs oben in der Seitenleiste, Fuß-Knöpfe unten, Tab-Leiste über dem Inhalt, Seitenaktionen rechts oben, KI rechts mit Composer unten.
- Beide Dichten (Komfortabel = Standard, Kompakt) müssen stimmen; hell und dunkel.
- Farben, Radien, Schatten, Schrift, Größen laufen über `web/css/tokens.css` – ein neuer Stil beginnt dort (z. B. `--radius-btn` für die Form aller Knöpfe, `--radius-row` für alle anklickbaren Zeilen wie Seitenbaum, Tabs, Menü- und Navigationseinträge, `--menu-bg`/`--shadow-pop` für alle Menüs).

## CSS- und Markup-Aufbau (PWA)

Ladereihenfolge in `web/index.html` = Kaskade:

| Datei | Inhalt |
|---|---|
| `css/tokens.css` | einzige Quelle für Farben, Flächen, Abstände, Radien, Schatten, Bewegung, Ebenen; Hell (`body.light`), Kompakt (`body.density-compact`, nur Größen) |
| `css/base.css` | Reset, Schrift, Icons, Übergänge, Touch-Grundregeln, Scrollleisten |
| `css/layout.css` | App-Raster (Seitenleiste · Inhalt · KI-Panel), Breakpoints |
| `css/ui.css` | Baukasten: Knöpfe (`.primary`, `.tonal`, `.quiet`, `.danger`, `.mini`, `.icon-btn`, Größen `.btn-sm`/`.btn-lg`, Textknöpfe `.link-btn`/`.text-link`), Felder (`.field`, `.search-field`), `.switch`, `.seg`, `.tabs`, `.chip`, `.badge`, `kbd`, `.status-dot` (`is-ok`/`is-warn`/`is-bad`/`is-busy`), `.card`, `.choice`, `.progress`, Menüs, Dialoge, Toasts (`.toast.warn`, `.toast-fixed`) |
| `css/editor.css`, `css/heft.css`, `css/chat-start.css` | Editor, Heft, Chat-Startseite |
| `css/nav.css`, `page.css`, `chat.css`, `anki.css`, `lernen.css`, `settings.css`, `overlays.css`, `home.css`, `library.css`, `zeitstrahl.css`, `shelf.css` | je ein Bereich; nur Lage und Besonderheiten, Aussehen der Bausteine kommt aus `ui.css` (z. B. Chat-Eingabe `.composer` in `chat.css` für Panel und großen Chat) |
| `beta-ui.css` | Beta-Design, nur mit `body.beta-ui` (Einstellungen → App & Speicher → Experimente, standardmäßig aus). Anordnung wie im Standard, eine Form je Dichte: Komfortabel rund, abgeleitet aus zwei Werten (Bereiche, Karten, Menüs `--radius-lg`; Kopfzeilen mit `--bar-pad` Luft ringsum; Knöpfe, Tabs, Zeilen `--radius-lg` − `--bar-pad`, passt genau in die Ecke), jeder Bereich trägt seine Kopfzeile selbst (Home-Leiste, Tab-Leiste, KI-Kopf, ohne Trennstrich darunter), Tabs so breit wie ihr Titel; Tab-Stil wählbar (`impala67BetaTabs`, `body.beta-tabs-reiter`): „Kopfzeile“ (Standard, erste Zeile im Inhalt) oder „Reiter“ (Komfortabel mit Tabs oben: Karteikarten-Reiter am Inhalt, der vordere geht nahtlos in die Seite über); Kompakt eckig (alle Radius-Tokens 0). Notizen und Titel in Literata (`--font-read`, `--font-display`, Dateien in `fonts/`), warmgrauer Hintergrund mit weißer Inhaltsfläche (dunkel: fast schwarz, Inhalt heller), Karteikarte mit roter Kopflinie. Fast nur Token-Überschreibungen; Bewährtes wandert nach `tokens.css`/`ui.css`. |

Regeln:
- Hover ist neutral (`--hover`), Auswahl trägt die Akzentfarbe (`--selected`); Knopfform immer `--radius-btn`, Zeilenform immer `--radius-row` – nie feste Pixelwerte, sonst folgt das Element keiner Design-Variante.
- Menüs entstehen aus Daten mit `UI.menu()` (`web/ui.js`): Einträge, Trenner, Überschriften, Untermenüs (`submenu`, Kopf `back`). Lage, Schließen, Untermenü-Wechsel und Pfeiltasten regelt `web/popovers.js`; Aktionen hängen wie bisher an `data-*`.
- Dialoge: `.modal` im `#overlay` über `UI.openDialog(overlay, { title, icon, hint, body, actions, size })` – gleicher Kopf (Titel, Schließen-X), gleiche Aktionszeile (`.modal-actions`). Ein Dialog über einem offenen Dialog (z. B. aus den Einstellungen) öffnet `UI.openStackDialog()` als `.stack-dialog`; Rückfragen dort `UI.confirmStack()`.
- Dialog-Inhalt nur aus Bausteinen: Felder `UI.field()` (`.field`), Kästchen `UI.check()` (`.check`), Auswahlkarten `.choice-grid`/`.choice`, Auswahllisten `.modal-list` mit `.menu-item`. Schließende Aktionen (`close: true`) tragen `data-overlay-close`, das Kreuz `#btnCloseOverlay`; keine Inline-Styles.
- `[hidden]` blendet immer aus (`base.css`), auch wenn eine Komponente `display` setzt – keine Einzelregeln je Element.
- Einstellungen nutzen dieselben Bausteine (`.switch`, `.seg`), keine eigenen Varianten.
- Bereichs-CSS nutzt nur Tokens und Baukasten-Klassen. Feste Farbwerte stehen nur in `tokens.css`; Ausnahmen sind Inhalts-Paletten, die gespeicherte Namen abbilden (Cover, Ordner-Töne, Zeitstrahl-Epochen), weiße Flächen unter Bildern/PDFs, neutrale Schatten und Lichtkanten (Schwarz/Weiß mit Transparenz) an Papier, Covern und Bildern sowie die immer dunklen Vollbild-Ansichten (Scanner, Bild-Lightbox im Zeitstrahl).
- Bereichs-Tokens: Bibliothek/GoodNotes `--gn-*`, `--book-spine`, `--paper`, `--paper-ink`; Heft `--heft-paper`, `--paper-rule`, `--seg-on` (Umschalter auf Popups), Scanner `--scan-bg`, `--scan-ok-rgb`; PDF `--pdf-desk`, `--z-pdf-full`; Heft-Radierer `--heft-eraser`, Muster-Heft `--heft-cover`; Knöpfe auf Bildern `--glass`/`--glass-hover`/`--on-glass`; Zieh-Vorschau `--z-drag`; Warnschrift `--warn-text`.
- Kein CSS aus JS: keine `<style>`-Einspielungen, keine Inline-Styles für Aussehen. Inline nur Datenwerte (Farben, Größen und Tiefen aus Inhalten als Custom Property, z. B. `--sw`, `--pen`, `--d`, PDF-Höhe `--pdf-h`, Baumtiefe `--row-depth`/`--tree-depth`, Listeneinzug `--indent`) und von JS berechnete Lage, Größe und Sichtbarkeit. Bewusste Ausnahmen: das KI-Theme eines Zeitstrahls (`theme.css`, Inhalt, im Kern entschärft, auf `.zs-world[data-zs]` begrenzt), eigenständige Export-Dokumente (`extras.js`) und die Notfall-Anzeige beim Startfehler (`boot.js`). Zustände über Klassen (`.drop-before`/`.drop-after`, `.is-error`, `.is-fullscreen`).
- Kein `!important` und keine Gewichts-Tricks (`:root body …`); einzige Ausnahmen sind globale Schalter (`[hidden]`, Performance-Modus, reduzierte Bewegung). Eigene Hover-Regeln an Knöpfen als `:hover:not(:disabled)`, damit sie die allgemeine Knopf-Regel aus `ui.css` schlagen.
- Editor-Text, Zitate und Listen folgen der Schriftgröße-Einstellung (`--font-base`).

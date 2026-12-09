# Codequalität Impala67 – Stichproben-Analyse (Stand 2026-12-10)

Methode: Kennzahlen je Datei (Zeilen, leere `catch {}`, `setTimeout`/`rAF`, `addEventListener` vs. `removeEventListener`, `FIX:`/`Audit`-Kommentare, `try?`/`runCatching`/Delays), dann je Datei 2–4 Ausschnitte gelesen. `core/impala-ffi` und `core/impala-wasm` ausgenommen. Nur selbst gesehene Befunde.

Noten: **gut** · **mittel** (groß/teils unschön, aber tragfähig – höchstens aufteilen) · **schlecht** (gezielt umbauen) · **neu schreiben** (Struktur trägt nicht mehr).

---

## Übersicht

| Note | Dateien |
|---|---|
| neu schreiben | `web/heft.js` (+ `web/heft-input.js`), `web/app.js` (`wireEvents`), `web/experimente.js`, `ios/Impala67/Heft/HeftCanvas.swift`, Wissenslandkarte `web/graph.js` + `android/…/graph/` (in den Kern) |
| schlecht | `web/render.js` (Chat-Log/Sidebar-Teil), `web/heft-input.js` |
| mittel | `web/editor.js`, `web/settings.js`, `web/util.js`, `web/state.js`, `web/drive.js`, `web/heft-scanner-ui.js`, `core/impala-heft/src/worksheet.rs`, `core/impala-scan/src/detect.rs`, `core/impala-model/src/conflict.rs`, `core/impala-model/src/analysis.rs`, `ios/…/Settings/SettingsSheet.swift`, `ios/…/Notes/NoteEditor.swift`, `ios/…/Notes/NoteCommands.swift`, `ios/…/App/DevBridge.swift`, `android/…/heft/scan/ImpalaScanner.kt`, `android/…/sync/CloudSyncController.kt`, `android/…/ai/AiChatViewModel.kt` |
| gut | `web/db.js`, `web/ai.js`, `web/sync-cloudflare.js`, `web/heft-viewport.js`, `web/zeitstrahl.js`, `core/impala-drive/src/client.rs`, `core/impala-sync/src/client.rs`, `core/impala-model/src/reduce.rs`, `core/impala-model/src/kleinteile.rs` (Code), `core/impala-storage`, `ios/…/Library/*`, `android/…/heft/HeftViewModel.kt`, `android/…/heft/HeftViewport.kt` |

Querschnittsbefund: **Drei verschiedene Undo-Modelle für Hefte** – PWA eigener JS-Stapel mit Objekt-Mutation (`web/heft.js:158-165`, `736-761`), Android Umkehr-Ops aus dem Kern (`HeftViewModel.kt:649-675`), iPad `UndoManager` nur über `PKDrawing` (`HeftCanvas.swift:1234,1377,1469`). Das widerspricht „Logik gehört in den Kern“ und erklärt einen Teil der Komplexität in `heft.js` und `HeftCanvas.swift`.

---

## PWA `web/`

### web/heft.js (1920 Z.) – **neu schreiben**
- Ein einziger Riesen-Closure mit 35 `let`-Anweisungen (viele mehrfach, z. B. `heft.js:168,170,173`) als veränderlicher Zustand: Werkzeug, Auswahl, Lasso, Undo/Redo, Popover, Export-Auswahl, Drag-Zustand, Timer.
- Zustand wird an `heft-input.js` per Getter/Setter-Beutel durchgereicht (`heft.js:715-733`): `idx`, `tool`, `drawing`, `sel`, `lassoSel` sind von zwei Modulen aus beschreibbar.
- Eigene Arbeitskopie + Schatten + Diff (`heft.js:178-247`) und eigener Undo-Stapel, der Seitenobjekte direkt mutiert (`heft.js:736-761`, `1609-1610`) – Android nutzt dafür die Umkehr-Ops des Kerns.
- Timer als Reparatur: `adoptForeign` verschiebt sich per `setTimeout(…,120)` solange gezeichnet wird (`heft.js:218-222`); `setTimeout(() => suppressEraserClick = false, 0)` (`1643`); Toolbar-Flackern per 700‑ms‑Timer + langer FIX-Kommentar (`133-152`).
- Copy-Paste in der Seitenverwaltung: viermal `grid.querySelectorAll(".drag-target").forEach(remove)` in Einzeilern (`heft.js:1064-1072`); Listener je `wirePagesPop()`-Aufruf neu angehängt, nie entfernt (45 `addEventListener` vs. 7 `removeEventListener` in der Datei).

**Zielbild:** Der Kern hält Arbeitsstand und Undo (wie Android: jede Geste = `heftApply` → Umkehr-Ops), JS kennt nur noch „Ansicht + laufende Geste“. Aufteilen in einen kleinen Heft-Controller (Laden/Fremd-Events/Speichern), eine Werkzeug-/Gesten-Zustandsmaschine und eine separate Seitenverwaltung (Popover mit eigenem, abbaubarem Listener-Satz). **Aufwand: L**

### web/heft-input.js (642 Z.) – **schlecht** (gehört zum heft.js-Umbau)
- Arbeitet ausschließlich auf dem geteilten Beutel `H` (`H.tool`, `H.drawing`, `H.lassoSel`, `H.sel`, z. B. `heft-input.js:156-249`).
- Drei fast identische `H.drawing = {…}`-Objekte für Lasso-Drehen/-Skalieren/-Verschieben mit denselben 8 Feldern (`heft-input.js:188-233`).
- Leere `catch {  }` um `setPointerCapture`/`vibrate` (`176`, `300`, `345`, `374`) – harmlos, aber Muster.

### web/app.js – `wireEvents` (Z. 85–629) – **neu schreiben**
- Eine Funktion mit ~545 Zeilen, ein globaler `click`-Handler mit `if (t.dataset.x) …`-Kette (`app.js:175-…`, Beispiel `261-330`).
- `CLICKABLE` ist eine handgepflegte Liste aus ~110 `data-*`-Selektoren plus `button` (`app.js:162-173`); fehlt ein Attribut, greift es nur zufällig über `button` (z. B. `data-libsmart`, `data-homeaction` stehen nicht in der Liste, werden aber behandelt: `261`, `289`).
- Symptomflicken: FIX-`pointerdown`-Handler, weil Re-Renders zwischen mousedown/up den Klick fraßen (`app.js:133-141`); Tastatur-Reset per dreifachem `setTimeout(…,50/180/360)` plus `setTimeout(…,60)` (`app.js:609-628`).
- Mehrere `document.addEventListener("click", …)` nebeneinander (`126`, `175`) – Reihenfolge-Abhängigkeiten („ZUERST, sonst zerstört closeOutside …“, `176-177`).

**Zielbild:** Eine Aktions-Registry `ACTIONS[name] = handler` mit genau einem Attribut (`data-action="…"`), jedes Feature registriert seine Aktionen selbst; der Delegations-Handler sucht nur `closest("[data-action]")`. Viewport-Reset über ein einziges `visualViewport`-Ereignis statt Timer-Salve. **Aufwand: M**

### web/experimente.js (629 Z.) – **neu schreiben**
- „Beobachter statt render-anki-Umbau“: `MutationObserver` auf `document.body` mit `subtree: true` (`experimente.js:619`) patcht per `insertAdjacentHTML` fremdes Lernkarten-DOM (`182`, `196`, `206`, `243`).
- Capture-Listener auf `document` für `click`/`change`/`input`/`keydown` (`109`, `121`, `365`, `374`), die bewusst *vor* `app.js` laufen (`137-138`) – Reihenfolge als Logik.
- Modulweiter veränderlicher Zustand (`shownAt`, `hintLevel`, `hintsUsedFor`, `lastCountedCard`, `varTrackedFor`, `feynCard`, `feynVerdict`, `feynDraft`: `148-153`, `349-351`) plus mehrere „Bug-Fix“-Kommentare, die Re-Render-Folgen flicken (`75-79`, `85-87`, `189-194`).
- Fehler verschluckt: 7 leere `catch (err) {}` (u. a. `56`, `220`, `225`, `233`, `264`, `274`); `localStorage`-Schlüssel je Karte (`impala67ExpSeen:`/`ExpVar:`/`ExpHints:` + ID, `215-262`) werden nie aufgeräumt.
- Feynman gilt laut Kommentar als regulär („kein experiments-Flag mehr“, `176`), lebt aber weiter im Experimente-Hack.

**Zielbild:** Feynman/Hinweise/MC/Varianten als echte Bestandteile der Lernkarten-Ansicht (`render-anki.js` rendert die Knöpfe selbst, Zustand in `S` bzw. im Kern), KI-Prompts und JSON-Parsen im Kern (`impala-ai`), Cache über den Kern statt loser `localStorage`-Schlüssel. Kein `MutationObserver`. **Aufwand: M**

### web/render.js (1659 Z.) – **schlecht**
- Zustand als Expando-Properties am DOM: `log._chatStaticEnd`, `log._chatLive`, `live._thinkHost`, `restHost._chatHtml`, `restHost._stream`, `main._lastPageShellHtml` (`render.js:1265-1286`, `706`).
- Render-Schlüssel aus 7 Teilen, um unnötige Rebuilds zu vermeiden, plus Sonderfall „nicht rendern während Umbenennen“ (`render.js:472-486`).
- 8 `FIX:`-Kommentare, die Symptome des `innerHTML`-Renderns dokumentieren (`186`, `472`, `715`, `1196`, `1271`, `1352`, `1433`), u. a. „Heft NIE remounten“ (`715-719`).
- HTML per String-Konkatenation über Dutzende Zeilen (`render.js:737-760`).
Empfehlung: Chat-Log in eigenes Modul mit eigenem Zustand (keine Expandos), Seitenkopf über `U.morph` konsequent statt Sonderfälle. Kein kompletter Neubau nötig.

### web/editor.js (1895 Z.) – **mittel** (groß aber ordentlich)
- Klarer Aufbau (Modell `blocks`, `mutate`, `render`, `wire`), Listener einmalig pro Host über `wiredHosts` (`editor.js:1403-1405`) bzw. `globalWired` (`1706-1708`).
- `onKeydown` ist eine lange Kette `if (mod && e.key.toLowerCase() === …)` (`1117-1206`); `document`-Click-Handler mit if-Kette (`1711-1765`).
- Timer-Reparaturen klein (`setTimeout(…,0)` nach `focusout`, `1444-1450`). 24 Modul-`let`s, aber jeweils kommentiert (`58-78`).

### web/settings.js (1328 Z.) – **mittel**
- Bereits in Schema/Renderer/Action-State zerlegt (`settings.js:13-15`).
- Copy-Paste „Knopf sperren → Text ändern → finally zurücksetzen“ in jedem Handler (`1004-1016`, `1021-1035`, `1052-1069`, `1079-1089`).
- Verschluckte Fehler: `catch {}` um `purgeOrphanBlobs` (`1028`) und `DB.delBlob` (`1060`); Reload per `setTimeout(…,900)` (`1084`, `1250`).

### web/util.js (978 Z.) – **mittel** (Sammelbecken, aufteilen)
- `U` ist ein Gott-Objekt: Script-Loader, localStorage, **Hybride Logische Uhr** mit globalem Zustand (`_clockOffsetMs`, `_lastNowMs`, `util.js:140-165`), DOM-`morph`, Toast/Confirm, Markdown, Sanitizer, ZIP/CRC32, Base64, Animation.
- Die HLC ist Datenmodell-Logik und gehört nach Projektregel in den Kern.
- 10 `FIX`/`Audit`-Kommentare, die Historie statt Absicht erzählen (`133`, `170-189`, `430`, `509`, `562`, `581`).
- Code selbst sauber (Sanitizer-Fallback `522-540`, LRU-Cache `552-586`).

### web/state.js (806 Z.) – **mittel**
- Saubere Hülle um `ModelCore`; aber `S` ist ein globaler, frei beschreibbarer UI-Zustand mit ~55 Feldern für alle Bereiche (Chat, Anki, Bibliothek, Menüs, Verlauf …) (`state.js:22-78`).
- Selbstheilung beim Blob-Laden liest notfalls das ganze Log (`state.js:458-469`) – bewusst, dokumentiert.

### web/drive.js (474 Z.) – **mittel**
- Widersprüchliche Kommentare: „ifAvailable: der zweite Tab wartet nicht“ direkt gefolgt von „Bug-4-Fix: kein ifAvailable“ (`drive.js:323-328`).
- Eigene `isEditing()`-Heuristik, die per `document.querySelector(".heft-writing")` an eine CSS-Klasse aus `heft.js` gekoppelt ist (`383-391`); ähnliche Heuristiken in `app.js:589` und `sync-cloudflare.js` (`isWritingActive`, `250-256`).
- Polling-Aufschub per `setTimeout(…,5000)` mit Obergrenze (`411-425`) – funktioniert, aber Timer-Logik statt Ereignis.

### web/heft-scanner-ui.js (888 Z.) – **mittel**
- Sauberes `owner`-Objekt je Scanner-Sitzung, Aufräumen in `closeScanner` inkl. `removeEventListener("resize", …)` (`heft-scanner-ui.js:190-201`).
- 5 leere `catch {  }` (`18`, `21`, `199`, `438`, `552`).
- Stabilisierung der Live-Erkennung (`stabilizeLiveInfo`, `248…`) existiert parallel in Kotlin (`ImpalaScanner.kt:486-491`) – Kandidat für den Kern.

### web/graph.js (585 Z.) – **neu schreiben (in den Kern, zusammen mit android/graph)**
- Fach-Heuristik per Regex-Tabelle im UI-Modul (`graph.js:150-156`), KI-Prompts als String-Literale (`170-176`), Clustering per Worker mit 120‑s‑Timeout (`192-211`).
- Derselbe Prompt steht wörtlich in Kotlin (`GraphAnalysis.kt:51-56`), dort aber mit anderem Algorithmus (ohne Embeddings) – beide schreiben dieselbe gespeicherte Struktur und unterscheiden sich per `model`-Marker (`GraphViewModel.kt:36`, `GraphAnalysis.kt:13`).
Zielbild siehe Android/graph.

### web/ai.js (481 Z.) – **gut**
- Dünne Ein-/Ausgabe zum Kern (`ai.js:38-67`), Debug-Protokoll begrenzt (`75-83`).
- Kleine Dopplung: Heftseiten-Kontext zweimal gebaut (`ai.js:282-290` und `319-327`).

### web/db.js (872 Z.) – **gut**
- Sorgfältiges IndexedDB-Handling (Retry mit Timeout und Schließen verwaister Verbindungen, `db.js:86-111`; transaktionssichere Migration `629-653`). Einziger leerer `catch` um `tx.abort()` (`649`) ist vertretbar.

### web/heft-viewport.js (746 Z.) – **gut**
- Klare Render-Strategie (Basis + Detail-Kachel, `heft-viewport.js:451-482`), Debounce-Timer gezielt (`483-486`). Expandos `cv.__heftDpr`/`__heftTile` (`471`, `445`) sind der einzige Schönheitsfehler.

### web/sync-cloudflare.js (480 Z.) – **gut**
- Dünne Hülle um den Rust-Sync, Socket-Lebenszyklus mit `socket !== ws`-Prüfungen sauber (`sync-cloudflare.js:316-337`). Fehler bewusst still (`requestSync().catch(() => {})`, `260-262`).

### web/zeitstrahl.js (699 Z.) – **gut/mittel**
- Bereits in 8 Teilmodule zerlegt (`zeitstrahl.js:7-13`), Logik im Kern (`ZS_CORE`). UI-Zustand-Initialisierung als unlesbarer Einzeiler (`24-27`).

---

## Kern `core/impala-*`

### impala-heft/src/worksheet.rs (2674 Z.) – **mittel** (aufteilen, nicht neu schreiben)
- Vier Themen in einer Datei: Parser (`324-625`), LaTeX→Unicode (`626-1187`), Textlayout (`1188-1555`), SVG-Renderer (`1662-2412`).
- `render_block_svg` ist ein `match` über ~470 Zeilen (`1662-2128`) mit wiederholten `TextStyle { … }`-Literalen (`1679`, `1688`, `1702`, `1727`, `1742`).
- Toter Code: `for (i, line) in …enumerate() { let _ = i; … }` (`worksheet.rs:1721-1722`).
- `let _ = write!(svg, …)` auf `String` ist unbedenklich (unfehlbar).

### impala-scan/src/detect.rs (1078 Z.) – **mittel**
- Bildverarbeitung mit vielen Magic Numbers (`detect.rs:659-674`: 70.0, 58.0, 0.55, 0.48, 0.78, 13.0, 0.72 …) ohne benannte Konstanten.
- `mask_quads` über ~230 Zeilen (`654-881`). Sonst fachlich sauber, keine `unwrap`.

### impala-model/src/conflict.rs (911 Z.) – **mittel**
- Konflikte sind eine stringbasierte JSON-Map: `c.set("pageId", …)`, `c.set("reason", …)` … 12 bzw. 13 Felder je Fall (`conflict.rs:326-338`, `386-397`) – Tippfehler fallen erst zur Laufzeit auf. Logik (Drei-Wege-Merge, deterministischer Verlierer) ist gut (`282-350`).

### impala-model/src/analysis.rs (1156 Z.) – **mittel**
- Dieselbe Review-Schleife dreimal: `compute_subjects` (`177-212`), `compute_best_time` (`278-308`) und kombiniert `compute_subjects_and_best_time` (`311…`).
- `tone: "ok".to_string()` als Stringtyp (`275`). Sonst getypt und getestet.

### impala-model/src/reduce.rs (824 Z.) – **gut**
- Bewusst „wie JS“ für deterministisches Replay, kommentiert (`reduce.rs:1-5`), keine Panics im Produktivpfad.

### impala-model/src/kleinteile.rs (455 Z.) – **gut** (Name/Zuständigkeit schwach)
- „Schulnoten, Tagesartikel-Auswahl und Chat-Sitzungsliste“ in einem Modul namens „Kleinteile“ (`kleinteile.rs:1`) – drei Fachgebiete, sollte drei Module sein. Code selbst sauber (`33-80`).

### impala-drive/src/client.rs (1011 Z.) – **gut**
- Klarer Durchgang mit Phasen, Traits für Netz/Token/Speicher/Uhr (`client.rs:1-8`, `264-353`). Nummerierte Historien-Marker (`[F4]`, `[A2]`) sind das einzige Rauschen.

### impala-sync/src/client.rs (756 Z.) – **gut**
- Builder, Stop-Flag, saubere Zustandsfelder (`client.rs:209-278`).

### impala-storage – **gut**
- `unwrap()` in `sqlite.rs` nur in Tests (`sqlite.rs:532-549`).

---

## iPad `ios/Impala67/`

### Heft/HeftCanvas.swift (1846 Z.) – **neu schreiben**
- `Coordinator` als Gott-Klasse mit ~40 veränderlichen Feldern (`HeftCanvas.swift:88-278`), davon vier parallele Strich-Buchhaltungen `known`, `parked`, `removed`, `pending` plus `batchAdd`/`batchRemove` (`249-263`).
- Änderungen werden durch Diff des gesamten `PKDrawing` erraten, inkl. Erkennung „reine Verschiebung“ über Matrix-Komponenten (`sync`, `994-1064`, besonders `1018-1030`).
- Undo inkonsistent: Striche über `UndoManager`/`setDrawing` (`1374-1379`), aber Lasso-Löschen von Bildern/Textfeldern geht direkt in den Kern ohne Undo-Eintrag (`1391-1396`) – Android kann das über die Kern-Umkehr.
- Fehler still: `if let d = try? core.heftPage(…)` (`1367`, `1399`), `DispatchQueue.main.async { commitPending() }` als Reihenfolge-Trick (`1061`), `Task.sleep(800ms)` als Ruhe-Erkennung (`672-678`).
- Verstößt deutlich gegen die Regel „Dateien möglichst < 300 Zeilen“.

**Zielbild:** Strich-Identität über eine eigene kleine `StrokeLedger`-Struktur (ein Dictionary Seed → Kern-ID/Seite, keine vier Maps), Undo vollständig über die Kern-Umkehr-Ops wie Android, getrennte Teile für Seiten-Laden/Entladen, Lasso und Objekte (Bilder/Text). **Aufwand: L**

### Settings/SettingsSheet.swift (1524 Z.) – **mittel**
- Ordentlich in private Sub-Views zerlegt (`48`, `415`, `449`, `585`, `796`, `848`, `926`, `1088`, `1297`), nur zu groß für eine Datei.
- Copy-Paste in `AppInfo` (Dateigrößen zweimal ermittelt, `1260-1294`); Backup-Fehler still: `(try? BackupExport.write(store))` (`504`).

### Notes/NoteEditor.swift (1200 Z.) – **mittel**
- Zwei `.task` mit gleichem Schlüssel `pageId:pageMetaRevision` laden beide `pageDb` (`NoteEditor.swift:121-131` und `810-822`).
- `highlightCount` per Regex in Swift (`1188-1192`), laut Kommentar gespiegelt aus Kotlin – Logik gehört in den Kern.
- `Task.sleep(300ms)` als Entprellung (`825`) ok.

### Notes/NoteCommands.swift (684 Z.) – **mittel**
- Slash-Menü-Tabelle („Texte wörtlich aus SLASH in web/editor-menus.js“, `NoteCommands.swift:26-90…`) dreifach gepflegt (JS/Kotlin/Swift) – Kandidat für eine Kern-Tabelle. `try!` nur auf Literal-Regex (`214-215`).

### App/DevBridge.swift (579 Z.) – **mittel**
- Private API `_AXSSetAutomationEnabled` per `dlopen`/`dlsym` (`DevBridge.swift:366-374`), ohne `#if DEBUG` – landet in jeder IPA.
- Feste Wartezeiten nach Aktionen (`373`, `493`); 13 `try?` bei JSON (`168-288`), für ein Dev-Werkzeug vertretbar.

### Library/* – **gut**
- Entprelltes Laden per `.task(id:)` + `Task.sleep(150ms)` + `Task.detached` – sauber, aber dreimal kopiert (`LibraryScreen.swift:369-379`, `627-636`, `HeftShelf.swift:87-99`).

---

## Android `android/app/src/main/java/org/impala67/app/`

### graph/ (GraphViewModel.kt, GraphAnalysis.kt …, 840 Z.) – **neu schreiben (in den Kern, zusammen mit web/graph.js)**
- Fachlogik (Taxonomie, Gruppierung, Zyklen entfernen, Brücken) in Kotlin auf untypisierten `JSONObject`s (`GraphAnalysis.kt:23-41`, `GraphViewModel.kt:63-90`).
- Prompt wörtlich aus `web/graph.js` kopiert (`GraphAnalysis.kt:51-56` ↔ `graph.js:171-176`), Algorithmus aber abweichend.
- Fehler verschluckt mit falscher Rückmeldung: `saveSynth` meldet „gespeichert“ auch wenn `runCatching { store.dispatch(…) }` scheitert (`GraphViewModel.kt:114-118`). `!!` auf KI-Antwort (`GraphAnalysis.kt:48`, `59`).

**Zielbild:** Neues Kern-Crate/Modul (z. B. `impala-ai::graph`) mit getyptem `KnowledgeGraph`, Prompts, Antwort-Parsing, Fallback-Taxonomie und Bearbeitungs-Ops (Link setzen, Skill umbenennen); PWA und Android rufen nur noch `analyse`/`edit` und zeichnen. Embedding-Clustering optional als Kern-Eingabe. **Aufwand: M**

### heft/HeftViewModel.kt (687 Z.) – **gut**
- Einheitliches Schreibmuster mit `Mutex`, Batch, Undo über Kern-Umkehr (`HeftViewModel.kt:594-675`); Fehler werden als Meldung gezeigt (`627-630`, `643`).
- Schwäche: Sicherung vor dem Löschen scheitert still (`runCatching { backupNow() }`, `295`, `343`).

### heft/scan/ImpalaScanner.kt (618 Z.) – **mittel**
- Möglicher Lebenszyklus-Fehler: `onDispose` räumt `provider?.unbindAll()` und `executor.shutdown()` (`500`), `provider` wird aber erst im asynchronen Listener gesetzt (`467-499`) – wird der Dialog vor dem Laden geschlossen, bindet der Listener die Kamera danach trotzdem an und setzt den Analyzer auf einen beendeten Executor.
- `!!` auf `openOutputStream` (`179`); Erkennungsfehler still (`481`).
- Stabilitäts-/Auto-Auslöse-Logik in der UI (`486-508`), parallel zur PWA.

### heft/HeftViewport.kt (523 Z.) – **gut**
- Kamera/Seitenziele sauber gekapselt (`HeftViewport.kt:200-253`).

### ai/AiChatViewModel.kt (411 Z.) – **mittel/gut**
- Saubere StateFlow-Struktur; aber Speichern von Chats scheitert still (`runCatching { store.write { … saveChat … } }` ohne Meldung: `265`, `291`, `335`, `350`). `!!` auf `outcome.contextTotal` direkt nach Null-Prüfung (`158`) unnötig.

### sync/CloudSyncController.kt (362 Z.) – **mittel/gut**
- Klare Retry-Schleife (`261-298`) und Reconnect unter `lock` (`334-348`).
- `debounceJob`/`pingJob` werden aus OkHttp- bzw. Listener-Threads ohne Lock neu gesetzt (`249-258`, `308-311`); Warten aufs Heft per Polling auf statischen Zustand `HeftActivity.isWriting` (`253-255`).

---

## Fazit

Neu schreiben lohnt sich nur an fünf Stellen; alle haben dieselbe Ursache – Logik und Zustand liegen in der Oberfläche statt im Kern bzw. in einer klaren Komponente:
1. Heft-Bearbeitung PWA (`heft.js` + `heft-input.js`) und iPad (`HeftCanvas.swift`) auf die Kern-Umkehr-Ops umstellen, wie Android es schon tut.
2. `app.js` `wireEvents` → Aktions-Registry.
3. `experimente.js` → echte Funktionen der Lernansicht.
4. Wissenslandkarte (`web/graph.js`, `android/graph/`) → Kern.

Die großen Kern-Dateien sind fast durchweg „groß aber ordentlich“ und brauchen höchstens Aufteilung (`worksheet.rs`) oder Typisierung (`conflict.rs`).

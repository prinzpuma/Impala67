# FFI-Hülle: Befund und Zielbild

Stand: 2026-12-10. Gilt für `core/impala-ffi` (UniFFI-Hülle der Android- und iPad-App).

## 1. Befund

| Kennzahl | Wert |
|---|---|
| Zeilen gesamt (mit Tests) | ~14.900 – größtes Crate im Kern, größer als `impala-model` |
| Exportierte Funktionen | 335 (197 von beiden Apps genutzt, 46 nur Android, 48 nur iPad, **44 ungenutzt**) |
| `json!({…})`-Payloads im Produktionscode | 143 |
| `unwrap()` im Produktionscode | 0 |
| Tests | 105 |
| Dateien über 300 Zeilen (ohne Tests) | `heft_items` 1101, `drive` 902, `ai` 770, `sync` 687, `rag` 665, `study_records` 496, `decks` 424, `markdown` 407, `heft` 364, `conflicts` 331 |

Handwerklich sauber (keine Panics, gute Kommentare, Tests vorhanden). Das Problem ist der **Schnitt**:

1. **Die Hülle ist eine zweite Befehlsschicht.** Welche Nutzeraktion welches Event mit welchem Payload
   erzeugt, steht in der PWA in JS (`web/app-click-*.js` …) und in der FFI-Hülle ein zweites Mal in Rust
   (143 `json!`-Payloads, über 30 Event-Arten). Das Modell kennt Events nur lesend (`impala_model::Event`),
   eine schreibende, typisierte Seite fehlt. Folge: Payload-Formen sind doppelt gepflegt und können
   auseinanderlaufen – gefährlich, weil sie synchronisiert werden.
2. **Fachregeln in der Hülle.** `heft_items.rs` prüft Striche, Bilder, Textfelder, Seitenreihenfolge, „letzte
   Seite nicht löschbar“, baut Hintergrundseiten, dupliziert/löscht Lasso-Auswahlen und zerlegt dataURLs.
   `lib.rs::summary` liest `favorite`/`isTemplate`/… selbst aus `extra`, obwohl `impala_model::library` das
   kann. Diese Regeln gelten nur in den nativen Apps, nicht in der PWA.
3. **Der Sitzungskern steckt in der Hülle.** `Inner` (SQLite, Modell, Suche, Uhr, Änderungsmeldungen) und die
   Adapter für Sync, Drive und KI-Werkzeuge sind plattformneutrales Rust, aber an UniFFI gebunden. Das leere
   Fassaden-Crate `impala-core` (16 Zeilen) ist dafür nie genutzt worden.
4. **Untypisierte Hintertür.** `ImpalaCore::dispatch(kind, payload_json)` wird von Android rund 20-mal
   benutzt (`pageUpdate` mit `favorite`/`icon`/`cover`/`isTemplate`/`tags`, `cardCreate`, `settingsSet`,
   `teleEvent`), vom iPad einmal. Dazu Parameter mit JSON als Text (`setting_json`, `ops_json`, `undo_json`).
5. **Eine Sperre für alles.** Jeder Lese- und Schreibzugriff geht über `Arc<Mutex<Inner>>`. Checkpoint samt
   Log-Verdichtung und Sync-Import halten sie lange; `busy.rs` misst die Hänger, statt sie zu verhindern.
6. **Fehler ohne Art.** `CoreError` kennt nur `Storage` und `Invalid` mit Text; die Apps können
   „unbekannte Seite“, „letzte Heftseite“ und „kaputte Eingabe“ nicht unterscheiden.
7. **Breite, ungleichmäßige Oberfläche.** 44 ungenutzte Exporte; freie Funktionen, denen die App Werte
   zurückreicht, die der Kern selbst hat (`drive_sync_interval_ms(setting_json)`); Parameterwüsten
   (`stroke_ids, image_ids, text_ids` in sechs Lasso-Methoden, `#[allow(too_many_arguments)]`).
8. Kleinkram: `description` in `Cargo.toml` doppelt falsch kodiert („HÃ¼lle“).

Bewusst **gut so** und beizubehalten: eigene Threads für Sync/Drive/KI mit blockierenden Aufrufen
(`block_on` + `ureq`; UniFFI-async brächte einen Executor ohne Gewinn), `panic = "unwind"` im Profil
`native`, Wiederaufnahme nach vergifteter Sperre, Änderungsmeldung beim Freigeben der Sperre.

## 2. Zielbild

```
Fach-Crates (impala-model, impala-heft, impala-srs, …)   reine Logik, kein Zustand
   + impala_model::command   NEU: typisierte Befehle → geprüftes Event (eine Quelle für Payloads)
   + impala_heft::edit       NEU: Heft-Änderungen bauen und prüfen
        │
impala-app  (NEU, ersetzt das leere impala-core)          Sitzung: SQLite + Modell + Suche + Uhr,
        │                                                 Befehle ausführen, Abfragen, Änderungsmeldung,
        │                                                 Sync-/Drive-/Werkzeug-Adapter, Sperrmodell
impala-ffi                                                nur UniFFI-Typen, From-Umwandlungen, 1–5 Zeilen
                                                          je Methode; kein json!, keine Fachregel
```

### 2.1 Befehlsschicht im Modell

- `impala_model::command` (umgesetzt): Trait `Command` mit
  `fn event(&self, &State) -> Result<Option<(kind, Value)>, Rule>` (prüfen und bauen in einem; `None` =
  nichts zu ändern, kein Event), je Fachgebiet ein Enum: `PageCommand`, `DeckCommand`, `CardCommand`,
  `RecordCommand` (Noten, Lernsitzungen). `Rule::{NotFound { kind, id }, IntoOwnSubtree, Invalid(text)}`;
  die Hülle setzt sie in `commands.rs` in `CoreError` um (Texte wie bisher).
- Gegenprobe als Test: Befehl → Event → `Event::parse` ergibt dieselbe Bedeutung; die Tests vergleichen den
  genauen JSON-Text, die Payloads bleiben **byte-gleich zu vorher** (Sync-Kompatibilität, ältere Apps).
  Erzeugte Swift-Bindings blieben nach jedem Schritt unverändert.
- Später kann die WASM-Hülle dieselben Befehle anbieten und die JS-Payload-Bauer der PWA ablösen
  (eigenes Projekt, nicht Teil dieses Umbaus).

### 2.2 Sitzungs-Crate `impala-app`

- `Session` = heutiges `Inner`; `execute(Command) -> Result<Done, AppError>`, Abfragen, `reload`,
  Checkpoint, Import/Export, Speicherpflege.
- Adapter `SyncStore`, `DriveStore`, `impala_tools::Host` für `Session` wandern mit.
- Die Ablauftests (`*_workflow_tests.rs`) laufen hier ohne UniFFI.

### 2.3 Sperrmodell

- **Lesen ohne Warten (Schnappschuss)**: Nach jeder Änderung veröffentlicht der Kern unter der
  Schreibsperre einen Schnappschuss (`impala-ffi/src/view.rs`: `Core`, `View`); alle Abfragen der
  Oberfläche lesen daraus und warten nie auf die Sperre – auch nicht hinter einem wartenden Schreiber
  (das war der Grund für die Hänger: ein langer Sync-Import oder Checkpoint hielt jede Abfrage an).
  Der Zustand ist dafür geteilt (`impala-shared::Shared`, `JsMap`, `Hefte`, Heftseiten): ein
  Schnappschuss kostet nur Zählerstände, eine Änderung kopiert nur Tabelle und berührten Eintrag.
  Was in der Datenbank liegt (Dateien, Verlauf, Konflikte, Speicher-Kontrolle), liest
  `Core::with_storage` über eine zweite SQLite-Verbindung (WAL). Neue Abfragen: `self.read()`
  (Schnappschuss) oder `self.with_storage(…)`; `read_locked()` nur, wer die Datenbank der Sitzung
  zusammen mit dem Modell braucht (Checkpoint-Vorbereitung). Tests: `impala-ffi/src/view_tests.rs`.
- Ändern bleibt exklusiv (`RwLock`). Die Apps setzen Änderungen, deren Ergebnis die Oberfläche nicht
  sofort braucht, abseits des Hauptthreads ab (Android `ImpalaStore.write`, iPad `ImpalaStore.write`).
- Der Such-Cache (`NoteSearch` braucht `&mut`) hat eine eigene kleine Sperre und wird mit dem
  Schnappschuss geteilt.
- Schwere Arbeit außerhalb der Sperre: Log-Verdichtung im Checkpoint, JSON-Parsen beim Import,
  Base64 für Heftbilder.
- `busy.rs` bleibt als Diagnose; Ziel: keine Haltezeit ≥ 100 ms auf UI-Pfaden. Messung vorher/nachher, kein
  Messwert darf schlechter werden.

### 2.4 Oberfläche der Hülle

- `dispatch(kind, payload_json)` fällt aus dem Export. Ersatz für die heutigen App-Aufrufe:
  `set_page_favorite`, `set_page_icon`, `set_page_cover` (setzt `coverImg` zurück), `set_page_template`,
  `set_page_tags`, `create_card(CardDraft)`, `set_setting(key, value)`, `record_telemetry(kind, data)`.
- Fehler: `CoreError::{ NotFound { what, id }, Rule { code, message }, Invalid { reason }, Storage { reason } }`
  – `message` zum Anzeigen, `code` für die Logik.
- Heft: `HeftSelection { strokes, images, texts }` statt drei Listen; `heft_apply(Vec<HeftChange>)` als
  allgemeiner Weg, Sondermethoden nur dort, wo der Kern rechnet (Lasso drehen/skalieren/duplizieren,
  Bild einfügen, Hintergrundseite).
- Funktionen, die Einstellungen brauchen, lesen sie selbst (Methode am Kern statt `setting_json`).
- Ungenutzte Exporte: geprüft, keiner ist toter Code (App-Lücken bzw. Kern-Logik, die sonst in
  den Apps nachgebaut würde) – sie bleiben, Liste in `docs/ffi-umbau/ungenutzte-exporte.md`.
- Jede Datei < 300 Zeilen ohne Tests.

## 3. Umbau-Reihenfolge

Jede Phase baut grün (`cargo test`, `cargo clippy -D warnings`), ändert keine gespeicherten Formate und
wird einzeln committet. Swift-Bindings lokal erzeugen (`npm run build:ios-core`); Kotlin-Bindings und
Android-Bau prüft der GitHub-Lauf (kein lokaler Android-Bau, kein ungefragter iOS-Push).

| Phase | Inhalt | Wirkung auf die Apps |
|---|---|---|
| 0 | Kleinkram: `description`, `CoreError` mit Arten (`NotFound`, `Rule`), ungenutzte Exporte prüfen | Fehlertext-Auswahl in beiden Apps |
| 1 | `impala-app` anlegen, `Inner` + `changes` + `storage_care` + Adapter + Ablauftests verschieben. **Erledigt** (`a5066f6`, `c6e6592`): Session, changes, storage_care, Sync-Weitergabe, Werkzeug-Host, Fremd-Import, Konflikte, Sync-/Drive-Ablage; übrig: 10 `impl Inner`-Blöcke mit Fachmethoden | keine (API gleich) |
| 2 | `impala_model::command` aufbauen, FFI-Module nacheinander umstellen (pages, ui, daily, database, cards, card_ops, decks, study_records, chats, heft_library); Golden-Tests je Event-Art. **Erledigt** (`0559244`) | keine |
| 3 | `impala_heft::edit`: Strich/Bild/Text bauen, Seitenregeln, Lasso duplizieren/löschen, Hintergrundseite, dataURL; `HeftSelection`. **Erledigt** (`de2fcce`) | Lasso-Aufrufe in beiden Apps |
| 4 | Typisierte Ersatzmethoden, `dispatch` aus dem Export nehmen. **Erledigt** (`357c556`, `fef8b5c`) | ~20 Android-Stellen, 1 iPad-Stelle |
| 5 | Sperrmodell (`RwLock`, schwere Arbeit außerhalb), Messung mit `busy.rs`. **Erledigt** (`65a5a21`): Checkpoint unter der Lesesperre serialisiert. Danach: Lesen aus Schnappschüssen statt unter der Sperre, Speicher-Kontrolle ohne Sperre (siehe 2.3); offen: Log-Verdichtung unter der Schreibsperre | keine (API gleich) |
| 6 | Große Dateien teilen, Einstellungs-Funktionen zu Methoden. **Erledigt** (`e3954ce`, `d1b2eb7`): keine Datei über 300 Zeilen, `json!` 83 → 13 (nur Ausgaben an die App) | wenige Aufrufe |

Ziel nach Phase 6: `impala-ffi` unter ~5.000 Zeilen, 0 `json!` im Produktionscode, keine Datei über 300
Zeilen, keine Fachregel außerhalb der Fach-Crates.

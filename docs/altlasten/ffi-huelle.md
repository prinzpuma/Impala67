# Analyse der UniFFI-Hülle `core/impala-ffi/src/` (Stand 2026-12-10, nur gelesen)

Grundlage: `AGENTS.md`, `core/AGENT-REGELN.md`, alle 43 Dateien in `core/impala-ffi/src/` (große vollständig oder in den relevanten Teilen gelesen, kleine per Grep überflogen – so markiert), Vergleich mit `core/impala-wasm/src/` und den Fach-Crates. Nur Befunde, die im Code gesehen wurden; Unsicheres ist als „wahrscheinlich“ markiert.

## Gesamturteil

1. Die Hülle ist mit rund 15 000 Zeilen keine dünne Hülle, sondern eine zweite Fachschicht: Undo-Algorithmus für Hefte, logische Uhr, Notenschnitt, Review-Ablauf samt Undo-Stapel, Konflikt-Vormerkliste, Seitenordnung, Tagesnotizen, OCR-Auswahl und Chat-Nachrichtenformat stehen nur hier und nicht in den Fach-Crates – die PWA nutzt dafür andere (JS- oder Kern-)Wege.
2. Etwa ein Drittel ist mechanisches Umkopieren: Spiegel-Records/-Enums mit `From`-Paaren für fast jeden Fachtyp (markdown, analysis, drive, conflicts, heft, study_records), oft doppelt geschrieben.
3. Fehlerbehandlung ist uneinheitlich: Viele Lese-/Schreibfehler werden still zu „leer“ (`.ok()`, `unwrap_or_default`, `let _ =`), was an zwei Stellen gespeicherte Daten überschreiben kann; Panics gibt es außerhalb der Tests kaum (nur `expect` beim Thread-Start).
4. Die Sperrlogik hat zwei Wege (`CoreGuard` mit Änderungsmeldung, `crate::lock` ohne), wodurch KI-Änderungen und Drive-Übernahmen nicht sofort an die Oberfläche gemeldet werden; mehrere Aufrufe halten die Kern-Sperre über Log-Vollscans oder den ganzen Vektorspeicher.
5. Es gibt eine Handvoll echter Bugs (u. a. wiederhergestellte Hefte ohne OCR, verlorene „Rückgängig“-Markierung im KI-Chat, abgelöstes Abbruch-Token, verlorene Konfliktliste bei Lesefehler); die Neufassung sollte mit diesen Fixes beginnen und dann Logik und Typen in die Crates ziehen.

## Je Datei

Zeilen = nicht-leere Zeilen (`Measure-Object -Line`), Tests eingeschlossen.

### lib.rs – 728 Zeilen – Note: mittel
- **Zeichensalat**: 53 doppelt kodierte Umlaute („HÃ¼lle“, „Ã¶ffnet“) in Kommentaren, z. B. lib.rs:1-4, 69, 101, 175, 266, 300; nur in dieser Datei.
- **Fachlogik**: `create_page_of_kind` (lib.rs:389-418) wählt den Workspace (Eltern → „default“) und baut die Payload; `recent_pages` (lib.rs:533-555) filtert Konfliktseiten (`conflictpg-`, `isConflict`) und sortiert nach `page_updated`; `link_candidates` (lib.rs:567-580) sortiert dagegen nach `updated()`. `palette_pages` (palette.rs:138-139) sortiert noch einmal anders und filtert keine Konfliktseiten. Dieselbe „zuletzt bearbeitet“-Regel steht also dreimal da, jedes Mal anders.
- **Spiegel**: `summary()` (lib.rs:196-217) liest 10 Felder aus `extra` per String-Schlüssel – das gehört als typisierte Sicht ins Modell.
- **Copy-Paste**: Blob-Metadaten in `add_file` (lib.rs:632-636) und `set_cover_image` (lib.rs:653-656) sind gleich gebaut.
- **Verschluckt**: `device_id` (lib.rs:296-302) erzeugt bei einem Lesefehler jedes Mal eine neue ID (Echo-Unterdrückung des Sync leidet); `save_checkpoint` (lib.rs:620) verwirft Verdichtungsfehler (kommentiert).
- **`page_summaries`** filtert gelöschte Seiten (lib.rs:562), `page()` nicht (lib.rs:491-501): uneinheitlich.
- Positiv: `lock()` erholt sich von vergifteten Mutexen (lib.rs:267); `CoreGuard` meldet Änderungen nach dem Freigeben (lib.rs:364-371).

### heft_items.rs – 1347 – Note: neu schreiben
- **Fachlogik in der Hülle**: `build_stroke/build_image/build_text` (heft_items.rs:165-257) mit Prüfregeln und Standardwerten (Dicke 3.0); `shape_ends` (152-162); eigener dataURL-Parser `split_data_url` (268-294, sonst nirgends im Kern); Seitenzählung in `change_ops` (374-400); `heft_add_background_page` baut PageAdd + Hintergrund + OCR-Op selbst (920-972); OCR-Auftragswahl `heft_ocr_jobs` (1140-1161), während die WASM-Hülle das als `needsOcr` in `heftIndexSummary` liefert (impala-wasm/src/model.rs:788) – zwei verschiedene Wege für dieselbe Entscheidung.
- **BUG** heft_items.rs:1145: `p.trashed.is_some()` statt `p.is_trashed()`. `pageRestore` setzt `trashed` auf `false` (impala-model/src/reduce.rs:230), das typisierte Feld ist `Option<bool>` (types.rs:21-23). Wiederhergestellte Hefte bekommen deshalb wahrscheinlich nie mehr OCR-Aufträge.
- **Formen-Rundreise**: `stroke_data` liefert bei Formen den geschlossenen Umriss (heft.rs:162-163, Rechteck/Dreieck/Ellipse: erster = letzter Punkt, geometry.rs:243-257). Wird so ein Strich über `heft_set_strokes`/`SetStroke` zurückgeschrieben, setzt `build_stroke` `pts = [erster, letzter]` (heft_items.rs:188-189). Rechtecke speichern dann zweimal dieselbe Ecke, Pfeile das falsche Ende. Bounds und Zeichnen nutzen die Form und bleiben richtig (geometry.rs:320-331), aber das gespeicherte `pts` weicht vom PWA-Format ab.
- **Genauigkeit**: Punkte wandern als `f32` (heft.rs:24, 163-167). Jedes Zurückschreiben eines geladenen Strichs rundet alle Koordinaten.
- **Doppelte APIs**: nur Striche gegen gemischte Auswahl: `heft_select_by_lasso`/`heft_select_lasso` (677/704), `heft_strokes_bounds`/`heft_lasso_bounds` (691/732), `heft_duplicate_strokes`/`heft_duplicate_lasso` (660/828). `heft_delete_lasso` (857-878) baut `remove_op` (263) von Hand nach. Dazu kommen Schreibwege ohne Undo in heft.rs (siehe unten).
- **Copy-Paste**: `HashSet`-Aufbau `want_s/want_i/want_t` fünfmal (499-501, 740-742, 837-839 …); Fehlertext „Skalierfaktor“ (628) und „Skalierungsfaktor“ (791).
- **JSON-String statt Typ**: `HeftEdit.undo: String` (111), `heft_apply_ops(ops_json)` (552-559), `heft_preview` serialisiert Ops nach `Value` (570).
- **Sperre**: `heft_ocr_jobs` berechnet unter der Kern-Sperre `content_key` für jede Seite jedes Hefts (1141-1160), gegen die Regel „Hefte nie alle auf einmal“.
- Lasso-Polygon als `Vec<f32>`: Ein ungerades Element fällt still weg (684, 711).

### heft_undo.rs – 252 – Note: neu schreiben (Ort falsch, Code ordentlich)
- Der ganze Umkehr-Algorithmus (heft_undo.rs:16-252, mit drei Pfaden) ist reine Heft-Fachlogik und gehört nach `impala-heft`. Die PWA hat ihn nicht; ein Grep nach `inverse` findet ihn im Kern nur hier. PWA und native Apps berechnen Rückgängig deshalb unterschiedlich.

### heft.rs – 420 – Note: mittel
- **Spiegel**: `HeftShape` mit `from_core`/`to_core` (heft.rs:30-105), `HeftStroke/HeftImage/HeftText/HeftPageData` (14-155); `tool`/`paper` sind Strings statt Enum (18, 141); `paper_name` geht über eine serde-Rundreise (157-159).
- **Fach-Standards in der Hülle**: Farbe `#1f2937`, Dicke 3.0, Druck 0.5 (heft.rs:167-174).
- **Copy-Paste**: `heft_ops` (heft.rs:240-256) wiederholt den Ablauf von `Inner::dispatch` (lib.rs:323-335) mit einer handgebauten Sync-Meldung.
- **Parallel-APIs ohne Undo**: `heft_add_stroke`, `heft_remove_strokes`, `heft_commit_strokes`, `heft_add_page`, `heft_remove_page` (heft.rs:307-381) neben `heft_apply`/`HeftChange`; `new_page_op` (267-271) doppelt zu `HeftChange::AddPage` (heft_items.rs:339-345).
- `create_heft` schreibt zwei Events unter zwei Sperren (heft.rs:282-284): Dazwischen gibt es ein Heft ohne Seite.
- `page_data` berechnet bei jedem Lesen `content_key` (heft.rs:223).

### drive.rs – 1281 – Note: schlecht
- **Spiegel-Massen**: `DriveBackupLevel`, `DriveGate`, `DriveChangeStep`, `DriveTimerStep`, `DriveAuth` (beide Richtungen), `DriveUiState` (beide Richtungen), `DriveStatusView`, `DriveButton` mit match-Umsetzern (drive.rs:557-906, ca. 350 Zeilen ohne eigene Logik).
- **Doppelt**: `needs_hint` wird per match nachgebaut (drive.rs:616-621), obwohl es `BackupLevel::needs_hint()` gibt (impala-drive/src/status.rs:176). `drive_synced_ui` baut `DriveStatusView` von Hand (867-870), obwohl `From<StatusView>` existiert (832-836). `drive_failed_ui` erfindet ein `DriveError::BadResponse` aus dem Text (876).
- **Leistung/Sperre**: `drive_backup_view` (drive.rs:594-607) liest unter der Kern-Sperre in 500er-Schritten, bis ein eigenes Event gefunden ist. Sind alle Events über dem Wasserstand fremd (frisches Gerät nach Wiederherstellung), liest es bei jedem Aufruf das ganze Log und wandelt jede Map in einen `Value` um (604).
- **Verschluckt**: `adopt_cloudflare` (drive.rs:368) verwirft den Dispatch-Fehler, sodass der übernommene Cloudflare-Schlüssel still fehlen kann. Weil `crate::lock` statt `CoreGuard` genutzt wird, wird die Änderung auch nicht gemeldet. `status()`/`drive_backup_view` machen Lesefehler zu „0 hochgeladen“ (535, 595).
- **Panic**: `.expect("Drive-Thread")` (drive.rs:460).
- **Stringly**: `DriveModeInfo.mode: String` (134), Einstellungswerte als JSON-Text (`setting`, 628-631).
- **Tests**: Die Drive-API-Attrappe ist aus `impala-drive/tests/roundtrip.rs` kopiert (drive.rs:917, Kommentar „wie …roundtrip.rs“).
- Positiv: Thread-Modell mit Kanal, `Stoppable` mit Byte-Zähler (302-327).

### ai.rs – 855 – Note: schlecht
- **BUG verlorenes Update**: `prepare` liest den Chat zu Beginn (ai.rs:464), `run_blocking` schreibt am Ende den kompletten Verlauf von damals plus neue Einträge zurück (564). Was während des Laufs am selben Chat geändert wurde, ist danach weg: `undo_ai_change` setzt `undone` (ai_tools.rs:245-248), ein importiertes `chatUpsert` vom anderen Gerät ebenso. Der Rückgängig-Haken verschwindet, und ein zweites Rückgängig wird möglich.
- **BUG Abbruch**: `refine` (ai.rs:644-645) nimmt keine `busy`-Sperre und ersetzt das gemeinsame `cancel`-Token. Läuft parallel ein `run`, bricht `cancel()` danach nur noch `refine` ab, nicht den Lauf. `complete` (628) läuft ebenfalls ohne `busy`.
- **BUG run_async**: Scheitert der Thread-Start, wird das verworfen (`drop(spawned)`, ai.rs:602-608). Der Listener bekommt weder `on_finished` noch `on_failed`, und die Oberfläche wartet ewig.
- **Verschluckt**: Ungültiges `providers_json` fällt still auf die gespeicherten Quellen zurück (ai.rs:94, 713), obwohl das iPad die Schlüssel bewusst nur im Schlüsselbund hält. Ungültiges `history_json` wird zu einem leeren Verlauf (649-650). Fehler der semantischen Suche werden zu „keine Treffer“ (507). Die Safety-ID wird bei Schreibfehler verworfen (115).
- **Fachlogik**: Das Chat-Nachrichtenformat (`item_message`/`user_message`, ai.rs:328-359), die Werkzeugauswahl (362-373) und die Auflösung der Einstellungen (90-130) stehen in der Hülle statt in `impala-ai`.
- **Meldung**: `save_chat_raw` läuft über `lock()` (`Locked`) statt `CoreGuard` (564), sodass der gespeicherte Chat nicht sofort gemeldet wird (siehe changes.rs).
- **Copy-Paste**: `wall_ms` dreimal im Crate (ai.rs:320, ai_tools.rs:20, clock.rs:18); `resolve → ChatConfig → HttpProvider` dreimal (485/511, 629-631, 646-648).

### ai_tools.rs – 463 – Note: mittel
- `Env` läuft über `impala_tools`, das ist gut. Werkzeug-Änderungen gehen aber über `lock(self.core)` (ai_tools.rs:114, 129, 280). Seiten, die die KI ändert, werden deshalb erst beim nächsten `ImpalaCore`-Aufruf gemeldet.
- Ein unbekanntes Werkzeug wird still zu `null` (ai_tools.rs:129). Ohne Plattform gilt bei `ask` die letzte Option als Antwort (209), eine Regel, die die Hülle selbst festlegt.
- `run_mcp_tool` und `undo_ai_changes` arbeiten mit JSON-Strings (255, 287).

### sync.rs – 744 – Note: mittel
- **Verschluckt mit Folgen**: `history` = `events_after(0…).unwrap_or_default()` (sync.rs:243). Bei einem Lesefehler prüft die Konflikterkennung gegen eine leere Historie, was zu falschen Merge- oder Konfliktentscheidungen führen kann. Außerdem liest das unter der Kern-Sperre das ganze Log.
- `let _ = self.remember_conflicts(...)` (266) ist kommentiert, kann aber mit dem conflicts.rs-Bug zusammen die Liste leeren.
- **Doppelt**: `handle_server_message` entscheidet bei laufendem Durchgang selbst über die Aktion (sync.rs:618-623), parallel zu `SyncClient::handle_server_message`.
- **Klon**: `ws_auth_message` serialisiert alle Einstellungen, um ein Feld zu lesen (sync.rs:646); `allow_secrets` zeigt, dass `settings.get` direkt geht (171).
- **Panic**: `.expect("Sync-Thread")` (518).
- Zufall für die Reconnect-Streuung aus `subsec_nanos` (668-669): Fachlogik plus schwache Quelle.
- Positiv: klarer Thread mit Befehlskanal, `settle_remote` außerhalb des Durchgangs (179-198).

### conflicts.rs – 425 – Note: mittel
- **BUG Datenverlust**: `pending_conflicts` macht Lese- und JSON-Fehler zu einer leeren Liste (conflicts.rs:203-211). `remember_conflicts` mischt die neuen Konflikte in diese leere Liste und speichert sie (223-229). Die bisherigen Vormerkungen sind danach überschrieben.
- **Fachlogik**: Die Persistenz der Vormerkliste (Meta-JSON, `PENDING_MAX` 200, 26-31, 214-220) liegt in der Hülle; `COPY_PREFIX` (30) dupliziert `CONFLICT_PREFIX` in impala-model/src/conflict.rs:470.
- **Spiegel**: `ConflictType`, `ConflictResolution` (+ zwei Umsetzer, 129-143), `ConflictSide` aus String `"remote"/"local"` (161-166), `DiffRow`.
- **Nicht atomar**: `resolve_conflict` schreibt mehrere Events nacheinander (260-262); scheitert eins, bleibt der Konflikt halb gelöst.
- **Leistung**: `conflict_count` baut für den Zähler die komplette Liste samt Texten und Alt-Kopien-Scan über alle Seiten (277-279).

### study_records.rs – 727 – Note: schlecht
- **Doppelt zum Kern**: `weighted_average`, `grades()`-Sortierung und `grades_by_subject` (study_records.rs:42-69, 352-374) sind neu geschrieben, obwohl `impala_model::kleinteile::{all_grades, weighted_average, grades_by_subject}` existieren (kleinteile.rs:75-119) und die WASM-Hülle sie nutzt (impala-wasm/src/model.rs:1364-1394). Die Hülle rundet auf 2 Stellen und sortiert mit anderem Gleichstand-Kriterium als die PWA.
- **Validierung doppelt**: `add_grade` prüft 1…6 und Gewicht ≥ 0,25 (386-390), was der Reducer ohnehin klemmt (reduce.rs:331-333).
- **BUG Zeitzone**: Ohne `date` nimmt der Reducer `head16(t, 10)`, also den UTC-Tag (reduce.rs:334, so auch im Doc-Kommentar study_records.rs:377). Zwischen 0 und 1 bzw. 2 Uhr Ortszeit bekommt eine Note das Datum von gestern, wenn die App kein Datum mitschickt.
- **Spiegel + Rundreise**: `LearningSessionInfo` ↔ `LearningSessionData` (162-181). Die `learning_time_*`-Funktionen (184-255) lassen sich alle Sitzungen von der App zurückgeben, statt im Kern zu rechnen. `HomeNudgeInfo` spiegelt `HomeNudge` (141-160), und `home_nudge` wird für Wert und Text zweimal berechnet (236-255).
- **Inkonsistenz**: `learning_seconds_total` summiert Dauern (464-466), `learning_time_merged_seconds` verschmilzt Überlappungen (184-188). Je nach Ansicht ergeben sich zwei verschiedene Gesamtzeiten.

### rag.rs – 664 – Note: mittel
- **Sperre**: `built_index` lädt den ganzen Vektorspeicher unter der Kern-Sperre (rag.rs:488) und klont jeden Eintrag beim Parsen (377). `search` hält den Cache-Mutex auch während des Einbettens der Anfrage (600-604), sodass Suchen nacheinander laufen.
- **Hängender Index (wahrscheinlich)**: `update` bricht beim ersten Fehler einer Seite ab (`?`, rag.rs:565). Die Reihenfolge von `stale` ist stabil, und eine Seite, die immer scheitert (z. B. `"Kein Text."`, 429), blockiert alle späteren.
- Werte gehen per String-Rundreise in kompakte Zahlen (431-432); `PlatformEmbedder::dim` liefert 0 (211-213).
- `source_of`/`stamp_of` (331-374) setzen den Indextext zusammen, parallel zu `web/rag.js` – Kandidat für `impala-search`.
- Positiv: Einbetten außerhalb der Sperre mit Stand-Prüfung danach (433-436).

### clock.rs – 79 – Note: mittel (Code gut, Ort falsch)
- Die hybride logische Uhr (clock.rs:1-54) ist Fachlogik für alle Versionen (in der PWA `U.now`/`U.observeTime`) und liegt nur hier.
- Viele Stellen umgehen sie und nutzen die rohe Systemzeit ohne Versatzkorrektur: `cards.rs:90` (`wall_now` für SRS-Fälligkeit, während das Event-`t` korrigiert ist), heft_library.rs:29, pages.rs:114, ai.rs:320, ai_tools.rs:20.

### markdown.rs – 350 – Note: mittel
- ~230 Zeilen reiner Spiegel `MdBlock/MdBlockKind/MdHeadingLevel/MdListStyle/MdShortcutType` mit `From` in beide Richtungen (markdown.rs:7-193, 262-276); laut Modulkommentar bewusst („ohne Serde“).
- `markdown_plain_text` erzeugt UUIDs, die verworfen werden (211-212); `md_convert_block` nimmt den Zieltyp als String (279); `md_continuation_block` liefert ein festes Paar als `Vec` (286-289); `md_list_numbers` schickt alle Blöcke über die Grenze (299-302).

### pages.rs – 296 – Note: mittel
- **Fachlogik**: Sortierschlüssel beim Verschieben (Mitte, ±`ORDER_STEP`, sonst Systemzeit; pages.rs:100-119) gehört ins Modell. `page_links` (197-223) baut die Backlink-Regel nach (`to_lowercase` statt der Normalisierung `lower()` aus impala-search/src/notes.rs:126) und ist quadratisch: n×n `contains` plus `out.iter().any` je Seite. Graph und Rückverweise können sich deshalb unterscheiden (wahrscheinlich bei Sonderzeichen).
- **Sperre**: `page_history` liest das ganze Log unter der Kern-Sperre (232).
- **Nicht atomar**: `move_subtree_to_workspace` (45-53), `empty_page_trash` (151-158) schreiben je Seite ein Event.
- `move_page_to_workspace` ruft `page_ref` doppelt (127-128); `settings_json`/`update_settings` sind JSON-Strings (249-260).

### analysis.rs – 226 – Note: mittel
- Nur Spiegel und Casts (analysis.rs:14-203). `SubjectRow` und `Slot` werden je zweimal identisch gebaut (104-118, 126-128); `peak: -1` als Ersatz für `None` (134).

### cards.rs – 312 – Note: mittel
- **Fachlogik**: Der ganze Review-Ablauf (Undo-Satz, Vorintervall per linearem Scan über alle Reviews, Payload mit `first/learning/dueAt`; cards.rs:196-241) liegt hier. Die Phase kommt aus String-Vergleichen (76-81). `ensure_deck` durchsucht alle Karten (116-124).
- Eigene Zufallsquelle aus UUID-Bytes (105-108).
- **Wahrscheinlicher Bug**: `review_card` speichert die Bewertung (239) und meldet danach einen Fehler, wenn nur `push_review_undo` scheitert (240). Die App kann dann erneut bewerten, und die Bewertung zählt doppelt.

### card_ops.rs – 291 – Note: mittel
- Review-Undo-Stapel als Meta-JSON in der Hülle (card_ops.rs:11-70), Lesefehler → leerer Stapel (47-54). `archived_cards` verspricht „neueste zuerst“, hängt aber unsortiert in HashMap-Reihenfolge an (131-140).

### decks.rs – 534 – Note: mittel
- `duplicate_deck` sagt den Namen der Kopie selbst voraus (decks.rs:299-302), doppelt zu reduce.rs:749-751. **Wahrscheinlicher Bug**: Anders als bei `rename_deck`/`move_deck` (254, 274) prüft die Hülle nicht, ob „X (Kopie)“ schon existiert. Der Reducer legt dann in den bestehenden Stapel (reduce.rs:752-757), und beim zweiten Duplizieren verschmelzen die Kopien.
- `reorder_decks` schreibt ein Event je Stapel (283-292); `write_deck_conf` klont die ganze Konfiguration (216).

### chats.rs – 288 – Note: mittel
- Feld-Zerlegung `message_of`/`message_json` (chats.rs:86-142) ist ein Spiegel des Chat-Formats mit `extra_json`-String. `derived_title` (152-157) ist Fachlogik; die Chat-Sortierung gibt es im Kern als `kleinteile::sort_chat_values` (kleinteile.rs:367).
- `chat_raw` gibt bei gelöschtem Chat `None` zurück (163-165). Ein KI-Lauf mit dieser ID legt ihn dann neu an.

### changes.rs – 207 – Note: mittel
- `content_only` (changes.rs:140-149) entscheidet fachlich, was eine reine Inhaltsänderung ist; das gehört zu `impala_model::touched`.
- **Strukturfehler**: Meldungen gehen nur über `CoreGuard::drop` raus (lib.rs:364-371). Aufrufe über `crate::lock` (ai.rs:564, ai_tools.rs:114/129, drive.rs:368) sammeln Änderungen, die erst beim nächsten Aufruf über `ImpalaCore` gemeldet werden.

### palette.rs – 217 – Note: mittel
- Die Workspace-Namenssuche ist dreimal kopiert (palette.rs:122-126, 144-148, 168-172). `palette_chats` klont für die Anzahl jedes ganze Nachrichten-Array (202-205). Die Sortierung „zuletzt“ weicht von lib.rs ab (139).

### heft_library.rs – 363 – Note: mittel
- Regal-Reihenfolge `order_key`, `end_order` aus der Systemzeit und Zyklusprüfung mit 10 000 Sprüngen (heft_library.rs:24-31, 125-134) sind Fachlogik. Die WASM-Hülle bekommt das Regal fertig aus dem Modell (`library_gn_shelf`, impala-wasm/src/model.rs:1341).

### daily.rs – 95 – Note: mittel
- Die Tagesnotiz-Regeln (Wurzel „Daily Notes“, Workspace „default“, Snippet 70 Zeichen; daily.rs:25-83) stehen in der Hülle. Wurzel und Tagesseite sind zwei Events.

### ui.rs – 61 – Note: mittel
- **Bug**: `set_ui_tabs` vergleicht die volle Liste mit dem gespeicherten, auf 12 gekürzten Stand (ui.rs:30-34). Ab 13 Tabs schreibt deshalb jeder Aufruf ein neues `uiTabsSet`-Event, das auch synchronisiert wird.

### stats.rs – 257 – Note: mittel
- `learning_stats_json` (stats.rs:216-243) liefert einen JSON-String und klont dafür alle Reviews und die Telemetrie.

### heft_export.rs – 108 – Note: gut
- Dünn. `safe_file_name` (heft_export.rs:45) wird weder in `android/` noch in `ios/` genutzt, ist also toter Export.

### heft_history.rs – 68 – überflogen, mittel
- Der Heft-Stand wandert als JSON-String (`v: 2`, heft_history.rs:18-37); ein ungültiger Stand wird beim Prüfen still zu `None` (37).

### Klein und dünn (überflogen, Note gut, keine Befunde)
`ai_status.rs` (81), `busy.rs` (68), `card_transfer.rs` (108), `cloze.rs` (111), `database.rs` (97), `heft_erase.rs` (89), `heft_lasso.rs` (97), `relative_time.rs` (30), `scan.rs` (93), `storage_care.rs` (127; Frist `HEFT_BLOB_GRACE_MS` als Fachkonstante in der Hülle, Zeile 14), `subjects.rs` (135), `zone.rs` (25), `bin/uniffi-bindgen.rs` (3).

### Testdateien – gut
`heft_workflow_tests.rs` (309), `start_workflow_tests.rs` (201), `sync_workflow_tests.rs` (286) sind echte Ablauftests über `ImpalaCore`. Die Sync-Attrappe (sync.rs:694-746) ist angemessen; die Drive-Attrappe ist kopiert (siehe drive.rs). Es fehlen Tests für parallele KI-Läufe, die Änderungsmeldung nach KI-Werkzeugen und Lesefehler im Konfliktspeicher.

### Toter Code / Plattformabdeckung
Grep über `android/app/src/main/java` und `ios/Impala67` (ohne `Core/Generated`): Komplett ungenutzt ist nur `safeFileName` (heft_export.rs:45). Viele Funktionen nutzt nur Android (Heft-Lasso, Drive-Timer, Noten, Stapelbaum) oder nur iOS (`aiStatus`, `aiSourceState`). Das ist Parität, kein toter Code.

## Echte Bugs (nach Schwere)

1. **heft_items.rs:1145** – `trashed.is_some()` statt `is_trashed()`: Wiederhergestellte Hefte bekommen wahrscheinlich keine OCR-Aufträge mehr (`pageRestore` setzt `false`, reduce.rs:230).
2. **ai.rs:464/564 + ai_tools.rs:230-248** – Verlorenes Update: Der KI-Lauf überschreibt am Ende den ganzen Chat mit dem Stand vom Start. `undone`-Markierungen und Fremdänderungen, die während des Laufs entstanden, gehen verloren.
3. **ai.rs:644-645** – `refine` ersetzt das gemeinsame Abbruch-Token ohne `busy`-Sperre: `cancel()` stoppt einen parallel laufenden `run` nicht mehr.
4. **conflicts.rs:203-229** – Lese- oder JSON-Fehler der Vormerkliste → leere Liste → `remember_conflicts` überschreibt alle offenen Konflikte.
5. **sync.rs:243** – Lesefehler der Historie wird zu einer leeren Historie: falsche Konflikt- und Merge-Entscheidungen beim Import möglich.
6. **ai.rs:602-608** – `run_async` verwirft einen gescheiterten Thread-Start: kein `on_failed`, die Oberfläche hängt.
7. **changes.rs / lib.rs:364-371 mit ai.rs:564, ai_tools.rs:114/129, drive.rs:368** – Änderungen über `crate::lock` werden nicht gemeldet. KI-Seitenänderungen, gespeicherte Chats und der übernommene Cloudflare-Schlüssel erscheinen erst nach einem anderen Aufruf.
8. **drive.rs:368** – Ein Fehler beim Übernehmen des Cloudflare-Schlüssels wird verschluckt.
9. **drive.rs:594-607** – `drive_backup_view` liest bei rein fremden Events das ganze Log unter der Kern-Sperre, bei jedem Aufruf (Ruckler).
10. **study_records.rs:378-399 / reduce.rs:334** – Note ohne Datum bekommt den UTC-Tag (nachts der Vortag).
11. **ui.rs:30-34** – Ab 13 Tabs schreibt jeder `set_ui_tabs`-Aufruf ein synchronisiertes Event.
12. **heft.rs:162-163 + heft_items.rs:188-189** – Formen-Rundreise speichert falsches `pts` (Rechteck: zweimal dieselbe Ecke, Pfeil: falsches Ende); dazu f32-Rundung aller Punkte bei jedem `SetStroke`.
13. **cards.rs:239-240** – Bewertung gespeichert, aber Fehler gemeldet, wenn nur der Undo-Stapel scheitert → doppelte Bewertung möglich (wahrscheinlich).
14. **cards.rs:90, 201** – SRS-Fälligkeit aus der unkorrigierten Systemzeit, Event-Zeit aus der korrigierten Uhr: Bei falsch gehender Geräteuhr passen sie nicht zusammen.
15. **decks.rs:296-302** – Zweites Duplizieren verschmilzt mit der vorhandenen „(Kopie)“ (keine Kollisionsprüfung; wahrscheinlich).
16. **rag.rs:564-565** – Eine dauerhaft scheiternde Seite blockiert jedes weitere Indexieren (wahrscheinlich).
17. **sync.rs:518, drive.rs:460** – `expect` beim Thread-Start: Panic über die FFI-Grenze, die App stürzt ab (selten).

## Vorschlag für die Neufassung

### Zielbild
- **Hülle = Zustand + Grenze**: `ImpalaCore` hält Speicher, Sperre, Uhr und Melder. Jede exportierte Methode ist 3–10 Zeilen: Sperre nehmen, *eine* Fachfunktion rufen, Ergebnis zurückgeben.
- **Ein Schreibweg**: `fn write<T>(&self, f: impl FnOnce(&mut Inner) -> Result<T>) -> Result<T>` mit garantierter Änderungsmeldung. `crate::lock` bleibt nur für reine Lesezugriffe der Hintergrund-Threads. Keine `expect` an der Grenze.
- **Typen aus den Crates**: in den Fach-Crates `#[cfg_attr(feature = "uniffi", derive(uniffi::Record/Enum))]`, Feature nur in `impala-ffi` aktiv, sonst `#[uniffi::remote]`. Keine Spiegel-Enums und keine `From`-Paare mehr. Erwartete Ersparnis: ~1 500 Zeilen.
- **Keine JSON-Strings an der Grenze**: Undo als undurchsichtiges Objekt (`HeftUndo`), Einstellungen über typisierte Zugriffe, Quellen als Record, Statistik typisiert.
- **Fehler nie still zu „leer“**, wenn danach geschrieben wird (Konflikte, Undo-Stapel, Historie).

### Reihenfolge und Aufwand
1. **Bugfixes (S, ~1 Tag)**: Bugs 1–11 und 13–17 einzeln beheben, mit gezielten Tests in den vorhandenen Testmodulen (keine neuen `test/*.test.mjs`). Für Bug 2 beim Speichern den aktuellen Chat neu lesen und nur die neuen Nachrichten anhängen; für Bug 10 lokales Datum über `DeviceZone` mitgeben.
2. **Sperre und Meldung vereinheitlichen (S, 0,5–1 Tag)**: `write()`-Weg einführen und alle Schreibstellen umstellen; schwere Lesevorgänge (Log-Vollscan, Vektorspeicher, OCR-Aufträge, Konfliktzähler) aus der Sperre nehmen oder zwischenspeichern.
3. **Fachlogik in die Crates (M–L, 4–5 Tage)**:
   - `heft_undo.rs`, `build_*`, `split_data_url`, Hintergrundseite, OCR-Auftragswahl → `impala-heft` (1,5 Tage; die PWA kann dann dieselbe Umkehr nutzen)
   - `clock.rs` → `impala-model` oder `impala-srs` (0,5)
   - Review-Ablauf und Undo-Stapel → `impala-model`/`impala-srs` (1)
   - Noten, Chats, Tagesnotizen und Regal-Reihenfolge auf `impala_model::kleinteile`/Bibliothek umstellen, eigene Fassungen löschen (1)
   - Konflikt-Vormerkliste → `impala_model::conflict` (0,5)
   - Seitenordnung und `page_links` → `impala_model::query` (0,5)
   - `content_only` → `impala_model::changes` (0,25)
4. **Spiegeltypen abbauen (M, 2–3 Tage inkl. Apps)**: Feature `uniffi` in `impala-markdown`, `impala-drive`, `impala-model` (analysis, conflict, learning_time) und `impala-heft`. Namen über `#[uniffi(name = …)]` stabil halten, sonst Kotlin/Swift anpassen; Bindings neu erzeugen (`npm run build:ios-core`; Android über den GitHub-Bau).
5. **Parallel-APIs entfernen (S–M, 1 Tag + Android)**: alte Heft-Schreibwege ohne Undo (heft.rs:307-381) und die Lasso-Varianten nur für Striche zugunsten von `heft_apply` und der gemischten Auswahl streichen; Android-Aufrufer umstellen.
6. **JSON-Strings ersetzen (M, 1–2 Tage + Apps)**: `HeftEdit.undo`, `AiOptions.providers_json`, `refine(history_json)`, `learning_stats_json`, `settings_json`/`update_settings` (Letzteres ggf. als typisierte Teil-Setter).
7. **Aufräumen (S, 0,5 Tage)**: Zeichensalat in lib.rs, dreifaches `wall_ms`, doppeltes `new_id`, kopierte Drive-Attrappe durch die aus `impala-drive/tests` ersetzen (gemeinsames Test-Hilfsmodul), `safe_file_name` streichen oder nutzen.

Gesamt: ca. 10–14 Arbeitstage. Die Schritte 1–2 bringen den größten Nutzen bei kleinstem Risiko und sollten zuerst und getrennt committet werden.

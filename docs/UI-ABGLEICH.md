# UI-Abgleich: PWA-Texte in Android und iPad

<!-- Erzeugt von tools/ui-abgleich.mjs (npm run ui:abgleich), nicht von Hand ändern. -->

Automatischer Abgleich aller sichtbaren Texte (Buttons, Titel, Dialoge, Einstellungen, Hinweise). Die PWA ist die Vorlage:
Fehlt ein PWA-Text in einer App, fehlt dort meist der Dialog oder die Funktion – oder die App hat einen älteren Wortlaut.
Für einen einzelnen Dialog: `node tools/ui-abgleich.mjs <dateiname>` zeigt alle Texte mit ✓/✗ in der Konsole.

**2157 PWA-Texte** · Android hat 866 (40 %) · iPad hat 698 (32 %)

## Übersicht

| PWA-Datei | Texte | fehlt Android | fehlt iPad | Gegenstück Android | Gegenstück iPad |
|---|---:|---:|---:|---|---|
| [settings-renderer.js](#settings-rendererjs) | 287 | 157 | 169 | SettingsAppearance.kt | SettingsSheet.swift |
| [settings.js](#settingsjs) | 112 | 84 | 95 | SettingsCloudflare.kt | SettingsSheet.swift |
| [zeitstrahl.js](#zeitstrahljs) | 90 | 88 | 87 | SettingsAiModels.kt | CardEditorSheet.swift |
| [zeitstrahl-onboarding.js](#zeitstrahl-onboardingjs) | 61 | 60 | 60 | DatabaseView.kt | DatabaseView.swift |
| [render-anki.js](#render-ankijs) | 114 | 61 | 51 | ReviewParts.kt | CardsScreen.swift |
| [experimente.js](#experimentejs) | 73 | 58 | 51 | Feynman.kt | Feynman.swift |
| [zeitstrahl-dialogs.js](#zeitstrahl-dialogsjs) | 56 | 54 | 53 | DeckDialogs.kt | DeckTree.swift |
| [controller.js](#controllerjs) | 54 | 51 | 48 | DeckDialogs.kt | SettingsLearning.swift |
| [heft-scanner-ui.js](#heft-scanner-uijs) | 58 | 34 | 55 | ImpalaScanner.kt | HeftExport.swift |
| [graph.js](#graphjs) | 62 | 15 | 61 | GraphViewModel.kt | GraphView.swift |
| [ai.js](#aijs) | 32 | 32 | 32 | – | – |
| [zeitstrahl-edit.js](#zeitstrahl-editjs) | 33 | 30 | 31 | GraphInspector.kt | ChatParts.swift |
| [settings-schema.js](#settings-schemajs) | 92 | 29 | 23 | SettingsSearch.kt | SettingsSearch.swift |
| [render-chat.js](#render-chatjs) | 86 | 24 | 25 | ChatParts.kt | ChatParts.swift |
| [render.js](#renderjs) | 81 | 20 | 29 | DeskPageActions.kt | NoteEditor.swift |
| [editor.js](#editorjs) | 31 | 22 | 23 | BlockView.kt | BlockOps.swift |
| [fach.js](#fachjs) | 23 | 23 | 22 | – | HomeWeek.swift |
| [sync-cloudflare.js](#sync-cloudflarejs) | 24 | 22 | 21 | CloudSyncController.kt | SyncController.swift |
| [boot.js](#bootjs) | 22 | 21 | 20 | SettingsAiModels.kt | SettingsAi.swift |
| [extras.js](#extrasjs) | 50 | 16 | 25 | CardTransferDialogs.kt | CardTransfer.swift |
| [pdfs.js](#pdfsjs) | 27 | 18 | 22 | PdfViewer.kt | PdfScreen.swift |
| [settings-action-state.js](#settings-action-statejs) | 23 | 19 | 20 | SettingsData.kt | SettingsData.swift |
| [Allgemein (in vielen Dialogen)](#allgemein-in-vielen-dialogen) | 91 | 17 | 21 | HeftPagesSheet.kt | ShellSheets.swift |
| [app-click-anki.js](#app-click-ankijs) | 20 | 16 | 18 | CardArchiveScreen.kt | CardEditorSheet.swift |
| [drive.js](#drivejs) | 17 | 16 | 16 | DriveController.kt | DriveController.swift |
| [library.js](#libraryjs) | 51 | 17 | 15 | LibraryDialogs.kt | HeftShelf.swift |
| [chat-fullscreen.js](#chat-fullscreenjs) | 26 | 13 | 18 | ChatList.kt | ChatModel.swift |
| [schulnoten.js](#schulnotenjs) | 16 | 15 | 15 | DatabaseView.kt | DatabaseView.swift |
| [lernmuster.js](#lernmusterjs) | 25 | 3 | 25 | StatsScreen.kt | – |
| [zeitstrahl-refresh.js](#zeitstrahl-refreshjs) | 16 | 16 | 12 | – | ReviewScreen.swift |
| [index.html](#indexhtml) | 26 | 12 | 15 | DeskAiPanel.kt | AiPanel.swift |
| [updater.js](#updaterjs) | 14 | 13 | 13 | SettingsUpdate.kt | SettingsSheet.swift |
| [tools.js](#toolsjs) | 11 | 11 | 11 | – | – |
| [lernzeit.js](#lernzeitjs) | 14 | 9 | 12 | LearningTracker.kt | IdleAnimal.swift |
| [app-click-pages.js](#app-click-pagesjs) | 15 | 7 | 13 | TrashScreen.kt | ShellSheets.swift |
| [embedding.js](#embeddingjs) | 10 | 10 | 10 | – | – |
| [heft-actions.js](#heft-actionsjs) | 12 | 9 | 11 | HeftPagesSheet.kt | HeftHistory.swift |
| [heft-import.js](#heft-importjs) | 19 | 5 | 15 | HeftTransfer.kt | HeftScreen.swift |
| [zeitstrahl-graph.js](#zeitstrahl-graphjs) | 13 | 10 | 10 | HomeArticle.kt | HomeArticle.swift |
| [anki-stats.js](#anki-statsjs) | 44 | – | 19 | StatsScreen.kt | StatsScreen.swift |
| [drive-status.js](#drive-statusjs) | 11 | 9 | 9 | SettingsDrive.kt | SettingsDrive.swift |
| [heft-toolbar-ui.js](#heft-toolbar-uijs) | 32 | 4 | 13 | HeftState.kt | HeftToolbar.swift |
| [db.js](#dbjs) | 8 | 8 | 8 | – | – |
| [editor-selbar.js](#editor-selbarjs) | 8 | 8 | 8 | – | – |
| [heft-export.js](#heft-exportjs) | 18 | 7 | 9 | HeftTransfer.kt | HeftExport.swift |
| [qr-scanner.js](#qr-scannerjs) | 10 | 8 | 8 | ImpalaScanner.kt | CloudflarePairing.swift |
| [split-view.js](#split-viewjs) | 9 | 8 | 8 | LinkMenu.kt | EditorMenus.swift |
| [home-article.js](#home-articlejs) | 20 | 15 | – | HomeArticle.kt | HomeArticle.swift |
| [search.js](#searchjs) | 21 | 7 | 8 | SearchModel.kt | ShellSheets.swift |
| [asset-loader.js](#asset-loaderjs) | 7 | 7 | 7 | – | – |
| [voice.js](#voicejs) | 7 | 7 | 6 | – | Dictation.swift |
| [drive-sync-policy.js](#drive-sync-policyjs) | 6 | 6 | 6 | – | – |
| [editor-inline.js](#editor-inlinejs) | 6 | 6 | 6 | – | – |
| [worksheet.js](#worksheetjs) | 6 | 6 | 6 | – | – |
| [app-click-buttons.js](#app-click-buttonsjs) | 6 | 6 | 5 | – | HeftShelf.swift |
| [rag.js](#ragjs) | 5 | 5 | 5 | – | – |
| [sync-transfer.js](#sync-transferjs) | 5 | 5 | 5 | – | – |
| [zeitstrahl-tools.js](#zeitstrahl-toolsjs) | 5 | 5 | 5 | – | – |
| [heft-scan.js](#heft-scanjs) | 6 | 4 | 5 | ScanPixels.kt | ChatView.swift |
| [performance-profiler-settings.js](#performance-profiler-settingsjs) | 5 | 4 | 5 | ProfilerSettings.kt | – |
| [state.js](#statejs) | 5 | 4 | 5 | ProfilerSettings.kt | – |
| [conflict-flow.js](#conflict-flowjs) | 11 | 4 | 4 | ConflictsScreen.kt | ConflictsSheet.swift |
| [diagram.js](#diagramjs) | 4 | 4 | 4 | – | – |
| [perf-hint.js](#perf-hintjs) | 4 | 4 | 4 | – | – |
| [performance-profiler.js](#performance-profilerjs) | 4 | 4 | 4 | – | – |
| [rich-content.js](#rich-contentjs) | 5 | 4 | 4 | BlockView.kt | BlockViews.swift |
| [zeitstrahl-store.js](#zeitstrahl-storejs) | 4 | 4 | 4 | – | – |
| [heft.js](#heftjs) | 4 | 3 | 4 | HeftScreen.kt | – |
| [home-view.js](#home-viewjs) | 40 | 4 | 3 | HomeStats.kt | HomeScreen.swift |
| [lernanalyse.js](#lernanalysejs) | 14 | 1 | 6 | HomeAnalysis.kt | HomeCustomize.swift |
| [app.js](#appjs) | 7 | 3 | 3 | ChatParts.kt | ChatParts.swift |
| [conflict-ui.js](#conflict-uijs) | 20 | 3 | 3 | ConflictCompare.kt | ConflictCompare.swift |
| [tabs.js](#tabsjs) | 3 | 3 | 3 | – | – |
| [heft-lasso.js](#heft-lassojs) | 3 | 2 | 3 | ChatList.kt | – |
| [heft-pages-ui.js](#heft-pages-uijs) | 8 | 1 | 4 | HeftPagesSheet.kt | HeftPagesSheet.swift |
| [app-dialogs.js](#app-dialogsjs) | 2 | 2 | 2 | – | – |
| [log-scan.js](#log-scanjs) | 2 | 2 | 2 | – | – |
| [md-html.js](#md-htmljs) | 2 | 2 | 2 | – | – |
| [optional-modules.js](#optional-modulesjs) | 2 | 2 | 2 | – | – |
| [qrcode.js](#qrcodejs) | 2 | 2 | 2 | – | – |
| [scan-ocr.js](#scan-ocrjs) | 2 | 2 | 2 | – | – |
| [db-view.js](#db-viewjs) | 12 | 2 | 1 | DatabaseView.kt | DatabaseView.swift |
| [editor-menus.js](#editor-menusjs) | 17 | 1 | 2 | EditorBlockCommands.kt | NoteCommands.swift |
| [heft-storage.js](#heft-storagejs) | 2 | 1 | 2 | HeftViewModel.kt | – |
| [chats.js](#chatsjs) | 1 | 1 | 1 | – | – |
| [checkpoint-scheduler.js](#checkpoint-schedulerjs) | 1 | 1 | 1 | – | – |
| [compact-events.js](#compact-eventsjs) | 1 | 1 | 1 | – | – |
| [editor-keys.js](#editor-keysjs) | 1 | 1 | 1 | – | – |
| [editor-outline.js](#editor-outlinejs) | 1 | 1 | 1 | – | – |
| [heft-chrome.js](#heft-chromejs) | 1 | 1 | 1 | – | – |
| [heft-indexer.js](#heft-indexerjs) | 1 | 1 | 1 | – | – |
| [heft-label.js](#heft-labeljs) | 1 | 1 | 1 | – | – |
| [heft-paint.js](#heft-paintjs) | 1 | 1 | 1 | – | – |
| [overlay.js](#overlayjs) | 1 | 1 | 1 | – | – |
| [pdfpaste.js](#pdfpastejs) | 1 | 1 | 1 | – | – |
| [popovers.js](#popoversjs) | 1 | 1 | 1 | – | – |
| [sandbox.js](#sandboxjs) | 1 | 1 | 1 | – | – |
| [settings-ui.js](#settings-uijs) | 1 | 1 | 1 | – | – |
| [shortcuts.js](#shortcutsjs) | 1 | 1 | 1 | – | – |
| [storage-tools.js](#storage-toolsjs) | 1 | 1 | 1 | – | – |
| [sync-core.js](#sync-corejs) | 1 | 1 | 1 | – | – |
| [sync-crypto.js](#sync-cryptojs) | 1 | 1 | 1 | – | – |
| [sync-maintenance.js](#sync-maintenancejs) | 1 | 1 | 1 | – | – |
| [telemetrie.js](#telemetriejs) | 2 | – | 2 | strings.xml | – |
| [util.js](#utiljs) | 1 | 1 | 1 | – | – |
| [zeitstrahl-lesson.js](#zeitstrahl-lessonjs) | 1 | 1 | 1 | – | – |
| [related-pages.js](#related-pagesjs) | 3 | – | 1 | PageFooter.kt | NoteFooter.swift |
| [chat-start.js](#chat-startjs) | 13 | – | – | ChatView.kt | ChatView.swift |
| [heft-tools.js](#heft-toolsjs) | 4 | – | – | HeftState.kt | HeftPaper.swift |

## Fehlende Texte je PWA-Datei

### settings-renderer.js

287 Texte · Android 45 % · iPad 41 %

| Text | Android | iPad |
|---|:-:|:-:|
| 0 MB | ✗ | ✗ |
| 0.0 MB | ✗ | ✗ |
| Aktiv | ✗ | ✓ |
| Aktiviert · prüfe den lokalen Modell-Cache … | ✗ | ✗ |
| Alles Wichtige auf einen Blick. | ✗ | ✗ |
| Als Favorit anheften | ✗ | ✗ |
| Alt | ✗ | ✗ |
| Anbieter | ✗ | ✗ |
| Änderungsprotokoll (Seq | ✗ | ✗ |
| Antwort zeigen / als „Gut“ bewerten | ✗ | ✗ |
| API-Schlüssel | ✗ | ✓ |
| API-Schlüssel bleiben nur auf diesem Gerät | ✗ | ✗ |
| API-Schlüssel reisen verschlüsselt mit auf deine eigenen Geräte | ✗ | ✗ |
| App-Shell, Reader-Bibliotheken und temporäre Caches. Alte App-Versionen räumt das Update selbst weg. | ✗ | ✗ |
| App-Updates | ✓ | ✗ |
| App-Werkzeuge erlauben | ✗ | ✗ |
| Auf dem lokalen Dev-Server immer aktiv | ✗ | ✗ |
| Auffälligkeit | ✗ | ✗ |
| Auffälligkeiten | ✓ | ✗ |
| Aussehen, Lesbarkeit und was die Startseite zeigt. | ✗ | ✗ |
| B / I / U | ✗ | ✗ |
| Belegt auf deinem Sync-Server (Limit | ✗ | ✗ |
| Belegter Speicher | ✗ | ✗ |
| Bereich als Markdown | ✗ | ✗ |
| Bereit für die Offline-Suche · ca. | ✗ | ✗ |
| Beta-Funktionen sind anfangs aus und lassen sich einzeln einschalten. | ✗ | ✗ |
| Bewerten (Nochmal · Schwer · Gut · Einfach) | ✗ | ✗ |
| Bilder ohne Heftseite | ✗ | ✗ |
| Bis zu drei inhaltlich ähnliche Seiten unter jeder Notiz (braucht die lokale KI) | ✗ | ✗ |
| Bleibt nur auf diesem Gerät | ✗ | ✗ |
| Block bzw. ganze Seite markieren | ✗ | ✗ |
| Block-Menü an der Schreibmarke | ✗ | ✗ |
| Caches & Offline-Dateien | ✗ | ✗ |
| Dateien | ✓ | ✗ |
| Dateien doppelt im Cache | ✗ | ✗ |
| Datenbank, Hefte, PDFs, Caches und Offline-Daten | ✗ | ✗ |
| Dein Impala-Sync-Server | ✗ | ✗ |
| Der letzte Download war unvollständig · vorhandene Teile werden weiterverwendet | ✗ | ✗ |
| Diagnose kopieren | ✓ | ✗ |
| Die KI darf Notizen suchen, lesen und auf Wunsch ändern | ✗ | ✗ |
| Die KI fasst deine Notizen einmal am Tag als kurzen Artikel zusammen | ✗ | ✗ |
| Direkt zu offenem Tab wechseln | ✗ | ✗ |
| Dokumente & PDFs | ✗ | ✗ |
| Download fortsetzen | ✗ | ✗ |
| Download nötig (ca. | ✗ | ✗ |
| Drive nutzt den privaten App-Speicher. Anmelde-Tokens bleiben immer auf dem Gerät. | ✗ | ✗ |
| Echtzeit-Sync über WebSockets mit Ende-zu-Ende-Verschlüsselung | ✗ | ✗ |
| Editor | ✗ | ✗ |
| Eigener Anbieter | ✗ | ✗ |
| Eingebettete Folien, Fotos und Strichdaten. | ✗ | ✗ |
| Einmaliger Download (ca. | ✗ | ✗ |
| Einrichtung erforderlich | ✗ | ✗ |
| Einstellungen durchsuchen | ✗ | ✗ |
| Einstellungen schließen | ✗ | ✗ |
| Einstellungen, API-Schlüssel, Chats und Karteikarten bleiben erhalten | ✗ | ✗ |
| Einstellungsbereiche | ✗ | ✗ |
| Ende-zu-Ende verschlüsselt (AES-GCM, 256 Bit). Der Server sieht nie Klartext. | ✗ | ✗ |
| Erfasst lokal Hänger in Eingabe, Rendern und Sync sowie App- und KI-Fehler – nie Inhalte oder Zugangsdaten | ✗ | ✗ |
| Erscheint in der Begrüßung. Sieht auch der Betreiber des Sync-Servers. | ✗ | ✗ |
| Erste Zeile im Inhaltsbereich | ✗ | ✗ |
| Esc | ✗ | ✗ |
| Events | ✗ | ✗ |
| Fett / Kursiv / Unterstrichen | ✗ | ✗ |
| Für ältere Geräte: ohne Animationen, Milchglas-Effekte und Scan-Texterkennung | ✗ | ✗ |
| Für Suche aktivieren | ✗ | ✗ |
| Gamepad, Tastenhinweise, Vibration und Tastenbelegung | ✓ | ✗ |
| GB | ✗ | ✗ |
| Gespeichert | ✓ | ✗ |
| Geteilte Ansicht (Split-View) | ✗ | ✗ |
| Gilt appweit | ✓ | ✗ |
| Google Client-ID | ✗ | ✓ |
| Google meldet dich nach einer Stunde ab – ein Tipp sichert weiter | ✗ | ✗ |
| Google-Speicher | ✗ | ✗ |
| Heft-Bilder doppelt im Start-Speicher | ✗ | ✗ |
| Hefte & Notizen | ✗ | ✗ |
| Herunterladen (ca. | ✗ | ✗ |
| Hinterlege unter Erweitert eine Google Client-ID | ✗ | ✗ |
| Hinzufügen | ✗ | ✗ |
| Holt aus dem Drive-Backup, was diesem Gerät fehlt. Löscht nichts. | ✗ | ✗ |
| Horizontale Leiste über dem Inhalt | ✗ | ✗ |
| Im Browser-Cache vorhanden, aber noch nicht aktiviert | ✗ | ✗ |
| Im Verlauf zurück / vor | ✗ | ✗ |
| Impala67 belegt | ✗ | ✗ |
| Impala67 v | ✗ | ✗ |
| in Drive | ✗ | ✗ |
| Inline-Code | ✗ | ✗ |
| Installiert | ✗ | ✗ |
| Intervall | ✗ | ✓ |
| Intervall für automatische Synchronisierung | ✗ | ✗ |
| JSON exportieren | ✓ | ✗ |
| Karteikarte | ✓ | ✗ |
| KB | ✗ | ✗ |
| Kein Modell passt zu „ | ✗ | ✓ |
| Keine Caches erfasst | ✗ | ✗ |
| Keine Einstellung gefunden | ✓ | ✗ |
| Keine Hefte vorhanden | ✗ | ✗ |
| Keine Modelle erreichbar. Richte unten einen Anbieter ein oder trag die Modell-ID von Hand ein. | ✗ | ✗ |
| Keine PDFs vorhanden | ✗ | ✗ |
| KI-Schlüssel mitsynchronisieren | ✗ | ✗ |
| Klick | ✗ | ✗ |
| Komfortabel ist der Standard, Kompakt zeigt mehr auf einmal | ✗ | ✗ |
| Kopfzeile | ✗ | ✗ |
| Leer lassen, wenn keiner nötig ist | ✗ | ✗ |
| Leertaste | ✗ | ✗ |
| Lernanalyse als JSON | ✗ | ✗ |
| MB | ✓ | ✗ |
| MB (0 %) | ✗ | ✗ |
| MB im Browser-Cache · wird im Leerlauf aus dem Arbeitsspeicher entladen | ✗ | ✗ |
| MB), danach ist die Offline-Suche wieder da | ✗ | ✗ |
| MB), danach offline im Browser nutzbar | ✗ | ✗ |
| MCP-Live-Bridge | ✗ | ✗ |
| Menüs, Suche oder Dialog schließen | ✗ | ✗ |
| Messpunkt | ✗ | ✗ |
| Messpunkte | ✓ | ✗ |
| Mit dem Stern heftest du ein Modell an – Favoriten stehen auch im Modell-Menü des Chats ganz oben. | ✗ | ✗ |
| Modell löschen | ✓ | ✗ |
| Modell nicht in der Liste? | ✗ | ✗ |
| Modell suchen … | ✗ | ✗ |
| Modell-ID | ✓ | ✗ |
| Modell-ID von Hand eintragen | ✗ | ✗ |
| Modell-ID, z. B. gpt-5.6-luna | ✗ | ✗ |
| Modell-Liste neu laden | ✗ | ✗ |
| Nach jeder Änderung sichern | ✗ | ✗ |
| Navigation & Ansicht | ✗ | ✗ |
| Nicht verfügbar | ✗ | ✗ |
| Noch | ✓ | ✗ |
| Noch kein Anbieter – wähle unten einen aus. | ✗ | ✗ |
| Nur sichern | ✓ | ✗ |
| OAuth-Webclient-ID | ✗ | ✓ |
| Öffnet beim Start das Regal statt der zuletzt offenen Seite – nur auf diesem Gerät | ✗ | ✗ |
| ohne Verweis | ✗ | ✗ |
| OpenAI-kompatibler Endpunkt | ✗ | ✓ |
| Original-Dateien. Auslagern behält Volltext und Suche, spart aber Gerätespeicher. | ✗ | ✗ |
| Original-PDFs auslagern | ✗ | ✗ |
| Performance-Profiler und MCP-Live-Bridge | ✗ | ✗ |
| Privatsphäre | ✗ | ✗ |
| Protokoll löschen | ✓ | ✗ |
| Räumt sich beim nächsten Verdichten, Neustart oder Update selbst auf. | ✗ | ✗ |
| Reist verschlüsselt mit auf deine eigenen Geräte (Sync & Backup) | ✗ | ✗ |
| Reiter | ✗ | ✗ |
| Reiter, die am Inhalt hängen (Komfortabel, Tabs oben) | ✗ | ✗ |
| Rückgängig / Wiederholen | ✗ | ✗ |
| Schlüssel erzeugen | ✗ | ✗ |
| Seite in rechter Spalte öffnen | ✗ | ✗ |
| Seitenbaum als ZIP mit Markdown-Dateien | ✗ | ✗ |
| Seitenleiste ein-/ausklappen | ✗ | ✗ |
| Semantische Suche (Bekko a8m) | ✓ | ✗ |
| Sichert regelmäßig, solange die App offen ist | ✗ | ✗ |
| Speicher im Blick behalten, Tastenkürzel nachschlagen und die App aktuell halten. | ✗ | ✗ |
| Speicher wird analysiert … | ✗ | ✗ |
| Speicher wird ermittelt … | ✗ | ✗ |
| Speicher-Details konnten nicht ermittelt werden. | ✗ | ✗ |
| Speicher-Kontrolle | ✗ | ✗ |
| Speicher-Kontrolle: nichts doppelt oder verwaist. | ✗ | ✗ |
| Speichern & testen | ✗ | ✗ |
| Spracheingabe für KI-Coach | ✗ | ✗ |
| Startseite | ✗ | ✓ |
| Strg | ✗ | ✗ |
| Strg K | ✗ | ✗ |
| Suche & Befehlsmenü | ✗ | ✗ |
| Sync & Verlauf | ✗ | ✗ |
| Sync-Schlüssel (E2EE) | ✓ | ✗ |
| Tab-Stil | ✗ | ✗ |
| Tastenkürzel | ✗ | ✗ |
| Tonfall, Fach und dauerhafte Vorlieben – gilt für jeden Chat | ✗ | ✗ |
| Treffer im neuen Tab öffnen | ✗ | ✗ |
| Updates werden nur auf Wunsch geprüft | ✓ | ✗ |
| Verdichten & aufräumen | ✗ | ✗ |
| Verfügbar | ✗ | ✗ |
| Vertikale Tabs in der Seitenleiste, offene Seiten im Baum markiert | ✗ | ✗ |
| Verweise auf entfernte Bilder | ✗ | ✗ |
| Vorschläge | ✗ | ✗ |
| Wähle ein Modell und richte die Anbieter ein, über die es läuft. | ✗ | ✗ |
| Wird berechnet … | ✓ | ✗ |
| Worker-URL | ✗ | ✓ |
| Z / Y | ✗ | ✗ |
| z. B. Antworte kurz und auf Deutsch. | ✗ | ✗ |
| Zusätzlich zum Intervall, nach kurzer Bündelung | ✗ | ✗ |

### settings.js

112 Texte · Android 25 % · iPad 15 %

| Text | Android | iPad |
|---|:-:|:-:|
| “ und seine Zugangsdaten werden entfernt. | ✗ | ✗ |
| ). Tippe „Update laden“. | ✗ | ✗ |
| Aktivieren fehlgeschlagen | ✗ | ✗ |
| Aktuell: v | ✗ | ✗ |
| Alle löschen | ✓ | ✗ |
| Alle Seiten löschen | ✓ | ✗ |
| Alle Seiten wurden gelöscht — die App lädt neu. | ✗ | ✗ |
| Alles löschen | ✓ | ✗ |
| alte Events und | ✗ | ✗ |
| Anbieter entfernen? | ✗ | ✗ |
| Änderungen | ✗ | ✗ |
| Änderungen importiert — die App lädt neu. | ✗ | ✗ |
| Änderungen verwerfen? | ✗ | ✗ |
| Änderungen von einem anderen Gerät übernommen. | ✗ | ✗ |
| Anmeldung fehlgeschlagen | ✗ | ✗ |
| Automatischer Sync: alle | ✓ | ✗ |
| Bitte Cloudflare Worker URL eintragen. | ✗ | ✗ |
| Bitte eine Modell-ID eintragen. | ✗ | ✗ |
| Bitte gib eine Cloudflare Worker URL ein. | ✗ | ✗ |
| Bitte Sync-Schlüssel eintragen oder generieren. | ✗ | ✗ |
| Bitte zuerst eine Worker-URL und einen Sync-Schlüssel eintragen. | ✗ | ✗ |
| Bundle v | ✗ | ✗ |
| Check fehlgeschlagen | ✗ | ✗ |
| Cloud-Daten wurden erfolgreich gelöscht. | ✗ | ✗ |
| Cloudflare Echtzeit-Sync erfolgreich verbunden! | ✗ | ✗ |
| Cloudflare-Sync abgeschlossen. | ✗ | ✗ |
| Cloudflare-Sync getrennt. | ✗ | ✗ |
| diesen Anbieter | ✗ | ✗ |
| Drive sichert jetzt nur. | ✗ | ✗ |
| Drive synchronisiert jetzt mit anderen Geräten. | ✗ | ✗ |
| Du hast Änderungen noch nicht gespeichert. | ✗ | ✗ |
| du kannst die App trotzdem neu laden. | ✗ | ✗ |
| Einstellungen gespeichert. | ✗ | ✗ |
| Fehler beim Auslagern | ✗ | ✗ |
| Fehler beim Herunterladen | ✗ | ✗ |
| Fehler beim Löschen | ✗ | ✗ |
| Fehler beim Löschen der Karteikarten | ✗ | ✗ |
| Fehler beim Löschen der Seiten | ✗ | ✗ |
| Fehler beim Verdichten | ✗ | ✗ |
| Fortschritt | ✗ | ✗ |
| Karteikarte | ✓ | ✗ |
| Karteikarte gelöscht. | ✗ | ✗ |
| Karteikarten gelöscht. | ✓ | ✗ |
| Kein Schlüssel zum Kopieren vorhanden. | ✗ | ✗ |
| Kein Update nötig. | ✗ | ✗ |
| Keine auslagerbaren PDFs gefunden. | ✗ | ✗ |
| Keine Modelle erreichbar — Quelle prüfen. | ✗ | ✗ |
| KI-Schlüssel bleiben nur auf diesem Gerät. | ✗ | ✗ |
| KI-Schlüssel werden mitsynchronisiert. | ✗ | ✗ |
| Kopieren nicht möglich. Bitte manuell markieren. | ✗ | ✗ |
| Kopieren nicht möglich. Bitte manuell teilen. | ✗ | ✗ |
| Kopplungs-Link kopiert – schick ihn an dein anderes Gerät (z. B. per Notiz oder Mail). | ✗ | ✗ |
| Lade Modell-Dateien herunter … | ✗ | ✗ |
| Lagere aus… | ✗ | ✗ |
| Log verdichten & Reste aufräumen | ✗ | ✗ |
| Lokal neuer als Server-Stand. | ✗ | ✗ |
| Lokales Modell aus dem Cache gelöscht. | ✗ | ✗ |
| Lokales Modell heruntergeladen. | ✗ | ✗ |
| Lösche Karten… | ✗ | ✗ |
| Lösche Seiten… | ✗ | ✗ |
| Löschen fehlgeschlagen. | ✓ | ✗ |
| MB freigegeben). | ✗ | ✗ |
| Möchtest du die Binärdaten von | ✗ | ✗ |
| Möchtest du wirklich alle | ✓ | ✗ |
| Modell übernommen | ✗ | ✗ |
| Modelle werden geladen… | ✗ | ✗ |
| Name gespeichert. | ✓ | ✗ |
| Neuer Anbieter | ✗ | ✗ |
| Original-PDFs auslagern | ✗ | ✗ |
| PDF(s) (ca. | ✗ | ✗ |
| PDF(s) erfolgreich ausgelagert (~ | ✗ | ✗ |
| PDFs auslagern | ✗ | ✗ |
| Scanne den QR-Code mit Impala67 auf dem anderen Gerät (Einstellungen → Sync & Backup → QR-Code scannen). | ✗ | ✗ |
| Semantische Suche aktiviert. | ✗ | ✗ |
| Server v | ✗ | ✗ |
| Status konnte nicht ermittelt werden | ✗ | ✗ |
| Sync abgeschlossen — alles aktuell. | ✗ | ✗ |
| Sync fehlgeschlagen | ✗ | ✗ |
| Sync fertig | ✗ | ✗ |
| Sync nach jeder Änderung aktiviert. | ✗ | ✗ |
| Sync nach jeder Änderung deaktiviert. | ✗ | ✗ |
| Sync-Fehler | ✗ | ✓ |
| Themen gespeichert. | ✓ | ✗ |
| Unbekannter Fehler | ✓ | ✗ |
| Ungültige Verbindungsdaten im QR-Code. | ✓ | ✗ |
| Update fehlgeschlagen | ✗ | ✗ |
| Update-Check fehlgeschlagen. | ✗ | ✗ |
| Update-Modul nicht geladen (updater.js) | ✗ | ✗ |
| URL unvollständig | ✗ | ✗ |
| Verbinden & Synchronisieren | ✗ | ✗ |
| Verbindung fehlgeschlagen. Prüfe URL und Konfiguration. | ✗ | ✗ |
| Verbindung wird geprüft … | ✗ | ✗ |
| Verdichtet | ✗ | ✗ |
| verwaiste Blobs bereinigt. | ✗ | ✗ |
| Vorschlag übernehmen | ✗ | ✗ |
| Weiter bearbeiten | ✗ | ✗ |

### zeitstrahl.js

90 Texte · Android 2 % · iPad 3 %

| Text | Android | iPad |
|---|:-:|:-:|
| “ – Lektion „ | ✗ | ✗ |
| “ für die Lektion „ | ✗ | ✗ |
| “ ist die Lektion „ | ✗ | ✗ |
| “ zur Lektion „ | ✗ | ✗ |
| 1. Einstieg | ✗ | ✗ |
| Abruf-Check | ✗ | ✗ |
| Abruf-Check bestanden! | ✗ | ✗ |
| Alle Zeitstrahlen | ✗ | ✗ |
| Alle Zeitstrahlen als JSON sichern | ✗ | ✗ |
| Allgemein | ✗ | ✗ |
| Ansicht | ✗ | ✓ |
| Antworten prüfen | ✗ | ✗ |
| Arbeitsblatt | ✗ | ✗ |
| Arbeitsblatt erstellen lassen | ✗ | ✗ |
| Ausarbeiten lassen | ✗ | ✗ |
| automatisch richtig – Freitext prüft die KI. | ✗ | ✗ |
| Backup als JSON gespeichert. | ✗ | ✗ |
| Backup importieren | ✗ | ✗ |
| Baut auf auf | ✗ | ✗ |
| Bewerte bitte meine Freitext-Antworten im Quiz der Lektion „ | ✗ | ✗ |
| Deine Antwort / Rechnung … | ✗ | ✗ |
| Deine Lernwelten | ✗ | ✗ |
| Der Nutzer ist in der Übersicht des KI-Zeitstrahls. Zeitstrahlen | ✗ | ✗ |
| Diese Lektion ist noch ein Entwurf. | ✗ | ✗ |
| Eine KI-Antwort läuft bereits. | ✗ | ✗ |
| Einstiegsfrage (Pre-Test) | ✗ | ✗ |
| Entwürfe | ✗ | ✗ |
| Ergänze bitte im Zeitstrahl „ | ✗ | ✗ |
| Erstelle bitte mit create_worksheet ein Arbeitsblatt zur Lektion „ | ✗ | ✗ |
| Ersten Zeitstrahl starten | ✗ | ✗ |
| Faden | ✗ | ✗ |
| Fertig – prüfen lassen | ✗ | ✗ |
| Freitext von der KI bewerten lassen | ✗ | ✗ |
| Frische | ✗ | ✗ |
| Gelesen – als erledigt markieren | ✗ | ✗ |
| Gerüst bauen lassen | ✗ | ✗ |
| Guter Einstieg – genau das klärt die Lektion gleich | ✗ | ✗ |
| Heute auffrischen | ✗ | ✗ |
| Hinweis | ✗ | ✓ |
| Ich bin mit dem Arbeitsblatt „ | ✗ | ✗ |
| im Zeitstrahl „ | ✗ | ✗ |
| Importiert | ✗ | ✗ |
| Inhalt | ✗ | ✗ |
| Interview oder MCP | ✗ | ✗ |
| Jetzt Lektion lesen | ✗ | ✗ |
| JSON-Backup importieren | ✗ | ✗ |
| KI prüft | ✗ | ✗ |
| KI um vertiefende Übung / Zwischenlektion bitten | ✗ | ✗ |
| KI-Bewertung offen | ✗ | ✗ |
| KI-Zeitstrahl (Übersicht) | ✗ | ✗ |
| Klausur | ✗ | ✗ |
| Klicken zum Vergrößern | ✗ | ✗ |
| Lass die KI ein Gerüst bauen oder lege die erste Lektion selbst an. | ✗ | ✗ |
| Lektion „ | ✗ | ✗ |
| Lektion anlegen | ✗ | ✗ |
| Lektion hinzufügen | ✗ | ✗ |
| Lektionen | ✗ | ✗ |
| Lektionen filtern … | ✗ | ✗ |
| Lektionen sind noch Entwürfe – prüfen, dann | ✗ | ✗ |
| Lern dein Fach als Geschichte | ✗ | ✗ |
| lies sie mit read_timeline (node) und trage das Ergebnis mit check_lesson ein, mit kurzem Feedback. | ✗ | ✗ |
| Lösung | ✗ | ✗ |
| Mehrere Antworten möglich. | ✗ | ✗ |
| Metadaten bearbeiten | ✗ | ✗ |
| Nächste Lektion | ✗ | ✗ |
| Neue Fragen-Varianten ergänzen | ✗ | ✗ |
| Noch kein Arbeitsblatt verknüpft. | ✗ | ✗ |
| Noch keine Lektionen | ✗ | ✗ |
| Ohne Epoche | ✗ | ✗ |
| Prüfe Titel, Jahr und Verbindungen – dann schreibt die KI Story, Bilder und Kontrollfragen. | ✗ | ✗ |
| Schätzung / Ergebnis | ✗ | ✗ |
| Schwachstellen | ✗ | ✗ |
| Selbst schreiben | ✗ | ✗ |
| Streifen | ✗ | ✗ |
| Text schließen & Abruf-Check starten | ✗ | ✗ |
| Text und Quiz direkt bearbeiten | ✗ | ✗ |
| Tipp abgeben | ✗ | ✗ |
| Titel, Jahr & Verbindungen bearbeiten | ✗ | ✗ |
| Überspringen & lesen | ✗ | ✗ |
| Übung | ✗ | ✗ |
| Verstehen | ✗ | ✗ |
| Vorherige Lektion | ✗ | ✗ |
| Was vermutest du? … | ✗ | ✗ |
| Weiterlernen | ✓ | ✗ |
| Werkzeuge: edit_timeline, read_timeline, check_lesson, wikipedia, create_worksheet. | ✗ | ✗ |
| Wie es weitergeht | ✗ | ✗ |
| Wieder öffnen | ✗ | ✗ |
| Zeitstrahl bearbeiten | ✗ | ✗ |
| Ziel: ca. | ✗ | ✗ |

### zeitstrahl-onboarding.js

61 Texte · Android 2 % · iPad 2 %

| Text | Android | iPad |
|---|:-:|:-:|
| “ (ID | ✗ | ✗ |
| ) angelegt – bereit für MCP. | ✗ | ✗ |
| Absprachen | ✗ | ✗ |
| Aufbau | ✗ | ✗ |
| Baue bitte per Impala67-MCP (impala_read_timeline, impala_edit_timeline) den KI-Zeitstrahl „ | ✗ | ✗ |
| Besondere Schwerpunkte / Absprachen (optional) | ✗ | ✗ |
| Die Auswahl bleibt fest am Zeitstrahl gespeichert – für App-KI und MCP-Agenten. | ✗ | ✗ |
| Eigener Stil | ✗ | ✗ |
| Eigenes Lernziel | ✗ | ✗ |
| Eigenes Vorwissen | ✗ | ✗ |
| Entdeckungen auf einer Zeitachse | ✗ | ✗ |
| Erklär- und Lernstil | ✗ | ✗ |
| Für MCP-Agent kopieren | ✗ | ✗ |
| Geschichte mit echten Jahren (history) | ✗ | ✗ |
| Gib dem Zeitstrahl zuerst einen Namen. | ✗ | ✗ |
| Kapitel und Voraussetzungen | ✗ | ✗ |
| Keine passenden Seiten gefunden. | ✗ | ✗ |
| Klassisches Formular | ✗ | ✗ |
| Klausur | ✗ | ✗ |
| Klausur sicher bestehen | ✗ | ✗ |
| Klausur-Feinschliff | ✗ | ✗ |
| Klausurdatum | ✗ | ✗ |
| Klausurtermin (optional) | ✗ | ✗ |
| Knapp & formelbasiert | ✗ | ✗ |
| Komplett neu im Thema | ✗ | ✗ |
| Lernpfad (path) | ✗ | ✗ |
| Lernziel | ✗ | ✗ |
| Lies passende Skripte aus meinem Projektordner oder Impala67. | ✗ | ✗ |
| Material | ✗ | ✗ |
| Mit App-KI starten | ✗ | ✗ |
| Oder eigenen Stil beschreiben … | ✗ | ✗ |
| Oder eigenes Vorwissen beschreiben … | ✗ | ✗ |
| Oder eigenes Ziel eintippen … | ✗ | ✗ |
| Ohne Name | ✗ | ✗ |
| Schnelle Wiederholung | ✗ | ✗ |
| Sehr gute Note (1,x) | ✗ | ✗ |
| Seiten und Hefte filtern | ✗ | ✗ |
| Speichert den Brief und kopiert den MCP-Auftrag | ✗ | ✗ |
| Stelle mir gerne noch 1–2 gezielte Rückfragen (Grill-Me), bevor du das Gerüst mit impala_edit_timeline anlegst. | ✗ | ✗ |
| Stil | ✗ | ✗ |
| Stil & Start | ✗ | ✗ |
| Story + Praxisbeispiele | ✗ | ✗ |
| Übungsblätter gerechnet | ✗ | ✗ |
| verknüpfte Seiten | ✗ | ✗ |
| Verknüpfte Seiten in Impala67 | ✗ | ✗ |
| Viele Rechenaufgaben | ✗ | ✗ |
| Visuell mit Skizzen | ✗ | ✗ |
| Vorlesung gehört | ✗ | ✗ |
| Vorwissen | ✗ | ✗ |
| Was ist dein Ziel und wo stehst du gerade? | ✗ | ✗ |
| Welche Skripte oder Hefte gehören dazu? | ✗ | ✗ |
| Wie sollen die Lektionen aufgebaut sein? | ✗ | ✗ |
| Wikipedia für historische Einordnung & Bilder erlauben | ✗ | ✗ |
| Wofür bauen wir diesen Zeitstrahl? | ✗ | ✗ |
| z. B. E-Technik | ✗ | ✗ |
| z. B. Elektronik 1 | ✗ | ✗ |
| z. B. Fokus auf Rechenaufgaben aus Altklausuren, keine Herleitungen … | ✗ | ✗ |
| Zeitstrahl angelegt & MCP-Auftrag in die Zwischenablage kopiert! | ✗ | ✗ |
| Ziel & Stand | ✗ | ✗ |
| Zusammenhänge verstehen | ✗ | ✗ |

### render-anki.js

114 Texte · Android 46 % · iPad 55 %

| Text | Android | iPad |
|---|:-:|:-:|
| ‹ Stapel | ✗ | ✗ |
| ← Stapel | ✗ | ✗ |
| ␣ Antwort/Gut · 1–4 bewerten | ✗ | ✗ |
| ✓ Alles gelernt | ✗ | ✗ |
| Alle Karten wiederholen | ✗ | ✗ |
| Alle Stapel im Feynman-Modus: erst in eigenen Worten erklären, dann von der KI prüfen lassen | ✗ | ✗ |
| Als Cloze speichern | ✗ | ✗ |
| Browser | ✗ | ✗ |
| Cloze / Lückentext | ✗ | ✗ |
| Die KI prüft deine Erklärung gegen die Rückseite, deckt auf und schlägt eine Note vor | ✗ | ✗ |
| Diese Karte aussetzen | ✗ | ✗ |
| Diese Karte bearbeiten | ✗ | ✗ |
| Diktieren statt tippen (Web Speech API) | ✗ | ✗ |
| Du hast alle Karten dieser Runde durchgearbeitet. | ✗ | ✗ |
| Export | ✗ | ✓ |
| Fällige Karten aller Stapel gemischt statt Stapel für Stapel — Interleaved Practice festigt das Langzeitgedächtnis | ✗ | ✗ |
| Fällige Wiederholungen (mit Tageslimit) · offene Lernschritte heute · neue Karten (mit Tageslimit) | ✗ | ✗ |
| Feynman | ✓ | ✗ |
| Feynman-Modus: erst selbst erklären (tippen oder diktieren), die KI prüft gegen die Rückseite und schlägt die Note vor | ✗ | ✗ |
| Frage & Antwort erstellen | ✗ | ✗ |
| für diese Suche | ✗ | ✗ |
| Geraten | ✗ | ✓ |
| Heute gelernt nochmal wiederholen | ✗ | ✗ |
| Heute gelernt trotzdem wiederholen | ✗ | ✗ |
| Heute Gelerntes wiederholen | ✗ | ✗ |
| Ich bin unsicher | ✗ | ✗ |
| Ich müsste raten | ✗ | ✗ |
| Ich weiß die Antwort sicher | ✗ | ✗ |
| Intervall | ✗ | ✓ |
| Karteikarten-Ansicht wird neu geladen… | ✗ | ✗ |
| Klicken zum Sortieren | ✗ | ✗ |
| Kurzzeitgedächtnis-Falle | ✗ | ✗ |
| Lege deinen ersten Stapel an — über „＋ Neu“. | ✗ | ✓ |
| Lernen beenden | ✗ | ✗ |
| Lernen starten | ✗ | ✓ |
| Lernkarte(n) sind später heute wieder dran. | ✗ | ✗ |
| Lernschritt | ✗ | ✗ |
| Lernschritte | ✗ | ✗ |
| Letzte Bewertung rückgängig machen | ✗ | ✗ |
| Morgen geht’s weiter | ✗ | ✓ |
| Neu · Lernen · Wiederholen (wie Anki) | ✗ | ✗ |
| Neue Karte, neuer Stapel, Import oder Export | ✗ | ✗ |
| Noch keine Stapel — mit + einen anlegen | ✗ | ✗ |
| Noch keine Stapel — über „＋ Neu“ einen anlegen | ✗ | ✓ |
| Nochmal wiederholen | ✗ | ✗ |
| Sicher | ✗ | ✓ |
| Stapel archivieren | ✗ | ✗ |
| Stapel durchsuchen | ✗ | ✗ |
| Tage Intervall | ✗ | ✗ |
| Tageslimits & Leech-Verhalten (Stapel-Optionen) | ✗ | ✗ |
| Tastatur | ✗ | ✗ |
| Text markieren → „Lücke einfügen“. „Als Cloze speichern“ erzeugt pro Lücke eine Karte. | ✗ | ✗ |
| TXT, CSV oder Anki-Paket | ✗ | ✗ |
| Unsicher | ✗ | ✓ |
| Vollbild: Seitenleiste und Tab-Leiste aus-/einblenden | ✗ | ✗ |
| weitere Karten anzeigen | ✗ | ✗ |
| Wie sicher bist du? | ✗ | ✓ |
| Wiederholung fertig! | ✗ | ✗ |
| Wiederholungs-Sitzung | ✗ | ✗ |
| Zu den Stapeln | ✗ | ✗ |
| Zum Bearbeiten klicken | ✗ | ✗ |
| Zurück zu den Stapeln | ✗ | ✓ |

### experimente.js

73 Texte · Android 21 % · iPad 30 %

| Text | Android | iPad |
|---|:-:|:-:|
| Als Quiz | ✗ | ✗ |
| Auflösung zeigen | ✗ | ✗ |
| Beantworte aus dem Bauch | ✗ | ✗ |
| Begründung des Lernenden | ✗ | ✗ |
| bestätige mit den Bewertungs-Buttons. Die Entscheidung bleibt bei dir. | ✗ | ✗ |
| Deine Begründung … | ✗ | ✗ |
| Deine Vermutung … | ✗ | ✗ |
| Diktat wird von diesem Browser nicht unterstützt | ✗ | ✗ |
| Distraktor-Quiz | ✗ | ✓ |
| Elaborative Interrogation | ✗ | ✓ |
| Elaborative Interrogation: kurz begründen verankert das Wissen tiefer. Überspringen ist ok. | ✗ | ✗ |
| Erfolgloses Vorab-Raten verbessert nachweislich das spätere Behalten (Pre-Testing-Effekt). | ✗ | ✗ |
| Erst erklären | ✗ | ✗ |
| Erst selbst versuchen! Hinweise gibt es nach dem ersten Abrufversuch. | ✗ | ✗ |
| Experiment aktiviert | ✗ | ✗ |
| Experiment deaktiviert | ✗ | ✗ |
| Fehler-Detektor | ✗ | ✓ |
| Fehler-Detektor jetzt starten | ✗ | ✗ |
| Fehler-Detektor nicht möglich | ✗ | ✗ |
| Folgefrage | ✗ | ✗ |
| Folgefrage wird erstellt … | ✗ | ✗ |
| Frage den Nutzer, welche Begriffe als Erklärung in der Notiz oder als neue Karteikarte ergänzt werden sollen. | ✗ | ✗ |
| Fragen-Variation | ✗ | ✓ |
| Gestufte Hinweise | ✗ | ✓ |
| Gib in 2–3 Sätzen Feedback: Was stimmt, was fehlt, was ist falsch? | ✗ | ✗ |
| Hinweis | ✗ | ✓ |
| Hinweise gerade nicht verfügbar (KI offline?) | ✗ | ✗ |
| keine Fragen | ✗ | ✗ |
| Keine weiteren Hinweise | ✗ | ✗ |
| KI nicht erreichbar | ✗ | ✓ |
| KI-Vorschlag | ✗ | ✗ |
| Meine Erklärung … | ✗ | ✗ |
| Mit Hinweisen abgerufen — bewerte ehrlich (eher „Schwer“). | ✗ | ✗ |
| Musterantworten zeigen — dann lesen | ✗ | ✗ |
| Nach ca. jeder 4. gut beantworteten Karte fragt die KI „Und warum?“ nach — mit kurzem Feedback zu deiner Begründung. | ✗ | ✗ |
| Nach deinem Klick kommt sofort die Auflösung mit Erklärung — so prägt sich kein Distraktor ein. | ✗ | ✗ |
| Neues PDF | ✗ | ✗ |
| Noch ein Hinweis | ✗ | ✗ |
| Original zeigen | ✗ | ✗ |
| Pre-Testing | ✗ | ✗ |
| Pre-Testing bei PDFs | ✗ | ✗ |
| Prüfen | ✗ | ✗ |
| Quiz nicht möglich | ✗ | ✗ |
| Quiz wird erstellt … | ✗ | ✗ |
| Schreibe eine kurze Erklärung (5–8 Sätze) zum Thema „ | ✗ | ✗ |
| Stelle GENAU EINE kurze Warum- oder Wie-Folgefrage zu dieser Karte (nur die Frage, eine Zeile). | ✗ | ✗ |
| Text wird erstellt … | ✗ | ✗ |
| Textauszug | ✗ | ✗ |
| Titel der zu prüfenden Seite | ✗ | ✗ |
| Überspringen | ✗ | ✗ |
| Unbrauchbare KI-Antwort | ✗ | ✗ |
| Und warum? | ✗ | ✗ |
| Variante | ✗ | ✗ |
| Von der KI prüfen lassen | ✗ | ✗ |
| Vorab-Fragen werden erstellt … | ✗ | ✗ |
| Vorschlag der KI aus deiner Erklärung | ✗ | ✗ |
| Wissenslücken-Detektor | ✗ | ✗ |
| Zu welchem Thema soll die KI eine Erklärung mit eingebauten Fehlern schreiben? | ✗ | ✗ |

### zeitstrahl-dialogs.js

56 Texte · Android 4 % · iPad 5 %

| Text | Android | iPad |
|---|:-:|:-:|
| “ diese Entwurfs-Lektionen aus | ✗ | ✗ |
| “ mit allen Lektionen und deinem Fortschritt löschen? Das lässt sich nicht rückgängig machen. | ✗ | ✗ |
| “) 8–20 Lektionen an, NUR als Gerüst: title | ✗ | ✗ |
| Absprachen | ✗ | ✗ |
| alle Wege sollen auf den Klausurstoff zulaufen. | ✗ | ✗ |
| Arbeite bitte im Zeitstrahl „ | ✗ | ✗ |
| Aufbau | ✗ | ✗ |
| Baue bitte das Gerüst für meinen KI-Zeitstrahl „ | ✗ | ✗ |
| Baut auf auf | ✗ | ✗ |
| body als Story im Aufbau aus der edit_timeline-Beschreibung (Das Rätsel → | ✗ | ✗ |
| Dein Fortschritt darin geht verloren. | ✗ | ✗ |
| Der Weg → Der Durchbruch → | ✗ | ✗ |
| Die Lektion braucht einen Titel. | ✗ | ✗ |
| Die Reihenfolge erzählt eine durchgehende Geschichte: Jede Lektion löst ein Problem, das die vorige offen gelassen hat. | ✗ | ✗ |
| Eine KI-Antwort läuft bereits. | ✗ | ✗ |
| Entdeckungen auf einer Zeitachse | ✗ | ✗ |
| Epoche | ✗ | ✗ |
| Export | ✗ | ✓ |
| Gerüst bauen lassen | ✗ | ✗ |
| Gewünschter Stil | ✗ | ✗ |
| Gib dem Zeitstrahl einen Namen. | ✗ | ✗ |
| images (Wikipedia-Bilder), sources (Skriptseiten und Wikipedia) | ✗ | ✗ |
| Jahr | ✗ | ✗ |
| Je Lektion mit edit_timeline: pretest (das Rätsel als Vorhersage-Frage vor dem Lesen) | ✗ | ✗ |
| Kapitel und Voraussetzungen | ✗ | ✗ |
| Keine Seiten im aktuellen Bereich. | ✗ | ✗ |
| Klausur am | ✗ | ✗ |
| Kurzbeschreibung | ✗ | ✗ |
| Leer anlegen | ✗ | ✗ |
| Lege mit edit_timeline (title „ | ✗ | ✗ |
| Lektion „ | ✗ | ✗ |
| Lektion bearbeiten | ✗ | ✗ |
| Lektion löschen | ✗ | ✗ |
| Lernziel | ✗ | ✗ |
| Mein Schwerpunkt | ✗ | ✗ |
| Neue Lektion | ✗ | ✗ |
| nie mit späterem Jahr | ✗ | ✗ |
| Nutze Wikipedia (wikipedia) für die historische Reihenfolge der Entdeckungen. | ✗ | ✗ |
| Schwerpunkt | ✗ | ✗ |
| Seiten und Hefte filtern | ✗ | ✗ |
| sources (Skriptseiten) | ✗ | ✗ |
| Strang | ✗ | ✗ |
| Such dir das passende Material selbst (search, read_pages). | ✗ | ✗ |
| Titel, Jahr, Strang und Verbindungen bleiben, wie sie sind. | ✗ | ✗ |
| Verknüpftes Material | ✗ | ✗ |
| Verknüpftes Material (lies es mit read_pages, IDs in Klammern) | ✗ | ✗ |
| Vorwissen | ✗ | ✗ |
| Vorwissen & Stil | ✗ | ✗ |
| Wikipedia für Geschichte und Bilder nutzen | ✗ | ✗ |
| Worum es in der Lektion geht | ✗ | ✗ |
| year (echtes Jahr), era (Epoche) | ✗ | ✗ |
| Zeitstrahl als JSON exportiert. | ✗ | ✗ |
| Zeitstrahl bearbeiten | ✗ | ✗ |
| Zeitstrahl löschen | ✗ | ✗ |

### controller.js

54 Texte · Android 6 % · iPad 11 %

| Text | Android | iPad |
|---|:-:|:-:|
| A / ✕ | ✗ | ✗ |
| Achse | ✗ | ✗ |
| Aktuell | ✗ | ✗ |
| Anlernen | ✗ | ✗ |
| B / ○ | ✗ | ✗ |
| Bedient denselben Lernmodus wie Maus und Tastatur | ✗ | ✗ |
| Belegung anlernen | ✗ | ✗ |
| Belegung entfernen | ✗ | ✗ |
| Bewertungstasten decken eine verdeckte Antwort zuerst nur auf. | ✗ | ✗ |
| Controller | ✗ | ✓ |
| Controller erkannt — unter Einstellungen → Controller einschalten. | ✗ | ✗ |
| Controller verbunden | ✗ | ✗ |
| Controller verbunden, Belegung unbekannt — bitte in den Einstellungen anlernen. | ✗ | ✗ |
| Controller-Steuerung | ✗ | ✓ |
| D-Pad ← | ✗ | ✗ |
| D-Pad → | ✗ | ✗ |
| D-Pad ↑ | ✗ | ✗ |
| D-Pad ↓ | ✗ | ✗ |
| Deadzone | ✗ | ✗ |
| Deadzone und nicht standardisierte HID-Geräte | ✗ | ✗ |
| Der Controller wird nur im Lernmodus abgefragt. | ✗ | ✗ |
| Drücke jetzt die Taste für „ | ✗ | ✗ |
| Einfach (4) | ✗ | ✗ |
| Gut (3) | ✗ | ✗ |
| Karte ausgesetzt. | ✗ | ✗ |
| Kein Controller verbunden | ✗ | ✗ |
| Kein Pad gemeldet – einmal eine Taste am Controller drücken (Browser melden Pads erst danach). | ✗ | ✗ |
| Kurze Rückmeldung nach einer Bewertung | ✗ | ✗ |
| L1 | ✗ | ✗ |
| L2 | ✗ | ✗ |
| L3 | ✗ | ✗ |
| Lernmodus verlassen | ✗ | ✗ |
| Nächster Stapel | ✗ | ✗ |
| Nochmal (1) | ✗ | ✗ |
| R1 | ✗ | ✗ |
| R2 | ✗ | ✗ |
| R3 | ✗ | ✗ |
| Schwer (2) | ✗ | ✗ |
| Select | ✗ | ✗ |
| Standard-Belegung | ✗ | ✗ |
| Standard-Belegung wiederhergestellt. | ✗ | ✗ |
| Start | ✓ | ✗ |
| Taste | ✗ | ✗ |
| Tastenbelegung | ✗ | ✓ |
| Tastenhinweise | ✗ | ✗ |
| Tastenhinweise ein-/ausblenden | ✗ | ✗ |
| Vibration | ✗ | ✓ |
| Vorheriger Stapel | ✗ | ✗ |
| X / □ | ✗ | ✗ |
| Y / △ | ✗ | ✗ |
| zeigt die Antwort. | ✗ | ✗ |
| Zeigt die zugehörige Taste direkt an Aktionen | ✗ | ✗ |

### heft-scanner-ui.js

58 Texte · Android 41 % · iPad 5 %

| Text | Android | iPad |
|---|:-:|:-:|
| 1 Scan ist | ✗ | ✗ |
| Als PDF speichern | ✗ | ✗ |
| Aufbereitet · Ecken anpassen für manuellen Zuschnitt | ✗ | ✗ |
| Aufgenommen · nächstes Blatt hinlegen | ✓ | ✗ |
| Aufnahmen | ✗ | ✗ |
| Auto | ✓ | ✗ |
| Auto-Scan an: löst aus, sobald ein Blatt ruhig erkannt ist | ✗ | ✗ |
| Automatisch auslösen, sobald ein Blatt ruhig erkannt ist | ✗ | ✗ |
| Bereits aufgenommene Scans bleiben erhalten. | ✗ | ✗ |
| Blatt erkannt · bereit | ✓ | ✗ |
| Blatt vollständig ins Bild legen | ✓ | ✗ |
| Blattrand vollständig sichtbar halten | ✗ | ✗ |
| Dokument wird stabilisiert… | ✓ | ✗ |
| Drehen | ✓ | ✗ |
| Ecken anpassen | ✗ | ✗ |
| Ecken dürfen sich nicht kreuzen und müssen ausreichend Abstand haben. | ✗ | ✗ |
| Eine Seite konnte nicht aufbereitet werden | ✗ | ✗ |
| Filter für neue und vorhandene Seiten | ✗ | ✗ |
| Foto konnte nicht gelesen werden | ✗ | ✓ |
| Fotos | ✓ | ✗ |
| Fotos auswählen… | ✓ | ✗ |
| Fotos oder Bilder auswählen | ✗ | ✗ |
| Ins Heft | ✓ | ✗ |
| Kamera ruhiger halten | ✓ | ✗ |
| Kamera startet noch — kurz warten und erneut tippen | ✗ | ✗ |
| Kamera wird geprüft… | ✓ | ✗ |
| Kamera wurde beendet — du kannst Fotos auswählen. | ✗ | ✗ |
| Kameraverbindung wurde unterbrochen. | ✗ | ✗ |
| Keine fertigen Scans zum Export | ✗ | ✗ |
| Keine Kamera verfügbar oder Zugriff abgelehnt. | ✗ | ✗ |
| Kontrast | ✗ | ✗ |
| Kontrast zu gering | ✓ | ✗ |
| Licht | ✓ | ✗ |
| Links Rohfoto · rechts entzerrter und aufbereiteter Scan | ✗ | ✗ |
| Mehr Licht nötig | ✓ | ✗ |
| Noch keine Seite | ✓ | ✗ |
| Nur Scan | ✗ | ✗ |
| PDF konnte nicht erzeugt werden | ✗ | ✗ |
| PDF mit | ✗ | ✗ |
| Rohbild wird geladen… | ✗ | ✗ |
| Scan | ✓ | ✗ |
| Scan fehlgeschlagen | ✓ | ✗ |
| Scannen | ✓ | ✗ |
| Scans sind | ✗ | ✗ |
| Scans verwerfen? | ✗ | ✗ |
| Seite aufnehmen | ✓ | ✗ |
| Seite wird noch aufbereitet… | ✗ | ✗ |
| Seite(n) gespeichert | ✗ | ✗ |
| Seiten konnten nicht vorbereitet werden | ✗ | ✗ |
| Seiten werden vorbereitet… | ✗ | ✗ |
| Spiegelung | ✓ | ✗ |
| Taschenlampe | ✗ | ✗ |
| Taschenlampe ist auf diesem Gerät nicht verfügbar | ✗ | ✗ |
| Weich | ✗ | ✗ |
| Weiter scannen | ✓ | ✗ |
| Zu hell / Spiegelung vermeiden | ✓ | ✗ |

### graph.js

62 Texte · Android 76 % · iPad 2 %

| Text | Android | iPad |
|---|:-:|:-:|
| Als Karte speichern | ✓ | ✗ |
| Als Voraussetzung verbinden | ✓ | ✗ |
| Alter Wissensgraph erkannt | ✗ | ✗ |
| Analyse aktualisieren | ✓ | ✗ |
| Analyse fehlgeschlagen | ✓ | ✗ |
| Analysiere Karten | ✗ | ✗ |
| Änderungen speichern | ✓ | ✗ |
| Auffrischen | ✓ | ✗ |
| Aus deinen Karten abgeleitetes Unterthema. | ✓ | ✗ |
| Baue deine Themenlandkarte | ✓ | ✗ |
| Clustering dauerte zu lange. | ✗ | ✗ |
| Clustering fehlgeschlagen. | ✗ | ✗ |
| Deine Themenlandkarte | ✓ | ✗ |
| Details schließen | ✓ | ✗ |
| Die KI benennt | ✗ | ✗ |
| Die KI ordnet deine Karten in Fächer, Teilgebiete und verknüpfte Unterthemen. | ✓ | ✗ |
| Die neue Analyse ordnet deine Karten als verknüpfte Unterthemen. | ✗ | ✗ |
| Die Themenlandkarte kann kontrolliert aktualisiert werden. | ✓ | ✗ |
| Embedding-Modell fehlt | ✗ | ✗ |
| Embeddings | ✗ | ✗ |
| Erkenne Fächer und Themen | ✓ | ✗ |
| Erkunden | ✓ | ✗ |
| Erzeuge Synthese-Frage | ✓ | ✗ |
| Fach › Thema | ✓ | ✗ |
| Für große Sammlungen bitte unter Einstellungen → KI ein Embedding-Modell auswählen. | ✗ | ✗ |
| Gelernt | ✓ | ✗ |
| gelernte Unterthemen | ✓ | ✗ |
| Graph-Modus | ✗ | ✗ |
| Im Aufbau | ✓ | ✗ |
| Jetzt aktualisieren | ✗ | ✗ |
| Jetzt analysieren | ✓ | ✗ |
| Lernlücke | ✓ | ✗ |
| Lokales Clustering läuft außerhalb der Oberfläche. | ✗ | ✗ |
| Mindestens vier Karteikarten werden benötigt. | ✓ | ✗ |
| mögliche Lücken | ✓ | ✗ |
| Nächster Schritt | ✓ | ✗ |
| Neue Lerninhalte erkannt | ✓ | ✗ |
| Noch keine Karte deckt dieses Unterthema ab. | ✓ | ✗ |
| Noch nicht gelernt | ✓ | ✗ |
| Noch zu wenig Lernstoff | ✓ | ✗ |
| Ordne Wissen | ✗ | ✗ |
| Skill gespeichert | ✓ | ✗ |
| Speichern fehlgeschlagen | ✓ | ✗ |
| Stapel sind nur Hinweise – die KI baut eine allgemeine Taxonomie. | ✓ | ✗ |
| Strukturiere „ | ✓ | ✗ |
| Synthese | ✓ | ✗ |
| Synthese fehlgeschlagen | ✓ | ✗ |
| Synthese-Frage | ✓ | ✗ |
| Synthese-Karte gespeichert | ✓ | ✗ |
| Themenlandkarte aktualisiert | ✓ | ✗ |
| Tippe auf einen Knoten, um Lernstand und fachliche Verbindungen zu sehen. | ✗ | ✗ |
| Tippe jetzt auf den Skill, den du verbinden möchtest. | ✓ | ✗ |
| Unterthema auswählen | ✗ | ✗ |
| Unterthemen suchen | ✓ | ✗ |
| Unterthemen verbinden | ✓ | ✗ |
| Verbindung als Synthese-Frage | ✓ | ✗ |
| Verbindung gespeichert | ✓ | ✗ |
| Verwandte Unterthemen | ✓ | ✗ |
| Voraussetzungen | ✓ | ✗ |
| Ziel auswählen | ✓ | ✗ |
| Zugehörige Karten lernen | ✓ | ✗ |

### ai.js

32 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| “ ist kein Handschrift-Heft. | ✗ | ✗ |
| Abgebrochen | ✗ | ✗ |
| Auto-RAG übersprungen | ✗ | ✗ |
| Cloud-Embeddings werden nicht mehr unterstützt (Einstellungen → KI). | ✗ | ✗ |
| den Datenstrom | ✗ | ✗ |
| die Verbindung | ✗ | ✗ |
| Embedding-Fehler | ✗ | ✗ |
| Embedding-Netzwerkfehler | ✗ | ✗ |
| Embedding-Texte müssen als Array übergeben werden. | ✗ | ✗ |
| Endpoint | ✗ | ✗ |
| Erstellt | ✗ | ✗ |
| Es ist gerade kein Heft geöffnet — bitte page_title angeben. | ✗ | ✗ |
| Für dieses Modell ist über den aktuellen Chat-Adapter keine steuerbare Thinking-Stufe dokumentiert. | ✗ | ✗ |
| Heft-Modul nicht verfügbar. | ✗ | ✗ |
| HTTP | ✗ | ✗ |
| HTTP-Anfrage | ✗ | ✗ |
| HTTP-Erfolg | ✗ | ✗ |
| HTTP-Fehler | ✗ | ✗ |
| Impala67 KI-Debugprotokoll | ✗ | ✗ |
| Ja | ✗ | ✗ |
| Kein Embedding-Modell konfiguriert. | ✗ | ✗ |
| Keine Seite mit Titel „ | ✗ | ✗ |
| KI-Timeout | ✗ | ✗ |
| Lokaler-Embedding-Fehler | ✗ | ✗ |
| Netzwerkfehler | ✗ | ✗ |
| Noch keine KI-Anfrage in dieser Sitzung protokolliert. | ✗ | ✗ |
| Provider | ✗ | ✗ |
| Sekunden abgeschlossen. | ✗ | ✗ |
| Thinking-Fähigkeiten | ✗ | ✗ |
| Warte auf Bestätigung… | ✗ | ✗ |
| Warte auf deine Auswahl… | ✗ | ✗ |
| Zeitüberschreitung: Der KI-Server hat | ✗ | ✗ |

### zeitstrahl-edit.js

33 Texte · Android 9 % · iPad 6 %

| Text | Android | iPad |
|---|:-:|:-:|
| Änderungen speichern | ✓ | ✗ |
| Antworten (eine pro Zeile) | ✗ | ✗ |
| Auswahl | ✗ | ✗ |
| Dies ist ein Handschrift-Heft. Öffne es direkt im Editor, um darin zu blättern oder zu schreiben. | ✗ | ✗ |
| Diese Seite ist leer. | ✗ | ✗ |
| Einheit | ✗ | ✗ |
| Erklärung (optional) | ✗ | ✗ |
| Frage entfernen | ✗ | ✗ |
| Frage hinzufügen | ✗ | ✗ |
| Fragetext … | ✗ | ✗ |
| Freitext | ✗ | ✗ |
| Im Tab öffnen | ✗ | ✗ |
| Inhalt bearbeiten | ✗ | ✗ |
| Kontrollfragen | ✗ | ✗ |
| Kurzbeschreibung | ✗ | ✗ |
| Lektion gespeichert. | ✗ | ✗ |
| Lektionstext (Markdown & LaTeX) | ✗ | ✗ |
| Lückentext | ✗ | ✗ |
| Musterlösung (für KI-Bewertung) | ✗ | ✗ |
| Offene Verständnisfrage … | ✗ | ✗ |
| Option A | ✗ | ✗ |
| Option B | ✗ | ✗ |
| Quelle nicht gefunden. | ✗ | ✗ |
| Rechenaufgabe … | ✗ | ✗ |
| Richtige Position(en), ab 0 (z. B. 0 oder 0, 2) | ✗ | ✗ |
| Story, Kernkonzept, Formeln … | ✗ | ✗ |
| Toleranz (abs.) | ✗ | ✗ |
| Vorschau umschalten | ✗ | ✗ |
| Warum ist das richtig? | ✗ | ✗ |
| z. B. V, Ω | ✗ | ✗ |
| Zahl | ✗ | ✗ |

### settings-schema.js

92 Texte · Android 68 % · iPad 75 %

| Text | Android | iPad |
|---|:-:|:-:|
| Aktionen an Controller-Tasten binden | ✗ | ✗ |
| Anbieter | ✗ | ✗ |
| API-Schlüssel lokal behalten oder auf eigene Geräte übertragen | ✗ | ✗ |
| App mit einem KI-Assistenten auf diesem Rechner verbinden | ✗ | ✗ |
| App-Updates | ✓ | ✗ |
| App-Werkzeuge erlauben | ✗ | ✗ |
| Controller | ✗ | ✓ |
| Deadzone & HID | ✗ | ✗ |
| Design, Lesbarkeit und Startseite | ✗ | ✗ |
| Die KI darf Notizen suchen, lesen und ändern | ✗ | ✗ |
| Für ältere Geräte: ohne Animationen, Milchglas-Effekte und Scan-Texterkennung | ✗ | ✗ |
| Gamepad verbinden, Tastenhinweise und Vibration | ✗ | ✓ |
| Google Client-ID | ✗ | ✓ |
| Impala AI, Gemini, OpenAI, LM Studio und eigene Endpunkte | ✗ | ✗ |
| KI-Anbieter | ✗ | ✗ |
| KI-Schlüssel mitsynchronisieren | ✗ | ✗ |
| Lokales Modell für die Suche nach Bedeutung | ✗ | ✗ |
| MCP-Live-Bridge | ✗ | ✗ |
| Modell suchen, wählen und als Favorit anheften | ✗ | ✗ |
| Modell, Anbieter und lokale KI | ✗ | ✗ |
| OAuth-Webclient für Google Drive | ✗ | ✓ |
| Optionale KI-gestützte Lernmodi | ✗ | ✓ |
| Privatsphäre | ✗ | ✗ |
| Rohe Achsen und nicht standardisierte Controller | ✗ | ✗ |
| Speicher und Updates | ✗ | ✗ |
| Startseite | ✗ | ✓ |
| Tab-Stil | ✗ | ✗ |
| Tabs als erste Zeile im Inhalt oder als Reiter, die am Inhalt hängen | ✗ | ✗ |
| Tastenbelegung | ✗ | ✓ |
| Version prüfen und Update installieren | ✗ | ✗ |

### render-chat.js

86 Texte · Android 72 % · iPad 71 %

| Text | Android | iPad |
|---|:-:|:-:|
| Änderungen anzeigen | ✗ | ✗ |
| Änderungsvorschau | ✗ | ✗ |
| Anhang | ✗ | ✓ |
| Anhängen | ✗ | ✓ |
| Antwort anpassen | ✗ | ✗ |
| Antwort in die Zwischenablage kopieren | ✗ | ✗ |
| Erst spätere Änderungen rückgängig machen | ✗ | ✗ |
| Fotos und Dateien hinzufügen | ✓ | ✗ |
| Geändert | ✗ | ✗ |
| Gesamte KI-Aktion rückgängig machen | ✗ | ✗ |
| Gleich lang, neu formuliert | ✗ | ✗ |
| Hat erstellt | ✗ | ✗ |
| Hat geändert | ✗ | ✗ |
| Heft · Seite | ✗ | ✓ |
| Herunterladen | ✓ | ✗ |
| KI-Status | ✗ | ✗ |
| Letzte Chats | ✗ | ✗ |
| Modell wählen | ✗ | ✗ |
| Rückgängig machen | ✗ | ✗ |
| Seite geändert | ✗ | ✗ |
| Seite öffnen | ✗ | ✗ |
| Seiten · wird als PDF-Kontext angehängt | ✓ | ✗ |
| Seitenkontext · Anfang mitgesendet | ✗ | ✗ |
| Unbenannte Seite | ✗ | ✗ |
| wird als Bild mitgesendet | ✗ | ✗ |
| Zeichen | ✗ | ✗ |
| Zeichen · wird als Datei angehängt | ✓ | ✗ |
| Zeichen) — Rest auf Nachfrage | ✗ | ✗ |

### render.js

81 Texte · Android 75 % · iPad 64 %

| Text | Android | iPad |
|---|:-:|:-:|
| ★ Favoriten | ✓ | ✗ |
| Abwählen | ✓ | ✗ |
| Alle Chats auswählen | ✓ | ✗ |
| Als Favorit ganz nach oben pinnen | ✗ | ✗ |
| Als Markdown speichern | ✗ | ✗ |
| API-Fähigkeiten werden geprüft… | ✗ | ✗ |
| Ausgewählte Chats löschen | ✓ | ✗ |
| Auswahl aufheben | ✓ | ✗ |
| Blöcke · Markdown · Verlinkungen | ✓ | ✗ |
| Breadcrumb | ✗ | ✗ |
| Cover | ✗ | ✓ |
| Cover wählen | ✓ | ✗ |
| Denkaufwand | ✓ | ✗ |
| Dieses Heft ist archiviert. | ✗ | ✗ |
| Exportieren & Teilen | ✗ | ✓ |
| Gespeichert & Vorschläge | ✓ | ✗ |
| Geteilte Ansicht | ✗ | ✗ |
| Geteilte Ansicht schließen | ✗ | ✗ |
| Gilt auch für alle Unterseiten. | ✗ | ✓ |
| KI nicht erreichbar (Einstellungen → KI prüfen) | ✗ | ✗ |
| KI verbunden | ✗ | ✗ |
| KI-Status wird geprüft… | ✗ | ✗ |
| Klick: erneut prüfen | ✗ | ✗ |
| leere Vorderseite) | ✗ | ✗ |
| Neu anlegen | ✓ | ✗ |
| Nicht steuerbar | ✗ | ✗ |
| Notion-Seite | ✓ | ✗ |
| Oder aus einer Vorlage | ✓ | ✗ |
| Oder ein eigenes Bild als Deckblatt (wird lokal gespeichert) | ✗ | ✗ |
| Papier · Stift · Seiten | ✓ | ✗ |
| Papierkorb leeren | ✓ | ✗ |
| Seiten, Stapel und Karten — wiederherstellbar, bis du sie endgültig löschst. | ✗ | ✓ |
| Seitentitel | ✗ | ✗ |
| Zu Favoriten hinzufügen | ✗ | ✓ |

### editor.js

31 Texte · Android 29 % · iPad 26 %

| Text | Android | iPad |
|---|:-:|:-:|
| Audio | ✗ | ✗ |
| Ausschneiden: Zwischenablage nicht verfügbar — mit Strg+Z rückgängig machen. | ✗ | ✗ |
| Befehl konnte nicht ausgeführt werden | ✗ | ✗ |
| Bild fehlt | ✗ | ✗ |
| BR | ✗ | ✗ |
| Datei fehlt | ✗ | ✗ |
| Datei konnte nicht geladen werden | ✗ | ✗ |
| Datei nicht gefunden | ✗ | ✗ |
| Files | ✗ | ✗ |
| Heft öffnen | ✗ | ✗ |
| Herunterladen | ✓ | ✗ |
| Kopieren fehlgeschlagen | ✗ | ✗ |
| Kopiert | ✗ | ✓ |
| Neue Gleichung — klicken zum Bearbeiten | ✗ | ✗ |
| Nichts rückgängig zu machen | ✗ | ✗ |
| Nichts zu wiederholen | ✗ | ✗ |
| Schreib etwas, oder drücke „/“ für Befehle … | ✗ | ✗ |
| Spalte hinzufügen | ✗ | ✗ |
| Sprache | ✗ | ✗ |
| Tab | ✗ | ✗ |
| Toggle | ✗ | ✗ |
| Überschrift | ✓ | ✗ |
| Zeile hinzufügen | ✗ | ✗ |
| Ziehen oder klicken | ✗ | ✗ |

### fach.js

23 Texte · Android 0 % · iPad 4 %

| Text | Android | iPad |
|---|:-:|:-:|
| Biologie | ✗ | ✗ |
| Chemie | ✗ | ✗ |
| Deutsch | ✗ | ✗ |
| Elektrotechnik | ✗ | ✗ |
| Englisch | ✗ | ✗ |
| English Englisch Vocabulary Vocab Grammar Reading Comprehension Listening Mediation Phrasal Verbs Tenses Language | ✗ | ✗ |
| Französisch | ✗ | ✗ |
| Französisch Franzoesisch Français Francais French Vocabulaire Grammaire Langue Française Traduction Compréhension Verbes | ✗ | ✗ |
| Geografie | ✗ | ✗ |
| Informatik | ✗ | ✗ |
| Kunst | ✗ | ✗ |
| Latein | ✗ | ✗ |
| Maschinenbau | ✗ | ✗ |
| Mathematik | ✗ | ✗ |
| Musik | ✗ | ✗ |
| Physik | ✗ | ✗ |
| Politik | ✗ | ✗ |
| Religion / Ethik | ✗ | ✗ |
| Sonstiges | ✗ | ✓ |
| Spanisch | ✗ | ✗ |
| Spanisch Español Espanol Spanish Vocabulario Gramática Lengua Española Traducción Comprensión Verbos | ✗ | ✗ |
| Sport | ✗ | ✗ |
| Wirtschaft | ✗ | ✗ |

### sync-cloudflare.js

24 Texte · Android 8 % · iPad 13 %

| Text | Android | iPad |
|---|:-:|:-:|
| “ ist größer als 100 MB und wird nicht synchronisiert — sie bleibt nur auf diesem Gerät. | ✗ | ✗ |
| 0.0 MB / 1000 MB (0 %) | ✗ | ✗ |
| Aktueller Stand synchronisiert | ✗ | ✗ |
| Cloudflare-Sync ist nicht eingerichtet. | ✗ | ✗ |
| Das Gerät ist offline. | ✗ | ✗ |
| Das Gerät ist offline. Lokale Änderungen bleiben erhalten und werden später synchronisiert. | ✗ | ✗ |
| Der Cloudflare-Sync-Server ist nicht erreichbar. | ✗ | ✗ |
| Echtzeit-Synchronisierung aktiv | ✗ | ✗ |
| Einrichtungsfehler | ✗ | ✗ |
| Gleiche Änderungen ab… | ✗ | ✗ |
| In der Benchmark-Spielwiese ist der Sync aus. | ✗ | ✗ |
| Live verbunden | ✗ | ✗ |
| Migration fehlgeschlagen | ✗ | ✗ |
| Nicht autorisiert | ✗ | ✗ |
| Nicht eingerichtet | ✗ | ✗ |
| Spielwiese | ✗ | ✗ |
| Sync wird in | ✗ | ✗ |
| Sync-Fehler | ✗ | ✓ |
| URL oder Sync-Schlüssel fehlt. | ✗ | ✗ |
| Verbinde einen Cloudflare-Sync-Server | ✗ | ✗ |
| Verbindung unterbrochen | ✗ | ✗ |
| Verbindung wird aufgebaut… | ✗ | ✗ |

### boot.js

22 Texte · Android 5 % · iPad 9 %

| Text | Android | iPad |
|---|:-:|:-:|
| “ koppeln? Alle Notizen werden dorthin übertragen. Nur bestätigen, wenn der Link von deinem eigenen Gerät stammt. | ✗ | ✗ |
| ✍️ **Hefte** – Schreibe und zeichne mit dem Stift. | ✗ | ✗ |
| 🃏 **Karteikarten** – Lerne mit Wiederholungen, die sich an dich anpassen. | ✗ | ✗ |
| 👋 Willkommen | ✗ | ✗ |
| 📝 **Notizen** – Schreibe in Markdown und lege Unterseiten an. | ✗ | ✗ |
| 🔄 **Sync** – Optional halten sich deine Geräte synchron. | ✗ | ✗ |
| 🤖 **KI-Chat** – Stelle Fragen zu deinen eigenen Inhalten. | ✗ | ✗ |
| 1. Lege deine erste Seite mit **+ Neue Seite** auf der Startseite an. | ✗ | ✗ |
| 2. Richte optional eine KI in den ⚙️ **Einstellungen** ein. | ✗ | ✗ |
| 3. Finde alles schnell mit **Strg+K**. | ✗ | ✗ |
| Ansicht aufbauen… | ✗ | ✗ |
| Arbeitsbereich laden… | ✗ | ✗ |
| Browser hat dauerhaften Speicher abgelehnt | ✗ | ✗ |
| Cloudflare-Sync verbunden. | ✗ | ✗ |
| Datenbank öffnen… | ✗ | ✗ |
| Dieses Gerät ist bereits mit einem Sync verbunden. | ✗ | ✗ |
| Impala67 ist dein Ort für Notizen, Handschrift und Lernen. Alles bleibt lokal auf deinem Gerät. | ✗ | ✗ |
| Koppeln | ✗ | ✗ |
| Mit dem Sync-Server „ | ✗ | ✗ |
| Start fehlgeschlagen | ✗ | ✓ |
| Start vorbereiten… | ✗ | ✗ |

### extras.js

50 Texte · Android 68 % · iPad 50 %

| Text | Android | iPad |
|---|:-:|:-:|
| Anki-Paket | ✓ | ✗ |
| Arial | ✗ | ✗ |
| Back | ✗ | ✗ |
| Default | ✓ | ✗ |
| Fehler, bis eine Karte als Leech markiert wird | ✗ | ✗ |
| Front | ✗ | ✗ |
| Impala67 Basic | ✗ | ✗ |
| INSERT INTO cards VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) | ✓ | ✗ |
| INSERT INTO col VALUES (1,?,?,?,11,0,0,0,?,?,?,?,?) | ✓ | ✗ |
| INSERT INTO notes VALUES (?,?,?,?,?,?,?,?,?,?,?) | ✓ | ✗ |
| Interner Link (mit Strg+C kopieren) | ✗ | ✗ |
| Karte 1 | ✗ | ✗ |
| Karten importiert (Bilder/Audio werden nicht übernommen). | ✗ | ✗ |
| KaTeX konnte nicht geladen werden. | ✗ | ✗ |
| Kein gültiges ZIP-Archiv. | ✗ | ✗ |
| Keine Cloze-Lücken gefunden — erst Text markieren und „Lücke einfügen“ klicken. | ✗ | ✗ |
| Keine gültigen Karten gefunden. | ✓ | ✗ |
| KI-Anweisung (mit Strg+C kopieren) | ✗ | ✗ |
| Leech-Schwelle | ✗ | ✗ |
| PDF konnte nicht vorbereitet werden | ✗ | ✗ |
| PDF wird vorbereitet … | ✗ | ✗ |
| Popup blockiert — bitte für diese Seite erlauben. | ✗ | ✗ |
| SELECT decks FROM col | ✓ | ✗ |
| Textdatei (empfohlen), CSV/TSV bzw. Anki-Text oder Anki-Paket (.apkg ohne Medien). | ✓ | ✗ |
| TXT-Format anzeigen | ✓ | ✗ |

### pdfs.js

27 Texte · Android 33 % · iPad 19 %

| Text | Android | iPad |
|---|:-:|:-:|
| 3) kompakte Markdown-Zusammenfassung (Überschriften, Stichpunkte, wichtigste Formeln als Klartext), 4) 2-5 Tags. | ✗ | ✗ |
| An Breite anpassen | ✓ | ✗ |
| Auf 100% zurücksetzen | ✗ | ✗ |
| Aufgaben: 1) guten deutschen Titel vergeben, 2) passende Elternseite aus der Liste wählen (oder null) | ✗ | ✗ |
| Breite | ✗ | ✗ |
| Der interne Viewer konnte das PDF nicht direkt darstellen. | ✗ | ✗ |
| Du bist ein präziser Bibliothekar. Antworte NUR mit gültigem JSON. | ✗ | ✗ |
| Im neuen Tab öffnen | ✗ | ✗ |
| KI sortiert ein & fasst zusammen… | ✗ | ✗ |
| Neues PDF: " | ✗ | ✗ |
| PDF Anzeige | ✗ | ✗ |
| PDF aufklappen | ✗ | ✗ |
| PDF einklappen | ✗ | ✗ |
| PDF wird gelesen… | ✗ | ✗ |
| PDF-Auszug | ✗ | ✗ |
| PDF-Daten nicht gefunden. | ✓ | ✗ |
| PDF-Worker konnte nicht für die Offline-Nutzung gespeichert werden | ✗ | ✗ |
| Vergrößern | ✓ | ✗ |
| Verkleinern | ✓ | ✗ |
| Vollbild beenden (Esc) | ✗ | ✗ |
| Vollbild umschalten | ✗ | ✗ |
| Vorhandene Seiten der App | ✗ | ✗ |

### settings-action-state.js

23 Texte · Android 17 % · iPad 13 %

| Text | Android | iPad |
|---|:-:|:-:|
| App neu laden | ✗ | ✗ |
| Backup wird erstellt… | ✗ | ✗ |
| Cloudflare einrichten | ✗ | ✗ |
| Cloudflare erneut verbinden | ✗ | ✗ |
| Cloudflare synchronisieren | ✗ | ✗ |
| Cloudflare synchronisiert… | ✗ | ✗ |
| Cloudflare verbinden & synchronisieren | ✗ | ✗ |
| Cloudflare verbindet… | ✗ | ✗ |
| Daten liegen nur auf diesem Gerät | ✗ | ✗ |
| Drive einrichten | ✗ | ✗ |
| Drive synchronisieren | ✗ | ✗ |
| Gesichert | ✗ | ✗ |
| Letzte Sicherung vor | ✗ | ✗ |
| Live-Sync aktiv | ✗ | ✗ |
| Live-Sync aktiv · noch keine eigene Sicherung | ✗ | ✗ |
| Mit Google anmelden & synchronisieren | ✗ | ✗ |
| Nach Updates suchen | ✓ | ✗ |
| Noch kein Backup | ✗ | ✗ |
| Ungesichert seit | ✗ | ✗ |
| Update installieren | ✗ | ✗ |

### Allgemein (in vielen Dialogen)

91 Texte · Android 81 % · iPad 77 %

| Text | Android | iPad |
|---|:-:|:-:|
| Backspace | ✗ | ✗ |
| Delete | ✗ | ✗ |
| Enter | ✗ | ✗ |
| Ergebnis | ✓ | ✗ |
| Error | ✗ | ✗ |
| Erweitert | ✗ | ✓ |
| Escape | ✗ | ✗ |
| Fach | ✗ | ✗ |
| Gerät koppeln | ✗ | ✗ |
| Geschichte | ✗ | ✗ |
| INPUT | ✗ | ✗ |
| KI-Zeitstrahl | ✗ | ✗ |
| Lernpfad | ✗ | ✗ |
| Modell | ✓ | ✗ |
| Neuer Zeitstrahl | ✗ | ✗ |
| Spracheingabe starten (Alt+Leertaste) | ✓ | ✗ |
| Update v | ✗ | ✗ |
| Update wird geladen… | ✗ | ✗ |
| Verwerfen | ✓ | ✗ |
| Vollbild | ✓ | ✗ |
| Weiter | ✗ | ✗ |
| Zeitstrahl | ✗ | ✗ |

### app-click-anki.js

20 Texte · Android 20 % · iPad 10 %

| Text | Android | iPad |
|---|:-:|:-:|
| “ in den Papierkorb legen? | ✗ | ✗ |
| Alle Karten | ✗ | ✗ |
| Bitte einen Stapel wählen oder einen neuen Namen eingeben. | ✗ | ✗ |
| Die Vorderseite darf nicht leer sein. | ✗ | ✗ |
| Diese Karte in den Papierkorb legen? | ✗ | ✗ |
| Dieser Stapel enthält keine aktiven Karten. | ✗ | ✗ |
| Heute gelernt | ✗ | ✗ |
| In diesem Stapel wurden heute noch keine Karten gelernt. | ✗ | ✗ |
| Karte archiviert. | ✗ | ✗ |
| Karte im Papierkorb. | ✗ | ✗ |
| Karte löschen | ✗ | ✗ |
| Karte wiederhergestellt. | ✓ | ✗ |
| Karte(n) (inkl. Unterstapel) wandern mit und sind wiederherstellbar. | ✗ | ✗ |
| Name des Unterstapels von „ | ✗ | ✗ |
| Stapel archiviert. | ✗ | ✗ |
| Stapel im Papierkorb. | ✗ | ✗ |
| Stapel löschen | ✗ | ✗ |
| Stapel wiederhergestellt. | ✓ | ✗ |

### drive.js

17 Texte · Android 6 % · iPad 6 %

| Text | Android | iPad |
|---|:-:|:-:|
| Cloudflare-Sync übernommen | ✗ | ✗ |
| Die Geräteuhr weicht ~ | ✗ | ✗ |
| Diese Anmeldung wurde bereits verworfen. | ✗ | ✗ |
| Google-Anmeldefenster wurde blockiert. | ✗ | ✗ |
| Google-Anmeldung geschlossen. | ✗ | ✗ |
| Google-Anmeldung konnte nicht geöffnet werden. | ✗ | ✗ |
| Google-Anmeldung lädt noch oder es besteht keine Internetverbindung. Bitte gleich erneut versuchen. | ✗ | ✗ |
| Google-Drive-Zugriff wurde nicht vollständig freigegeben. | ✗ | ✗ |
| In der Benchmark-Spielwiese ist das Drive-Backup aus. | ✗ | ✗ |
| Kein Zugriffstoken erhalten. | ✗ | ✗ |
| Keine Google Client-ID hinterlegt (einmalig in Einstellungen → Sync eintragen). | ✗ | ✗ |
| Min von der Serverzeit ab — Sync-Konflikte werden per Zeitstempel entschieden. Bitte Datum/Uhrzeit prüfen. | ✗ | ✗ |
| Notizen werden über Cloudflare geladen. | ✗ | ✗ |
| Offline | ✗ | ✗ |
| Offline – die Google-Anmeldung benötigt eine Internetverbindung. | ✗ | ✗ |
| Sync fehlgeschlagen | ✗ | ✗ |

### library.js

51 Texte · Android 67 % · iPad 71 %

| Text | Android | iPad |
|---|:-:|:-:|
| “ in den Papierkorb legen? | ✗ | ✗ |
| Aus Archiv wiederherstellen | ✗ | ✗ |
| Beim Löschen bleiben Hefte und Unterordner erhalten und wandern eine Ebene nach oben. | ✓ | ✗ |
| Bild konnte nicht als Cover gesetzt werden | ✗ | ✓ |
| Cover | ✗ | ✓ |
| Cover wählen und direkt losschreiben | ✗ | ✗ |
| Das Archiv ist leer. Archivierte Hefte und Seiten erscheinen hier und können jederzeit wiederhergestellt werden. | ✗ | ✗ |
| Der Ordner erscheint nur in Dokumente, nie im Notion-Baum. | ✗ | ✗ |
| Dieser Ordner hat keine Seiten. | ✗ | ✗ |
| Favorit | ✓ | ✗ |
| Heft archiviert. | ✗ | ✗ |
| Heft löschen | ✗ | ✗ |
| Hefte und weitere Ordner organisieren | ✗ | ✗ |
| in Dokumente | ✗ | ✗ |
| Keine Treffer für diese Suche im Archiv. | ✗ | ✗ |
| Ordner | ✗ | ✓ |
| Ordneroptionen | ✗ | ✓ |
| Vorlage | ✗ | ✗ |
| Was möchtest du | ✗ | ✗ |

### chat-fullscreen.js

26 Texte · Android 50 % · iPad 31 %

| Text | Android | iPad |
|---|:-:|:-:|
| “ wirklich löschen? Das kann nicht rückgängig gemacht werden. | ✓ | ✗ |
| Alle löschen | ✓ | ✗ |
| Analysiere das angehängte PDF. | ✗ | ✗ |
| Antwort notiert — der vorherige KI-Lauf ist nicht mehr aktiv. | ✗ | ✗ |
| Beschreibe das angehängte Bild. | ✗ | ✗ |
| Bild konnte nicht gelesen werden | ✗ | ✗ |
| Chat gelöscht. | ✗ | ✗ |
| Chats gelöscht. | ✓ | ✗ |
| Chats wirklich löschen? Das kann nicht rückgängig gemacht werden. | ✓ | ✗ |
| Den ausgewählten Chat wirklich löschen? Das kann nicht rückgängig gemacht werden. | ✗ | ✗ |
| Die KI antwortet gerade — bitte kurz warten. | ✗ | ✗ |
| Die KI antwortet in diesem Chat noch — bitte kurz warten. | ✗ | ✗ |
| Die KI antwortet in einem der Chats noch — bitte kurz warten. | ✗ | ✗ |
| Die KI antwortet noch in einem Chat — bitte kurz warten. | ✗ | ✗ |
| Fasse die angehängte Datei zusammen. | ✗ | ✗ |
| Modelle konnten nicht geladen werden | ✓ | ✗ |
| PDF konnte nicht gelesen werden | ✗ | ✗ |
| Rückgängig machen fehlgeschlagen | ✗ | ✗ |

### schulnoten.js

16 Texte · Android 6 % · iPad 6 %

| Text | Android | iPad |
|---|:-:|:-:|
| ↓ Markdown | ✗ | ✗ |
| ＋ Eintragen | ✗ | ✗ |
| Bitte Fach und eine Note von 1 bis 6 angeben. | ✗ | ✗ |
| Gesamtschnitt | ✗ | ✗ |
| Gewichtung | ✗ | ✗ |
| Kommentar | ✗ | ✗ |
| Kommentar (optional) | ✗ | ✗ |
| Noch keine Noten | ✗ | ✗ |
| Note | ✗ | ✗ |
| Note eingetragen. | ✗ | ✗ |
| Note gelöscht. | ✗ | ✗ |
| Note konnte nicht gespeichert werden. | ✗ | ✗ |
| Note löschen | ✗ | ✗ |
| Schulnoten | ✗ | ✗ |
| Trag die erste Note ein — der gewichtete Schnitt erscheint sofort. | ✗ | ✗ |

### lernmuster.js

25 Texte · Android 88 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| “ aus dem Gedächtnis. | ✓ | ✗ |
| “? Ehrlich bewerten hilft dem Planer. | ✓ | ✗ |
| ＋ Karte | ✓ | ✗ |
| × App gewechselt | ✓ | ✗ |
| Abschnitt | ✓ | ✗ |
| Beobachtung, keine Regel — Tageszeit, Fach und Schwierigkeit sind nicht herausgerechnet. | ✓ | ✗ |
| Beobachtungen aus deinem Lernverlauf: Muster zum Prüfen, keine Regeln. | ✓ | ✗ |
| Du bist ein präziser Karteikarten-Autor. Antworte NUR mit gültigem JSON. | ✓ | ✗ |
| Erfolgsquote nach Tageszeit | ✓ | ✗ |
| Erkläre die Kernaussagen von „ | ✓ | ✗ |
| Experiment | ✓ | ✗ |
| Experimente × Bewertung | ✓ | ✗ |
| Fehler und Denkzeit steigen — 5 Minuten Pause bringen hier mehr als Weitermachen. | ✓ | ✗ |
| Karte in „Problemzonen“ angelegt. | ✓ | ✗ |
| Lern-Analyse | ✓ | ✗ |
| Ø Bewertung | ✓ | ✗ |
| ohne Experimente | ✗ | ✗ |
| Problemzonen | ✓ | ✗ |
| Problemzonen (viel Lesezeit) | ✓ | ✗ |
| Reviews | ✓ | ✗ |
| s bis zum Aufdecken und dann „ | ✓ | ✗ |
| Selbst prüfen: Seite öffnen und mit der eigenen Erklärung vergleichen. | ✓ | ✗ |
| Sitzungsverlauf × Erfolg | ✓ | ✗ |
| Uhr | ✗ | ✗ |
| zu wenig Daten | ✗ | ✗ |

### zeitstrahl-refresh.js

16 Texte · Android 0 % · iPad 25 %

| Text | Android | iPad |
|---|:-:|:-:|
| Aktuell verblasst kein Thema – du kannst direkt mit der nächsten Lektion weitermachen. | ✗ | ✗ |
| Alles frisch! | ✗ | ✗ |
| Auffrischung auswerten | ✗ | ✗ |
| Deine Antwort … | ✗ | ✗ |
| Fragen aus allen verblassenden Themen gemischt – kurzes aktives Erinnern hält den Stoff bis zur Klausur stabil. | ✗ | ✗ |
| Gemischte Auffrischung | ✗ | ✗ |
| Geraten | ✗ | ✓ |
| Knoten · ca. | ✗ | ✗ |
| Knoten aufgefrischt! | ✗ | ✗ |
| Kurz-Auffrischung | ✗ | ✗ |
| Lösung | ✗ | ✗ |
| Sicher | ✗ | ✓ |
| Unsicher | ✗ | ✓ |
| Wie sicher bist du? | ✗ | ✓ |
| Wie sicher? | ✗ | ✗ |
| Zurück zum Zeitstrahl | ✗ | ✗ |

### index.html

26 Texte · Android 54 % · iPad 42 %

| Text | Android | iPad |
|---|:-:|:-:|
| Aktuelle Heft-Seite als Bild anhängen | ✓ | ✗ |
| Am Handy läuft Impala67 im Querformat. Für das Hochformat gibt es die Android-App. | ✗ | ✗ |
| Anhängen | ✗ | ✓ |
| Bitte quer halten | ✗ | ✗ |
| Breite der Seitenleiste ändern | ✗ | ✗ |
| Fotos und Dateien hinzufügen | ✓ | ✗ |
| Geteilte Ansicht | ✗ | ✗ |
| Im Tab öffnen | ✗ | ✗ |
| Impala67 — Notizen · PDFs · KI | ✗ | ✗ |
| Impala67 startet… | ✗ | ✗ |
| KI öffnen | ✓ | ✗ |
| KI-Status | ✗ | ✗ |
| Modell wählen | ✗ | ✗ |
| PDF oder Bild anhängen | ✓ | ✗ |
| Seiten oder Personen erwähnen… | ✗ | ✗ |
| Wissensgraph — Seiten & Verknüpfungen mit FSRS-Färbung | ✗ | ✗ |

### updater.js

14 Texte · Android 7 % · iPad 7 %

| Text | Android | iPad |
|---|:-:|:-:|
| Aktualisieren | ✗ | ✓ |
| App wird neu geladen… | ✗ | ✗ |
| HTML statt JSON @ | ✗ | ✗ |
| HTML statt Service Worker @ | ✗ | ✗ |
| HTTP | ✗ | ✗ |
| ist noch nicht vollständig ladbar (Server verteilt sie evtl. noch). Bitte gleich erneut versuchen. | ✗ | ✗ |
| keine Release-Version in service-worker.js | ✗ | ✗ |
| Suche Update… | ✓ | ✗ |
| Update aktiv · App wird neu geladen… | ✗ | ✗ |
| Update auf v | ✗ | ✗ |
| Update fehlgeschlagen | ✗ | ✗ |
| Update konnte nicht aktiviert werden. Bitte erneut versuchen. | ✗ | ✗ |
| Update wird aktiviert… | ✗ | ✗ |
| Version nicht erreichbar | ✗ | ✗ |

### tools.js

11 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| ask_choice muss interaktiv im Chat beantwortet werden (Agent-Loop). | ✗ | ✗ |
| Bedeutungssuche ohne Treffer — Stichwortsuche verwendet. | ✗ | ✗ |
| Die Rückseite ist bereits aufgedeckt. | ✗ | ✗ |
| Die Rückseite ist noch NICHT aufgedeckt — die Antwort nicht verraten, außer der Nutzer bittet ausdrücklich darum. | ✗ | ✗ |
| Kein Embedding-Modell konfiguriert — Stichwortsuche verwendet. | ✗ | ✗ |
| Mathe-Modul (math.js) konnte nicht geladen werden. Internetverbindung für den Erstabruf erforderlich. | ✗ | ✗ |
| Mathe-Modul (math.js) nicht geladen — evtl. noch offline/kein Netz beim ersten Start. | ✗ | ✗ |
| Numerisch berechnet (Simpson-Regel) — kein symbolisches Ergebnis. | ✗ | ✗ |
| Rechenfehler | ✗ | ✗ |
| Unbekanntes Tool | ✗ | ✗ |
| Undo-Daten fehlen. | ✗ | ✗ |

### lernzeit.js

14 Texte · Android 36 % · iPad 14 %

| Text | Android | iPad |
|---|:-:|:-:|
| 40 Minuten | ✗ | ✗ |
| 5 Min Pause | ✓ | ✗ |
| 5 Min weiter | ✗ | ✗ |
| 5 Minuten Pause — Zeit zum Durchatmen! | ✗ | ✗ |
| am Stück. Eine 5-minütige Pause hilft deinem Gehirn, das Gelernte zu festigen. | ✗ | ✗ |
| Du lernst schon | ✗ | ✗ |
| fokussiert gelernt. Gute Arbeit! | ✗ | ✗ |
| KI / Allgemein | ✗ | ✗ |
| Lernblock geschafft | ✗ | ✗ |
| Pause machen | ✗ | ✗ |
| Weiterlernen | ✓ | ✗ |
| Zeit für eine kurze Pause? | ✓ | ✗ |

### app-click-pages.js

15 Texte · Android 53 % · iPad 13 %

| Text | Android | iPad |
|---|:-:|:-:|
| “ endgültig löschen? Das kann nicht rückgängig gemacht werden. | ✓ | ✗ |
| Das kann nicht rückgängig gemacht werden. | ✗ | ✗ |
| Der Papierkorb ist bereits leer. | ✗ | ✗ |
| Elemente im Papierkorb endgültig löschen? Das kann nicht rückgängig gemacht werden. | ✗ | ✗ |
| Fach wird wieder automatisch erkannt | ✗ | ✗ |
| Heft umbenennen | ✓ | ✗ |
| Karte wiederhergestellt. | ✓ | ✗ |
| Karte(n) werden unwiderruflich entfernt. | ✗ | ✗ |
| Papierkorb geleert. | ✗ | ✗ |
| Papierkorb leeren | ✓ | ✗ |
| Seite im Papierkorb. | ✗ | ✗ |
| Seite umbenennen | ✓ | ✗ |
| Stapel wiederhergestellt. | ✓ | ✗ |

### embedding.js

10 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Bekko a8m (Lokal im Browser, 256d) | ✗ | ✗ |
| Der Embedding-Adapter benötigt eine embed-Funktion. | ✗ | ✗ |
| Embedding Worker Fehler | ✗ | ✗ |
| Embedding-Dienst ist noch nicht initialisiert. | ✗ | ✗ |
| Embedding-Texte müssen als Array übergeben werden. | ✗ | ✗ |
| Lokal (Offline) | ✗ | ✗ |
| Lokales Embedding lieferte keine Vektoren. | ✗ | ✗ |
| Lokales Embedding unvollständig | ✗ | ✗ |
| Web Worker werden in diesem Browser nicht unterstützt. | ✗ | ✗ |
| Worker-Fehler | ✗ | ✗ |

### heft-actions.js

12 Texte · Android 25 % · iPad 8 %

| Text | Android | iPad |
|---|:-:|:-:|
| ausgewählte Seite | ✗ | ✗ |
| ausgewählte Seiten | ✗ | ✗ |
| Diese Heftseite wirklich löschen? | ✗ | ✗ |
| Diesen Stand wiederherstellen? Der aktuelle Stand wird vorher im Verlauf gesichert. | ✓ | ✗ |
| Heft wurde inzwischen geändert — bitte Auswahl prüfen | ✗ | ✗ |
| Keine fertigen Scans zum Einfügen | ✓ | ✗ |
| px ui-rounded, 'Segoe Print', sans-serif | ✗ | ✗ |
| Scan(s) als Heftseiten eingefügt | ✗ | ✗ |
| Seite konnte nicht gelöscht werden | ✗ | ✗ |
| Seite(n) gelöscht · über Verlauf wiederherstellbar | ✗ | ✗ |
| Seiten konnten nicht gelöscht werden | ✗ | ✗ |

### heft-import.js

19 Texte · Android 74 % · iPad 21 %

| Text | Android | iPad |
|---|:-:|:-:|
| Als neue Notiz-Seite(n) | ✓ | ✗ |
| Am Anfang | ✓ | ✗ |
| Bild dekodieren fehlgeschlagen | ✗ | ✗ |
| Datei lesen fehlgeschlagen | ✗ | ✗ |
| Dateien | ✓ | ✗ |
| IMG | ✓ | ✗ |
| Import abgeschlossen | ✓ | ✗ |
| In Impala67 importieren | ✓ | ✗ |
| KB | ✗ | ✗ |
| MB | ✓ | ✗ |
| Nach der aktuellen Seite | ✓ | ✗ |
| Ort | ✓ | ✗ |
| PDF-Engine konnte nicht geladen werden | ✗ | ✗ |
| Vor der aktuellen Seite | ✓ | ✗ |
| Ziel-Heft konnte nicht geöffnet werden. | ✗ | ✗ |

### zeitstrahl-graph.js

13 Texte · Android 23 % · iPad 23 %

| Text | Android | iPad |
|---|:-:|:-:|
| Als Nächstes | ✗ | ✗ |
| Entwurf | ✗ | ✗ |
| Geschafft | ✗ | ✗ |
| Geschafft · Frische | ✗ | ✗ |
| Jahr | ✗ | ✗ |
| Jahre | ✗ | ✗ |
| Kapitel lesen | ✗ | ✗ |
| Noch offen | ✗ | ✗ |
| Offene Frage | ✗ | ✗ |
| v. Chr. | ✗ | ✗ |

### anki-stats.js

44 Texte · Android 100 % · iPad 57 %

| Text | Android | iPad |
|---|:-:|:-:|
| × vergessen · Intervall | ✓ | ✗ |
| Abfragen pro Stapel. | ✓ | ✗ |
| Abstand | ✓ | ✗ |
| Aktivität — letzte 12 Monate | ✓ | ✗ |
| Am häufigsten vergessen. Ein Klick öffnet die Karte zum Bearbeiten. | ✓ | ✗ |
| Behalten nach Wiederholungsabstand | ✓ | ✗ |
| ca. 1 Tag | ✓ | ✗ |
| ca. 14 Tage | ✓ | ✗ |
| ca. 3 Tage | ✓ | ✗ |
| ca. 7 Tage | ✓ | ✗ |
| Fällige Karten pro Tag. „Heute“ enthält auch alles Überfällige. | ✓ | ✗ |
| Intervall ab 3 Wochen · von | ✓ | ✗ |
| Karten, nach Stand | ✓ | ✗ |
| Prognose — nächste 7 Tage | ✓ | ✗ |
| Reife Karten | ✓ | ✗ |
| Richtig | ✓ | ✗ |
| Spitze | ✓ | ✗ |
| Wie oft eine Karte richtig war, wenn sie nach etwa so vielen Tagen wieder auftauchte. | ✓ | ✗ |
| Wiederholungen — letzte 30 Tage | ✓ | ✗ |

### drive-status.js

11 Texte · Android 18 % · iPad 18 %

| Text | Android | iPad |
|---|:-:|:-:|
| Anmeldung läuft… | ✗ | ✗ |
| Drive-Sync | ✗ | ✗ |
| Drive-Sync wartet auf eine Internetverbindung | ✗ | ✗ |
| Google Drive ist nicht verbunden | ✗ | ✗ |
| Google Drive ist verbunden | ✗ | ✗ |
| Google-Verbindung wird hergestellt | ✗ | ✗ |
| Offline | ✗ | ✗ |
| Sichert weiter, sobald du auf „Jetzt sichern“ tippst | ✗ | ✗ |
| Verbunden als | ✗ | ✗ |

### heft-toolbar-ui.js

32 Texte · Android 88 % · iPad 59 %

| Text | Android | iPad |
|---|:-:|:-:|
| Bild aufnehmen | ✓ | ✗ |
| Bild hinzufügen | ✓ | ✗ |
| Bilder | ✗ | ✗ |
| Bilder einfügen oder bearbeiten | ✓ | ✗ |
| Laserpointer — nicht speichern | ✓ | ✗ |
| Lasso — Striche auswählen | ✓ | ✗ |
| Leiste einklappen — mehr Platz zum Schreiben | ✓ | ✗ |
| nochmal tippen für Farbe und Dicke | ✓ | ✗ |
| Optionen verschieben | ✗ | ✗ |
| PDF oder Bild importieren | ✓ | ✗ |
| Seite hinzufügen | ✓ | ✗ |
| Seitenleiste ein-/ausklappen | ✗ | ✗ |
| Werkzeuge | ✗ | ✗ |

### db.js

8 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Event benötigt id, t und type als String. | ✗ | ✗ |
| Event muss ein Objekt sein. | ✗ | ✗ |
| Event-Log-Info abgebrochen. | ✗ | ✗ |
| IndexedDB antwortet nicht (Versuch | ✗ | ✗ |
| IndexedDB ließ sich nicht öffnen. | ✗ | ✗ |
| Keine Impala67-Exportdatei. | ✗ | ✗ |
| Kompaktierung | ✗ | ✗ |
| Log-Auszug | ✗ | ✗ |

### editor-selbar.js

8 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Auswahl als Karteikarte anlegen | ✗ | ✗ |
| Code (Strg+E) | ✗ | ✗ |
| Fett (Strg+B) | ✗ | ✗ |
| Formel ($…$) | ✗ | ✗ |
| Hervorheben | ✗ | ✗ |
| KI zur Auswahl fragen | ✗ | ✗ |
| Kursiv (Strg+I) | ✗ | ✗ |
| Textformatierung | ✗ | ✗ |

### heft-export.js

18 Texte · Android 61 % · iPad 50 %

| Text | Android | iPad |
|---|:-:|:-:|
| Auswahl | ✗ | ✗ |
| Eine PNG-Datei pro ausgewählter Seite | ✓ | ✗ |
| Einzelne Bilder | ✓ | ✗ |
| Export gespeichert | ✗ | ✗ |
| Export geteilt | ✗ | ✗ |
| Format prüfen und anschließend teilen | ✗ | ✗ |
| Impala67 Heft | ✗ | ✗ |
| PDF mit | ✗ | ✗ |
| Seite(n) gespeichert | ✗ | ✗ |

### qr-scanner.js

10 Texte · Android 20 % · iPad 20 %

| Text | Android | iPad |
|---|:-:|:-:|
| Analysiere Bild… | ✗ | ✗ |
| Fehler beim Lesen des Bildes. | ✗ | ✗ |
| Halte die Kamera auf den QR-Code des anderen Geräts. | ✗ | ✗ |
| Kamera nicht verfügbar. Bitte Foto wählen. | ✓ | ✗ |
| Kein QR-Code im Bild gefunden. | ✗ | ✗ |
| QR-Code aus Foto/Screenshot lesen | ✗ | ✗ |
| Scan abgebrochen | ✗ | ✗ |
| Suche QR-Code … | ✗ | ✗ |
| Unbekannter QR-Code. Bitte Impala67-Code scannen. | ✗ | ✓ |

### split-view.js

9 Texte · Android 11 % · iPad 11 %

| Text | Android | iPad |
|---|:-:|:-:|
| Andere Seite in der rechten Spalte wählen | ✗ | ✗ |
| Diese Seite hat noch keinen Inhalt. | ✗ | ✗ |
| Geteilte Ansicht schließen (Alt+S) | ✗ | ✗ |
| Heft im Hauptbereich bearbeiten | ✗ | ✗ |
| Im Hauptbereich öffnen | ✗ | ✗ |
| Keine zweite Seite zum Öffnen vorhanden. | ✗ | ✗ |
| Links und rechts tauschen | ✗ | ✗ |
| Seite wechseln… | ✗ | ✗ |

### home-article.js

20 Texte · Android 25 % · iPad 100 %

| Text | Android | iPad |
|---|:-:|:-:|
| Archivierte Notiz | ✗ | ✓ |
| Danach Markdown-Fließtext. Keine Einleitung wie „Hier ist dein Artikel“. | ✗ | ✓ |
| Dein Tagesartikel wird geschrieben … | ✗ | ✓ |
| Die KI hat keinen Text geliefert. | ✗ | ✓ |
| Du schreibst kurze, gut lesbare Wissensartikel auf Deutsch für Lernende. Sachlich, anschaulich, ohne Floskeln. | ✗ | ✓ |
| Frühere Artikel hießen | ✗ | ✓ |
| Grundlage sind meine Notizen unten: Fasse ihre Kernaussagen verständlich zusammen und verknüpfe sie. | ✗ | ✓ |
| Kein Tagesartikel | ✗ | ✓ |
| KI nicht erreichbar | ✗ | ✓ |
| Noch keine Artikel. | ✗ | ✓ |
| Noch keine Notizen mit Inhalt — trag Themen in den Einstellungen ein. | ✗ | ✓ |
| Schreibe einen kurzen Artikel (250–400 Wörter) über | ✗ | ✓ |
| wähle einen anderen Schwerpunkt oder Blickwinkel. | ✗ | ✓ |
| Widerspricht eine Notiz gesichertem Wissen, weise im Hintergrund kurz darauf hin. | ✗ | ✓ |
| Zu diesem Thema gibt es noch keine Notizen — schreibe aus allgemeinem Wissen. | ✗ | ✓ |

### search.js

21 Texte · Android 67 % · iPad 62 %

| Text | Android | iPad |
|---|:-:|:-:|
| “ als neue Seite anlegen | ✗ | ✗ |
| Aktion | ✓ | ✗ |
| Dunkles Design | ✗ | ✓ |
| Esc | ✗ | ✗ |
| Helles Design | ✗ | ✓ |
| Neu anlegen | ✓ | ✗ |
| Neuer Tab | ✗ | ✗ |
| Schnell-Notiz | ✗ | ✗ |
| Schnellaktion | ✗ | ✗ |
| Suchen oder Befehl eingeben… | ✓ | ✗ |

### asset-loader.js

7 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| geladen, aber Offline-Speicherung fehlgeschlagen | ✗ | ✗ |
| Modul | ✗ | ✗ |
| Netzwerk- oder Integritätsfehler beim Laden von | ✗ | ✗ |
| Netzwerkfehler beim Laden von | ✗ | ✗ |
| Sekunden geladen werden | ✗ | ✗ |
| Stylesheet | ✗ | ✗ |
| Zusatzmodul konnte nicht innerhalb von | ✗ | ✗ |

### voice.js

7 Texte · Android 0 % · iPad 14 %

| Text | Android | iPad |
|---|:-:|:-:|
| Aufnahme stoppen | ✗ | ✗ |
| Chat-Eingabe ist nicht offen. | ✗ | ✗ |
| Die KI antwortet noch — bitte kurz warten. | ✗ | ✗ |
| Mikrofon konnte nicht gestartet werden | ✗ | ✓ |
| Mikrofonzugriff ist nicht verfügbar. | ✗ | ✗ |
| Spracheingabe | ✗ | ✗ |
| Spracheingabe wird von diesem Browser nicht unterstützt. | ✗ | ✗ |

### drive-sync-policy.js

6 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| 1 Stunde | ✗ | ✗ |
| 15 Minuten | ✗ | ✗ |
| 3 Stunden | ✗ | ✗ |
| 30 Minuten | ✗ | ✗ |
| 5 Minuten | ✗ | ✗ |
| Täglich (Backup-Modus) | ✗ | ✗ |

### editor-inline.js

6 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| DEL | ✗ | ✗ |
| EM | ✗ | ✗ |
| Formel bearbeiten | ✗ | ✗ |
| INS | ✗ | ✗ |
| MARK | ✗ | ✗ |
| SPAN | ✗ | ✗ |

### worksheet.js

6 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| “ — bitte eindeutige ID angeben. | ✗ | ✗ |
| “ ist kein Heft. | ✗ | ✗ |
| Arbeitsblatt-SVG konnte nicht gerendert werden. | ✗ | ✗ |
| create_worksheet: Keine Seiten erzeugt. | ✗ | ✗ |
| Heft konnte nicht angelegt werden. | ✗ | ✗ |
| Mehrere Hefte heißen „ | ✗ | ✗ |

### app-click-buttons.js

6 Texte · Android 0 % · iPad 17 %

| Text | Android | iPad |
|---|:-:|:-:|
| Bild konnte nicht als Cover gesetzt werden | ✗ | ✓ |
| Heft-Seite angehängt — sie geht mit der nächsten Nachricht an die KI. | ✗ | ✗ |
| Heft-Seite konnte nicht angehängt werden | ✗ | ✗ |
| Neuer Chat gestartet | ✗ | ✗ |
| Öffne zuerst ein Heft, um eine Seite anzuhängen. | ✗ | ✗ |
| Seiten- und Personen-Erwähnungen folgen als Nächstes. | ✗ | ✗ |

### rag.js

5 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Embedding unvollständig für Seite | ✗ | ✗ |
| Embedding-Konfiguration wurde während der Indexierung geändert. | ✗ | ✗ |
| RAG-Worker antwortet nicht. | ✗ | ✗ |
| RAG-Worker-Fehler | ✗ | ✗ |
| Seite wurde während der Indexierung geändert. | ✗ | ✗ |

### sync-transfer.js

5 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Cloudflare-Sync abgebrochen. | ✗ | ✗ |
| Der Cloudflare-Sync-Server ist nicht erreichbar. | ✗ | ✗ |
| GET | ✗ | ✗ |
| Netzwerkfehler | ✗ | ✗ |
| Zeitüberschreitung beim Cloudflare-Sync: keine Datenübertragung. | ✗ | ✗ |

### zeitstrahl-tools.js

5 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| check_lesson: Zeitstrahl „ | ✗ | ✗ |
| edit_timeline: Zeitstrahl „ | ✗ | ✗ |
| Mit title einen Zeitstrahl öffnen. | ✗ | ✗ |
| Noch kein Zeitstrahl – mit edit_timeline anlegen. | ✗ | ✗ |
| Unbekanntes Tool | ✗ | ✗ |

### heft-scan.js

6 Texte · Android 33 % · iPad 17 %

| Text | Android | iPad |
|---|:-:|:-:|
| Bild dekodieren fehlgeschlagen | ✗ | ✗ |
| Blob lesen fehlgeschlagen | ✗ | ✗ |
| Graustufen | ✓ | ✗ |
| JPEG-Export fehlgeschlagen | ✗ | ✗ |
| Scan-Worker ausgefallen | ✗ | ✗ |

### performance-profiler-settings.js

5 Texte · Android 20 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Performance-Diagnose kopiert. | ✓ | ✗ |
| Performance-Profiler aktiviert. | ✗ | ✗ |
| Performance-Profiler deaktiviert. | ✗ | ✗ |
| Performance-Protokoll gelöscht. | ✗ | ✗ |
| Zwischenablage nicht verfügbar – bitte JSON exportieren. | ✗ | ✗ |

### state.js

5 Texte · Android 20 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| dispatch erwartet einen Event-Typen als String, erhalten | ✗ | ✗ |
| dispatch-Hook (after) | ✗ | ✗ |
| dispatch-Hook (before) | ✗ | ✗ |
| MB belegt | ✗ | ✗ |
| Speichern fehlgeschlagen | ✓ | ✗ |

### conflict-flow.js

11 Texte · Android 64 % · iPad 64 %

| Text | Android | iPad |
|---|:-:|:-:|
| ⚠ Konflikt | ✗ | ✗ |
| Der andere Stand ist nicht mehr vorhanden. Es wurde nichts geändert. | ✗ | ✗ |
| Die gerettete Kopie fehlt. Es wurde nichts geändert. | ✗ | ✗ |
| Konflikt erledigt. | ✗ | ✗ |

### diagram.js

4 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Diagramm wird geladen… | ✗ | ✗ |
| Diagramm-Fehler | ✗ | ✗ |
| Internetverbindung nötig, um die Diagramm-Engine zum ersten Mal zu laden. | ✗ | ✗ |
| Leeres Diagramm | ✗ | ✗ |

### perf-hint.js

4 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Die App ruckelt auf diesem Gerät öfter. Performance-Modus einschalten? Weniger Animationen und Effekte, dafür flüssiger. | ✗ | ✗ |
| Einschalten | ✗ | ✗ |
| Nein danke | ✗ | ✗ |
| Performance-Modus ist an — änderbar unter Einstellungen › Darstellung. | ✗ | ✗ |

### performance-profiler.js

4 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| erzwungenes Layout | ✗ | ✗ |
| Impala67 performance trace | ✗ | ✗ |
| Uncaught Error | ✗ | ✗ |
| Unhandled Promise Rejection | ✗ | ✗ |

### rich-content.js

5 Texte · Android 20 % · iPad 20 %

| Text | Android | iPad |
|---|:-:|:-:|
| Code-Highlighting (highlight.js) konnte nicht geladen werden. | ✗ | ✗ |
| Diagramm-Engine wird geladen… | ✗ | ✗ |
| Formel-Engine (KaTeX) konnte nicht geladen werden. | ✗ | ✗ |
| Internetverbindung erforderlich, um Diagramm-Engine zum ersten Mal zu laden. | ✗ | ✗ |

### zeitstrahl-store.js

4 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Datei ist kein gültiges JSON. | ✗ | ✗ |
| IndexedDB nicht verfügbar | ✗ | ✗ |
| Keine gültigen Zeitstrahlen gefunden. | ✗ | ✗ |
| Keine Zeitstrahlen in der Datei gefunden. | ✗ | ✗ |

### heft.js

4 Texte · Android 25 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| ＋ Neue Seite | ✗ | ✗ |
| Heft laden… | ✓ | ✗ |
| Heft-Vorschau | ✗ | ✗ |
| Loslassen: neue Seite | ✗ | ✗ |

### home-view.js

40 Texte · Android 90 % · iPad 93 %

| Text | Android | iPad |
|---|:-:|:-:|
| Angeheftet | ✗ | ✗ |
| Heft · Seite | ✗ | ✓ |
| Karten anlegen | ✗ | ✓ |
| Sync einrichten | ✓ | ✗ |
| Wochenziel umschalten | ✗ | ✗ |

### lernanalyse.js

14 Texte · Android 93 % · iPad 57 %

| Text | Android | iPad |
|---|:-:|:-:|
| Lernanalyse | ✓ | ✗ |
| Lernzeit dieser Woche gegen das Wochenziel | ✗ | ✗ |
| Schaffe ich das Wochenziel? | ✓ | ✗ |
| Wann lerne ich am besten? | ✓ | ✗ |
| Was kommt auf mich zu? | ✓ | ✗ |
| Welche Fächer lassen nach? | ✓ | ✗ |

### app.js

7 Texte · Android 57 % · iPad 57 %

| Text | Android | iPad |
|---|:-:|:-:|
| Eine KI-Antwort läuft bereits im Hintergrund. | ✗ | ✗ |
| Workspace-Export fehlgeschlagen | ✗ | ✗ |
| Zwischenablage blockiert. | ✗ | ✗ |

### conflict-ui.js

20 Texte · Android 85 % · iPad 85 %

| Text | Android | iPad |
|---|:-:|:-:|
| Entscheidung | ✗ | ✗ |
| Offene Konflikte | ✗ | ✗ |
| Schließen (Esc) | ✗ | ✗ |

### tabs.js

3 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Chat schließen | ✗ | ✗ |
| Die KI antwortet gerade noch — Chat trotzdem schließen? | ✗ | ✗ |
| Diese Frage wurde noch nicht beantwortet — Chat trotzdem schließen? | ✗ | ✗ |

### heft-lasso.js

3 Texte · Android 33 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Auswahl aufheben | ✓ | ✗ |
| Auswahl duplizieren | ✗ | ✗ |
| Auswahl löschen | ✗ | ✗ |

### heft-pages-ui.js

8 Texte · Android 88 % · iPad 50 %

| Text | Android | iPad |
|---|:-:|:-:|
| Raster | ✓ | ✗ |
| Seite verschieben | ✓ | ✗ |
| Verlauf wird geladen … | ✓ | ✗ |
| Ziehen zum Verschieben | ✗ | ✗ |

### app-dialogs.js

2 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Alles gesichert. | ✗ | ✗ |
| Sichern fehlgeschlagen | ✗ | ✗ |

### log-scan.js

2 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| IndexedDB blockiert. | ✗ | ✗ |
| Unbekannter Log-Auszug | ✗ | ✗ |

### md-html.js

2 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| DOMPurify nicht geladen, nutze eingebauten Filter | ✗ | ✗ |
| PRE | ✗ | ✗ |

### optional-modules.js

2 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Mermaid | ✗ | ✗ |
| Ungueltige CDN-Antwort fuer | ✗ | ✗ |

### qrcode.js

2 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Bytes | ✗ | ✗ |
| Text zu lang für QR-Code | ✗ | ✗ |

### scan-ocr.js

2 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Tesseract ist nach dem Laden nicht verfügbar | ✗ | ✗ |
| Tesseract.js konnte nicht geladen werden | ✗ | ✗ |

### db-view.js

12 Texte · Android 83 % · iPad 92 %

| Text | Android | iPad |
|---|:-:|:-:|
| Datenbank | ✗ | ✓ |
| Eintrag | ✗ | ✗ |

### editor-menus.js

17 Texte · Android 94 % · iPad 88 %

| Text | Android | iPad |
|---|:-:|:-:|
| Entf | ✓ | ✗ |
| Fertig ↵ | ✗ | ✗ |

### heft-storage.js

2 Texte · Android 50 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Heft-Stand wiederhergestellt | ✓ | ✗ |
| Snapshot fehlt oder ist beschädigt | ✗ | ✗ |

### chats.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Chat konnte nicht gesichert werden | ✗ | ✗ |

### checkpoint-scheduler.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Checkpoint-Callback fehlt. | ✗ | ✗ |

### compact-events.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Kompaktierung abgebrochen. | ✗ | ✗ |

### editor-keys.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Tab | ✗ | ✗ |

### editor-outline.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Gliederung | ✗ | ✗ |

### heft-chrome.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| ＋ Neue Seite | ✗ | ✗ |

### heft-indexer.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| App brach während der Scan-Texterkennung ab | ✗ | ✗ |

### heft-label.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Heftseite nicht gefunden | ✗ | ✗ |

### heft-paint.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| px ui-rounded, 'Segoe Print', sans-serif | ✗ | ✗ |

### overlay.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Bestätigen | ✗ | ✗ |

### pdfpaste.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Geteiltes PDF konnte nicht geöffnet werden. | ✗ | ✗ |

### popovers.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| End | ✗ | ✗ |

### sandbox.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Spielwiese | ✗ | ✗ |

### settings-ui.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Nicht gespeicherte Änderungen | ✗ | ✗ |

### shortcuts.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Space | ✗ | ✗ |

### storage-tools.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Unbenanntes Heft | ✗ | ✗ |

### sync-core.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| X-Impala-Sync-Protocol | ✗ | ✗ |

### sync-crypto.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| SHA-256 | ✗ | ✗ |

### sync-maintenance.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Cloudflare-Sync ist nicht eingerichtet. | ✗ | ✗ |

### telemetrie.js

2 Texte · Android 100 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Impala67 | ✓ | ✗ |
| Lerndaten exportiert. | ✓ | ✗ |

### util.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Invalid Date | ✗ | ✗ |

### zeitstrahl-lesson.js

1 Texte · Android 0 % · iPad 0 %

| Text | Android | iPad |
|---|:-:|:-:|
| Abschnitte | ✗ | ✗ |

### related-pages.js

3 Texte · Android 100 % · iPad 67 %

| Text | Android | iPad |
|---|:-:|:-:|
| Verwandte Seiten ausgeblendet. Unter Einstellungen → Darstellung wieder einschalten. | ✓ | ✗ |

## Nur in den nativen Apps

Texte ohne PWA-Gegenstück: native Extras, Plattform-Texte oder ein Wortlaut, den die PWA inzwischen geändert hat.

<details><summary>Android: 374 Texte</summary>

- **AiChatViewModel.kt**: Erst die späteren Seitenänderungen rückgängig machen, dann bearbeiten. · Gleich · Heftseite konnte nicht angehängt werden. · KI konnte nicht gestartet werden.
- **Apkg.kt**: "name":"Impala67 Basic","type":0,"mod" · CREATE TABLE graves (usn integer, oid integer, type integer)
- **AppShell.kt**: KI-Assistent · Route
- **AppUpdater.kt**: APK konnte nicht gespeichert werden · Accept · Download antwortet mit · Download fehlgeschlagen. · Download unvollständig · Erlaube Impala67 das Installieren von Apps und tippe dann erneut auf „Installieren“. · GitHub antwortet mit · Prüfen fehlgeschlagen · Release ohne Versionsnummer · hat noch keine APK – später erneut prüfen
- **ArchiveScreen.kt**: Archivierte Hefte und Seiten erscheinen hier und können jederzeit wiederhergestellt werden. · Das Archiv ist leer. · Keine Einträge in dieser Ansicht.
- **BackgroundWork.kt**: Du hast · Impala67 – Karteikarten fällig · Lern-Erinnerung · zur Wiederholung bereit.
- **BlockMenu.kt**: Blockmenü · Hintergrund · Lernkarte konnte nicht erstellt werden · Markdown
- **CardBrowserScreen.kt**: Keine Karte gefunden · Mehr anzeigen · Noch keine Karten — mit „Neue Karte“ eine anlegen
- **CardEditorSheet.kt**: Als Lückentext speichern · Die Karte braucht eine Vorder- oder Rückseite. · Keine Lücke im Text — erst Text markieren und „Lücke einfügen“. · Lückentext: Text markieren → „Lücke einfügen“. „Als Lückentext speichern“ erzeugt pro Lücke eine Karte.
- **CardTransferDialogs.kt**: Karten exportiert. · TXT-Format ausblenden
- **ChatAttachment.kt**: Heftseite
- **ChatList.kt**: Chat-Optionen · In eigenem Tab öffnen
- **ChatParts.kt**: Denkt nach… · Für Bilder braucht es ein Modell mit Bildverständnis (Vision). · KI-Einstellungen öffnen · Nachricht bearbeiten · ↺ Rückgängig
- **ChatView.kt**: Spracheingabe beenden
- **CloudflarePairing.kt**: Gerät automatisch koppeln · Kopplungs-Link · Kopplungs-Link kopiert! Sende ihn an dein Smartphone (z. B. via Notizen/Mail). · Kopplungs-QR-Code · Scanne diesen QR-Code mit der Impala67-App auf deinem Smartphone/Tablet · unter Einstellungen → Sync → QR-Code scannen).
- **CloudSyncController.kt**: Abgewiesen · Alle Geräte auf demselben Stand · Bitte zuerst verbinden. · Cloud-Speicher voll – Cloud-Stand leeren oder verdichten · Echtzeit-Synchronisierung über WebSockets mit Ende-zu-Ende-Verschlüsselung · Konflikt(e) – siehe Konflikte · Ungültiger Sync-Schlüssel. · Verbinde …
- **ComplexBlocks.kt**: Als Markdown bearbeiten · Aufklappen · Zuklappen
- **ComposerParts.kt**: Anfang mitgesendet · Seitenkontext aus · antippen zum Mitsenden · Seitenkontext wieder mitsenden · Verfügbare Modelle · kein Text erkannt) · ‹ Zurück
- **ConflictsScreen.kt**: Weniger dazu
- **ConflictText.kt**: Die Entscheidung konnte nicht angewendet werden. Es wurde nichts geändert. · dd.MM.yy, HH:mm
- **DailyScreen.kt**: Daily Notes · EEEE, dd. MMMM yyyy · LLLL yyyy · Tag anklicken öffnet (oder erstellt) die Tagesseite
- **DatabaseView.kt**: 1 Eintrag · Leeren · d. MMM yyyy
- **DeckDialogs.kt**: Das hat nicht geklappt · Leech-Schwelle (Fehler bis zur Markierung) · Unterstapel erben die Einstellungen ihres Eltern-Stapels. · Unterstapel von „ · Zurücksetzen · “ samt Unterstapeln und allen Karten wandert in den Papierkorb. · ↺ Rückgängig
- **DeckRow.kt**: 1 Karte · Karten ansehen · Unterstapel anzeigen · Unterstapel ausblenden
- **DeskDecks.kt**: Karten ansehen · Noch keine Stapel · Unterstapel anzeigen · Unterstapel ausblenden
- **DeskPageActions.kt**: Als Markdown (.md) speichern · Dokument · Interner Link · Karten konnten nicht erstellt werden · PDF-Export für Hefte · folgt mit einem der nächsten Module.
- **DeskShell.kt**: Seitenleiste verbreitern
- **DeskTreeRow.kt**: Ausklappen · Einklappen · Neue Seite in
- **Destinations.kt**: Keine Seite gewählt · Wähle eine Seite aus der Liste.
- **Dictation.kt**: Kein Zugriff auf das Mikrofon. · Ohne Mikrofon-Berechtigung keine Spracheingabe. · Spracheingabe braucht Internet oder ein offline geladenes Sprachpaket. · Spracheingabe fehlgeschlagen (Fehler · Spracheingabe ist auf diesem Gerät nicht verfügbar.
- **DriveController.kt**: Anmeldung abgebrochen. · Geräteuhr weicht · Google hat kein Zugriffstoken geliefert. · Google-Anmeldung fehlgeschlagen. · Minuten ab · Pausiert – zum Weitersichern neu anmelden
- **EditorMedia.kt**: Datei nicht verfügbar · Datei wird geladen… · Keine App zum Öffnen gefunden.
- **EditorToolbar.kt**: Block löschen · H1 · H2 · H3 · Link
- **Feynman.kt**: Bewerte die Erklärung als Rubrik. Antworte NUR als JSON · Stopp · “ — bestätige mit den Bewertungs-Buttons. Die Entscheidung bleibt bei dir.
- **GraphAnalysis.kt**: Die KI ordnet · Karten zu Unterthemen.
- **HeftCorners.kt**: Seite löschen
- **HeftHistoryGrid.kt**: Stand wiederherstellen · dd.MM., HH:mm
- **HeftImagePick.kt**: Ohne Kamera-Berechtigung kein Foto.
- **HeftInput.kt**: keine Seite
- **HeftState.kt**: Breit · Fein
- **HeftToolbar.kt**: Marker · Radierer (halten: kurz radieren) · Stift
- **HeftTopBar.kt**: Die Seite mit allem, was darauf steht, wird entfernt. Rückgängig geht in dieser Sitzung. · KI-Assistent · Seite löschen
- **HeftTransfer.kt**: 1 Datei · Importiere Datei · Keine lesbare Datei
- **HeftViewModel.kt**: Scan nicht eingefügt · Stand fehlt oder ist beschädigt · Änderung nicht möglich
- **HomeAnalysis.kt**: Lernanalyse ▴ · Lernanalyse ▾
- **HomeBackup.kt**: Sicherung gestartet.
- **HomeState.kt**: EEEE, d. MMMM · Heft · Seite 1
- **HomeStats.kt**: Karten anlegen →
- **impala_ffi.kt**: Rust panic · Unexpected CALL_ERROR · UniFFI API checksum mismatch: try cleaning and rebuilding your project · UniFFI contract version mismatch: try cleaning and rebuilding your project · UniffiHandleMap.get: Invalid handle · UniffiHandleMap: Invalid handle · Unknown rust call status
- **ImpalaScanner.kt**: 1 Scan ist noch nicht gespeichert. Trotzdem schließen? · Aufnahme fehlgeschlagen. · Aufnahmen erscheinen hier · Kamera nicht verfügbar. Bitte Fotos wählen. · Licht aus · PDF gespeichert. · PDF konnte nicht gespeichert werden. · Scans sind noch nicht gespeichert. Trotzdem schließen?
- **Incoming.kt**: Geteilt
- **InlineFormat.kt**: Fett · Kursiv · Link einfügen · Markieren · Unterstrichen
- **LearningTracker.kt**: Du lernst schon 40 Minuten am Stück. Eine 5-minütige Pause hilft deinem Gehirn, das Gelernte zu festigen.
- **LibraryDialogs.kt**: Anderes Bild · Der Ordner erscheint nur in Dokumente, nie im Seitenbaum. · Hauptbereich (kein Ordner) · Heftname · In Ordner verschieben…
- **LibraryImport.kt**: PDF nicht lesbar
- **LibraryPdf.kt**: Dokument
- **LibraryScreen.kt**: Als Seite öffnen · Archiv ist leer · Leeren · PDF hinzufügen · PDF öffnen
- **MoreExports.kt**: Alle Notizen als Markdown-Dateien in einem ZIP · Bewertungen, Lernzeiten und Lern-Telemetrie als JSON · Notizen als Markdown exportiert. · Workspace
- **MoreScreen.kt**: Ablage · Archivierte Notizen & Hefte · Bereiche · Design, KI, Konto · Ende-zu-Ende verschlüsselt · Cloudflare & Google Drive · Gelöschte Inhalte · PDFs & Dokumente · Synchronisation · Vernetzte Notizen · Zeiten & Statistiken
- **NoteRows.kt**: Favorit hinzufügen · In den Papierkorb · Unterseiten öffnen
- **NotesModel.kt**: d. MMM yyyy, HH:mm
- **NotesScreen.kt**: Alle Notizen · Erste Notiz anlegen · Für „ · Noch keine Notizen · Noch keine Unterseiten · Notizen durchsuchen · ＋ Unterseite
- **PdfViewer.kt**: Dokument
- **Profiler.kt**: Bildwechsel · Die App wurde zuletzt nicht sauber beendet. · Start bis zum ersten Bild
- **ProfilerSettings.kt**: Alle Messpunkte · Misst Hänger, Start, Kern-Aufrufe und Fehler – nur auf diesem Gerät · Modus · Nur Auffälligkeiten · Performance-Diagnose gespeichert. · Protokoll · Protokoll gelöscht.
- **ReviewParts.kt**: Alle Stapel · Die nächste Lernkarte ist ab · Lernkarten sind später heute wieder dran. · Uhr wieder dran.
- **RichBlocks.kt**: Impala
- **Routes.kt**: Daily Notes · KI-Assistent · Mehr · Notizen · Sync-Konflikte
- **ScanEditor.kt**: Ecken anpassen: in „Vorher“ ziehen · Nachher · Original · Vorher
- **ScanPixels.kt**: Unscharf
- **SearchModel.kt**: Daily Note von heute öffnen · Daily-Notes-Kalender öffnen · Drive-Sync in Einstellungen öffnen
- **SearchScreen.kt**: Eingabe löschen
- **SemanticIndex.kt**: Download abgebrochen. · Download fehlgeschlagen.
- **SettingsAiModels.kt**: API-Key · Aktive Quelle · Aktives Modell · Eingeben · Gemini · Kein Modell gewählt · Keine Modelle gefunden. Prüfe die Quellen unten. · LM Studio · Manuelle Modell-ID · Modelle gefunden. · Nur wenn die Quelle das Modell nicht auflistet · Quelle · Quelle hinzufügen · Test fehlgeschlagen. · Teste … · Wähle ein verfügbares Chat-Modell · Zugangsdaten werden erst mit Speichern übernommen.
- **SettingsAiSync.kt**: Aktiv – läuft lokal auf dem Gerät · Aktiviert, aber das Modell fehlt auf diesem Gerät · Aus – findet Notizen nach Bedeutung (KI-Chat, „Verwandt“). Download · Folgt mit dem Heft-Modul · Handschrifterkennung (Digital Ink) · Indexiert Notizen… noch · Laden & aktivieren · Modell wird geladen… · Stellt der KI die App-Werkzeuge zur Verfügung · Tonfall, Fach und dauerhafte Vorlieben · Tools mitsenden
- **SettingsApp.kt**: Aus: Dokumente mit dem Google-Scanner scannen · Beta-Design · Eigener Scanner mit Kamera, Auto-Scan, Ecken und Filtern · Experimente · Experimente können sich noch ändern und gelten nur auf diesem Gerät. · Gerät · Google Drive · zum Weitersichern neu anmelden · Impala-Scanner · Konfigurieren · Noch kein Modell gewählt · Noch kein lokales Backup · Platz zum Testen neuer Design-Ideen – aktuell ohne Wirkung
- **SettingsAppearance.kt**: Bestimmt Abstände und Informationsdichte · Die KI fasst deine Notizen einmal am Tag als kurzen Artikel auf der Startseite zusammen · Erscheint in der Begrüßung auf der Startseite. Wird auch dem Betreiber des Sync-Servers angezeigt. · Für ältere Geräte: ohne Animationen, Milchglas-Effekte und Handschrift-Erkennung · Haptisches Feedback · Hintergrundbild · Horizontale Leiste oben (Standard) · Status- und Navigationsleiste ausblenden – Wischen vom Rand zeigt sie kurz an · Taktile Vibrationen bei Aktionen, Werkzeugwechsel und Bewertungen · Vertikale Tabs in der linken Seitenleiste · Zeigt unter jeder Notiz bis zu drei inhaltlich ähnliche Seiten (braucht das Embedding-Modell unter KI) · Öffnet beim Start das GoodNotes-Regal statt der zuletzt offenen Seite – nur auf diesem Gerät
- **SettingsCloudflare.kt**: 100 % Ende-zu-Ende verschlüsselt (AES-GCM 256-Bit). Der Server sieht niemals Klartext-Notizen. · Cloudflare Worker URL · Deine lokalen Daten auf diesem Gerät bleiben vollständig erhalten. · Gerät koppeln (QR-Code) · Löscht den synchronisierten Datenstand auf dem Cloudflare-Server · Möchtest du wirklich alle synchronisierten Daten auf dem Cloudflare-Server löschen? · Schlüssel generieren · Sync-Schlüssel · Verbinden · Verwendeter Speicherplatz auf deinem Cloudflare Sync-Server
- **SettingsData.kt**: Deine Einstellungen, API-Keys, Karteikarten und Stapel bleiben erhalten. Bereits synchronisierte · Einstellungen, API-Keys, Chats und Karteikarten bleiben erhalten · Möchtest du wirklich alle lokalen Seiten unwiderruflich löschen? · Seiten können beim nächsten Sync zurückkommen. · Stapeln · Verwendeter Speicher · dd.MM.yyyy, HH:mm · deinen anderen Geräten synchronisiert und kann nicht rückgängig gemacht werden. · frei auf dem Gerät · samt Lernfortschritt · wirklich löschen? Die Löschung wird auch mit
- **SettingsDrive.kt**: %.1f MB geladen · Drive verwendet den privaten App-Speicher. OAuth-Zugriffstokens bleiben immer gerätelokal. · Holt alles aus dem Drive-Backup, was diesem Gerät fehlt. Löscht nichts. · Holt und sichert Daten regelmäßig, solange die App geöffnet ist · Mit Google verbinden · Nach jeder Änderung synchronisieren · Neu anmelden · Nur sichern (Backup) · Sichert Änderungen nach kurzer Bündelung zusätzlich zum Intervall · Sync-Intervall · Tipp: Bei aktivem Cloudflare-Sync reicht das tägliche Backup-Intervall völlig aus. · Zum Weitersichern neu anmelden · dd.MM.yyyy, HH:mm · im App-Ordner
- **SettingsLearning.kt**: Beta-Funktionen sind standardmäßig aus und lassen sich einzeln aktivieren. · Folgt mit dem Lern-Modul · Folgt mit dem Lern-Modul (Feynman, Fehlerhinweise, Multiple Choice)
- **SettingsSearch.kt**: Aktives Modell · Aktives Modell suchen und auswählen · Beta-Design · Der KI die App-Werkzeuge zur Verfügung stellen · Dokumenten-Scanner · Einstellungen suchen… · Experimente · Für ältere Geräte: ohne Animationen, Milchglas-Effekte und Handschrift-Erkennung · Gerät · Google-Scanner oder Impala-Scanner verwenden · Haptisches Feedback · KI-Quellen · OpenAI, Gemini, LM Studio und eigene Endpunkte · Platz zum Testen neuer Design-Ideen – aktuell ohne Wirkung · Taktile Vibrationen bei Aktionen, Werkzeugwechsel und Bewertungen · Tools mitsenden
- **SettingsState.kt**: Alles Wichtige auf einen Blick – ohne technische Details. · Design, Lesbarkeit und Oberfläche · Ein ruhiges Erscheinungsbild, das zu deinem Gerät und deinem Lernstil passt. · Modelle, Quellen und lokale KI · Modelle, Zugänge und lokale KI – alles auf einer Seite. · Speicher im Blick behalten, die App aktuell halten und Neues ausprobieren. · Speicher, Updates und Experimente
- **SettingsUpdate.kt**: Aktuell – neueste Version ist v · Installieren · Installiert v · Lade v · Update verfügbar: v · Updates kommen als APK aus den GitHub-Releases. Deine Daten bleiben beim Installieren erhalten. · ist geladen und bereit zur Installation
- **SettingsViewModel.kt**: 1 Chat gelöscht. · 1 Karteikarte gelöscht. · Alle Seiten wurden gelöscht. · Anweisungen gespeichert. · Backup fehlgeschlagen · Backup gespeichert. · Diese Quelle ist bereits eingerichtet · Fehlgeschlagen · Neue Quelle · Quelle entfernt. · Quelle gespeichert. · Änderungen importiert.
- **ShellNav.kt**: Die geteilte Datei ließ sich nicht lesen. · Tagesseite konnte nicht angelegt werden. · Wird importiert … · folgt mit einem der nächsten Module.
- **StartScreens.kt**: Der Start dauert ungewöhnlich lange … Große Datenmengen werden noch geladen. · Impala67 konnte nicht starten
- **StatsScreen.kt**: d. MMM
- **StatsViewModel.kt**: Karte konnte nicht angelegt werden.
- **strings.xml**: Fällige Karteikarten wiederholen · Neue Markdown-Notiz anlegen · Neue Notiz · Neues Handschrift-Heft anlegen
- **StudyScreen.kt**: 1 Karte · Lege deinen ersten Stapel an. · Noch keine Stapel — mit „Neuer Stapel“ einen anlegen
- **TableEditor.kt**: Spalte · Zeile
- **TrashScreen.kt**: Seiten im Papierkorb endgültig löschen? Das kann nicht rückgängig gemacht werden. · Seiten – wiederherstellbar, bis du sie endgültig löschst.

</details>

<details><summary>iPad: 446 Texte</summary>

- **AiPanel.swift**: KI-Coach öffnen
- **AiSettings.swift**: Gemini · LM Studio
- **BlockOps.swift**: H1 · H2 · H3
- **BlockTextView.swift**: Alle Blöcke auswählen · Fett · Kursiv · Link einfügen · Markieren · Nach oben · Nach unten · Unterstrichen
- **BlockViews.swift**: Als Markdown bearbeiten · Aufklappen · Auswählen (mehrere) · Erledigt · Gelb · Grau · Hintergrund · Lernkarte konnte nicht erstellt werden · Lila · Nach oben · Nach unten · Offen · Pink · Rot · Zuklappen
- **CardEditorSheet.swift**: Als Lückentext speichern · Die Karte braucht eine Vorder- oder Rückseite. · Karte in den Papierkorb? · Keine Lücke im Text — erst Text markieren und „Lücke einfügen“. · Lückentext: Text markieren → „Lücke einfügen“. „Als Lückentext speichern“ erzeugt pro Lücke eine Karte. · Vorschau
- **CardsCommon.swift**: 1 Karte
- **CardsScreen.swift**: 1 Minute · Absteigend · Andere Suche versuchen. · Archivierte Karten & Stapel · Aufsteigend · Noch keine Karten · Richtung · Sortieren · Sortieren nach · Über „+“ eine Karte anlegen. · ＋ Neu
- **CardTransfer.swift**: Andere Datei wählen … · Auf geerbte Werte zurücksetzen · Das hat nicht geklappt · Leech-Schwelle (Fehler bis zur Markierung) · TXT-Format · Tageslimits · Textdatei (empfohlen) oder CSV/TSV bzw. Anki-Text. · Vorschau · ohne Papierkorb und Archiv. Die Textdatei lässt sich bearbeiten und wieder importieren.
- **ChatAttach.swift**: Heftseite
- **ChatList.swift**: In eigenem Tab öffnen
- **ChatModel.swift**: Erst die späteren Seitenänderungen rückgängig machen, dann bearbeiten. · Es läuft bereits eine KI-Anfrage. · Gleich · Rückgängig fehlgeschlagen
- **ChatParts.swift**: Denkt nach… · KI-Einstellungen öffnen · Nachricht bearbeiten · ↺ Rückgängig
- **ChatView.swift**: Anfang mitgesendet · Datei konnte nicht gelesen werden (PDF ohne Text oder kein Textformat). · Datei oder PDF · Diktat beenden · Gedankengang (Denkaufwand) · Heftseite anhängen · Heftseite konnte nicht gelesen werden. · Ich höre zu … · KI-Einstellungen … · Modelle neu laden · Seitenkontext aus · antippen zum Mitsenden · Seitenkontext wieder mitsenden · Verfügbare Modelle
- **CloudflarePairing.swift**: Erlaube den Kamerazugriff in den Einstellungen oder kopiere den Kopplungs-Link vom anderen Gerät. · Gerät automatisch koppeln · Kamera nicht verfügbar · Kopplungs-Link kopiert! Sende ihn an dein Smartphone (z. B. via Notizen/Mail). · Kopplungs-QR-Code · Richte die Kamera auf den Kopplungs-QR-Code. · Scanne diesen QR-Code mit der Impala67-App auf deinem Smartphone/Tablet (unter Einstellungen → Sync → QR-Code scannen).
- **ConflictsSheet.swift**: Alle Geräte sind sich einig. · Weniger dazu
- **ConflictText.swift**: Die Entscheidung konnte nicht angewendet werden. Es wurde nichts geändert.
- **DatabaseView.swift**: 1 Eintrag · Eigener Wert… · Leeren · Neue Zeile anlegen · Noch keine Einträge – „Neue Zeile“ legt eine Unterseite an.
- **DeckTree.swift**: Archivierte Karten & Stapel · Das hat nicht geklappt · Karten ansehen · Noch keine Stapel · Unterstapel von „ · “ samt Unterstapeln und allen Karten wandert in den Papierkorb.
- **Dictation.swift**: Mikrofon oder Spracherkennung nicht erlaubt (Einstellungen → Impala67). · Spracherkennung ist gerade nicht verfügbar.
- **DriveAuth.swift**: Content-Type · Google hat kein Zugriffstoken geliefert. · Keine Antwort · POST · S256 · Ungültige Antwort von Google. · Zeitüberschreitung
- **DriveController.swift**: Anmeldung abgebrochen. · Geräteuhr weicht · Google-Anmeldung fehlgeschlagen. · Minuten ab · Pausiert – zum Weitersichern neu anmelden
- **Feynman.swift**: Bewerte die Erklärung als Rubrik. Antworte NUR als JSON · Diktat · Ich höre zu … · Stopp · “ — bestätige mit den Bewertungs-Buttons. Die Entscheidung bleibt bei dir.
- **GraphView.swift**: Anzeige · Einpassen · Erwähne in einer Notiz den Titel einer anderen Seite (z. B. [[Titel]]) – dann erscheint hier eine Linie. · Noch keine Verbindungen · Seiten ohne Verbindung · Unterseiten verbinden · Verbindungen · Wissensgraph mit
- **HeftExport.swift**: Aktuelle Seite (Seite · Alle Seiten · Das PDF-Dokument konnte nicht erzeugt werden. · Die PNG-Bilder konnten nicht erzeugt werden. · Eine PNG-Datei pro Seite · Einzelne Bilder (PNG) · Erstelle PDF-Dokument … · Freigestellter Hintergrund · Hintergrund · Papier · Seitenumfang · Standard (Papierfarbe und Linien) · Transparent · Umfang · Weiß · Weißer Hintergrund mit Linien · Wird vorbereitet …
- **HeftHistory.swift**: Der jetzige Stand wird vorher im Verlauf gesichert und lässt sich so zurückholen. · Stand von
- **HeftObjectEdit.swift**: Textfeld löschen
- **HeftPagesSheet.swift**: Diese Seite wirklich löschen? · Papier · ausgewählte Seiten wirklich löschen?
- **HeftPaper.swift**: Gelb · Lila · Rot · Schwarz
- **HeftScreen.swift**: 1 Strich · Ausschneiden · Bild oder Text antippen oder halten, dann verschieben, skalieren oder löschen. · Foto aufnehmen · PDF oder Bilder importieren · Position · Seite hinzufügen oder einfügen · Seiten aus Dateien · Seitenübersicht · Striche · Text bearbeiten · Ziehen verschiebt, der Griff skaliert
- **HeftShelf.swift**: Anderes Bild · Aus der Farbe entsteht für jedes Heft ein eigenes Muster. · Ein eigenes Bild füllt das ganze Cover und hat Vorrang vor der Farbe. · Hauptbereich (kein Ordner) · Heftname · In Ordner verschieben…
- **HeftToolbar.swift**: Breit · Fein · Laserpointer – zeigen, ohne zu schreiben · Lasso – Striche auswählen · Leiste einklappen · Lineal · Marker · Stift · Text – antippen und direkt auf der Seite schreiben
- **HomeArticle.swift**: Notizen
- **HomeCards.swift**: Im Stapel lernen →
- **HomeCustomize.swift**: Die KI fasst deine Notizen einmal am Tag als kurzen Artikel auf der Startseite zusammen · Erscheint in der Begrüßung auf der Startseite. Wird auch dem Betreiber des Sync-Servers angezeigt. · Lernzeit · Lernzeit pro Woche (nur dieses Gerät, wie in der PWA). · Zeigt unter jeder Notiz bis zu drei inhaltlich ähnliche Seiten (braucht das Embedding-Modell unter KI)
- **HomeWeek.swift**: 1 Tag · Bereiche · Diese Woche · In dieser Woche wurde noch keine Lernzeit erfasst. · Karten-Statistik öffnen · Lernzeit · Lernzeit pro Tag · Letzte Woche · Min · Notizen · Nächste Woche · Prozent · Schnitt · Streak · Tagesschnitt · Tagesschnitt erreicht · Vorherige Woche · Woche · Ziel · d. MMM · ≥ 5 Min pro Tag
- **InlineMarkdown.swift**: Fett · Kursiv · Markieren · Unterstrichen
- **LibraryScreen.swift**: Als Seite öffnen · Archiv ist leer · Archivierte Seiten und Hefte erscheinen hier. · Aufklappen · PDF hinzufügen · PDF öffnen · Suche leeren · Zuklappen
- **NoteCommands.swift**: 1 Block kopiert · Bild eingefügt · Bilder eingefügt · Blöcke kopiert
- **NoteCover.swift**: Antippen, um das Cover zu ändern · Oder ein eigenes Bild als Cover
- **NoteEditor.swift**: 1 Block · Aa · Als Markdown (.md) speichern · Ausrücken · Ausschneiden · Block löschen · Blockmenü · Blöcke · Cover hinzufügen · Dokument · Einrücken · Icon hinzufügen · Karten konnten nicht erstellt werden · Link einfügen · Markdown-Datei konnte nicht erstellt werden. · PDF konnte nicht erstellt werden. · PDF konnte nicht geladen werden. · Seite archiviert. · Seite dupliziert.
- **PageHistorySheet.swift**: Version wiederhergestellt
- **PageTree.swift**: Aus Vorlage · Ausklappen · Einklappen · Neue Seite in
- **PdfScreen.swift**: Als Seite öffnen · Die Datei ist auf diesem Gerät noch nicht da. Nach dem nächsten Sync erneut öffnen. · Dokument · Zurück zur Bibliothek
- **Profiler.swift**: Kern-Sperre frei · Kern-Sperre gehalten von · Oberfläche (kein benannter Abschnitt) · Plattform-Thread
- **ReviewScreen.swift**: Alle Stapel · Das hat nicht geklappt · Die nächste Lernkarte ist ab · Lernkarten sind später heute wieder dran. · Uhr wieder dran.
- **RootView.swift**: Die Seite wurde gelöscht oder ist noch nicht synchronisiert.
- **SemanticIndex.swift**: Apples Satz-Embedding fehlt auf diesem Gerät.
- **SettingsAi.swift**: 100 % lokal (Apple Vision) · 100 % lokal (Apples Satzmodell, ohne Download) · Aktives Modell · Alle Notizen eingeordnet · Alle Notizen erkannt · Apples Satzmodell fehlt auf diesem Gerät · Bleibt lokal im Schlüsselbund · Falls die Quelle ein Modell nicht automatisch auflistet · Gedankengang (Denkaufwand) · Handschrifterkennung (Digital Ink) · Kein Modell gewählt · Keine Modelle gefunden. Prüfe die unten hinterlegten Quellen. · Manuelle Modell-ID · Modell-ID (z. B. gpt-4o oder claude-3-5-sonnet) · Modelle gefunden. · Modelle, Zugänge und lokale KI – alles auf einer Seite. · Neue Quelle · Nur wenn die Quelle das Modell nicht auflistet, die Modell-ID von Hand eingeben. · Quelle · Quelle entfernen · Quelle hinzufügen · Seiten in Bearbeitung · Seiten offen · Stellt der KI die App-Werkzeuge zur Verfügung · Teste … · Tonfall, Fach und dauerhafte Vorgaben für den KI-Assistenten · Tools mitsenden · Wähle ein verfügbares Chat-Modell · Zeigt Denkprozesse von Modellen mit Denkaufwand an · z. B. „Antworte prägnant und auf Deutsch.“
- **SettingsData.swift**: Aktion bestätigen · Alle Notizen des Arbeitsbereichs als Markdown (.md) · Backup erfolgreich erstellt. · Einstellungen, API-Keys, Chats und Karteikarten bleiben erhalten · Ereignisse übernommen. · Export-Fehler · Import erfolgreich · Import-Fehler · Lernanalyse- und Telemetriedaten als JSON · Stapeln · Workspace als Markdown · samt Lernfortschritt
- **SettingsDrive.swift**: %.1f MB geladen · Anmeldung abgebrochen. · Client-ID · Drive verwendet den privaten App-Speicher. OAuth-Zugriffstokens bleiben immer gerätelokal. · Für die Google-Anmeldung fehlt in dieser App-Version die iOS-Client-ID (GOOGLE_IOS_CLIENT_ID in project.yml). · Google Client-ID fehlt · Holt und sichert Daten regelmäßig, solange die App geöffnet ist · KI-Keys werden an deine eigenen Geräte übertragen · Keine Google Client-ID hinterlegt. · Mit Google verbinden · Nach jeder Änderung synchronisieren · Neu anmelden · Nur sichern (Backup) · OAuth-Webclient-ID für eigene Google-Projekte · Sichert Änderungen nach kurzer Bündelung zusätzlich zum Intervall · Sync-Intervall · Tipp: Bei aktivem Cloudflare-Sync reicht das tägliche Backup-Intervall völlig aus. · Tokens bleiben ausschließlich auf diesem Gerät · Tokens über Drive synchronisieren · Verwendeter Drive-Speicher · Wird gerätelokal für den OAuth-Flow hinterlegt · Zum Weitersichern neu anmelden · im App-Ordner
- **SettingsLearning.swift**: Beta-Funktionen sind standardmäßig aus und lassen sich einzeln aktivieren. · Blendet Tastenbelegung während des Lernens dezent am Bildschirmrand ein · Die KI fragt nach guten Bewertungen nach dem „Warum?“ zur Festigung · Erzeugt aus Karteikarten Multiple-Choice-Fragen mit plausiblen Fallen · Formuliert die Vorderseite bekannter Karten zur Abwechslung um · Generiert fehlerhafte Beispieltexte zur aktiven Fehlersuche · Gibt stufenweise Hilfestellungen vor dem Aufdecken der Antwort · Kabellose Bluetooth-Controller (PlayStation, Xbox, Switch Pro, MFi) · Karten abfragen, umdrehen und bewerten per Gamepad · Lernzeit pro Woche (nur dieses Gerät) · Taktile Rückmeldung beim Umdrehen und Bewerten · Tastenhinweise (HUD)
- **SettingsSearch.swift**: Aktives Modell · Aktives Modell suchen und auswählen · Beta-Design · Der KI die App-Werkzeuge zur Verfügung stellen · Experimente · Handschrifterkennung · Haptisches Feedback · Installierte Version und App-Details · KI-Keys lokal behalten oder auf eigene Geräte übertragen · KI-Quellen · Lernzeit · Lernzeit pro Woche · Lokale Handschrift-Erkennung mit Apple Vision, Trainingsbeispiele und Status · Ohne Übergänge, Milchglas-Effekte und Hintergrund-Handschrifterkennung · OpenAI, Gemini, LM Studio und eigene Endpunkte · Platz zum Testen neuer Design-Ideen · Semantische Verknüpfungen und verwandte Notizen · Taktile Vibrationen bei Aktionen, Werkzeugwechsel und Bewertungen · Tokens synchronisieren · Tools mitsenden
- **SettingsSheet.swift**: AES-GCM 256-Bit Verschlüsselung (E2EE) · Abrufen · Alles Wichtige auf einen Blick – ohne technische Details. · Alles neu vom Server abrufen · Aufräumen · Aus – Code vom PC eintragen · Bestimmt Abstände und Zeilenhöhe · Bestimmt Farben, Kontraste und Informationsdichte · Beta-Design · Bisher traten keine Hänger oder Fehler auf. · Deine lokalen Daten auf diesem Gerät bleiben vollständig erhalten. · Design, Lesbarkeit und Oberfläche · Die KI fasst Notizen einmal täglich als kurzen Startseiten-Artikel zusammen. · Ein ruhiges Erscheinungsbild, das zu deinem Gerät und deinem Lernstil passt. · Einstellungen suchen… · Erscheint in der Begrüßung auf der Startseite. Wird auch dem Betreiber des Sync-Servers angezeigt. · Experimente · Fehler beim Aufräumen · Gerät koppeln (QR-Code) · Gilt appweit für Notizen und Menüs · Google Drive · Anmeldung nötig · Haptisches Feedback · Horizontale Leiste oben (Standard) · Hänger · KI-Fehler · Keine Auffälligkeiten · Keine Einstellungen gefunden · Kern-Fehler · Kopplungs-Code oder ws://… · Langsam · Letzte Änderungen, noch nicht in die Datenbank übernommen · MCP-Bridge (WLAN) · Modelle, Quellen und lokale KI · Native iPad-App · Noch kein lokales Backup · Ohne Animationen, Milchglas und Hintergrund-OCR · Performance-Modus: für ältere Geräte ohne Animationen, Milchglas-Effekte und Hintergrund-Handschrifterkennung. · Platz zum Testen neuer Design-Ideen · Räume auf… · SQLite-Datenbank, Handschrift-Striche und Medien · Schlüssel · Schlüssel generieren · Schreib-Log (WAL) · Seiten, Ordner, Karteikarten und Zeichnungen · Speicher aufräumen · Speicher im Blick behalten, die App aktuell halten und Neues ausprobieren. · Speicher, Updates und Experimente · Startfehler · Statusleiste ausblenden · Suche PC im WLAN … · Sync-Schlüssel · Taktile Vibrationen bei Aktionen, Werkzeugwechsel und Bewertungen · Tägliche Zusammenfassung deiner Notizen auf der Startseite · URL des Cloudflare Workers · Uhrzeit, WLAN und Akku oben verstecken – mehr Platz für Notizen · Verbinden · Vertikale Tabs in der linken Seitenleiste · Verwendeter Speicher · Verwendeter Speicher der Datenbank und Notizdateien auf diesem iPad. · Verwendeter Speicherplatz · Zeigt unter jeder Notiz bis zu drei inhaltlich ähnliche Seiten · alte Änderungen entfernt · ms · Ø · Öffnet beim Start das GoodNotes-Regal statt der zuletzt offenen Seite – nur auf diesem Gerät · Überholte Änderungen und nicht mehr gezeigte Heft-Bilder entfernen, freien Platz zurückgeben · ⌘ K
- **ShellSheets.swift**: Die Karte wird unwiderruflich entfernt. · Drive-Sync in Einstellungen öffnen · Gelöschte Seiten, Stapel und Karten landen hier. · Keine Einträge in diesem Filter. · Leeren · Papierkorb endgültig leeren? · Suchen oder Befehl … · Wähle oben einen anderen Filter.
- **Sidebar.swift**: Neue Notiz
- **StatsScreen.swift**: 1 Abfrage · 1 Tag · 1 Woche · 2 Wochen · 3 Tage · Aktivität der letzten 12 Monate: an · Aktivität · letzte 12 Monate · Behalten nach Abstand · Bestand · EE · Karten (≥ 21 Tage) · Prognose · nächste 7 Tage · Quote · Stand · Tagen gelernt · Wiederholungen im Schnitt · Wiederholungen · letzte 30 Tage
- **SubjectSheet.swift**: Automatisch (erkannt · Fach für „ · Jetzt · Sammelseite · am Text erkannt · am Titel einer übergeordneten Seite erkannt · am Titel erkannt · aus dem Namen des Arbeitsbereichs · aus den Unterseiten · für diese Seite festgelegt · nichts Eindeutiges erkannt · von einer übergeordneten Seite
- **SyncController.swift**: Abgewiesen · Alle Geräte auf demselben Stand · Bitte zuerst verbinden. · Cloud-Speicher voll – Cloud-Stand leeren oder verdichten · Echtzeit-Synchronisierung über WebSockets mit Ende-zu-Ende-Verschlüsselung · Fehlend · Konflikt(e) – siehe Konflikte · Nichts gefehlt: alle · Rufe alles neu ab … · Sync abgebrochen. · Verbinde … · fehlende Änderungen nachgeholt (von · Änderungen vom Server waren schon da.
- **TabBar.swift**: Neue Notiz
- **TableEditor.swift**: Spalte · Zeile
- **Tokens.swift**: Voll

</details>

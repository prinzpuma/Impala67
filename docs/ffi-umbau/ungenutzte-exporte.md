# Exporte der FFI-Hülle, die keine App aufruft (Stand 2026-12-10)

Geprüft beim Umbau (Phase 0, docs/FFI-ZIELBILD.md). Ergebnis: **nichts davon ist toter Code** – es sind
Funktionen, die den Apps noch fehlen, oder Kern-Logik, die eine App sonst selbst nachbauen würde.
Sie bleiben deshalb in der Hülle; wer eine App-Lücke schließt, nutzt sie.

| Bereich | Exporte (Kotlin/Swift-Name) | Einordnung |
|---|---|---|
| Noten, Lernzeit | `addGrade`, `deleteGrade`, `gradesBySubject`, `learningSession`, `deleteLearningSession`, `learningSecondsTotal`, `learningTimeHomeNudge` | App-Lücke (Schulnoten bearbeiten, Lernzeit-Verlauf) |
| Karten | `resetCard`, `orphanTrashedCards`, `deckTree`, `cardParseTableCards`, `cardParseImpalaTxt`, `cardDuplicateCount` | App-Lücke (Anki-Ansicht, Import-Vorschau) |
| Seiten, Suche | `createWorkspace`, `pagePathLabel`, `searchSettingsCatalog` | App-Lücke |
| Heft | `heftSetStrokes`, `heftStyleStrokes`, `heftSetImageText`, `heftSetPageText`, `heftStrokesAt`, `heftFolderPath`, `heftInFolder`, `heftFolderMove` | App-Lücke (Stil ändern, Regal-Ordner verschieben) |
| Drive | `driveAuthState`, `driveTokenExpiryMs`, `driveStatusView`, `driveSyncedUi`, `driveFailedUi`, `driveActionState`, `driveAutoSyncGate`, `driveTypingIdleMs`, `DriveChangeTimer.onTimer` | Kern-Logik; die Apps steuern Drive bisher selbst |
| Sync, Speicher, KI | `compactCloud`, `storageCheck`, `embeddingModelKey`, `storePdfText`, `undoAiChanges`, `mergeTexts` | App-Lücke bzw. Diagnose |

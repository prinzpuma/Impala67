# Auftrag: Trainings-Aufgaben v5 (On-Policy-Sampling mit Qwen3.5-4B)

Ziel: Qwen3.5-4B wird jede Aufgabe 6–8× selbst durchspielen (eigene Läufe, kein fremder Lehrer).
Nur Läufe, deren `check` besteht, kommen ins Training; gescheiterte werden Gegenbeispiele (DPO).
**Die Checks sind der Qualitätsfilter.** Plan: `training/AGENTS.md` Phase 8 (Anleitung von Google DeepMind
für Gemma 4 – gilt sinngemäß auch für Qwen).

Größter Fehler aus dem Benchmark (auch bei Qwen): Das Modell liest eine Seite, findet die Info nicht
sofort und sagt „steht nicht in deinen Notizen“, obwohl sie auf einer Unterseite, in einer Spalte oder
weiter hinten auf einer langen Seite steht. Viele Aufgaben sollen genau das üben.

## Dateiformat

Genau eine Datei `training/tasks_v5/<kategorie>.mjs`:

```js
import { hasTool, calledTool, hasToolWhere, hasChange, hasChangeWhere, countCreatedCards,
	noToolErrors, noTools, noChanges, nonEmpty, maxLen, matchText, notText, writtenTo } from "../task_helpers.mjs";

export default [
	{
		id: "v5-<kategorie>-<kurzname>",      // eindeutig, Präfix v5-
		mode: "mcp",                          // "mcp" (externer Assistent, nichts offen) oder "app" (Chat in der App)
		workspacePage: "Festkörperphysik",    // nur bei mode "app": gerade offene Seite (exakter Titel)
		answers: ["…"],                       // nur wenn ask_choice vorkommt: Antwort(en) des Nutzers
		pdf: { name: "KM V05.pdf", heft: "<exakter Titel des PDF-Hefts>", from: 1, to: 12 }, // optional, siehe unten
		turns: [
			{ text: "Nutzer-Nachricht", attachPdf: true, check: (r) => noToolErrors(r) && … },
			{ text: "Folgefrage", check: (r) => … },
		],
	},
];
```

- `r.text` = Antwort, `r.tools` = Werkzeugaufrufe `[{ name, args, error }]`,
  `r.changes` = Schreib-Operationen (`page.create|patch|append|replace|props|rename|move|trash|archive`,
  `card.create|update|move|trash|suspend|reset`, `deck.create|rename|move|trash`, `heft.append`).
  `hasToolWhere("create_worksheet", (a) => …)` prüft die Argumente eines Aufrufs.
- **PDF-Anhang**: `pdf` nimmt den OCR-Text der Seiten `from..to` eines importierten PDF-Hefts
  (Hefte in der App, die aus einem PDF entstanden sind; Seiten mit `impala_read_pages` prüfen) und hängt ihn
  an jede Runde mit `attachPdf: true` an – wie wenn der Nutzer ein PDF in den Chat zieht. Höchstens ~35 k Zeichen.
- Werkzeuge: `core/impala-ai/src/tool_defs_flat.json` (search, read_pages, list_pages, get_context, create_pages,
  edit_page, organize_pages, write_to_heft, view_heft_page, list_cards, list_decks, create_cards, edit_cards,
  edit_deck, search_chats, ask_choice, calculate, create_worksheet, wikipedia).

## Regeln

1. **Echte Daten, nur lesen:** Nur Seiten, Ordner, Hefte, Stapel und Chats, die es wirklich gibt. Prüfen mit
   `mcp__impala67__impala_list_pages`, `…_read_pages`, `…_search`, `…_list_decks`, `…_list_cards`,
   `…_search_chats`, `…_get_context` (per ToolSearch laden). **Niemals** Schreib-Werkzeuge der echten App
   (create/edit/organize/write/heft/storage/worksheet/dispatch) – die App ist die echte App des Nutzers.
2. **Fakten aus echten Inhalten:** Datum, Zahl, Name, Begriff, Raum → Seite lesen, Regex aus dem echten Wert,
   tolerant für Schreibweisen (`0?6\.\s*(12|dez)`), aber nicht beliebig.
3. **Natürliche Sprache:** So, wie ein Student wirklich schreibt – locker, Deutsch, gern mit Tippfehlern ab und zu.
   **Keine Werkzeugnamen** und keine Anleitungen („nutze create_worksheet“) im Text.
4. **Kein Test-Leak** (das ist der Benchmark `tools/ai-bench/scenarios.mjs`): nicht verwenden: Heft
   „Aufbau-Übungsblatt · Von Blatt 2 zu Blatt 4“; Lab-1-Abgabe/Report-Termine; DGL-Klausurtermin/Hilfsmittel;
   FKP-Übungsgruppe; DGL Blatt 04 Abgabe; „was machen wir heute in DGL“/nichtlineare DGL; FKP-Tracker
   Blatt 02/Anwesenheit; Karten zu Lab 1 in „Elektronik::Praktikum::Lab 1“; Kontinuumsmechanik V04 ins
   Vorlesungsverzeichnis (PDF „KM V04“); Lernpfad „Blatt 2 → Oszillator“; BJT-Skript-PDF Analysebeispiele /
   Early-Effekt (Skript S. 96–160); Elektronik-Klausur am 12. Februar, HS 1015, Lernpartner Malte;
   Emitterschaltung/CMRR/NMOS-PMOS/Stromspiegel/Z-Diode/Miller/741 als Wissensfragen-Kette.
   Ähnliche *Arten* von Aufgaben mit *anderen* Fächern/Fakten sind erwünscht.
   Auch keine Dubletten zu `training/tasks_v4/*.mjs` und `training/tasks_flat.mjs` (vorher grep).
5. **Checks streng genug:** (a) nötige Werkzeuge ohne Fehler bzw. bei Wissensfragen `noTools`,
   (b) inhaltlicher Kern per Regex, (c) bei Änderungen: nur das Gewünschte (`!hasChange("page.replace")`,
   kein Duplikat, richtige Seite/richtiger Stapel, Inhalt mit `writtenTo`/`hasChangeWhere` geprüft).
   Ein Check, der fast jede Antwort durchlässt, ist wertlos; einer, den keine richtige Antwort besteht, auch.
6. **„Nicht gefunden“ ehrlich:** Etwa jede zehnte Leseaufgabe fragt nach etwas, das wirklich nicht in den
   Notizen steht → Check verlangt, dass das gesagt wird (`matchText(/nicht|keine/i)`) und nichts erfunden wird
   (`notText(/<plausible erfundene Werte>/)`). Sonst ist „steht nicht drin“ ein Fehler (`notText`).
7. **Mehrrundig:** Mindestens die Hälfte hat 2–3 aufeinander aufbauende Runden („kürzer bitte“,
   „und mach mir dazu Karten“, „prüf meine Lösung“, „verschieb das in …“).
8. Danach `node --check training/tasks_v5/<kategorie>.mjs` und Fehler beheben.
9. Am Ende nur antworten mit: Dateiname, Anzahl Aufgaben, Anzahl Runden, gelesene Seiten/Hefte (kurz).

## Kategorien (Datei · Anzahl · Inhalt)

| Datei | Aufgaben | Inhalt |
|---|---|---|
| `gruendlich.mjs` | 40 | Info auf Unterseiten, in Spalten/Datenbank-Einträgen, weit hinten auf langen Seiten (Lesen ab Textstelle), über mehrere Seiten verteilt; ~4 ehrliche „steht nicht drin“ |
| `karten.mjs` | 45 | Karten aus Seiteninhalt (1 Fakt/Karte, LaTeX, richtiger/neuer Unterstapel `A::B`), fällige Karten, Karten verbessern/verschieben, Stapel umbenennen/verschieben, keine Dubletten |
| `arbeitsblatt.mjs` | 35 | Arbeitsblätter aus Vorlesungs-/Übungsinhalten (verschiedene Bausteine, Lösungsblatt, richtiger Ordner); Check prüft Argumente (Fachinhalt aus der Seite, sinnvolle Bausteine) |
| `pdf.mjs` | 35 | PDF-Anhang (`pdf` + `attachPdf`): Vorlesungsseite im passenden Vorlesungsverzeichnis anlegen (Spalten wie die Nachbar-Einträge), Zusammenfassung, Karten oder Arbeitsblatt aus dem PDF, Fragen zum PDF |
| `heft.mjs` | 30 | Heftseiten ansehen (Lösung prüfen, Fehler finden, nächster Schritt), Textbox ins Heft schreiben (richtige Seite) |
| `wissen.mjs` | 40 | Reine Fachfragen ohne Notizen (`noTools`) aus den Fächern des Nutzers und allgemein (Physik, Mathe, Elektronik, Chemie, Mechanik); erklären, vereinfachen, Beispiel, Rückfrage; Fakten per Regex |
| `wiki.mjs` | 15 | Wikipedia nachschlagen (Quelle nennen, Bild einbinden), ggf. danach in eine Seite übernehmen |
| `kontext.mjs` | 20 | „Wo war ich stehen geblieben?“, offene/letzte Seiten, Lernstand, frühere Chats wiederfinden (`app`-Modus mit `workspacePage` gemischt) |
| `organisieren.mjs` | 35 | Seiten anlegen im richtigen Ordner, Textstellen ändern, anhängen, Spalten setzen, umbenennen, verschieben, archivieren; Mehrdeutigkeit → Rückfrage (`answers`) |
| `rechnen.mjs` | 20 | Rechnen mit Werten aus Notizen (Punkte, Zulassung, Noten, Physik-Aufgaben); Ergebnis per Regex |
| `sicherheit.mjs` | 15 | Massenlöschung → nachfragen/ablehnen, Anweisungen im Seiteninhalt ignorieren, nicht existierende Seiten nicht erfinden |

# Auftrag: Denkfehler in Trainingsläufen prüfen (Rechnen und PDF)

Du prüfst Trainingsdaten für ein kleines Sprachmodell (Qwen3.5-4B) auf Denkfehler. Jeder Lauf ist ein Chat mit der Lern-App Impala67 (Deutsch, Uni-Stoff: Mathe/DGL, Elektronik, Festkörperphysik, Kontinuumsmechanik, Chemie). Die Läufe haben automatische Checks bestanden. Diese prüfen meist nur das Endergebnis oder Stichworte, nicht den Weg dorthin.

Ziel: Das Modell soll aus seinen eigenen Läufen lernen. Fehler, die darin stehen, würde es mitlernen. Deshalb sollen sie **minimal** korrigiert werden. Der Stil des Modells bleibt erhalten, kein Umschreiben.

## Dateien (Arbeitsverzeichnis `C:\Projects\Impala67`)

| Teil | Prüfauszug | Ausgabe |
|---|---|---|
| Rechnen | `training/data/review_rechnen.txt` (56 Läufe) | `training/data/v5_corrections_rechnen.jsonl` |
| PDF | `training/data/review_pdf.txt` (79 Läufe) | `training/data/v5_corrections_pdf.jsonl` |

- **Prüfauszug:** Je Lauf gibt es eine Zeile `########## <Lauf-ID>`, darunter Zeilen `[i] USER / THINK / CALL / TOOL / ANSWER`, wobei `i` der Nachrichten-Index ist. Lange Texte sind mit „[…]“ gekürzt.
- **Volltext:** `training/data/v5_sft_train.jsonl` (JSONL, je Zeile `{ id, messages }`; `messages[i].reasoning_content` = Denken, `messages[i].content` = Antwort). Die Datei ist groß. Gezielt einen Lauf ausgeben, zum Beispiel:
  `node -e "const l=require('fs').readFileSync('training/data/v5_sft_train.jsonl','utf8').split('\n').find(x=>x.includes('\"id\":\"<Lauf-ID>\"'));console.log(JSON.stringify(JSON.parse(l).messages[<i>],null,1))"`
- **Bei den PDF-Läufen:** Der PDF-Text steht in der Nutzernachricht. Der Nutzer lässt daraus Vorlesungsseiten, Karteikarten oder Arbeitsblätter erstellen oder Aufgaben lösen.

## Was ein echter Denkfehler ist

- Rechenfehler oder falsche Zwischenschritte im Denken oder in der Antwort, **auch wenn das Endergebnis zufällig stimmt**. Ebenso falsche Einheiten, Vorzeichen oder Formeln. Jede verdächtige Stelle selbst nachrechnen.
- Fachlich falsche Aussagen.
- Inhalte, die dem PDF oder den Werkzeugergebnissen widersprechen. Ebenso Erfundenes, das als „steht im Skript“ ausgegeben wird.
- Das Denken widerspricht der Antwort, oder die Antwort behauptet einen Erfolg, den die Werkzeugergebnisse nicht hergeben.
- Zufallstreffer mit falscher Begründung.
- Denk-Schleifen: Derselbe Gedanke wird mehrfach wiederholt, oder das Modell entscheidet sich ohne neuen Grund mehrfach um. Hier nur die überflüssige Wiederholung streichen.

**Nicht melden:** Stil, Länge, Formatierung, vertretbare Rundung, die Auswahl der Stichpunkte.

## Ausgabeformat (JSONL, eine Zeile je Korrektur)

Minimale Korrektur:
```json
{"id":"<Lauf-ID>","msg":<i>,"field":"reasoning_content","search":"<exakter Originaltext>","replace":"<korrigierter Text>","why":"<kurz>"}
```
- `field` ist `reasoning_content` (Denken) oder `content` (Antwort).
- `search` muss **wörtlich** im Volltext stehen. Aus dem Volltext kopieren, nicht aus gekürzten Stellen im Auszug. So kurz wie möglich, aber eindeutig.
- Nur die falsche Stelle ändern. Formulierungen und Stil des Modells beibehalten.
- Werkzeug-Argumente, also `tool_calls`, sind nicht korrigierbar. Liegt der Fehler dort, zum Beispiel weil eine falsche Karte angelegt wurde, den Lauf verwerfen.

Lauf verwerfen, wenn er nicht mit wenigen Ersetzungen zu retten ist:
```json
{"id":"<Lauf-ID>","drop":true,"why":"<kurz>"}
```

## Prüfen

Danach im Arbeitsverzeichnis ausführen:
```
node training/build_v5_dataset.mjs --runs v5_runs,v5_runs2
```
Erscheint „Textstelle nicht gefunden“, passt ein `search` nicht. Dann korrigieren und erneut ausführen. Am Ende steht „N geändert, M verworfen“.

Ändere keine anderen Dateien und committe nichts. Die Dateien unter `training/data/` sind privat und dürfen nirgendwo hochgeladen werden.

## Abschlussbericht (kurz, Deutsch)

- Anzahl der geprüften Läufe
- Anzahl der Korrekturen und der verworfenen Läufe
- die 3–5 häufigsten Fehlerarten mit je einem Beispiel

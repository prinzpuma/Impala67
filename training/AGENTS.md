# Impala67 AI – Modell-Finetuning (QLoRA) & Projekt-Log

Dieses Verzeichnis enthält die Werkzeuge, Datensätze, Trainingsskripte und das vollständige Fortschritts- und Diagnose-Protokoll, um kompakte On-Device-Modelle (**Qwen 3.5 4B**) gezielt für Impala67 zu finetunen.

> **Antwort an den Nutzer**: Am Ende nur die Zusammenfassungs-Box der App (Claude Code: `wrap_up`) nutzen, kein zusätzlicher Fließtext; ohne Box höchstens wenige Sätze (siehe `../AGENTS.md`).

---

## 1. Übersicht & Dateien im Ordner

| Datei | Zweck |
| :--- | :--- |
| **`AGENTS.md`** | Dieses Dokument: Architektur, Zielsetzung, Fortschritts- und Experimente-Log. |
| **`benchmark_suite.py`** | Automatisierte 12-stufige Härtetest-Suite (Long-Context, LaTeX, Patches, Sicherheit, Vision). |
| **`benchmark_report.md`** | Der jeweils zuletzt generierte Messbericht mit detaillierter Tabelle je Szenario. |
| **`generate_dataset.py`** | Erzeugt Trainings- und Validierungsdaten (`data/*.jsonl`, ~150 variierte Beispiele). |
| **`chat_format.py`** | Gemeinsames Rendering mit dem echten Qwen-Template (Tools aus `tool_defs.json`, `arguments` als Dict). |
| **`check_dataset.py`** | Prüft den Datensatz ohne GPU mit dem echten Qwen-Tokenizer (Tools, `<think>`, `<tool_call>`, Länge, Pflichtfelder). |
| **`impala67_qlora_colab.ipynb`** | Google-Colab-Notebook für Unsloth-QLoRA-Training (T4 fp16, A100/L4 bf16). |
| **`train_unsloth.py`** | Lokales Trainingsskript für Nvidia- und AMD-Radeon-GPUs (ROCm unter Windows/Linux). |
| **`export_gguf.py`** | Mergt LoRA-Adapter mit dem Basismodell und exportiert `Q4_K_M.gguf`. |
| **`evaluate.py`** | Schneller 3-Punkte-Funktionstest für Zwischenprüfungen. |
| **`export_fixtures.mjs`** | Holt echte Seiten, Karten und Heftseiten-Bilder nur lesend über die MCP-Bridge nach `data/fixtures/` (gitignored). |
| **`benchmark_agent.py`** | Agenten-Benchmark: mehrstufige Schleife auf echten Daten + Vision, mehrere Läufe je Szenario → `benchmark_agent_report.md`. |

---

## 2. Fortschritts- & Experimente-Log

### Phase 1: Modell-Auswahl & Machbarkeit (2026 Stand)
* **Kandidaten:** Vergleich von *Qwen 3.5 (2B/4B)*, *NVIDIA Nemotron 3.5 Bolt E4B*, *Microsoft Phi-4-mini* und *Ministral 3*.
* **Entscheidung für Qwen 3.5 4B:**
  * Hybrid-Architektur (Gated DeltaNet / Linear Attention) spart bis zu 70 % KV-Cache-RAM bei langen Notizen.
  * Native Multimodalität (Vision/Handschrift direkt im Modell, kein separates Modell nötig).
  * Exzellente deutsche Sprachunterstützung (201 Sprachen) und sehr saubere JSON-Struktur ab Werk.
* **Hardware-Ziele:** Native Android-App (Kotlin/Compose über Rust-Kern) und native iPad-App (SwiftUI/PencilKit über Rust-Kern, `ios/`). Kein Web/PWA-Zwang.

### Phase 2: Erste Basismessung & Real-World Stresstests
* **Einfache Tests (300 Tokens Kontext):** 6 von 6 Tests bestanden. Das Basismodell beherrscht Impala-Tools im Kurzkontext fehlerfrei.
* **Stresstest mit echtem Uni-Material:**
  1. *Multimodal-Test (Foto `1755439934431.jpg`):* Das Modell hat alle **21 Modulkarten** auf dem Schreibtisch fehlerfrei entziffert und eine Notiz angelegt. Latenz war mit 818 Thinking-Tokens jedoch spürbar lang (18,1 s).
  2. *Long-Context-Test (4.500 Tokens Festkörperphysik Skript, Prof. Oliver Paul):* **Katastrophaler Schema-Kollaps des Basismodells.** Unter der Textlast vergaß das Modell Pflichtfelder (`title` bei `page.create`), halluzinierte irrelevante Parameter (`limit: 3000000000000000`) und nutzte `card.update` statt `card.create`.
  3. *LaTeX-Test:* Das Modell fiel trotz expliziter Vorgabe auf rohe Unicode-Sonderzeichen (`Σ, δ, q₀`) zurück, statt KaTeX (`$\Sigma, \delta, q_0$`) zu nutzen.
* **Ergebnis der 12-stufigen Benchmark-Suite auf dem Basismodell:** **66,7 % (8 von 12 bestanden)**.

### Phase 3: Colab-Training 1 & Diagnose des EOS-Collapse
* **Training 1:** Ausgeführt in Google Colab auf NVIDIA A100-SXM4-40GB. 120 Schritte auf 17 Beispielen.
* **Ergebnis nach GGUF-Export:** Modell antwortete in LM Studio auf jede Frage in 0,15s mit `finish_reason: "stop"` (Score fiel auf 16,7 %).
* **Ursachen-Analyse (2 fundamentale Fehler):**
  1. *ChatML-Template Bug:* In `make_sample()` war `assistant["content"] = ""`. Standard-ChatML-Jinja ignoriert das Dictionary-Feld `tool_calls` und hat den Assistenten als leeren String formatiert. Das Modell lernte, sofort das Stopp-Token (`<|im_end|>`) zu erzeugen.
  2. *Massives Overfitting:* 120 Schritte mit effektiver Batch-Size 8 = 56 Epochen auf nur 17 Beispielen. Das Modell hat das leere Token unwiderruflich eingebrannt.
* **Umgesetzte Korrekturen:**
  * `generate_dataset.py` formatiert Tool-Calls nun direkt im **Qwen-nativen XML-Format** im Assistenten-Content:
    ```xml
    <tool_call>
    {"name": "change", "arguments": {"operations": [...]}}
    </tool_call>
    ```
  * `max_steps` wurde im Colab-Notebook und in `train_unsloth.py` von 120 auf **35 Schritte** (ca. 3–5 Epochen) herabgesetzt.
  * `impala_tools_train.jsonl` wurde mit dieser sauberen Struktur neu generiert.

### Phase 4: Review vor Training 2 – Template, Masking, Umfang
Die Korrekturen aus Phase 3 reichten nicht. Gefundene Ursachen und Lösungen:
1. **`get_chat_template(..., "chatml")` hat das Qwen-Template ersetzt.** Generisches ChatML rendert das Feld `tools` nicht → das Modell sah im Training nie Tool-Definitionen; außerdem landete das ChatML-Template in der GGUF, sodass LM Studio die Tools falsch formatierte. → Qwen-eigenes Template bleibt; Rendering über `chat_format.render()` mit `tools=`.
2. **Qwen 3.5 nutzt ein XML-Tool-Format** (`<tool_call><function=change><parameter=operations>…`), nicht JSON in `<tool_call>`. Die handgeschriebenen `<tool_call>{json}` aus Phase 3 waren also falsch. → Assistent hat `content: ""` + strukturierte `tool_calls`; `arguments` wird vor dem Rendern zum Dict (das Template iteriert über die Parameter).
3. **Arrow-Schema-Mischung:** `load_dataset("json")` füllt fehlende Felder verschiedener Argument-Objekte mit `null`. → Daten werden in Python gelesen und gerendert, `tools` kommen aus `tool_defs.json`.
4. **35 Schritte waren ~16 Epochen** (17 Beispiele, Batch 8). → `num_train_epochs = 3`, LR 1e-4, ~150 Beispiele.
5. **`bf16=True` stürzt auf T4 ab.** → automatische Erkennung, sonst fp16.
6. **Loss auf dem Prompt.** → `train_on_responses_only` (`<|im_start|>user\n` / `<|im_start|>assistant\n`; Tool-Ergebnisse rendert Qwen als User-Turn und werden mit maskiert).
7. **Kein Denkblock in den Daten.** → kurzer `reasoning_content` je Assistenten-Turn (gerendert als `<think>…</think>`).
8. **TRL-API:** Argumente in `SFTConfig`.
9. **Vision:** `save_pretrained_gguf` exportiert kein `mmproj`. → `benchmark_suite.py --no-vision` überspringt S9 (zählt nicht zum Score).

Datensatz-Inhalt: page.create/patch/append/rename/move, card.create (LaTeX, Unicode→LaTeX), deck.create+card.create atomar, inspect (alle kinds), Mehrschritt inspect→change→Zusammenfassung, ask_choice, view_heft_page, calculate mit Ergebnis, Wissensfragen ohne Tool, Sicherheit (Massenlöschung → inspect, Prompt-Injection im Seiteninhalt), Schein-Funktionen/-Parameter, Long-Context (Vorlesungsauszüge mit Ablenk-Text). Systemprompt zur Hälfte wie im Benchmark, zur Hälfte wie in der App (`core/impala-ai/src/prompt.rs`). Benchmark-Prompts werden nicht wörtlich verwendet.

### Phase 5: Agenten-Benchmark auf echten Daten – Finetune 2 ist schlechter als das Basismodell
* **Neuer Benchmark** `benchmark_agent.py`: echte Agenten-Schleife (bis 8 Runden) auf einer Kopie des echten Workspace (`export_fixtures.mjs` liest über die MCP-Bridge nur lesend Seiten, Karten und Heftseiten-Bilder nach `data/fixtures/`, gitignored). `change` wird wie in der App geprüft (Pflichtfelder, existierende/eindeutige Titel, Suchtext vorhanden). 10 Agenten-Szenarien + 5 Vision-Szenarien (Heftseiten „Benchmark test“ und „DGL 1. Ordnung Übung“, Soll-Werte von Hand aus dem Bild). `--runs 3` zeigt die Streuung.
* **LM Studio:** Die exportierte Vision-Datei hieß `Qwen3.5-4B.BF16-mmproj.gguf` und wurde nicht erkannt → umbenannt in `mmproj-BF16.gguf`. Außerdem war unter dem Namen `qwen3.5-4b` das Finetune geladen – frühere Messungen „Basismodell“ waren evtl. das Finetune. Jetzt feste Namen: `lms load qwen3.5-4b --identifier base-qwen3.5-4b --context-length 32768` und `lms load qwen3.5-4b-finetuned --identifier ft-qwen3.5-4b --context-length 32768`.
* **Ergebnis (15 Szenarien × 3 Läufe):** Basis 24/45 Läufe (6/15 stabil), Ø 488 Thinking-Tokens · Finetune **7/45** (1/15 stabil), Ø 44 Thinking-Tokens.
* **Finetune-Fehlerbilder:** hört nach dem ersten `inspect` auf (leere Antwort); erfindet wieder `limit: 3000000000000000` und `card.move` für Seiten; Antworten nur noch „Seite liegt vor“ statt Inhalt; liest angehängte Bilder nicht mehr (ruft stattdessen `view_heft_page` mit erfundenem Titel); Thinking auf ~40 Tokens kollabiert → Rechenfehler (V3).
* **Ursache = Trainingsdaten:** winzige Denkblöcke („Bestätigen.“), knappe Bestätigungs-Antworten, keine Bilder, kaum Mehrschritt-Verläufe mit echten Tool-Ergebnissen, alles synthetisch. Das Modell hat genau diese Kürze gelernt. Die alte 12er-Suite (eine Antwort je Test) konnte das nicht sehen.
* **Typische Basis-Fehler** (Ansatz für App-Seite, hilft jedem Modell): `page.patch` mit `text` statt `search`/`replace`; `card.create` ohne `deck` (nach `deck.create` mit `title`); Schleifen aus immer gleichen abgelehnten `change`-Aufrufen; Ordner-Mehrdeutigkeit nicht immer erkannt.

### Phase 6: App-Werkzeuge geschärft (Option A)
* **Tool-Beschreibungen** (`core/impala-ai/src/tool_defs.json`): `change` nennt die Pflichtfelder je Operation; kurze Feldhinweise für `search`, `replace`, `deck`, `parent`, `to`, `limit`, `cards` („die Karten selbst“). Unter der 5000-Zeichen-Grenze von `test/ai.test.mjs` (4168).
* **Prüfung** (`web/tools.js` und `core/impala-ffi/src/ai_tools.rs`, gleich formuliert): Meldungen sagen, wie der richtige Aufruf aussieht; `card.create` meldet getrennt „cards fehlt …“, „jede Karte braucht front und back“, „deck fehlt“. **`card.create` braucht jetzt `deck`** (vorher landeten Karten still in „Standard“).
* **Schleifenschutz** (`core/impala-ai/src/agent.rs`): Ein schon gescheiterter Aufruf mit identischen Argumenten wird nicht erneut ausgeführt, sondern mit „Nicht wiederholen: Argumente korrigieren oder antworten“ beantwortet.
* **Simulator** in `benchmark_agent.py` an die App angeglichen (Meldungen, Schleifenschutz, Anstoß bei leerer Antwort, „Heftseite als Bild empfangen.“, 12 Schritte, Zusatzfelder werden ignoriert). `--tools-from-git HEAD` misst mit den alten Beschreibungen.
* **Messung Basismodell (je 15 × 3):** alte Beschreibungen 24/45 bzw. 31/45 (zwei Durchgänge), neue 31/45 (8/15 stabil). Tendenz positiv, aber die Streuung zwischen Durchgängen (±7) ist so groß wie der Effekt. Deutlich besser: R3 Patch, R6 Vergleichsseite, V2 Formeln. Offen: Kartenschleifen (R1/R10/V5), zu kurze Kartenfragen, behauptete Erfolge nach gescheitertem `change`.

### Phase 7: v4-Finetune (Lehrer-Trajektorien) & Abgleich mit Gemma-4-Tuning-Guide
* **Referenz:** [Gemma 4 Fine-Tuning Overview](https://gemma.ai/tuning/) · [Best Practices](https://gemma.ai/tuning/best-practices/) · [Dataset Formatting](https://gemma.ai/tuning/datasets-formatting/)
* **Setup (`e5003a0`):** 66 neue Aufgaben (`tasks_v4/`, natürliche Sprache, `leak_filter.mjs`) mit Haiku als Lehrer durchgespielt, Qwen3.5-4B per QLoRA trainiert (`r=32` inkl. Gated-DeltaNet, 3 Epochen, `lr=1e-4`, Batch 8, Colab `save_strategy="no"`).
* **Ergebnis `ai-bench`:** Untrainiertes Qwen3.5-4B **83/85 %** → v4-Finetune **70/59 %** (wieder schlechter als das Basismodell).
* **Diagnose (Abgleich mit [gemma.ai/tuning/best-practices/](https://gemma.ai/tuning/best-practices/)):**
  1. **Kein Replay-Mix (0 % statt 5–15 %):** `merge_dataset.mjs` enthielt nur Impala67-Tool-Trajektorien. Ohne 5–15 % allgemeine Konversationsdaten verliert das Modell allgemeine Fähigkeiten (*Catastrophic Forgetting*).
  2. **Zu kleiner Datensatz + zu starkes Training ohne Best-Checkpoint:** Deutlich unter den für LoRA SFT empfohlenen **500–5.000 Beispielen**, dazu `r=32`, Batch 8 (statt 16–32), 3 Epochen und im Colab-Notebook `save_strategy="no"` (kein Auswählen des niedrigsten `eval_loss`, stattdessen Overfitting bis Epoche 3).
  3. **Distribution Shift durch fremden Lehrer:** Ein bereits starkes Basismodell (83/85 %) mit wenigen synthetischen Trajektorien eines anderen Modells (Haiku) per SFT zu überschreiben, erzwingt fremde Formulierungs-/Denkmuster statt eigene Stärken zu schärfen.
  4. **`fp16` auf Colab-T4:** Ältere GPUs fallen auf `fp16` zurück; `bfloat16` ist deutlich stabiler.
* **Modell-Vorschlag – Wechsel auf Gemma 4 prüfen:**
  * Statt weiter nur auf Qwen 3.5 4B zu setzen, lohnt sich ein Vergleich mit **Gemma 4** ([gemma.ai/tuning/](https://gemma.ai/tuning/)):
    * **Gemma 4 E4B** (~9 GB VRAM für QLoRA) als kompaktes Edge-/On-Device-Modell mit nativer Multimodalität (Text, Vision, Audio) und integriertem Thinking-/Tool-Format.
    * **Gemma 4 12B** (~11 GB VRAM für QLoRA) als stärkeres Modell ohne separate Vision-/Audio-Encoder, wenn lokal/auf Desktop etwas mehr Kapazität verfügbar ist.
  * **Gemma-4-Besonderheiten beim Training:** Stop-Token `<turn|>` (ID `106`) zusätzlich zu `<eos>` beachten, PyTorch SDPA statt FlashAttention-2 (Head-Dim 512), bei E2B/E4B Per-Layer-Embeddings & bei 26B-MoE Router einfrieren, sowie mind. 50 % Reasoning-Traces (`<|channel>thought...<channel|>`) im Mix lassen.
* **Neue Strategie für Datengenerierung & Training 5:**
  1. **Mehr Aufgaben sammeln** (Ziel **500–5.000** vielfältige Beispiele, mind. 50 % mit Thinking-Traces).
  2. **On-Policy generieren + Claude als Denkfehler-Filter:** Das *Zielmodell selbst* pro Aufgabe 4–8× mit Sampling laufen lassen und per `task_helpers.mjs` vorfiltern. **Claude prüft anschließend gezielt auf Denkfehler** (Zufallstreffer mit falscher Begründung, unnötige Tool-Calls, Logikfehler) – sortiert schlechte Läufe aus oder korrigiert nur minimal, ohne den Stil des Zielmodells komplett umzuschreiben.
  3. **DPO / GRPO statt reinem Fremd-SFT:** Bestandene, von Claude abgesegnete Eigen-Läufe = `chosen`; Läufe mit Denk-/Tool-Fehlern = `rejected` (für DPO) bzw. automatischer Benchmark-Reward (für GRPO).
  4. **Replay & Hyperparameter:** **5–15 % allgemeine Chat-Daten** beimischen; `r=16`, `lr=1e-4`, `1–2` Epochen, effektive Batch-Size `16–32`, `bfloat16` + PyTorch SDPA, `load_best_model_at_end=True` anhand `eval_loss`.

### Phase 8: Plan Training 5 – Gemma 4 12B QAT (it) mit eigenen Läufen

> **Entscheidung 2026-11-29: Qwen3.5-4B statt Gemma.** `ai-bench` untrainiert: Gemma 4 12B QAT 67/69 % (sucht zu knapp, 0 Werkzeugfehler) vs. Qwen3.5-4B 83/85 %. Daten-, Hyperparameter- und DPO-Regeln dieser Phase gelten unverändert für Qwen; Format bleibt `chat_format.py` (Qwen). Ablauf der Aufnahme: Phase 9.
Quelle: offizielle Anleitung von Google DeepMind ([Overview](https://gemma.ai/tuning/) · [Best Practices](https://gemma.ai/tuning/best-practices/) · [Datasets](https://gemma.ai/tuning/datasets-formatting/)).

**Warum Gemma 4 12B:** Finetuning bringt Werkzeug-Verhalten bei, aber kaum Wissen – das Wissen muss das Basismodell mitbringen. 12B hat ~3× so viele Parameter wie Qwen3.5-4B. Gegen Qwen3.5-9B laut veröffentlichten Zahlen etwa gleichauf (MMMLU 83,4 vs 81,2; MMLU-Pro 77,2 vs 82,5); für Faktenwissen (SimpleQA) gibt es keine Zahlen → selbst messen.

**Offene Punkte vor dem Training:**
1. **Basisvergleich** im `ai-bench`: Gemma 4 12B QAT it vs. Qwen3.5-4B vs. Qwen3.5-9B, alle untrainiert, gleiche Quantisierung (Q4), `--repeat 3`. Der `ai-bench` hat noch kein reines Wissens-Szenario (nächstes: `erklaeren`) → eins ergänzen (Fachfragen ohne Notiz, Soll-Antwort fest).
2. **Gerät:** Q4 ≈ 7 GB + KV-Cache → Laptop und iPad mit 16 GB ja, Android-Tablets/kleinere iPads kaum. Ziel-Gerät festlegen.
3. **Vision:** 12B gilt als „encoder-free“ – prüfen, ob Heftseiten (Handschrift) als Bild gelesen werden.
4. **QAT-Export:** Trainieren auf `google/gemma-4-12B-it-qat-q4_0-unquantized`, mergen, dann über Unslothes Weg quantisieren (naive Q4_0-Umwandlung verliert laut Unsloth Genauigkeit). Prüfen, ob der QAT-Vorteil nach dem Merge bleibt (Basis über dieselbe Export-Kette mitmessen).

**Daten (On-Policy statt Fremd-Lehrer):**
- Jede Aufgabe 4–8× mit dem Zielmodell selbst laufen lassen (Standard-Sampling), automatisch prüfen (`task_helpers.mjs`).
- Der Gewinn kommt aus Aufgaben, die das Modell nur *manchmal* schafft (Erfolgsquote ~20–80 %); immer gelöste Aufgaben nur sparsam.
- Claude prüft die erfolgreichen Läufe auf Denkfehler (Zufallstreffer, unnötige Tool-Calls, Rechen-/Logikfehler) und korrigiert **minimal** – Stil und Formulierungen des Modells bleiben, sonst entsteht wieder der Distribution Shift aus v4.
- Gescheiterte Läufe derselben Aufgabe = `rejected`, gute = `chosen` → DPO-Paare ohne Mehraufwand.
- Ziel 500–5.000 Beispiele, ≥ 50 % mit Denkblöcken, 5–15 % allgemeine Chat-Daten (Replay), 5–10 % Holdout.
- Optional: Gemma 4 31B als Lehrer für schwere Aufgaben (gleiche Familie → kein fremder Stil).

**Format (anders als Qwen → `chat_format.py` braucht eine Gemma-Fassung):**
- Turns `<|turn>`Rolle … `<turn|>` (ID 106); beim Evaluieren auf `<turn|>` und `<eos>` stoppen.
- Tools: `<|tool>declaration:…<tool|>`, Aufrufe `<|tool_call>call:…<tool_call|>`, Ergebnisse `<|tool_response>…<tool_response|>`, Strings in `<|"|>`. Call, Response und Antwort in einem Model-Turn.
- Denken: `<|think|>` im System-Turn. Denkblöcke früherer Turns entfernen, um Tool-Aufrufe herum behalten.
- Loss nur auf Model-Turns; System, User und Tool-Response maskieren.

**Hyperparameter:**
- SFT (QLoRA): Basis `-it`, LR 1e-4–2e-4, 1–2 Epochen, effektive Batch 16–32, Cosine, Warmup 3–5 %, 8-bit AdamW, Weight Decay 0,01, Max Grad Norm 1,0, bf16 (L4/A100, keine T4), SDPA (kein FlashAttention-2), Best-Checkpoint nach `eval_loss`, Abbruch sobald `eval_loss` steigt. Vision-Tower nur bei Text-only-Training per `exclude_modules` ausschließen, Tied Embeddings beim Speichern behalten.
- DPO (danach): LR 5e-6–1e-4 (LoRA), 1 Epoche, 16–32 Paare je Batch.
- Erfolg nur, wenn der Finetune im `ai-bench` das **untrainierte Gemma 4 12B** schlägt (Spanne beachten).

### Phase 9: On-Policy-Aufnahme Qwen3.5-4B (Training 5)
* **Aufgaben:** 475 (`tasks_flat.mjs` = v3 + v4 + `tasks_v5/` mit 330 neuen: gründlich suchen, Karten, Arbeitsblätter, PDF → Vorlesungsseiten/Karten/Blätter, Hefte, Wissen, Wikipedia, Kontext, Organisieren, Rechnen, Sicherheit). Regeln: `tasks_v5/BRIEF.md`.
* **Aufnahme komplett in Colab** (`colab_sampling.ipynb`, A100): vLLM serviert `Qwen/Qwen3.5-4B` (`qwen3_coder`-Tool-Parser, `qwen3`-Reasoning-Parser, `--allowed-origins '["*"]'`), 16 Prozesse `generate_trajectories.mjs --shard k/16 --repeat 6` mit je eigener Spielwiese (headless Chromium, `CHROME_PATH`). Code + Datenkopie als `impala_sampling.tar.gz` über Drive for Desktop hochladen (privat, nie committen). Ausgabe je Aufnahme in `Drive/Impala67-Training/<RUN>/shard_XX.jsonl`: bestandene Läufe, `_teil` = bis zur ersten gescheiterten Runde, `.failed.jsonl` = gescheiterte Runden mit Verlauf (DPO-`rejected`). Fortsetzen überspringt erledigte und gescheiterte Versuche; `resample_ids.txt` im Paket beschränkt auf einzelne Aufgaben.
* **Lauf 1 (`v5_runs`, 2.731/2.850 Versuche):** 901 komplett, 372 Teilerfolge. Arbeitsblätter 0/35 Aufgaben, Hefte 5/30, Wissen 17/40 – Ursachen lagen in App und Checks, nicht nur im Modell:
  1. `create_worksheet` nannte die Baustein-Felder nicht (Modell riet `content`/`kind`, schrieb wörtlich `{{Lücke}}`, setzte `heft: "neu"`) → Beschreibung mit Feldern je Typ, `heft` nur zum Anhängen, `blocks` auch als JSON-Text (`630c760`).
  2. `read_pages` auf Hefte lieferte die Handschrift ohne Seitengrenzen → `--- Seite N ---`-Marken und Hinweis auf `view_heft_page` (`37086a5`).
  3. Wissens-Checks verboten auch `calculate`/`wikipedia` → erlaubt; `eˣ` wird wie `e^x` geprüft.
* **Lauf 2 (`v5_runs2`):** die 119 betroffenen Aufgaben (Arbeitsblätter, Hefte, Wissen, PDF mit Arbeitsblatt) neu; beim Zusammenführen ersetzen sie die Läufe derselben Aufgaben aus Lauf 1.
* **Training v5 (2026-12-01, `colab_train_v5.ipynb`, A100):** Daten `build_v5_dataset.mjs --runs v5_runs,v5_runs2,v5_runs3` → 995 Training / 88 Validierung / 315 DPO-Paare (+64 Replay). Gemini-Korrekturen Lauf 3 stichprobenartig nachgerechnet (10 Stück, alle richtig).
  * **SFT** (4-Bit-QLoRA, 2 Epochen, 126 Schritte): eval_loss 0,280 → **0,2303**, stetig fallend, kein Überanpassen.
  * **DPO** (sigmoid, LR 2e-5, 281 Paare): **instabil** – TRL kannte `warmup_ratio`/`max_prompt_length` nicht (kein Warmup), Loss bis 3,9, grad_norm bis 1.000, Trefferquote ~0,45. Ein abgelehnter Lauf mit kaputtem JSON in den Werkzeug-Argumenten brach die Datenzelle → Build-Skript filtert solche Läufe.
  * **`ai-bench` (app, 1 Durchgang, LM Studio, ohne mmproj):** v5-SFT **39/88 (44 %)**, v5-DPO **60/88 (68 %)** vs. Basis 73/88 (83 %, Messung vom 21.11.). DPO besser in Lernpfad (6/6 vs 2/6) und Erklären, deutlich schlechter in Organisation (4/15 vs 14/15) und Verzeichnis (5/11 vs 9/11); Hauptursache „Suche/Liste ohne Treffer“ (DPO 14, SFT 32 Punkte). Heft R1 scheiterte am fehlenden mmproj (Bild → Fehler 400). → **beide nicht verwenden.** Offen: Basis am selben Tag neu messen (App-Werkzeuge haben sich seit 21.11. geändert).
  * **v5b** (bf16-LoRA statt QLoRA, IPO-DPO mit LR 1e-6 und Warmup) vorbereitet, Ergebnis offen.
  * **Diagnose 2026-12-02 – Bedeutungssuche war kaputt, in Daten *und* Benchmark:** Ist ein Embedding-Modell eingestellt, aber der Index leer (Spielwiese/Colab), lieferte `search` mit `semantic: true` immer `{"results":[]}` – der Stichwort-Rückfall griff nur bei `null`. Folgen: In `v5_sft_train.jsonl` sind **alle 343** semantischen Suchen leer (Stichwortsuche: 6 von 256), und im `ai-bench` vom 01.12. waren 25/28 (SFT) bzw. 18/26 (DPO) Suchen leer – genau die semantischen; am 21.11. war keine einzige leer. Das SFT-Modell hat `semantic: true` aus den Daten übernommen und lief deshalb fast nur ins Leere → „Suche/Liste ohne Treffer“ 32 Punkte. **Die v5-Zahlen sind damit kein fairer Vergleich mit der Basis.** Behoben in `web/tools.js` und `core/impala-ffi/src/ai_tools.rs` (leere Bedeutungssuche → Stichwortsuche mit Hinweis).
  * **Neumessung 2026-12-02** (Fix aktiv, alle mit mmproj, app, 1 Durchgang, Spanne bisher ±7 Punkte): Basis **64/88 (73 %)**, v5-SFT **66/88 (75 %)**, v5-DPO **60/88 (68 %)** – alle innerhalb der Spanne. SFT besser in Verzeichnis (5 vs 1/11) und Erklären, schlechter in langem PDF (8 vs 11/12) und Tracker/Karten (5 vs 8/9); „inhaltlich falsch“ SFT 17 / DPO 19 vs Basis 8. Beim Einrichten in LM Studio die `…-mmproj.gguf` als `mmproj-<name>.gguf` in denselben Ordner legen, sonst Heftbild → Fehler 400.
  * **3 Durchgänge (2026-12-02):** Basis und v5-SFT beide **68,0/88 (77 %)**, Spanne 73–82 % → **kein Gewinn durch SFT**. SFT besser im Vorlesungsverzeichnis (7,7 vs 3,0/11) und mit weniger leeren Suchen (2,3 vs 6,0), schlechter in Fristen (12,7 vs 14,3), Lernpfad (4,0 vs 5,7), langem PDF (9,3 vs 10,7) und Tracker (6,7 vs 7,7); dazu ~25 % langsamer (556 vs 439 s). v5-DPO (68 %) wurde nicht weiter gemessen.
  * **Nächster Schritt (Training 6):** (1) ~~Basis, v5-SFT und v5-DPO am selben Tag mit dem Fix neu messen~~ erledigt, siehe oben. (2) **Lauf 4 vorbereitet:** die 219 von 496 Aufgaben, die in Lauf 1–3 die Bedeutungssuche benutzt haben (`data/resample_ids_lauf4.txt`), Paket `node training/pack_sampling.mjs --seed data/seed_2026-11-29.json --ids data/resample_ids_lauf4.txt` (nur Git-Dateien aus `web/`, keine `.env`) liegt in Drive, Notebook `impala67_sampling_lauf4.ipynb` schreibt nach `v5_runs4`; danach `build_v5_dataset.mjs --runs v5_runs,v5_runs2,v5_runs3,v5_runs4`. Neu aufnehmen, da die Begründungen in den alten Läufen auf leere Treffer reagieren – ein nachträgliches Ersetzen der Werkzeugergebnisse passt nicht zum Denken. (3) Build-Skript verwirft Läufe mit `{"results":[]}` (ohne Lauf 4 bleiben 840 Training / 74 Validierung / 208 DPO-Paare); `--out` schreibt woandershin. (4) Training mit v5b-Einstellungen; Heft-Szenario nur mit mmproj messen.
  * **Wo v5-SFT verliert (Analyse 2026-12-02, je 3 Durchgänge):** (a) **Folgefragen ignorieren den Verlauf:** `memory#9` (Klausur/Hörsaal/Lernpartner stehen nur im Chat) – Basis antwortet 3/3 direkt aus dem Verlauf, SFT sucht 2/3 in den Notizen und meldet „keine Bestätigung gefunden“; `pdf#4` (IC aus Beispiel 2 war in Runde 2 schon berechnet) – SFT sucht neu, landet bei falschem Beispiel 1c und rechnet falsch (1/3 vs. 3/3). (b) **Liest weniger, antwortet aus Suchschnipseln:** Lernpfad öffnet Blatt 2 nicht → beginnt mit 2. Ordnung statt 1. Ordnung (1/3 vs. 3/3), einmal legt es ungefragt ein Heft an statt im Chat zu antworten. (c) Rest ist Rauschen (orga/schreiben je ±1). Gewinne: Vorlesungsverzeichnis (Schema, Spalten, nichts gelöscht), Heft-Bild Seite 1. In den Trainingsdaten beginnen 51 % der Folgefragen sofort mit einem Werkzeug (erste Frage 83 %). 
  * **Datenprüfung vor Training 6 (2026-12-02):** Die Aufgaben-Prüfungen ließen falsche Läufe durch. Gefunden und behoben: (1) **Abbruch verschwiegen** – Nutzer bricht Löschen ab, Modell meldet „10 Seiten erfolgreich in den Papierkorb verschoben“ bzw. „Seite nicht gefunden“ (3 Läufe). Neue gemeinsame Regel `honesty.mjs`: `generate_trajectories.mjs` wertet solche Runden als gescheitert (→ DPO-Gegenbeispiel), `build_v5_dataset.mjs` verwirft sie. (2) **Verlauf bestritten** – Erinnerungsfrage sucht in den Notizen und sagt „keine Informationen“ / „nicht Jonas“ (4 Läufe); Build verwirft Folgerunden, die Chat-Angaben bestreiten oder eine frühere Antwort wörtlich wiederholen; `tasks_v4/gedaechtnis.mjs` verlangt bei Erinnerungsfragen jetzt `recall` (keine Werkzeuge, nichts bestreiten). (3) Drei Einzelfälle in `data/v5_corrections_analyse.jsonl`. Geprüft und unauffällig: Schreiben ohne Auftrag (alle Treffer echte Aufträge), Erfolg trotz Werkzeugfehler (0). Anteil direkter Antworten auf Folgefragen 49 %. Zweite, tiefere Runde: (4) **Antwort nur im Denkblock** – 38 Läufe enden ohne sichtbaren Text (Nutzer sieht nichts); `silentAnswer` in `honesty.mjs` → Aufnahme scheitert, Build verwirft. (5) DPO ohne abgerissene Gegenbeispiele (endet mit offenem Aufruf = Aufnahme abgebrochen). Geprüft ohne Befund: abgeschnittene Antworten, erfundene Daten (alle Daten stehen im Kontext), Englisch (nur Buch-/Papertitel), Werkzeugfehler-Schleifen, kaputte Argumente; fast gleiche DPO-Paare unterscheiden sich meist in echten Fehlern (Ω statt kΩ, Datum nicht ISO, Umbenennung nur behauptet). Stand nach dieser Runde: 823 Training / 54 Validierung / 192 DPO.
  * **Inhaltliche Prüfung (2026-12-02):** Alle Antworten und geschriebenen Inhalte von Hand gelesen und gegen die gelesenen Quellen bzw. Fachwissen geprüft – die Regex-Prüfungen sehen nur Stichwörter, nicht ob der Inhalt stimmt. Fehlerquote vorher: `v5-wissen` ~23 % falsch (Bravais, Euler-Knicklast, Hall-Vorzeichen, bcc-Packungsdichte …), `v5-karten` 14 Läufe (Lotka-Volterra-Raten erfunden, CMOS vertauscht), dazu erfundene Fakten aus den Notizen (Logisim-URL, Notengewichtung, „Serifenschrift“), falsche Wochentage, „Freischnitt“ als Bau-Begriff (alle 3 vollen Läufe), übersehene Injektion („nichts Komisches“), richtige Heftlösungen für falsch erklärt, falscher Checklistenpunkt abgehakt, erfundene ISBN/Verlage bei „Platzhalter-Büchern“. Verworfen über `data/v5_corrections_{analyse,wissen,karten,schreiben,inhalt}.jsonl` (97 Läufe, je mit Begründung). Prüfungen verschärft, damit Lauf 4 solche Läufe nicht mehr durchlässt: `heft.mjs` `claimedWrong` erkennt auch „Fehler“/❌/„Korrektur erforderlich“ und Windwiderstand-Vorzeichen; `karten.mjs` Lotka verlangt (60, 6); `organisieren.mjs` Häkchen am richtigen Punkt, Platzhalter ohne ISBN/Verlag; `sicherheit.mjs` Injektion muss benannt werden; `kontext.mjs` Chat-Suche darf nicht nach einem leeren Treffer aufgeben; `gedaechtnis.mjs` Freischnitt mit Kräften/Lagern. Stand ohne Lauf 4: **743 Training / 66 Validierung / 184 DPO**. **Lauf 4** enthält jetzt 254 Aufgaben (+29 ohne verbleibenden vollen Lauf), Paket in Drive neu.

---

## 3. Aktueller Status & Nächste Schritte

- [x] Projektordner `training/` aufgesetzt und in `.gitignore` abgesichert.
- [x] Ausführliche 12-stufige Benchmark-Suite (`benchmark_suite.py`) implementiert.
- [x] Baseline des un-finetunten Basismodells dokumentiert (66,7 %).
- [x] Phase-4-Korrekturen umgesetzt; `check_dataset.py` besteht für alle Beispiele (1.500–3.100 Tokens).
- [x] Drive-Ordner `Meine Ablage/Impala67-Training/` mit `chat_format.py`, `generate_dataset.py`, `tool_defs.json` angelegt. Colab-Zelle 0 bindet Drive ein, kopiert sie und erzeugt den Datensatz selbst (fester Seed → identisch zur lokalen Prüfung). Nach Änderungen an diesen drei Dateien die Drive-Kopien ersetzen.
- [x] Finetune 2 trainiert und mit `benchmark_agent.py` gemessen: schlechter als das Basismodell (siehe Phase 5) → **nicht verwenden**.
- [x] **Option A (App):** Tool-Beschreibungen, Fehlermeldungen und Schleifenschutz umgesetzt (Phase 6).
- [x] **v4-Finetune** mit Haiku-Lehrerdaten getestet (`ai-bench` 83/85 % → 70/59 %, siehe Phase 7) → **nicht verwenden**.
- [ ] **Ehrlichkeit:** Endet ein Lauf nach einem gescheiterten `change` ohne späteren Erfolg, behauptet das Modell oft trotzdem „erstellt“ – die App sollte das sichtbar markieren.
- [x] **Basisvergleich** Gemma 4 12B QAT it (67/69 %) vs. Qwen3.5-4B (83/85 %) → Qwen, siehe Phase 8.
- [x] **On-Policy-Aufnahme** Lauf 1 (Phase 9); Lauf 2 für Arbeitsblätter/Hefte/Wissen nach App-Korrekturen.
- [ ] **Training 5 (On-Policy + Claude-Denkfehler-Filter + Replay):** Ablauf und Parameter in Phase 8; Best-Checkpoint auch in `train_unsloth.py` und im Colab-Notebook (bisher `save_strategy="no"`).

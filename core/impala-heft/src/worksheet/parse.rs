use serde_json::Value;

use super::types::{
    Block, BoxHeight, CheckItem, ClozePart, CodeLine, ColItem, MatrixCell, MatrixRow, Pair,
    Palette, WorksheetSpec, WritePaper, eq_any_ci,
};

// ---------------------------------------------------------------------------
// Parsing & Normalisierung

fn str_ref<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().filter_map(|k| v.get(*k).and_then(Value::as_str)).map(str::trim).find(|t| !t.is_empty())
}

fn str_field(v: &Value, keys: &[&str]) -> String {
    str_ref(v, keys).unwrap_or("").to_owned()
}

fn opt_field(v: &Value, keys: &[&str]) -> Option<String> {
    str_ref(v, keys).map(str::to_owned)
}

fn points_of(v: &Value, fallback: u32) -> u32 {
    v.get("points")
        .or_else(|| v.get("punkte"))
        .and_then(|p| p.as_u64().or_else(|| p.as_f64().map(|f| f.round().max(0.0) as u64)))
        .map_or(fallback, |p| p.min(100) as u32)
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

fn deterministic_shuffle_in_place<T>(items: &mut [T], seed_str: &str) {
    let n = items.len();
    if n <= 1 {
        return;
    }
    let mut state = fnv1a(seed_str.as_bytes());
    for i in (1..n).rev() {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let j = ((state >> 33) as usize) % (i + 1);
        items.swap(i, j);
    }
    // Falls zwei Elemente existieren und zufällig die Originalreihenfolge bleibt, einmal rotieren.
    if n == 2 && state & 1 == 0 {
        items.swap(0, 1);
    }
}

/// Ende der Lücke: das erste `}}`, vor dem alle Klammern einer Formel geschlossen sind (`{{$e^{x}$}}`, `{{x^{2}}}`).
fn cloze_end(after: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (i, b) in after.bytes().enumerate() {
        match b {
            b'{' => depth += 1,
            b'}' if depth > 0 => depth -= 1,
            b'}' if after[i + 1..].starts_with('}') => return Some(i),
            _ => {}
        }
    }
    after.find("}}")
}

pub(super) fn parse_cloze(raw: &str) -> (Vec<ClozePart>, Vec<String>) {
    let mut parts = Vec::new();
    let mut blanks = Vec::new();
    let mut rest = raw;
    while let Some(start) = rest.find("{{") {
        if start > 0 {
            parts.push(ClozePart::Text(rest[..start].to_owned()));
        }
        let after = &rest[start + 2..];
        let Some(end) = cloze_end(after) else {
            parts.push(ClozePart::Text(rest[start..].to_owned()));
            return (parts, blanks);
        };
        let word = after[..end].trim();
        if !word.is_empty() {
            blanks.push(word.to_owned());
            parts.push(ClozePart::Blank(blanks.len()));
        }
        rest = &after[end + 2..];
    }
    if !rest.is_empty() {
        parts.push(ClozePart::Text(rest.to_owned()));
    }
    (parts, blanks)
}

fn parse_col_items(b: &Value, key: &str) -> Vec<ColItem> {
    b.get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|it| {
                    let name = str_field(it, &["name", "title", "label"]);
                    let body = str_field(it, &["body", "text", "value"]);
                    (!name.is_empty() || !body.is_empty()).then_some(ColItem { name, body })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_block(
    b: &Value,
    idx: usize,
    sheet_title: &str,
    task_nr: &mut usize,
    total_points: &mut u32,
) -> Result<Block, String> {
    let kind = str_ref(b, &["type", "kind", "typ"]).unwrap_or("");
    let pos = idx + 1;

    if eq_any_ci(kind, &["merksatz", "info", "info_box", "hinweis"]) {
        let text = str_field(b, &["text", "content", "body", "inhalt"]);
        if text.is_empty() {
            return Err(format!("create_worksheet: Baustein {pos} (merksatz) braucht text."));
        }
        let label = opt_field(b, &["label", "title", "titel"]).unwrap_or_else(|| "Merksatz".into());
        return Ok(Block::Merksatz { label, text });
    }

    if eq_any_ci(kind, &["rechenbox", "calc", "aufgabe", "open"]) {
        let prompt = str_field(b, &["prompt", "text", "question", "aufgabe"]);
        if prompt.is_empty() {
            return Err(format!("create_worksheet: Baustein {pos} (rechenbox) braucht prompt."));
        }
        *task_nr += 1;
        let nr = *task_nr;
        let points = points_of(b, 4);
        *total_points += points;
        return Ok(Block::Rechenbox {
            nr,
            title: opt_field(b, &["title", "titel"]).unwrap_or_else(|| format!("Aufgabe {nr}")),
            prompt,
            points,
            paper: WritePaper::parse(str_ref(b, &["paper", "papier"]).unwrap_or("")),
            height: BoxHeight::parse(str_ref(b, &["height", "size", "hoehe"]).unwrap_or("")),
            hint: opt_field(b, &["hint", "tipp", "hinweis"]),
            solution: opt_field(b, &["solution", "loesung", "answer"]),
        });
    }

    if eq_any_ci(kind, &["lueckentext", "cloze"]) {
        let Some(text) = str_ref(b, &["text", "content", "prompt"]) else {
            return Err(format!("create_worksheet: Baustein {pos} (lueckentext) braucht text mit {{{{Lücken}}}}."));
        };
        let (parts, blanks) = parse_cloze(text);
        if blanks.is_empty() {
            return Err(format!("create_worksheet: Baustein {pos} (lueckentext) enthält keine {{{{Lücke}}}}."));
        }
        *task_nr += 1;
        let wordbank = if b.get("wordbank").and_then(Value::as_bool).unwrap_or(true) {
            let mut wb = blanks.clone();
            deterministic_shuffle_in_place(&mut wb, &format!("{sheet_title}:cloze:{idx}"));
            wb
        } else {
            Vec::new()
        };
        let points = points_of(b, blanks.len() as u32);
        *total_points += points;
        return Ok(Block::Lueckentext {
            nr: *task_nr,
            title: opt_field(b, &["title", "titel"]).unwrap_or_else(|| "Lückentext".into()),
            parts,
            blanks,
            wordbank,
            points,
        });
    }

    if eq_any_ci(kind, &["zuordnung", "matching"]) {
        let raw_pairs = b
            .get("pairs")
            .or_else(|| b.get("paare"))
            .and_then(Value::as_array)
            .ok_or_else(|| format!("create_worksheet: Baustein {pos} (zuordnung) braucht pairs."))?;
        let pairs: Vec<Pair> = raw_pairs
            .iter()
            .filter_map(|p| {
                let left = str_ref(p, &["left", "links", "term"])?;
                let right = str_ref(p, &["right", "rechts", "desc", "definition"])?;
                Some(Pair { left: left.to_owned(), right: right.to_owned() })
            })
            .collect();
        if pairs.is_empty() {
            return Err(format!("create_worksheet: Baustein {pos} (zuordnung) hat keine gültigen Paare."));
        }
        *task_nr += 1;
        let mut right_texts: Vec<String> = pairs.iter().map(|p| p.right.clone()).collect();
        deterministic_shuffle_in_place(&mut right_texts, &format!("{sheet_title}:match:{idx}"));
        let shuffled_right: Vec<(char, String)> =
            right_texts.into_iter().enumerate().map(|(i, r)| (char::from(b'A' + (i as u8 % 26)), r)).collect();
        let answers: Vec<(String, char)> = pairs
            .iter()
            .map(|p| {
                let ch = shuffled_right.iter().find(|(_, text)| text == &p.right).map_or('?', |(c, _)| *c);
                (p.left.clone(), ch)
            })
            .collect();
        let points = points_of(b, pairs.len() as u32);
        *total_points += points;
        return Ok(Block::Zuordnung {
            nr: *task_nr,
            title: opt_field(b, &["title", "titel"]).unwrap_or_else(|| "Zuordnung".into()),
            pairs,
            shuffled_right,
            answers,
            points,
        });
    }

    if eq_any_ci(kind, &["fehlersuche", "find_error", "error"]) {
        let raw_lines = b
            .get("lines")
            .or_else(|| b.get("zeilen"))
            .and_then(Value::as_array)
            .ok_or_else(|| format!("create_worksheet: Baustein {pos} (fehlersuche) braucht lines."))?;
        let lines: Vec<CodeLine> = raw_lines
            .iter()
            .map(|l| {
                if let Some(s) = l.as_str() {
                    CodeLine { code: s.to_owned(), error: None }
                } else {
                    let code = l.get("code").or_else(|| l.get("text")).and_then(Value::as_str).unwrap_or("").to_owned();
                    CodeLine { code, error: opt_field(l, &["error", "err", "fehler"]) }
                }
            })
            .collect();
        if lines.is_empty() {
            return Err(format!("create_worksheet: Baustein {pos} (fehlersuche) darf keine leeren lines haben."));
        }
        *task_nr += 1;
        let err_count = lines.iter().filter(|l| l.error.is_some()).count().max(1) as u32;
        let points = points_of(b, err_count * 2);
        *total_points += points;
        return Ok(Block::Fehlersuche {
            nr: *task_nr,
            title: opt_field(b, &["title", "titel"]).unwrap_or_else(|| "Fehler-Suche".into()),
            intro: opt_field(b, &["intro", "prompt", "text"]),
            lines,
            points,
        });
    }

    if eq_any_ci(kind, &["matrix", "table", "tabelle"]) {
        let mut headers: Vec<String> = b
            .get("headers")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(|s| s.trim().to_owned()).collect())
            .unwrap_or_default();
        let raw_rows = b
            .get("rows")
            .or_else(|| b.get("zeilen"))
            .and_then(Value::as_array)
            .ok_or_else(|| format!("create_worksheet: Baustein {pos} (matrix) braucht rows."))?;
        let mut rows = Vec::with_capacity(raw_rows.len());
        let mut blanks_count = 0u32;
        for r in raw_rows {
            let label = str_field(r, &["label", "title", "name"]);
            let raw_cells = r.get("cells").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
            let mut cells = Vec::with_capacity(raw_cells.len());
            for c in raw_cells {
                if let Some(s) = c.as_str() {
                    blanks_count += 1;
                    cells.push(MatrixCell { value: s.to_owned(), given: false });
                } else {
                    let value = str_field(c, &["value", "val", "text"]);
                    let given = c.get("given").and_then(Value::as_bool).unwrap_or(false);
                    if !given {
                        blanks_count += 1;
                    }
                    cells.push(MatrixCell { value, given });
                }
            }
            rows.push(MatrixRow { label, cells });
        }
        // Fehlt die Kopfzelle über der Zeilenbeschriftung, leere voranstellen (sonst verrutschen die Spalten).
        let max_cells = rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
        if !headers.is_empty() && headers.len() == max_cells {
            headers.insert(0, String::new());
        }
        if rows.is_empty() {
            return Err(format!("create_worksheet: Baustein {pos} (matrix) braucht mindestens eine Zeile."));
        }
        *task_nr += 1;
        let points = points_of(b, blanks_count.max(2));
        *total_points += points;
        return Ok(Block::Matrix {
            nr: *task_nr,
            title: opt_field(b, &["title", "titel"]).unwrap_or_else(|| "Vergleichs-Matrix".into()),
            headers,
            rows,
            points,
        });
    }

    if eq_any_ci(kind, &["two_col", "spalten", "kompakt"]) {
        let left = parse_col_items(b, "left");
        let right = parse_col_items(b, "right");
        if left.is_empty() && right.is_empty() {
            return Err(format!("create_worksheet: Baustein {pos} (two_col) braucht left/right Einträge."));
        }
        return Ok(Block::TwoCol {
            left_title: opt_field(b, &["left_title"]).unwrap_or_else(|| "Kernwissen".into()),
            left,
            right_title: opt_field(b, &["right_title"]).unwrap_or_else(|| "Typische Fallen".into()),
            right,
        });
    }

    if eq_any_ci(kind, &["kurzcheck", "check", "quiz"]) {
        let raw_items = b
            .get("items")
            .or_else(|| b.get("fragen"))
            .and_then(Value::as_array)
            .ok_or_else(|| format!("create_worksheet: Baustein {pos} (kurzcheck) braucht items."))?;
        let items: Vec<CheckItem> = raw_items
            .iter()
            .filter_map(|it| {
                if let Some(s) = it.as_str() {
                    let t = s.trim();
                    (!t.is_empty()).then(|| CheckItem { q: t.to_owned(), a: None })
                } else {
                    let q = str_ref(it, &["q", "question", "frage", "text"])?;
                    Some(CheckItem { q: q.to_owned(), a: opt_field(it, &["a", "answer", "antwort", "solution"]) })
                }
            })
            .collect();
        if items.is_empty() {
            return Err(format!("create_worksheet: Baustein {pos} (kurzcheck) hat keine gültigen items."));
        }
        *task_nr += 1;
        let points = points_of(b, items.len() as u32);
        *total_points += points;
        return Ok(Block::Kurzcheck {
            nr: *task_nr,
            title: opt_field(b, &["title", "titel"]).unwrap_or_else(|| "Schnell-Check (Wahr / Falsch)".into()),
            items,
            points,
        });
    }

    let other = kind.to_ascii_lowercase();
    Err(format!(
        "create_worksheet: unbekannter Baustein-Typ „{other}“ (erlaubt: merksatz, rechenbox, lueckentext, zuordnung, fehlersuche, matrix, two_col, kurzcheck)."
    ))
}

pub fn parse_worksheet(input: &Value) -> Result<WorksheetSpec, String> {
    let title = str_field(input, &["title", "titel"]);
    if title.is_empty() {
        return Err("create_worksheet: title fehlt.".into());
    }
    // Kleine Modelle schicken die Liste manchmal als JSON-Text statt als Array.
    let given = input.get("blocks").or_else(|| input.get("bausteine"));
    let from_text = given.and_then(Value::as_str).and_then(|s| serde_json::from_str::<Value>(s).ok());
    let raw_blocks = from_text
        .as_ref()
        .or(given)
        .and_then(Value::as_array)
        .ok_or_else(|| "create_worksheet: blocks muss eine Liste von Baustein-Objekten sein.".to_owned())?;
    if raw_blocks.is_empty() {
        return Err("create_worksheet: blocks darf nicht leer sein.".into());
    }

    let subject = opt_field(input, &["subject", "fach"]).unwrap_or_else(|| "Lernblatt".into());
    let badge = opt_field(input, &["badge"]).unwrap_or_else(|| "Arbeitsblatt".into());
    let duration = opt_field(input, &["duration", "dauer"]).unwrap_or_else(|| "20 Min".into());
    let palette = Palette::from_name(str_ref(input, &["accent", "color", "farbe"]).unwrap_or(""));
    let include_solutions = input.get("include_solutions").and_then(Value::as_bool).unwrap_or(false);

    let mut blocks = Vec::with_capacity(raw_blocks.len());
    let mut task_nr = 0usize;
    let mut total_points = 0u32;
    for (idx, b) in raw_blocks.iter().enumerate() {
        blocks.push(parse_block(b, idx, &title, &mut task_nr, &mut total_points)?);
    }

    Ok(WorksheetSpec { title, subject, badge, duration, palette, include_solutions, total_points, blocks })
}

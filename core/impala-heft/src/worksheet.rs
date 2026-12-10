//! Arbeitsblatt-Vorlagen: validiert das Baustein-JSON, bricht auf DIN-A4-Seiten
//! (`1000 × 1414`) um und erzeugt je Seite ein eigenständiges SVG sowie den zugehörigen
//! Klartext (`ocr_text`) für Suche und KI.

use std::borrow::Cow;
use std::fmt::Write as _;

use serde_json::{Value, json};

use crate::doc::{PAGE_H, PAGE_W};

const PAPER_BG: &str = "#fcfbf8";
const INK_DARK: &str = "#18181b";
const INK_MUTED: &str = "#52525b";
const BORDER_COLOR: &str = "#d4d4d8";
const SOFT_BG: &str = "#f4f4f0";
const FONT_SANS: &str =
    "ui-sans-serif, system-ui, -apple-system, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif";
const FONT_MONO: &str = "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace";

const MARGIN_X: f64 = 64.0;
const CONTENT_W: f64 = PAGE_W - 2.0 * MARGIN_X;
const FOOTER_Y: f64 = PAGE_H - 42.0;
const MAX_Y: f64 = FOOTER_Y - 24.0;
const BLOCK_GAP: f64 = 24.0;
const BODY_FONT: f64 = 16.5;
const BODY_LH: f64 = 24.0;
const INDENT_X: f64 = MARGIN_X + 36.0;
const INDENT_W: f64 = CONTENT_W - 36.0;

fn eq_any_ci(s: &str, opts: &[&str]) -> bool {
    opts.iter().any(|o| s.eq_ignore_ascii_case(o))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub primary: &'static str,
    pub soft: &'static str,
    pub badge_text: &'static str,
}

impl Palette {
    pub fn from_name(name: &str) -> Self {
        let s = name.trim();
        if eq_any_ci(s, &["teal", "green", "gruen"]) {
            Self { primary: "#0d9488", soft: "#f0fdfa", badge_text: "#115e59" }
        } else if eq_any_ci(s, &["amber", "orange", "yellow"]) {
            Self { primary: "#d97706", soft: "#fffbeb", badge_text: "#92400e" }
        } else if eq_any_ci(s, &["purple", "violet", "lila"]) {
            Self { primary: "#7c3aed", soft: "#f5f3ff", badge_text: "#5b21b6" }
        } else if eq_any_ci(s, &["rose", "red", "rot"]) {
            Self { primary: "#e11d48", soft: "#fff1f2", badge_text: "#9f1239" }
        } else {
            Self { primary: "#2563eb", soft: "#eff6ff", badge_text: "#1e40af" }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WritePaper {
    Grid,
    Lined,
    Dots,
    Blank,
}

impl WritePaper {
    fn parse(s: &str) -> Self {
        let s = s.trim();
        if eq_any_ci(s, &["lined", "liniert"]) {
            Self::Lined
        } else if eq_any_ci(s, &["dots", "punkte"]) {
            Self::Dots
        } else if eq_any_ci(s, &["blank", "blanko", "leer"]) {
            Self::Blank
        } else {
            Self::Grid
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxHeight {
    Sm,
    Md,
    Lg,
}

impl BoxHeight {
    fn parse(s: &str) -> Self {
        let s = s.trim();
        if eq_any_ci(s, &["sm", "s", "klein"]) {
            Self::Sm
        } else if eq_any_ci(s, &["lg", "l", "gross", "groß"]) {
            Self::Lg
        } else {
            Self::Md
        }
    }

    fn px(self) -> f64 {
        match self {
            Self::Sm => 116.0,
            Self::Md => 204.0,
            Self::Lg => 312.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Pair {
    pub left: String,
    pub right: String,
}

#[derive(Debug, Clone)]
pub struct CodeLine {
    pub code: String,
    pub error: Option<String>,
}

impl CodeLine {
    /// Zeilen mit `$…$` sind Formeln und werden wie Fließtext gesetzt; sonst bleibt der Code wörtlich.
    fn has_math(&self) -> bool {
        self.code.contains('$')
    }
}

#[derive(Debug, Clone)]
pub struct MatrixCell {
    pub value: String,
    pub given: bool,
}

#[derive(Debug, Clone)]
pub struct MatrixRow {
    pub label: String,
    pub cells: Vec<MatrixCell>,
}

#[derive(Debug, Clone)]
pub struct ColItem {
    pub name: String,
    pub body: String,
}

#[derive(Debug, Clone)]
pub struct CheckItem {
    pub q: String,
    pub a: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Block {
    Merksatz {
        label: String,
        text: String,
    },
    Rechenbox {
        nr: usize,
        title: String,
        prompt: String,
        points: u32,
        paper: WritePaper,
        height: BoxHeight,
        hint: Option<String>,
        solution: Option<String>,
    },
    Lueckentext {
        nr: usize,
        title: String,
        parts: Vec<ClozePart>,
        blanks: Vec<String>,
        wordbank: Vec<String>,
        points: u32,
    },
    Zuordnung {
        nr: usize,
        title: String,
        pairs: Vec<Pair>,
        shuffled_right: Vec<(char, String)>,
        answers: Vec<(String, char)>,
        points: u32,
    },
    Fehlersuche {
        nr: usize,
        title: String,
        intro: Option<String>,
        lines: Vec<CodeLine>,
        points: u32,
    },
    Matrix {
        nr: usize,
        title: String,
        headers: Vec<String>,
        rows: Vec<MatrixRow>,
        points: u32,
    },
    TwoCol {
        left_title: String,
        left: Vec<ColItem>,
        right_title: String,
        right: Vec<ColItem>,
    },
    Kurzcheck {
        nr: usize,
        title: String,
        items: Vec<CheckItem>,
        points: u32,
    },
}

#[derive(Debug, Clone)]
pub enum ClozePart {
    Text(String),
    Blank(usize),
}

#[derive(Debug, Clone)]
pub struct WorksheetSpec {
    pub title: String,
    pub subject: String,
    pub badge: String,
    pub duration: String,
    pub palette: Palette,
    pub include_solutions: bool,
    pub total_points: u32,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorksheetPage {
    pub svg: String,
    pub ocr_text: String,
    pub is_solution: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorksheetOutput {
    pub title: String,
    pub subject: String,
    pub total_points: u32,
    pub pages: Vec<WorksheetPage>,
}

impl WorksheetOutput {
    pub fn to_json(&self) -> Value {
        let pages: Vec<Value> = self
            .pages
            .iter()
            .map(|p| json!({ "svg": p.svg, "ocrText": p.ocr_text, "isSolution": p.is_solution }))
            .collect();
        json!({
            "title": self.title,
            "subject": self.subject,
            "totalPoints": self.total_points,
            "pages": pages,
        })
    }
}

// ---------------------------------------------------------------------------
// Parsing & Normalisierung

fn str_ref<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .filter_map(|k| v.get(*k).and_then(Value::as_str))
        .map(str::trim)
        .find(|t| !t.is_empty())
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
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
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

fn parse_cloze(raw: &str) -> (Vec<ClozePart>, Vec<String>) {
    let mut parts = Vec::new();
    let mut blanks = Vec::new();
    let mut rest = raw;
    while let Some(start) = rest.find("{{") {
        if start > 0 {
            parts.push(ClozePart::Text(rest[..start].to_owned()));
        }
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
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
            return Err(format!(
                "create_worksheet: Baustein {pos} (lueckentext) braucht text mit {{{{Lücken}}}}."
            ));
        };
        let (parts, blanks) = parse_cloze(text);
        if blanks.is_empty() {
            return Err(format!(
                "create_worksheet: Baustein {pos} (lueckentext) enthält keine {{{{Lücke}}}}."
            ));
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
            return Err(format!(
                "create_worksheet: Baustein {pos} (zuordnung) hat keine gültigen Paare."
            ));
        }
        *task_nr += 1;
        let mut right_texts: Vec<String> = pairs.iter().map(|p| p.right.clone()).collect();
        deterministic_shuffle_in_place(&mut right_texts, &format!("{sheet_title}:match:{idx}"));
        let shuffled_right: Vec<(char, String)> = right_texts
            .into_iter()
            .enumerate()
            .map(|(i, r)| (char::from(b'A' + (i as u8 % 26)), r))
            .collect();
        let answers: Vec<(String, char)> = pairs
            .iter()
            .map(|p| {
                let ch = shuffled_right
                    .iter()
                    .find(|(_, text)| text == &p.right)
                    .map_or('?', |(c, _)| *c);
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
            .ok_or_else(|| {
                format!("create_worksheet: Baustein {pos} (fehlersuche) braucht lines.")
            })?;
        let lines: Vec<CodeLine> = raw_lines
            .iter()
            .map(|l| {
                if let Some(s) = l.as_str() {
                    CodeLine { code: s.to_owned(), error: None }
                } else {
                    let code = l
                        .get("code")
                        .or_else(|| l.get("text"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    CodeLine { code, error: opt_field(l, &["error", "err", "fehler"]) }
                }
            })
            .collect();
        if lines.is_empty() {
            return Err(format!(
                "create_worksheet: Baustein {pos} (fehlersuche) darf keine leeren lines haben."
            ));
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
            return Err(format!(
                "create_worksheet: Baustein {pos} (matrix) braucht mindestens eine Zeile."
            ));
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
            return Err(format!(
                "create_worksheet: Baustein {pos} (two_col) braucht left/right Einträge."
            ));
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
                    Some(CheckItem {
                        q: q.to_owned(),
                        a: opt_field(it, &["a", "answer", "antwort", "solution"]),
                    })
                }
            })
            .collect();
        if items.is_empty() {
            return Err(format!(
                "create_worksheet: Baustein {pos} (kurzcheck) hat keine gültigen items."
            ));
        }
        *task_nr += 1;
        let points = points_of(b, items.len() as u32);
        *total_points += points;
        return Ok(Block::Kurzcheck {
            nr: *task_nr,
            title: opt_field(b, &["title", "titel"])
                .unwrap_or_else(|| "Schnell-Check (Wahr / Falsch)".into()),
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
    let from_text =
        given.and_then(Value::as_str).and_then(|s| serde_json::from_str::<Value>(s).ok());
    let raw_blocks = from_text
        .as_ref()
        .or(given)
        .and_then(Value::as_array)
        .ok_or_else(|| {
            "create_worksheet: blocks muss eine Liste von Baustein-Objekten sein.".to_owned()
        })?;
    if raw_blocks.is_empty() {
        return Err("create_worksheet: blocks darf nicht leer sein.".into());
    }

    let subject = opt_field(input, &["subject", "fach"]).unwrap_or_else(|| "Lernblatt".into());
    let badge = opt_field(input, &["badge"]).unwrap_or_else(|| "Arbeitsblatt".into());
    let duration = opt_field(input, &["duration", "dauer"]).unwrap_or_else(|| "20 Min".into());
    let palette = Palette::from_name(str_ref(input, &["accent", "color", "farbe"]).unwrap_or(""));
    let include_solutions =
        input.get("include_solutions").and_then(Value::as_bool).unwrap_or(false);

    let mut blocks = Vec::with_capacity(raw_blocks.len());
    let mut task_nr = 0usize;
    let mut total_points = 0u32;
    for (idx, b) in raw_blocks.iter().enumerate() {
        blocks.push(parse_block(b, idx, &title, &mut task_nr, &mut total_points)?);
    }

    Ok(WorksheetSpec {
        title,
        subject,
        badge,
        duration,
        palette,
        include_solutions,
        total_points,
        blocks,
    })
}

// ---------------------------------------------------------------------------
// LaTeX-Bereinigung & Textumbruch

fn take_braced(s: &str) -> Option<(&str, &str)> {
    let mut depth = 1usize;
    for (idx, b) in s.bytes().enumerate() {
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&s[..idx], &s[idx + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

fn ascii_cmd_len(s: &str) -> usize {
    s.bytes().take_while(u8::is_ascii_alphabetic).count()
}

fn is_style_wrapper(name: &str) -> bool {
    matches!(
        name,
        "text"
            | "textrm"
            | "textit"
            | "textbf"
            | "texttt"
            | "textsf"
            | "emph"
            | "mathrm"
            | "mathbf"
            | "mathit"
            | "mathsf"
            | "mathtt"
            | "mathcal"
            | "mathfrak"
            | "mathscr"
            | "boldsymbol"
            | "bm"
            | "operatorname"
            | "underline"
            | "boxed"
            | "phantom"
    )
}

fn map_mathbb_char(ch: char) -> char {
    match ch {
        'R' => 'ℝ',
        'N' => 'ℕ',
        'Z' => 'ℤ',
        'Q' => 'ℚ',
        'C' => 'ℂ',
        'K' => '𝕂',
        'E' => '𝔼',
        'P' => 'ℙ',
        'H' => 'ℍ',
        'F' => '𝔽',
        '1' => '𝟙',
        other => other,
    }
}

/// Entpackt Stil-Hüllen (`\text{…}`, `\mathrm{…}`, …) sowie `\mathbb{…}` in einem Durchlauf.
fn expand_style_and_mathbb(input: &str) -> Cow<'_, str> {
    let mut out: Option<String> = None;
    let mut rest = input;
    let mut consumed = 0usize;

    while let Some(pos) = rest.find('\\') {
        let after = &rest[pos + 1..];
        let name_len = ascii_cmd_len(after);
        let name = &after[..name_len];
        let tail = &after[name_len..];

        if name == "mathbb"
            && let Some(a) = tail.strip_prefix('{')
            && let Some((inner, r)) = take_braced(a)
        {
            let buf = out.get_or_insert_with(|| {
                let mut s = String::with_capacity(input.len());
                s.push_str(&input[..consumed]);
                s
            });
            buf.push_str(&rest[..pos]);
            let expanded = expand_style_and_mathbb(inner);
            buf.extend(expanded.chars().map(map_mathbb_char));
            consumed = input.len() - r.len();
            rest = r;
            continue;
        }

        let after_open = if name == "operatorname" {
            tail.strip_prefix("*{").or_else(|| tail.strip_prefix('{'))
        } else if is_style_wrapper(name) {
            tail.strip_prefix('{')
        } else {
            None
        };

        if let Some(a) = after_open
            && let Some((inner, r)) = take_braced(a)
        {
            let buf = out.get_or_insert_with(|| {
                let mut s = String::with_capacity(input.len());
                s.push_str(&input[..consumed]);
                s
            });
            buf.push_str(&rest[..pos]);
            buf.push_str(&expand_style_and_mathbb(inner));
            consumed = input.len() - r.len();
            rest = r;
            continue;
        }

        let step = pos + 1 + name_len;
        if let Some(buf) = out.as_mut() {
            buf.push_str(&rest[..step]);
        }
        consumed += step;
        rest = tail;
    }

    match out {
        Some(mut buf) => {
            buf.push_str(rest);
            Cow::Owned(buf)
        }
        None => Cow::Borrowed(input),
    }
}

/// Ersetzt `\frac`/`\dfrac`/`\tfrac`/`\cfrac`, `\binom`/`\dbinom`/`\tbinom` und `\sqrt` rekursiv.
fn expand_math_macros(input: &str) -> Cow<'_, str> {
    let mut out: Option<String> = None;
    let mut rest = input;
    let mut consumed = 0usize;

    while let Some(pos) = rest.find('\\') {
        let after = &rest[pos + 1..];
        let name_len = ascii_cmd_len(after);
        let name = &after[..name_len];
        let tail = &after[name_len..];

        match name {
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                if let Some(a1) = tail.strip_prefix('{')
                    && let Some((num, r1)) = take_braced(a1)
                    && let Some(a2) = r1.trim_start().strip_prefix('{')
                    && let Some((den, r2)) = take_braced(a2)
                {
                    let buf = out.get_or_insert_with(|| {
                        let mut s = String::with_capacity(input.len());
                        s.push_str(&input[..consumed]);
                        s
                    });
                    buf.push_str(&rest[..pos]);
                    let n = expand_math_macros(num);
                    let d = expand_math_macros(den);
                    if n.contains([' ', '+', '-']) {
                        let _ = write!(buf, "({n})");
                    } else {
                        buf.push_str(&n);
                    }
                    buf.push('/');
                    if d.contains([' ', '+', '-']) {
                        let _ = write!(buf, "({d})");
                    } else {
                        buf.push_str(&d);
                    }
                    consumed = input.len() - r2.len();
                    rest = r2;
                    continue;
                }
                if name != "frac" && tail.starts_with('{') {
                    let buf = out.get_or_insert_with(|| {
                        let mut s = String::with_capacity(input.len());
                        s.push_str(&input[..consumed]);
                        s
                    });
                    buf.push_str(&rest[..pos]);
                    buf.push_str("\\frac{");
                    rest = &tail[1..];
                    consumed = input.len() - rest.len();
                    continue;
                }
            }
            "binom" | "dbinom" | "tbinom" => {
                if let Some(a1) = tail.strip_prefix('{')
                    && let Some((n, r1)) = take_braced(a1)
                    && let Some(a2) = r1.trim_start().strip_prefix('{')
                    && let Some((k, r2)) = take_braced(a2)
                {
                    let buf = out.get_or_insert_with(|| {
                        let mut s = String::with_capacity(input.len());
                        s.push_str(&input[..consumed]);
                        s
                    });
                    buf.push_str(&rest[..pos]);
                    let n = expand_math_macros(n);
                    let k = expand_math_macros(k);
                    let _ = write!(buf, "binom({}, {})", n.trim(), k.trim());
                    consumed = input.len() - r2.len();
                    rest = r2;
                    continue;
                }
                if name != "binom" && tail.starts_with('{') {
                    let buf = out.get_or_insert_with(|| {
                        let mut s = String::with_capacity(input.len());
                        s.push_str(&input[..consumed]);
                        s
                    });
                    buf.push_str(&rest[..pos]);
                    buf.push_str("\\binom{");
                    rest = &tail[1..];
                    consumed = input.len() - rest.len();
                    continue;
                }
            }
            "sqrt" => {
                let buf = out.get_or_insert_with(|| {
                    let mut s = String::with_capacity(input.len());
                    s.push_str(&input[..consumed]);
                    s
                });
                buf.push_str(&rest[..pos]);
                let mut cur = tail;
                if let Some(a) = cur.strip_prefix('[')
                    && let Some(end) = a.find(']')
                {
                    let _ = write!(buf, "^{{{}}}", &a[..end]);
                    cur = &a[end + 1..];
                }
                buf.push('√');
                if let Some(a) = cur.trim_start().strip_prefix('{')
                    && let Some((inner, r)) = take_braced(a)
                {
                    let inner = expand_math_macros(inner.trim());
                    let single = inner.chars().count() == 1
                        || (inner.starts_with('\\')
                            && inner[1..].bytes().all(|b| b.is_ascii_alphabetic()));
                    if single {
                        buf.push_str(&inner);
                    } else {
                        let _ = write!(buf, "({inner})");
                    }
                    rest = r;
                } else {
                    rest = cur;
                }
                consumed = input.len() - rest.len();
                continue;
            }
            _ => {}
        }

        let step = pos + 1 + name_len;
        if let Some(buf) = out.as_mut() {
            buf.push_str(&rest[..step]);
        }
        consumed += step;
        rest = tail;
    }

    match out {
        Some(mut buf) => {
            buf.push_str(rest);
            Cow::Owned(buf)
        }
        None => Cow::Borrowed(input),
    }
}

/// Zeichen für einen LaTeX-Befehl (ohne Backslash). Unbekannte Befehle bleiben sichtbar stehen.
fn latex_symbol(name: &str) -> Option<&str> {
    Some(match name {
        // Pfeile
        "Rightarrow" | "implies" => "⇒",
        "rightarrow" | "to" => "→",
        "leftarrow" | "gets" => "←",
        "leftrightarrow" => "↔",
        "Leftarrow" => "⇐",
        "iff" | "Leftrightarrow" => "⇔",
        "mapsto" => "↦",
        "longrightarrow" => "⟶",
        "longleftarrow" => "⟵",
        "longleftrightarrow" => "⟷",
        "Longrightarrow" => "⟹",
        "Longleftarrow" => "⟸",
        "Longleftrightarrow" => "⟺",
        "uparrow" => "↑",
        "downarrow" => "↓",
        "updownarrow" => "↕",
        "Uparrow" => "⇑",
        "Downarrow" => "⇓",
        "nearrow" => "↗",
        "searrow" => "↘",
        "rightharpoonup" => "⇀",
        // Relationen & Logik
        "approx" => "≈",
        "equiv" => "≡",
        "sim" => "∼",
        "simeq" => "≃",
        "cong" => "≅",
        "asymp" => "≍",
        "doteq" => "≐",
        "coloneqq" => "≔",
        "eqqcolon" => "≕",
        "propto" => "∝",
        "cdot" => "·",
        "times" => "×",
        "div" => "÷",
        "leq" | "le" => "≤",
        "geq" | "ge" => "≥",
        "neq" | "ne" => "≠",
        "ll" => "≪",
        "gg" => "≫",
        "pm" => "±",
        "mp" => "∓",
        "infty" => "∞",
        "partial" => "∂",
        "nabla" => "∇",
        "forall" => "∀",
        "exists" => "∃",
        "land" | "wedge" => "∧",
        "lor" | "vee" => "∨",
        "lnot" | "neg" => "¬",
        "vdash" => "⊢",
        "models" => "⊨",
        "bot" | "perp" => "⊥",
        "top" => "⊤",
        "parallel" => "∥",
        "angle" => "∠",
        "triangle" => "△",
        // Mengen
        "in" => "∈",
        "notin" => "∉",
        "ni" => "∋",
        "subset" => "⊂",
        "subseteq" => "⊆",
        "subsetneq" => "⊊",
        "supset" => "⊃",
        "supseteq" => "⊇",
        "cup" => "∪",
        "cap" => "∩",
        "emptyset" | "varnothing" => "∅",
        "setminus" => "∖",
        "mid" => "∣",
        "nmid" => "∤",
        // Operatoren, Integrale & Begrenzer
        "int" => "∫",
        "iint" => "∬",
        "iiint" => "∭",
        "oint" => "∮",
        "sum" => "∑",
        "prod" => "∏",
        "coprod" => "∐",
        "oplus" | "bigoplus" => "⊕",
        "otimes" | "bigotimes" => "⊗",
        "odot" => "⊙",
        "ast" => "∗",
        "star" => "⋆",
        "bullet" => "•",
        "diamond" => "◇",
        "dagger" => "†",
        "ddagger" => "‡",
        "prime" => "′",
        "sqrt" => "√",
        "circ" => "∘",
        "degree" => "°",
        "ldots" | "dots" => "…",
        "cdots" => "⋯",
        "vdots" => "⋮",
        "ddots" => "⋱",
        "lfloor" => "⌊",
        "rfloor" => "⌋",
        "lceil" => "⌈",
        "rceil" => "⌉",
        "langle" => "⟨",
        "rangle" => "⟩",
        "lvert" | "rvert" | "vert" => "|",
        "lVert" | "rVert" | "Vert" => "‖",
        "colon" => ":",
        // Standardfunktionen & Operatoren
        "limsup" => "lim sup",
        "liminf" => "lim inf",
        "argmax" => "arg max",
        "argmin" => "arg min",
        "mod" | "bmod" | "pmod" => "mod",
        "sin" | "cos" | "tan" | "cot" | "sec" | "csc" | "arcsin" | "arccos" | "arctan"
        | "arccot" | "sinh" | "cosh" | "tanh" | "coth" | "arsinh" | "arcosh" | "artanh" | "ln"
        | "log" | "lg" | "exp" | "lim" | "sup" | "inf" | "max" | "min" | "arg" | "det" | "dim"
        | "ker" | "hom" | "deg" | "gcd" | "lcm" | "Pr" | "Re" | "Im" | "sgn" | "tr" | "rang"
        | "grad" | "rot" | "curl" | "span" | "diag" | "const" => name,
        // Sonderzeichen & Griechisch
        "hbar" => "ħ",
        "ell" => "ℓ",
        "aleph" => "ℵ",
        "imath" => "ı",
        "jmath" => "ȷ",
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "Gamma" => "Γ",
        "delta" => "δ",
        "Delta" => "Δ",
        "epsilon" | "varepsilon" => "ε",
        "zeta" => "ζ",
        "eta" => "η",
        "theta" | "vartheta" => "θ",
        "Theta" => "Θ",
        "iota" => "ι",
        "kappa" => "κ",
        "lambda" => "λ",
        "Lambda" => "Λ",
        "mu" => "μ",
        "nu" => "ν",
        "xi" => "ξ",
        "Xi" => "Ξ",
        "pi" => "π",
        "varpi" => "ϖ",
        "Pi" => "Π",
        "rho" | "varrho" => "ρ",
        "sigma" => "σ",
        "varsigma" => "ς",
        "Sigma" => "Σ",
        "tau" => "τ",
        "upsilon" => "υ",
        "Upsilon" => "Υ",
        "phi" | "varphi" => "φ",
        "Phi" => "Φ",
        "chi" => "χ",
        "psi" => "ψ",
        "Psi" => "Ψ",
        "omega" => "ω",
        "Omega" => "Ω",
        // Abstände & unsichtbare Größen-/Stilbefehle
        "quad" | "qquad" => "  ",
        "enspace" | "thinspace" | "medspace" | "thickspace" => " ",
        "left" | "right" | "displaystyle" | "textstyle" | "scriptstyle" | "scriptscriptstyle"
        | "limits" | "nolimits" | "negthinspace" | "nonumber" | "notag" | "big" | "Big"
        | "bigg" | "Bigg" | "bigl" | "bigr" | "Bigl" | "Bigr" | "biggl" | "biggr" | "Biggl"
        | "Biggr" => "",
        _ => return None,
    })
}

/// Ersetzt `\name` über den ganzen Befehlsnamen (nicht per Präfix, sonst würde `\le` in `\left` greifen).
fn replace_commands(s: &str) -> Cow<'_, str> {
    let mut out: Option<String> = None;
    let mut rest = s;
    let mut consumed = 0usize;

    while let Some(pos) = rest.find('\\') {
        let after = &rest[pos + 1..];
        let name_len = ascii_cmd_len(after);
        if name_len > 0 {
            let name = &after[..name_len];
            if let Some(sym) = latex_symbol(name) {
                let buf = out.get_or_insert_with(|| {
                    let mut b = String::with_capacity(s.len());
                    b.push_str(&s[..consumed]);
                    b
                });
                buf.push_str(&rest[..pos]);
                buf.push_str(sym);
                rest = &after[name_len..];
                // Unsichtbarer Begrenzer `\left.` / `\right.` schluckt den Punkt.
                if (name == "left" || name == "right") && let Some(r) = rest.strip_prefix('.') {
                    rest = r;
                }
                consumed = s.len() - rest.len();
                continue;
            }
            let step = pos + 1 + name_len;
            if let Some(buf) = out.as_mut() {
                buf.push_str(&rest[..step]);
            }
            consumed += step;
            rest = &after[name_len..];
            continue;
        }

        let repl = match after.as_bytes().first().copied() {
            Some(b',' | b';' | b':' | b' ') => Some(" "),
            Some(b'!' | b'(' | b')' | b'[' | b']') => Some(""),
            Some(b'{' | b'}' | b'%' | b'_' | b'&' | b'#' | b'$') => Some(&after[..1]),
            Some(b'|') => Some("‖"),
            _ => None,
        };
        if let Some(rep) = repl {
            let buf = out.get_or_insert_with(|| {
                let mut b = String::with_capacity(s.len());
                b.push_str(&s[..consumed]);
                b
            });
            buf.push_str(&rest[..pos]);
            buf.push_str(rep);
            rest = &after[1..];
            consumed = s.len() - rest.len();
        } else {
            let step = pos + 1;
            if let Some(buf) = out.as_mut() {
                buf.push_str(&rest[..step]);
            }
            consumed += step;
            rest = after;
        }
    }

    match out {
        Some(mut buf) => {
            buf.push_str(rest);
            Cow::Owned(buf)
        }
        None => Cow::Borrowed(s),
    }
}

/// Kombinierendes Diakritikum für LaTeX-Akzentbefehle (`\dot{x}` → `ẋ`, `\tilde{C}` → `C̃`).
fn accent_mark(name: &str) -> Option<char> {
    Some(match name {
        "dot" => '\u{0307}',
        "ddot" => '\u{0308}',
        "dddot" => '\u{20DB}',
        "tilde" | "widetilde" => '\u{0303}',
        "hat" | "widehat" => '\u{0302}',
        "bar" | "overline" => '\u{0304}',
        "vec" => '\u{20D7}',
        "acute" => '\u{0301}',
        "grave" => '\u{0300}',
        "breve" => '\u{0306}',
        "check" => '\u{030C}',
        _ => return None,
    })
}

fn push_accented(out: &mut String, inner: &str, name: &str, mark: char) {
    let t = inner.trim();
    if t.is_empty() {
        return;
    }
    // Mehrzeichen-Überstrich (`\overline{AB}`) markiert jedes Zeichen mit Combining Overline.
    if name == "overline" && t.chars().count() > 1 {
        for c in t.chars() {
            out.push(c);
            out.push('\u{0305}');
        }
        return;
    }
    let mut chars = t.chars();
    if let Some(first) = chars.next() {
        out.push(first);
        out.push(mark);
        out.push_str(chars.as_str());
    }
}

/// Ersetzt LaTeX-Akzente (`\dot{x}`, `\ddot{x}`, `\tilde{C}`, `\hat{\omega}`, auch `\dot x`).
fn replace_accents(s: &str) -> Cow<'_, str> {
    let mut out: Option<String> = None;
    let mut rest = s;
    let mut consumed = 0usize;

    while let Some(pos) = rest.find('\\') {
        let after = &rest[pos + 1..];
        let name_len = ascii_cmd_len(after);
        if name_len > 0
            && let Some(mark) = accent_mark(&after[..name_len])
        {
            let name = &after[..name_len];
            let tail = &after[name_len..];
            let tail_trim = tail.trim_start();
            if let Some(a) = tail_trim.strip_prefix('{')
                && let Some((inner, r)) = take_braced(a)
            {
                let buf = out.get_or_insert_with(|| {
                    let mut b = String::with_capacity(s.len());
                    b.push_str(&s[..consumed]);
                    b
                });
                buf.push_str(&rest[..pos]);
                let inner_done = replace_accents(inner);
                push_accented(buf, &inner_done, name, mark);
                rest = r;
                consumed = s.len() - rest.len();
                continue;
            }
            if tail.starts_with(char::is_whitespace)
                && let Some(ch) = tail_trim.chars().next()
                && !ch.is_whitespace()
            {
                let buf = out.get_or_insert_with(|| {
                    let mut b = String::with_capacity(s.len());
                    b.push_str(&s[..consumed]);
                    b
                });
                buf.push_str(&rest[..pos]);
                buf.push(ch);
                buf.push(mark);
                rest = &tail_trim[ch.len_utf8()..];
                consumed = s.len() - rest.len();
                continue;
            }
        }
        let step = pos + 1;
        if let Some(buf) = out.as_mut() {
            buf.push_str(&rest[..step]);
        }
        consumed += step;
        rest = after;
    }

    match out {
        Some(mut buf) => {
            buf.push_str(rest);
            Cow::Owned(buf)
        }
        None => Cow::Borrowed(s),
    }
}

fn format_math_cow(raw: &str) -> Cow<'_, str> {
    if !raw.contains(['$', '\\']) && !raw.contains("{,}") {
        return Cow::Borrowed(raw);
    }
    // `{,}` ist die deutsche Dezimalkomma-Schreibweise in LaTeX.
    let mut s: Cow<'_, str> = if raw.contains('$') {
        Cow::Owned(raw.replace('$', ""))
    } else {
        Cow::Borrowed(raw)
    };
    if s.contains("{,}") {
        s = Cow::Owned(s.replace("{,}", ","));
    }
    if !s.contains('\\') {
        return s;
    }
    if let Cow::Owned(next) = expand_style_and_mathbb(&s) {
        s = Cow::Owned(next);
    }
    if let Cow::Owned(next) = expand_math_macros(&s) {
        s = Cow::Owned(next);
    }
    if s.contains('\\')
        && let Cow::Owned(next) = replace_commands(&s)
    {
        s = Cow::Owned(next);
    }
    if s.contains('\\')
        && let Cow::Owned(next) = replace_accents(&s)
    {
        s = Cow::Owned(next);
    }
    s
}

pub fn format_math_text(raw: &str) -> String {
    format_math_cow(raw).into_owned()
}

/// Besucht `**Fett**`-Abschnitte ohne Allokation; unpaarige `**` bleiben unverändert stehen.
fn for_each_bold<'a>(mut rest: &'a str, mut f: impl FnMut(bool, &'a str)) {
    while let Some(pos) = rest.find("**") {
        let after = &rest[pos + 2..];
        if let Some(end) = after.find("**")
            && end > 0
        {
            if pos > 0 {
                f(false, &rest[..pos]);
            }
            f(true, &after[..end]);
            rest = &after[end + 2..];
            continue;
        }
        break;
    }
    if !rest.is_empty() {
        f(false, rest);
    }
}

fn count_bold_markers(text: &str) -> usize {
    text.matches("**").count()
}

fn plain_math_cow(raw: &str) -> Cow<'_, str> {
    let math = format_math_cow(raw);
    if !math.contains("**") {
        return math;
    }
    let mut out = String::with_capacity(math.len());
    for_each_bold(&math, |_, chunk| out.push_str(chunk));
    Cow::Owned(out)
}

fn char_width_factor(ch: char, mono: bool) -> f64 {
    if matches!(ch, '\u{0300}'..='\u{036F}' | '\u{20D0}'..='\u{20FF}') {
        return 0.0;
    }
    if mono {
        return 0.60;
    }
    match ch {
        'i' | 'l' | 'I' | '!' | '.' | ',' | ':' | ';' | '|' | '\'' | ' ' => 0.28,
        'f' | 'j' | 'r' | 't' | '(' | ')' | '[' | ']' | '-' => 0.36,
        'm' | 'w' | 'M' | 'W' | 'Ω' | 'Σ' => 0.80,
        'A'..='Z' | 'Ä' | 'Ö' | 'Ü' => 0.66,
        _ => 0.53,
    }
}

/// Zerlegt `^`/`_`-Hoch- und Tiefstellungen rekursiv als Slices ohne Zwischen-Allokationen.
fn visit_scripts<'a>(
    text: &'a str,
    shift: f64,
    scale: f64,
    f: &mut impl FnMut(&'a str, f64, f64),
) {
    let child = scale * if scale < 0.99 { 0.85 } else { 0.74 };
    let bytes = text.as_bytes();
    let mut normal_start = 0usize;
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if (b == b'^' || b == b'_')
            && let Some(next_ch) = text[i + 1..].chars().next()
            && !next_ch.is_whitespace()
        {
            if normal_start < i {
                f(&text[normal_start..i], shift, scale);
            }
            let (inner, next_i) = if next_ch == '{' {
                let start = i + 2;
                match take_braced(&text[start..]) {
                    Some((inside, rem)) => (inside, text.len() - rem.len()),
                    None => (&text[start..], text.len()),
                }
            } else {
                let end = i + 1 + next_ch.len_utf8();
                (&text[i + 1..end], end)
            };
            if !inner.is_empty() {
                let next_shift =
                    if b == b'^' { shift - 0.34 * scale } else { shift + 0.24 * scale };
                visit_scripts(inner, next_shift, child, f);
            }
            i = next_i;
            normal_start = next_i;
            continue;
        }
        i += 1;
    }

    if normal_start < text.len() {
        f(&text[normal_start..], shift, scale);
    }
}

fn est_width(text: &str, font_size: f64, mono: bool) -> f64 {
    let mut total = 0.0;
    for_each_bold(text, |_, chunk| {
        visit_scripts(chunk, 0.0, 1.0, &mut |slice, _, scale| {
            for c in slice.chars() {
                total += char_width_factor(c, mono) * font_size * scale;
            }
        });
    });
    total
}

/// Trennt an Leerraum, aber nicht innerhalb von `{…}` (sonst zerfällt `e^{(E-E_F)/k_B T}` über zwei Zeilen).
fn for_each_word<'a>(text: &'a str, mut f: impl FnMut(&'a str)) {
    let mut depth = 0usize;
    let mut start: Option<usize> = None;
    for (i, c) in text.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if c.is_whitespace() && depth == 0 {
            if let Some(st) = start.take() {
                f(&text[st..i]);
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(st) = start {
        f(&text[st..]);
    }
}

fn wrap_lines(raw: &str, max_w: f64, font_size: f64, mono: bool) -> Vec<String> {
    let clean = format_math_cow(raw);
    let mut lines = Vec::new();
    for para in clean.split('\n') {
        let trimmed = para.trim();
        if trimmed.is_empty() {
            lines.push(String::new());
            continue;
        }
        let balanced_bold = count_bold_markers(trimmed).is_multiple_of(2);
        let mut cur = String::new();
        let mut cur_markers = 0usize;

        for_each_word(trimmed, |word| {
            let word_markers = if balanced_bold { count_bold_markers(word) } else { 0 };
            if cur.is_empty() {
                cur.push_str(word);
                cur_markers = word_markers;
                return;
            }
            let prev_len = cur.len();
            cur.push(' ');
            cur.push_str(word);
            let next_markers = cur_markers + word_markers;
            let need_close = balanced_bold && !next_markers.is_multiple_of(2);
            if need_close {
                cur.push_str("**");
            }
            let probe_w = est_width(&cur, font_size, mono);
            if need_close {
                cur.truncate(cur.len() - 2);
            }
            if probe_w > max_w {
                cur.truncate(prev_len);
                if balanced_bold && !cur_markers.is_multiple_of(2) {
                    cur.push_str("**");
                    lines.push(std::mem::take(&mut cur));
                    cur.reserve(2 + word.len());
                    cur.push_str("**");
                    cur.push_str(word);
                    cur_markers = 1 + word_markers;
                } else {
                    lines.push(std::mem::take(&mut cur));
                    cur.push_str(word);
                    cur_markers = word_markers;
                }
            } else {
                cur_markers = next_markers;
            }
        });
        if !cur.is_empty() {
            lines.push(cur);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn push_xml_escaped(out: &mut String, s: &str) {
    let mut last = 0usize;
    for (i, b) in s.bytes().enumerate() {
        let esc = match b {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            b'\'' => "&#39;",
            _ => continue,
        };
        out.push_str(&s[last..i]);
        out.push_str(esc);
        last = i + 1;
    }
    out.push_str(&s[last..]);
}

#[derive(Clone, Copy)]
struct TextStyle<'a> {
    size: f64,
    fill: &'a str,
    weight: u16,
    mono: bool,
    italic: bool,
}

impl<'a> TextStyle<'a> {
    const fn sans(size: f64, fill: &'a str, weight: u16) -> Self {
        Self { size, fill, weight, mono: false, italic: false }
    }

    const fn mono(size: f64, fill: &'a str) -> Self {
        Self { size, fill, weight: 400, mono: true, italic: false }
    }

    const fn italic(size: f64, fill: &'a str) -> Self {
        Self { size, fill, weight: 400, mono: false, italic: true }
    }
}

/// `xml:space="preserve"`: Sonst verwerfen Renderer (rsvg) das Leerzeichen am Anfang eines `tspan`
/// nach einer Hoch-/Tiefstellung („n_i für“ → „nifür“).
fn open_text(svg: &mut String, x: f64, y: f64, st: TextStyle<'_>) {
    let TextStyle { size, fill, weight, mono, italic } = st;
    let font = if mono { FONT_MONO } else { FONT_SANS };
    let style_attr = if italic { r##" font-style="italic""## } else { "" };
    let _ = write!(
        svg,
        r##"<text x="{x:.1}" y="{y:.1}" xml:space="preserve" font-family="{font}" font-size="{size:.1}" font-weight="{weight}" fill="{fill}"{style_attr}>"##
    );
}

/// Text ohne Hoch-/Tiefstellung (Code, Unterstriche als Zeichen).
fn render_plain_text(svg: &mut String, x: f64, y: f64, st: TextStyle<'_>, text: &str) {
    open_text(svg, x, y, st);
    push_xml_escaped(svg, text);
    svg.push_str("</text>");
}

fn render_rich_text(svg: &mut String, x: f64, y: f64, st: TextStyle<'_>, text: &str) {
    open_text(svg, x, y, st);
    let size = st.size;
    let mut cur_shift = 0.0_f64;
    let mut active: Option<(bool, f64, f64)> = None;
    let mut in_tspan = false;

    for_each_bold(text, |bold, chunk| {
        visit_scripts(chunk, 0.0, 1.0, &mut |slice, shift, scale| {
            if let Some((ab, ashift, ascale)) = active
                && ab == bold
                && (ashift - shift).abs() < 1e-6
                && (ascale - scale).abs() < 1e-6
            {
                push_xml_escaped(svg, slice);
                return;
            }
            if in_tspan {
                svg.push_str("</tspan>");
                in_tspan = false;
            }
            let dy = (shift - cur_shift) * size;
            let scaled = (scale - 1.0).abs() > 1e-6;
            let bold_attr = bold && st.weight < 700;
            if dy.abs() >= 0.01 || scaled || bold_attr {
                svg.push_str("<tspan");
                if dy.abs() >= 0.01 {
                    let _ = write!(svg, r##" dy="{dy:.1}""##);
                }
                if scaled {
                    let _ = write!(svg, r##" font-size="{:.1}""##, size * scale);
                }
                if bold_attr {
                    svg.push_str(r##" font-weight="700""##);
                }
                svg.push('>');
                in_tspan = true;
            }
            push_xml_escaped(svg, slice);
            cur_shift = shift;
            active = Some((bold, shift, scale));
        });
    });

    if in_tspan {
        svg.push_str("</tspan>");
    }
    svg.push_str("</text>");
}

// ---------------------------------------------------------------------------
// Messung & SVG-Rendering je Baustein

#[derive(Debug, Clone)]
enum ClozeToken {
    Word(String),
    Blank(usize),
}

fn measure_cloze_lines(parts: &[ClozePart], max_w: f64) -> Vec<Vec<ClozeToken>> {
    let mut lines: Vec<Vec<ClozeToken>> = Vec::new();
    let mut cur: Vec<ClozeToken> = Vec::new();
    let mut cur_w = 0.0;

    let mut push_tok = |tok: ClozeToken| {
        let tw = match &tok {
            ClozeToken::Word(w) => est_width(w, 16.0, false) + 5.0,
            ClozeToken::Blank(_) => 104.0,
        };
        if !cur.is_empty() && cur_w + tw > max_w {
            lines.push(std::mem::take(&mut cur));
            cur.push(tok);
            cur_w = tw;
        } else {
            cur_w += tw;
            cur.push(tok);
        }
    };

    for p in parts {
        match p {
            ClozePart::Text(t) => {
                let clean = format_math_cow(t);
                for_each_bold(&clean, |bold, chunk| {
                    for word in chunk.split_whitespace() {
                        let tok = if bold { format!("**{word}**") } else { word.to_owned() };
                        push_tok(ClozeToken::Word(tok));
                    }
                });
            }
            ClozePart::Blank(nr) => push_tok(ClozeToken::Blank(*nr)),
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(Vec::new());
    }
    lines
}

fn measure_wordbank_rows(words: &[String], max_w: f64) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut cur = Vec::new();
    let mut cur_w = 0.0;
    for w in words {
        let clean = format_math_text(w);
        let pill_w = est_width(&clean, 13.5, false) + 22.0;
        if !cur.is_empty() && cur_w + pill_w > max_w {
            rows.push(std::mem::take(&mut cur));
            cur.push(clean);
            cur_w = pill_w + 8.0;
        } else {
            cur_w += pill_w + 8.0;
            cur.push(clean);
        }
    }
    if !cur.is_empty() {
        rows.push(cur);
    }
    rows
}

fn matrix_col_count(headers: &[String], rows: &[MatrixRow]) -> usize {
    headers.len().max(rows.first().map_or(2, |r| r.cells.len() + 1)).max(2)
}

fn measure_block(b: &Block) -> f64 {
    match b {
        Block::Merksatz { text, .. } => {
            44.0 + (wrap_lines(text, CONTENT_W - 44.0, 15.5, false).len() as f64) * 22.0 + 16.0
        }
        Block::Rechenbox { prompt, height, hint, .. } => {
            let prompt_h = (wrap_lines(prompt, INDENT_W, BODY_FONT, false).len() as f64) * BODY_LH;
            let hint_h = hint.as_deref().map_or(0.0, |h| {
                10.0 + (wrap_lines(h, INDENT_W, 13.5, false).len() as f64) * 19.0
            });
            34.0 + prompt_h + 10.0 + height.px() + hint_h
        }
        Block::Lueckentext { parts, wordbank, .. } => {
            let bank_h = if wordbank.is_empty() {
                0.0
            } else {
                (measure_wordbank_rows(wordbank, INDENT_W - 84.0).len() as f64) * 30.0 + 10.0
            };
            let lines = measure_cloze_lines(parts, INDENT_W - 36.0);
            34.0 + bank_h + 24.0 + (lines.len() as f64) * 34.0 + 16.0
        }
        Block::Zuordnung { pairs, shuffled_right, .. } => {
            let left_h = (pairs.len() as f64) * 44.0;
            let right_col_w = (INDENT_W - 22.0) * 0.52 - 36.0;
            let right_h: f64 = shuffled_right
                .iter()
                .map(|(_, t)| {
                    18.0 + (wrap_lines(t, right_col_w, 14.0, false).len() as f64) * 19.0 + 8.0
                })
                .sum();
            34.0 + left_h.max(right_h)
        }
        Block::Fehlersuche { intro, lines, .. } => {
            let intro_h = intro.as_deref().map_or(0.0, |i| {
                (wrap_lines(i, INDENT_W, 15.5, false).len() as f64) * 22.0 + 10.0
            });
            34.0 + intro_h + (lines.len() as f64) * 27.0 + 12.0
        }
        Block::Matrix { rows, headers, .. } => {
            let col_count = matrix_col_count(headers, rows);
            let cell_w = (INDENT_W - 20.0) / (col_count as f64) - 18.0;
            let body_h: f64 = rows
                .iter()
                .map(|r| {
                    let mut max_lines = wrap_lines(&r.label, cell_w, 14.5, false).len();
                    for c in r.cells.iter().filter(|c| c.given) {
                        max_lines = max_lines.max(wrap_lines(&c.value, cell_w, 14.5, false).len());
                    }
                    (max_lines.max(1) as f64) * 21.0 + 22.0
                })
                .sum();
            34.0 + 38.0 + body_h + 6.0
        }
        Block::TwoCol { left, right, .. } => {
            let col_w = (CONTENT_W - 20.0) / 2.0 - 32.0;
            let measure_col = |items: &[ColItem]| -> f64 {
                let mut h = 42.0;
                for it in items {
                    if !it.name.is_empty() {
                        h += (wrap_lines(&it.name, col_w, 15.0, false).len() as f64) * 20.0;
                    }
                    if !it.body.is_empty() {
                        h += (wrap_lines(&it.body, col_w, 13.5, false).len() as f64) * 19.0;
                    }
                    h += 12.0;
                }
                h + 8.0
            };
            measure_col(left).max(measure_col(right))
        }
        Block::Kurzcheck { items, .. } => {
            let text_w = INDENT_W - 140.0;
            let body_h: f64 = items
                .iter()
                .map(|it| (wrap_lines(&it.q, text_w, 15.0, false).len() as f64) * 21.0 + 20.0)
                .sum();
            34.0 + body_h + 4.0
        }
    }
}

fn render_task_header(svg: &mut String, y: f64, nr: usize, title: &str, points: u32, pal: Palette) {
    let _ = write!(
        svg,
        r##"<rect x="{MARGIN_X:.1}" y="{y:.1}" width="24" height="24" rx="5" fill="{}"/>"##,
        pal.primary
    );
    let _ = write!(
        svg,
        r##"<text x="{:.1}" y="{:.1}" text-anchor="middle" font-family="{FONT_SANS}" font-size="13.5" font-weight="700" fill="#ffffff">{nr}</text>"##,
        MARGIN_X + 12.0,
        y + 17.0
    );
    render_rich_text(
        svg,
        INDENT_X,
        y + 17.5,
        TextStyle::sans(18.0, INK_DARK, 700),
        &format_math_cow(title),
    );
    if points > 0 {
        let _ = write!(
            svg,
            r##"<text x="{:.1}" y="{:.1}" text-anchor="end" font-family="{FONT_SANS}" font-size="13.5" font-weight="600" fill="{INK_MUTED}">{points} Pkt</text>"##,
            PAGE_W - MARGIN_X,
            y + 17.0
        );
    }
}

fn render_block_svg(
    svg: &mut String,
    y: f64,
    bh: f64,
    b: &Block,
    pal: Palette,
    uid_prefix: &str,
) {
    match b {
        Block::Merksatz { label, text } => {
            let _ = write!(
                svg,
                r##"<rect x="{MARGIN_X:.1}" y="{y:.1}" width="{CONTENT_W:.1}" height="{bh:.1}" rx="8" fill="{SOFT_BG}"/>"##
            );
            let _ = write!(
                svg,
                r##"<rect x="{MARGIN_X:.1}" y="{y:.1}" width="5" height="{bh:.1}" rx="2.5" fill="{}"/>"##,
                pal.primary
            );
            render_rich_text(
                svg,
                MARGIN_X + 22.0,
                y + 24.0,
                TextStyle::sans(12.0, pal.primary, 700),
                &label.to_uppercase(),
            );
            let mut ty = y + 48.0;
            for line in wrap_lines(text, CONTENT_W - 44.0, 15.5, false) {
                render_rich_text(
                    svg,
                    MARGIN_X + 22.0,
                    ty,
                    TextStyle::sans(15.5, INK_DARK, 400),
                    &line,
                );
                ty += 22.0;
            }
        }
        Block::Rechenbox { nr, title, prompt, points, paper, height, hint, .. } => {
            render_task_header(svg, y, *nr, title, *points, pal);
            let mut cy = y + 46.0;
            for line in wrap_lines(prompt, INDENT_W, BODY_FONT, false) {
                render_rich_text(
                    svg,
                    INDENT_X,
                    cy,
                    TextStyle::sans(BODY_FONT, INK_DARK, 400),
                    &line,
                );
                cy += BODY_LH;
            }
            let box_y = cy - 10.0;
            let box_h = height.px();
            let _ = write!(
                svg,
                r##"<rect x="{INDENT_X:.1}" y="{box_y:.1}" width="{INDENT_W:.1}" height="{box_h:.1}" rx="8" fill=""##
            );
            match paper {
                WritePaper::Grid => {
                    let _ = write!(svg, "url(#{uid_prefix}-grid)");
                }
                WritePaper::Lined => {
                    let _ = write!(svg, "url(#{uid_prefix}-lined)");
                }
                WritePaper::Dots => {
                    let _ = write!(svg, "url(#{uid_prefix}-dots)");
                }
                WritePaper::Blank => svg.push_str("#ffffff"),
            }
            let _ = write!(svg, r##"" stroke="{BORDER_COLOR}" stroke-width="1.2"/>"##);
            if let Some(h) = hint {
                let mut hy = box_y + box_h + 20.0;
                for line in wrap_lines(&format!("Hinweis: {h}"), INDENT_W, 13.5, false) {
                    render_rich_text(svg, INDENT_X, hy, TextStyle::italic(13.5, INK_MUTED), &line);
                    hy += 19.0;
                }
            }
        }
        Block::Lueckentext { nr, title, parts, wordbank, points, .. } => {
            render_task_header(svg, y, *nr, title, *points, pal);
            let mut cy = y + 36.0;
            if !wordbank.is_empty() {
                render_rich_text(
                    svg,
                    INDENT_X,
                    cy + 16.0,
                    TextStyle::sans(13.0, INK_MUTED, 600),
                    "Wortbank:",
                );
                for row in measure_wordbank_rows(wordbank, INDENT_W - 84.0) {
                    let mut wx = INDENT_X + 76.0;
                    for word in row {
                        let pw = est_width(&word, 13.5, false) + 20.0;
                        let _ = write!(
                            svg,
                            r##"<rect x="{wx:.1}" y="{cy:.1}" width="{pw:.1}" height="24" rx="5" fill="{SOFT_BG}" stroke="{BORDER_COLOR}" stroke-width="1"/>"##
                        );
                        render_rich_text(
                            svg,
                            wx + 10.0,
                            cy + 16.5,
                            TextStyle::sans(13.5, INK_DARK, 500),
                            &word,
                        );
                        wx += pw + 8.0;
                    }
                    cy += 30.0;
                }
                cy += 8.0;
            }
            let lines = measure_cloze_lines(parts, INDENT_W - 36.0);
            let box_h = 20.0 + (lines.len() as f64) * 34.0 + 12.0;
            let _ = write!(
                svg,
                r##"<rect x="{INDENT_X:.1}" y="{cy:.1}" width="{INDENT_W:.1}" height="{box_h:.1}" rx="8" fill="#ffffff" stroke="{BORDER_COLOR}" stroke-width="1.2"/>"##
            );
            let mut ly = cy + 32.0;
            for line in lines {
                let mut lx = INDENT_X + 18.0;
                for tok in line {
                    match tok {
                        ClozeToken::Word(w) => {
                            render_rich_text(svg, lx, ly, TextStyle::sans(16.0, INK_DARK, 400), &w);
                            lx += est_width(&w, 16.0, false) + 5.5;
                        }
                        ClozeToken::Blank(bnr) => {
                            let _ = write!(
                                svg,
                                r##"<text x="{:.1}" y="{:.1}" font-family="{FONT_SANS}" font-size="11" font-weight="700" fill="{INK_MUTED}">({bnr})</text><line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="{INK_DARK}" stroke-width="1.4"/>"##,
                                lx + 2.0,
                                ly - 2.0,
                                lx + 20.0,
                                ly + 2.0,
                                lx + 98.0,
                                ly + 2.0
                            );
                            lx += 104.0;
                        }
                    }
                }
                ly += 34.0;
            }
        }
        Block::Zuordnung { nr, title, pairs, shuffled_right, points, .. } => {
            render_task_header(svg, y, *nr, title, *points, pal);
            let col_gap = 22.0;
            let left_w = (INDENT_W - col_gap) * 0.46;
            let right_x = INDENT_X + left_w + col_gap;
            let right_w = INDENT_W - left_w - col_gap;

            let mut ly = y + 36.0;
            for p in pairs {
                let _ = write!(
                    svg,
                    r##"<rect x="{INDENT_X:.1}" y="{ly:.1}" width="{left_w:.1}" height="36" rx="6" fill="{SOFT_BG}" stroke="{BORDER_COLOR}" stroke-width="1"/>"##
                );
                render_rich_text(
                    svg,
                    INDENT_X + 12.0,
                    ly + 23.0,
                    TextStyle::sans(14.5, INK_DARK, 600),
                    &format_math_cow(&p.left),
                );
                let bx = INDENT_X + left_w - 38.0;
                let _ = write!(
                    svg,
                    r##"<rect x="{bx:.1}" y="{:.1}" width="28" height="24" rx="4" fill="#ffffff" stroke="{BORDER_COLOR}" stroke-width="1.2"/>"##,
                    ly + 6.0
                );
                ly += 44.0;
            }

            let mut ry = y + 36.0;
            for (letter, text) in shuffled_right {
                let wrapped = wrap_lines(text, right_w - 44.0, 14.0, false);
                let rh = 16.0 + (wrapped.len() as f64) * 19.0;
                let _ = write!(
                    svg,
                    r##"<rect x="{right_x:.1}" y="{ry:.1}" width="{right_w:.1}" height="{rh:.1}" rx="6" fill="#ffffff" stroke="{BORDER_COLOR}" stroke-width="1"/><text x="{:.1}" y="{:.1}" font-family="{FONT_SANS}" font-size="13.5" font-weight="700" fill="{}">{letter}</text>"##,
                    right_x + 12.0,
                    ry + 22.0,
                    pal.primary
                );
                let mut ty = ry + 22.0;
                for wl in wrapped {
                    render_rich_text(
                        svg,
                        right_x + 32.0,
                        ty,
                        TextStyle::sans(14.0, INK_DARK, 400),
                        &wl,
                    );
                    ty += 19.0;
                }
                ry += rh + 8.0;
            }
        }
        Block::Fehlersuche { nr, title, intro, lines, points } => {
            render_task_header(svg, y, *nr, title, *points, pal);
            let mut cy = y + 40.0;
            if let Some(intro_text) = intro {
                for line in wrap_lines(intro_text, INDENT_W, 15.5, false) {
                    render_rich_text(
                        svg,
                        INDENT_X,
                        cy + 4.0,
                        TextStyle::sans(15.5, INK_DARK, 400),
                        &line,
                    );
                    cy += 22.0;
                }
                cy += 6.0;
            }
            let box_h = (lines.len() as f64) * 27.0;
            let _ = write!(
                svg,
                r##"<rect x="{INDENT_X:.1}" y="{cy:.1}" width="{INDENT_W:.1}" height="{box_h:.1}" rx="8" fill="#ffffff" stroke="{BORDER_COLOR}" stroke-width="1.2"/>"##
            );
            for (i, l) in lines.iter().enumerate() {
                let row_y = cy + (i as f64) * 27.0;
                if i > 0 {
                    let _ = write!(
                        svg,
                        r##"<line x1="{INDENT_X:.1}" y1="{row_y:.1}" x2="{:.1}" y2="{row_y:.1}" stroke="#e4e4e7" stroke-width="1"/>"##,
                        INDENT_X + INDENT_W
                    );
                }
                let _ = write!(
                    svg,
                    r##"<text x="{:.1}" y="{:.1}" text-anchor="end" font-family="{FONT_MONO}" font-size="13" fill="{INK_MUTED}">{}</text><line x1="{:.1}" y1="{row_y:.1}" x2="{:.1}" y2="{:.1}" stroke="#e4e4e7" stroke-width="1"/>"##,
                    INDENT_X + 34.0,
                    row_y + 18.5,
                    i + 1,
                    INDENT_X + 44.0,
                    INDENT_X + 44.0,
                    row_y + 27.0
                );
                if l.has_math() {
                    render_rich_text(
                        svg,
                        INDENT_X + 56.0,
                        row_y + 18.5,
                        TextStyle::sans(14.5, INK_DARK, 400),
                        &format_math_cow(&l.code),
                    );
                } else {
                    render_plain_text(
                        svg,
                        INDENT_X + 56.0,
                        row_y + 18.5,
                        TextStyle::mono(13.5, INK_DARK),
                        &l.code,
                    );
                }
                let _ = write!(
                    svg,
                    r##"<circle cx="{:.1}" cy="{:.1}" r="5.5" fill="none" stroke="#a1a1aa" stroke-width="1.2"/>"##,
                    INDENT_X + INDENT_W - 18.0,
                    row_y + 13.5
                );
            }
        }
        Block::Matrix { nr, title, headers, rows, points } => {
            render_task_header(svg, y, *nr, title, *points, pal);
            let ty = y + 36.0;
            let col_count = matrix_col_count(headers, rows);
            let col_w = INDENT_W / (col_count as f64);
            let total_h = bh - 40.0;
            let _ = write!(
                svg,
                r##"<rect x="{INDENT_X:.1}" y="{ty:.1}" width="{INDENT_W:.1}" height="38" rx="6" fill="{SOFT_BG}"/><rect x="{INDENT_X:.1}" y="{ty:.1}" width="{INDENT_W:.1}" height="{total_h:.1}" rx="8" fill="none" stroke="{BORDER_COLOR}" stroke-width="1.2"/>"##
            );
            for (ci, h) in headers.iter().take(col_count).enumerate() {
                let cx = INDENT_X + (ci as f64) * col_w;
                render_rich_text(
                    svg,
                    cx + 12.0,
                    ty + 24.0,
                    TextStyle::sans(14.5, INK_DARK, 700),
                    &format_math_cow(h),
                );
            }
            for ci in 1..col_count {
                let lx = INDENT_X + (ci as f64) * col_w;
                let _ = write!(
                    svg,
                    r##"<line x1="{lx:.1}" y1="{ty:.1}" x2="{lx:.1}" y2="{:.1}" stroke="{BORDER_COLOR}" stroke-width="1"/>"##,
                    ty + total_h
                );
            }
            let mut ry = ty + 38.0;
            for r in rows {
                let _ = write!(
                    svg,
                    r##"<line x1="{INDENT_X:.1}" y1="{ry:.1}" x2="{:.1}" y2="{ry:.1}" stroke="{BORDER_COLOR}" stroke-width="1"/>"##,
                    INDENT_X + INDENT_W
                );
                let label_lines = wrap_lines(&r.label, col_w - 22.0, 14.5, false);
                let mut max_lines = label_lines.len();
                let cell_wrapped: Vec<Option<Vec<String>>> = r
                    .cells
                    .iter()
                    .map(|c| {
                        if c.given {
                            let w = wrap_lines(&c.value, col_w - 22.0, 14.5, false);
                            max_lines = max_lines.max(w.len());
                            Some(w)
                        } else {
                            None
                        }
                    })
                    .collect();
                let rh = (max_lines.max(1) as f64) * 21.0 + 22.0;
                for (li, line) in label_lines.into_iter().enumerate() {
                    render_rich_text(
                        svg,
                        INDENT_X + 12.0,
                        ry + 24.0 + (li as f64) * 21.0,
                        TextStyle::sans(14.5, INK_DARK, 600),
                        &line,
                    );
                }
                for (ci, maybe_lines) in cell_wrapped.into_iter().enumerate() {
                    let cx = INDENT_X + ((ci + 1) as f64) * col_w;
                    if let Some(wlines) = maybe_lines {
                        let _ = write!(
                            svg,
                            r##"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" fill="{SOFT_BG}" fill-opacity="0.7"/>"##,
                            cx + 1.0,
                            ry + 1.0,
                            col_w - 2.0,
                            rh - 2.0
                        );
                        for (li, line) in wlines.into_iter().enumerate() {
                            render_rich_text(
                                svg,
                                cx + 12.0,
                                ry + 24.0 + (li as f64) * 21.0,
                                TextStyle::sans(14.5, INK_DARK, 400),
                                &line,
                            );
                        }
                    } else {
                        let line_y = ry + rh - 14.0;
                        let _ = write!(
                            svg,
                            r##"<line x1="{:.1}" y1="{line_y:.1}" x2="{:.1}" y2="{line_y:.1}" stroke="#a1a1aa" stroke-width="1" stroke-dasharray="3 4"/>"##,
                            cx + 12.0,
                            cx + col_w - 12.0
                        );
                    }
                }
                ry += rh;
            }
        }
        Block::TwoCol { left_title, left, right_title, right } => {
            let col_w = (CONTENT_W - 20.0) / 2.0;
            let draw_col = |svg: &mut String, x: f64, title: &str, items: &[ColItem], bg: &str| {
                let _ = write!(
                    svg,
                    r##"<rect x="{x:.1}" y="{y:.1}" width="{col_w:.1}" height="{bh:.1}" rx="8" fill="{bg}" stroke="{BORDER_COLOR}" stroke-width="1.2"/>"##
                );
                render_rich_text(
                    svg,
                    x + 16.0,
                    y + 26.0,
                    TextStyle::sans(12.0, pal.primary, 700),
                    &title.to_uppercase(),
                );
                let mut iy = y + 48.0;
                for it in items {
                    if !it.name.is_empty() {
                        for line in wrap_lines(&it.name, col_w - 32.0, 15.0, false) {
                            render_rich_text(
                                svg,
                                x + 16.0,
                                iy,
                                TextStyle::sans(15.0, INK_DARK, 700),
                                &line,
                            );
                            iy += 20.0;
                        }
                    }
                    if !it.body.is_empty() {
                        for line in wrap_lines(&it.body, col_w - 32.0, 13.5, false) {
                            render_rich_text(
                                svg,
                                x + 16.0,
                                iy,
                                TextStyle::sans(13.5, INK_MUTED, 400),
                                &line,
                            );
                            iy += 19.0;
                        }
                    }
                    iy += 12.0;
                }
            };
            draw_col(svg, MARGIN_X, left_title, left, SOFT_BG);
            draw_col(svg, MARGIN_X + col_w + 20.0, right_title, right, "#ffffff");
        }
        Block::Kurzcheck { nr, title, items, points } => {
            render_task_header(svg, y, *nr, title, *points, pal);
            let cy = y + 36.0;
            let box_h = bh - 38.0;
            let _ = write!(
                svg,
                r##"<rect x="{INDENT_X:.1}" y="{cy:.1}" width="{INDENT_W:.1}" height="{box_h:.1}" rx="8" fill="#ffffff" stroke="{BORDER_COLOR}" stroke-width="1.2"/>"##
            );
            let text_w = INDENT_W - 140.0;
            let mut iy = cy;
            for (idx, it) in items.iter().enumerate() {
                if idx > 0 {
                    let _ = write!(
                        svg,
                        r##"<line x1="{INDENT_X:.1}" y1="{iy:.1}" x2="{:.1}" y2="{iy:.1}" stroke="#e4e4e7" stroke-width="1"/>"##,
                        INDENT_X + INDENT_W
                    );
                }
                let lines = wrap_lines(&it.q, text_w, 15.0, false);
                let row_h = (lines.len() as f64) * 21.0 + 20.0;
                for (li, line) in lines.into_iter().enumerate() {
                    render_rich_text(
                        svg,
                        INDENT_X + 16.0,
                        iy + 24.0 + (li as f64) * 21.0,
                        TextStyle::sans(15.0, INK_DARK, 400),
                        &line,
                    );
                }
                let rx = INDENT_X + INDENT_W - 108.0;
                let mid_y = iy + row_h / 2.0 - 7.0;
                let _ = write!(
                    svg,
                    r##"<rect x="{rx:.1}" y="{mid_y:.1}" width="15" height="15" rx="3" fill="none" stroke="#71717a" stroke-width="1.3"/><text x="{:.1}" y="{:.1}" font-family="{FONT_SANS}" font-size="13" font-weight="600" fill="{INK_MUTED}">W</text><rect x="{:.1}" y="{mid_y:.1}" width="15" height="15" rx="3" fill="none" stroke="#71717a" stroke-width="1.3"/><text x="{:.1}" y="{:.1}" font-family="{FONT_SANS}" font-size="13" font-weight="600" fill="{INK_MUTED}">F</text>"##,
                    rx + 21.0,
                    mid_y + 12.0,
                    rx + 50.0,
                    rx + 71.0,
                    mid_y + 12.0
                );
                iy += row_h;
            }
        }
    }
}

fn push_block_ocr(ocr: &mut String, b: &Block) {
    match b {
        Block::Merksatz { label, text } => {
            let _ = writeln!(ocr, "{label}: {}", plain_math_cow(text));
        }
        Block::Rechenbox { nr, title, prompt, hint, .. } => {
            let _ = writeln!(ocr, "Aufgabe {nr}: {title}\n{}", plain_math_cow(prompt));
            if let Some(h) = hint {
                let _ = writeln!(ocr, "Hinweis: {}", plain_math_cow(h));
            }
        }
        Block::Lueckentext { nr, title, parts, wordbank, .. } => {
            let _ = writeln!(ocr, "Aufgabe {nr}: {title}");
            if !wordbank.is_empty() {
                let _ = writeln!(ocr, "Wortbank: {}", wordbank.join(", "));
            }
            for p in parts {
                match p {
                    ClozePart::Text(t) => ocr.push_str(&plain_math_cow(t)),
                    ClozePart::Blank(n) => {
                        let _ = write!(ocr, " ({n}) ____ ");
                    }
                }
            }
            ocr.push('\n');
        }
        Block::Zuordnung { nr, title, pairs, shuffled_right, .. } => {
            let _ = writeln!(ocr, "Aufgabe {nr}: {title}");
            for p in pairs {
                let _ = writeln!(ocr, "- {}", plain_math_cow(&p.left));
            }
            for (l, r) in shuffled_right {
                let _ = writeln!(ocr, "{l}: {}", plain_math_cow(r));
            }
        }
        Block::Fehlersuche { nr, title, intro, lines, .. } => {
            let _ = writeln!(ocr, "Aufgabe {nr}: {title}");
            if let Some(i) = intro {
                let _ = writeln!(ocr, "{}", plain_math_cow(i));
            }
            for (i, l) in lines.iter().enumerate() {
                let code = if l.has_math() {
                    plain_math_cow(&l.code)
                } else {
                    Cow::Borrowed(l.code.as_str())
                };
                let _ = writeln!(ocr, "{}: {code}", i + 1);
            }
        }
        Block::Matrix { nr, title, headers, rows, .. } => {
            let _ = writeln!(ocr, "Aufgabe {nr}: {title}");
            if !headers.is_empty() {
                let _ = writeln!(ocr, "{}", headers.join(" | "));
            }
            for r in rows {
                let _ = writeln!(ocr, "{}", r.label);
            }
        }
        Block::TwoCol { left_title, left, right_title, right } => {
            let _ = writeln!(ocr, "{left_title}:");
            for it in left {
                let _ = writeln!(ocr, "{} — {}", plain_math_cow(&it.name), plain_math_cow(&it.body));
            }
            let _ = writeln!(ocr, "{right_title}:");
            for it in right {
                let _ = writeln!(ocr, "{} — {}", plain_math_cow(&it.name), plain_math_cow(&it.body));
            }
        }
        Block::Kurzcheck { nr, title, items, .. } => {
            let _ = writeln!(ocr, "Aufgabe {nr}: {title}");
            for it in items {
                let _ = writeln!(ocr, "- {}", plain_math_cow(&it.q));
            }
        }
    }
}

fn push_sep(buf: &mut String, sep: &str) {
    if !buf.is_empty() {
        buf.push_str(sep);
    }
}

fn solution_entries(blocks: &[Block]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for b in blocks {
        match b {
            Block::Rechenbox { nr, title, solution: Some(sol), .. } => {
                out.push((format!("Aufgabe {nr} · {title}"), format_math_text(sol)));
            }
            Block::Lueckentext { nr, title, blanks, .. } => {
                let mut line = String::new();
                for (i, w) in blanks.iter().enumerate() {
                    push_sep(&mut line, "  ·  ");
                    let _ = write!(line, "({}) {}", i + 1, format_math_cow(w));
                }
                out.push((format!("Aufgabe {nr} · {title}"), line));
            }
            Block::Zuordnung { nr, title, answers, .. } => {
                let mut line = String::new();
                for (l, ch) in answers {
                    push_sep(&mut line, "  ·  ");
                    let _ = write!(line, "{} → {ch}", format_math_cow(l));
                }
                out.push((format!("Aufgabe {nr} · {title}"), line));
            }
            Block::Fehlersuche { nr, title, lines, .. } => {
                let mut body = String::new();
                for (i, l) in lines.iter().enumerate() {
                    if let Some(e) = &l.error {
                        push_sep(&mut body, "\n");
                        let _ = write!(body, "Zeile {}: {}", i + 1, format_math_cow(e));
                    }
                }
                if !body.is_empty() {
                    out.push((format!("Aufgabe {nr} · {title}"), body));
                }
            }
            Block::Matrix { nr, title, rows, .. } => {
                let mut body = String::new();
                for r in rows {
                    let mut row_line = String::new();
                    for c in r.cells.iter().filter(|c| !c.given && !c.value.is_empty()) {
                        push_sep(&mut row_line, " | ");
                        row_line.push_str(&format_math_cow(&c.value));
                    }
                    if !row_line.is_empty() {
                        push_sep(&mut body, "\n");
                        let _ = write!(body, "{}: {row_line}", format_math_cow(&r.label));
                    }
                }
                if !body.is_empty() {
                    out.push((format!("Aufgabe {nr} · {title}"), body));
                }
            }
            Block::Kurzcheck { nr, title, items, .. } => {
                let mut body = String::new();
                for (i, it) in items.iter().enumerate() {
                    if let Some(a) = &it.a {
                        push_sep(&mut body, "\n");
                        let _ = write!(body, "{}. {}", i + 1, format_math_cow(a));
                    }
                }
                if !body.is_empty() {
                    out.push((format!("Aufgabe {nr} · {title}"), body));
                }
            }
            _ => {}
        }
    }
    out
}

fn svg_open(uid_prefix: &str) -> String {
    let mut svg = String::with_capacity(4096);
    let _ = write!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {PAGE_W:.0} {PAGE_H:.0}" width="{PAGE_W:.0}" height="{PAGE_H:.0}"><defs>
<pattern id="{uid_prefix}-grid" width="22" height="22" patternUnits="userSpaceOnUse"><rect width="22" height="22" fill="#ffffff"/><path d="M 22 0 L 0 0 0 22" fill="none" stroke="#cbd5e1" stroke-width="0.9"/></pattern>
<pattern id="{uid_prefix}-lined" width="100" height="30" patternUnits="userSpaceOnUse"><rect width="100" height="30" fill="#ffffff"/><line x1="0" y1="29" x2="100" y2="29" stroke="#cbd5e1" stroke-width="1"/></pattern>
<pattern id="{uid_prefix}-dots" width="20" height="20" patternUnits="userSpaceOnUse"><rect width="20" height="20" fill="#ffffff"/><circle cx="10" cy="10" r="1.2" fill="#94a3b8"/></pattern>
</defs>
<rect width="{PAGE_W:.0}" height="{PAGE_H:.0}" fill="{PAPER_BG}"/>"##
    );
    svg
}

fn render_first_header(svg: &mut String, spec: &WorksheetSpec) -> f64 {
    let pal = spec.palette;
    let subject_up = format_math_cow(&spec.subject).to_uppercase();
    render_rich_text(svg, MARGIN_X, 74.0, TextStyle::sans(12.5, pal.primary, 700), &subject_up);
    let badge_x = MARGIN_X + est_width(&subject_up, 12.5, false) + 18.0;
    let badge_w = est_width(&spec.badge, 12.0, false) + 20.0;
    let _ = write!(
        svg,
        r##"<rect x="{badge_x:.1}" y="57" width="{badge_w:.1}" height="22" rx="5" fill="{SOFT_BG}" stroke="{BORDER_COLOR}" stroke-width="1"/>"##
    );
    render_rich_text(
        svg,
        badge_x + 10.0,
        72.5,
        TextStyle::sans(12.0, INK_DARK, 600),
        &spec.badge,
    );

    let mut ty = 108.0;
    for line in wrap_lines(&spec.title, CONTENT_W - 180.0, 26.0, false) {
        render_rich_text(svg, MARGIN_X, ty, TextStyle::sans(26.0, INK_DARK, 700), &line);
        ty += 32.0;
    }

    let right_x = PAGE_W - MARGIN_X;
    let dur = format!("Richtzeit: {}", spec.duration);
    render_rich_text(
        svg,
        right_x - est_width(&dur, 12.5, false),
        72.0,
        TextStyle::sans(12.5, INK_MUTED, 500),
        &dur,
    );
    if spec.total_points > 0 {
        let score_label = format!("/ {} Pkt", spec.total_points);
        let blank_w = 40.0;
        let box_w = blank_w + 8.0 + est_width(&score_label, 14.0, false) + 24.0;
        let bx = right_x - box_w;
        let _ = write!(
            svg,
            r##"<rect x="{bx:.1}" y="82" width="{box_w:.1}" height="32" rx="6" fill="{SOFT_BG}" stroke="{BORDER_COLOR}" stroke-width="1"/><line x1="{:.1}" y1="105" x2="{:.1}" y2="105" stroke="{INK_DARK}" stroke-width="1.2"/>"##,
            bx + 12.0,
            bx + 12.0 + blank_w
        );
        render_plain_text(
            svg,
            bx + 12.0 + blank_w + 8.0,
            103.0,
            TextStyle::sans(14.0, INK_DARK, 600),
            &score_label,
        );
    }

    let rule_y = ty.max(126.0) + 6.0;
    let _ = write!(
        svg,
        r##"<line x1="{MARGIN_X:.1}" y1="{rule_y:.1}" x2="{right_x:.1}" y2="{rule_y:.1}" stroke="{}" stroke-width="2.5"/>"##,
        pal.primary
    );
    rule_y + 24.0
}

fn render_continuation_header(svg: &mut String, spec: &WorksheetSpec, label: &str) -> f64 {
    render_rich_text(
        svg,
        MARGIN_X,
        66.0,
        TextStyle::sans(13.0, INK_MUTED, 600),
        &format!("{} · {label}", spec.title),
    );
    let _ = write!(
        svg,
        r##"<line x1="{MARGIN_X:.1}" y1="78" x2="{:.1}" y2="78" stroke="{}" stroke-width="1.5"/>"##,
        PAGE_W - MARGIN_X,
        spec.palette.primary
    );
    104.0
}

fn close_svg_with_footer(
    svg: &mut String,
    spec: &WorksheetSpec,
    page_no: usize,
    total_pages: usize,
) {
    let _ = write!(
        svg,
        r##"<line x1="{MARGIN_X:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="#e4e4e7" stroke-width="1"/>"##,
        FOOTER_Y - 18.0,
        PAGE_W - MARGIN_X,
        FOOTER_Y - 18.0
    );
    let left = format!("Impala67 · {}", spec.subject);
    let right = format!("Seite {page_no} / {total_pages}");
    render_rich_text(svg, MARGIN_X, FOOTER_Y, TextStyle::sans(12.0, INK_MUTED, 400), &left);
    render_rich_text(
        svg,
        PAGE_W - MARGIN_X - est_width(&right, 12.0, false),
        FOOTER_Y,
        TextStyle::sans(12.0, INK_MUTED, 400),
        &right,
    );
    svg.push_str("</svg>");
}

struct PageDraft {
    svg: String,
    ocr: String,
    is_solution: bool,
}

pub fn render_worksheet(input: &Value) -> Result<WorksheetOutput, String> {
    let spec = parse_worksheet(input)?;

    // 1) Aufgabenblöcke auf Seiten verteilen.
    let mut drafts: Vec<PageDraft> = Vec::new();
    let mut uid = String::from("p1");
    let mut cur_svg = svg_open(&uid);
    let mut cur_ocr = format!("{}\n{}\n", spec.subject, spec.title);
    let mut y = render_first_header(&mut cur_svg, &spec);
    let mut first_on_page = true;

    for block in &spec.blocks {
        let bh = measure_block(block);
        if !first_on_page && y + bh > MAX_Y {
            drafts.push(PageDraft { svg: cur_svg, ocr: cur_ocr, is_solution: false });
            let p_idx = drafts.len() + 1;
            uid = format!("p{p_idx}");
            cur_svg = svg_open(&uid);
            cur_ocr = format!("{} (Seite {p_idx})\n", spec.title);
            y = render_continuation_header(&mut cur_svg, &spec, "Fortsetzung");
        }
        render_block_svg(&mut cur_svg, y, bh, block, spec.palette, &uid);
        push_block_ocr(&mut cur_ocr, block);
        y += bh + BLOCK_GAP;
        first_on_page = false;
    }
    drafts.push(PageDraft { svg: cur_svg, ocr: cur_ocr, is_solution: false });

    // 2) Optionale Lösungsseite(n) hinten anhängen.
    if spec.include_solutions {
        let sols = solution_entries(&spec.blocks);
        if !sols.is_empty() {
            let mut sol_svg = svg_open(&format!("p{}", drafts.len() + 1));
            let mut sol_ocr = format!("Lösungsblatt · {}\n", spec.title);
            let mut sy = render_continuation_header(&mut sol_svg, &spec, "Lösungsblatt");
            let mut first_sol = true;

            for (head, body) in sols {
                let lines = wrap_lines(&body, CONTENT_W - 36.0, 14.5, false);
                let card_h = 36.0 + (lines.len() as f64) * 21.0 + 14.0;
                if !first_sol && sy + card_h > MAX_Y {
                    drafts.push(PageDraft { svg: sol_svg, ocr: sol_ocr, is_solution: true });
                    sol_svg = svg_open(&format!("p{}", drafts.len() + 1));
                    sol_ocr = format!("Lösungsblatt · {} (Forts.)\n", spec.title);
                    sy = render_continuation_header(&mut sol_svg, &spec, "Lösungsblatt");
                }
                let _ = write!(
                    sol_svg,
                    r##"<rect x="{MARGIN_X:.1}" y="{sy:.1}" width="{CONTENT_W:.1}" height="{card_h:.1}" rx="8" fill="{SOFT_BG}" stroke="{BORDER_COLOR}" stroke-width="1"/>"##
                );
                render_rich_text(
                    &mut sol_svg,
                    MARGIN_X + 18.0,
                    sy + 24.0,
                    TextStyle::sans(15.0, spec.palette.primary, 700),
                    &head,
                );
                let mut ly = sy + 46.0;
                for line in lines {
                    render_rich_text(
                        &mut sol_svg,
                        MARGIN_X + 18.0,
                        ly,
                        TextStyle::sans(14.5, INK_DARK, 400),
                        &line,
                    );
                    ly += 21.0;
                }
                let _ = writeln!(sol_ocr, "{head}: {body}");
                sy += card_h + 14.0;
                first_sol = false;
            }
            drafts.push(PageDraft { svg: sol_svg, ocr: sol_ocr, is_solution: true });
        }
    }

    let total_pages = drafts.len();
    let pages = drafts
        .into_iter()
        .enumerate()
        .map(|(i, mut d)| {
            close_svg_with_footer(&mut d.svg, &spec, i + 1, total_pages);
            WorksheetPage {
                svg: d.svg,
                ocr_text: d.ocr.trim().to_owned(),
                is_solution: d.is_solution,
            }
        })
        .collect();

    Ok(WorksheetOutput {
        title: spec.title,
        subject: spec.subject,
        total_points: spec.total_points,
        pages,
    })
}

// ---------------------------------------------------------------------------
// Tests

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parst_lueckentext_und_mathe() {
        let out = render_worksheet(&json!({
            "title": "DGL & Bänder",
            "subject": "Mathe",
            "include_solutions": true,
            "blocks": [
                { "type": "merksatz", "text": "Es gilt $\\frac{dy}{g(y)} = f(x)\\,dx$ mit $\\alpha \\le \\beta$." },
                { "type": "lueckentext", "text": "Das {{Valenzband}} liegt unter der {{Bandlücke}}." },
                { "type": "rechenbox", "prompt": "Löse $y' = 2x$", "solution": "$y = x^2 + C$" }
            ]
        }))
        .unwrap();

        assert_eq!(out.pages.len(), 2);
        assert!(!out.pages[0].is_solution);
        assert!(out.pages[1].is_solution);
        assert!(out.pages[0].svg.contains("<svg "));
        assert!(out.pages[0].svg.contains("dy/g(y)"));
        assert!(out.pages[0].svg.contains("α ≤ β"));
        assert!(out.pages[0].svg.contains("Wortbank:"));
        assert!(out.pages[1].ocr_text.contains("Valenzband"));
        assert!(out.pages[1].ocr_text.contains("x^2 + C"));
    }

    #[test]
    fn bricht_viele_bloecke_auf_mehrere_seiten_um() {
        let blocks: Vec<Value> = (1..=6)
            .map(|i| json!({ "type": "rechenbox", "title": format!("Aufgabe {i}"), "prompt": "Rechne.", "height": "lg" }))
            .collect();
        let out = render_worksheet(&json!({ "title": "Lang", "blocks": blocks })).unwrap();
        assert!(out.pages.len() >= 2, "erwartet Seitenumbruch, bekam {} Seite(n)", out.pages.len());
        assert!(out.pages[0].svg.contains(&format!("Seite 1 / {}", out.pages.len())));
    }

    #[test]
    fn lehnt_ungueltige_eingaben_ab() {
        assert!(render_worksheet(&json!({ "title": "", "blocks": [] })).is_err());
        assert!(render_worksheet(&json!({ "title": "X", "blocks": [{ "type": "unbekannt" }] })).is_err());
        assert!(
            render_worksheet(&json!({ "title": "X", "blocks": [{ "type": "lueckentext", "text": "Ohne Lücke" }] }))
                .is_err()
        );
    }

    fn page_svg(blocks: Value) -> String {
        render_worksheet(&json!({ "title": "T", "blocks": blocks })).unwrap().pages[0].svg.clone()
    }

    #[test]
    fn fehlersuche_setzt_formeln_und_laesst_code_woertlich() {
        let out = render_worksheet(&json!({
            "title": "T",
            "include_solutions": true,
            "blocks": [{ "type": "fehlersuche", "lines": [
                { "code": "$v_g = \\frac{1}{\\hbar} \\frac{dE}{dk}$", "error": "$m^* = \\hbar k$" },
                "x = a_b + c"
            ] }]
        }))
        .unwrap();
        let svg = &out.pages[0].svg;
        assert!(svg.contains("1/ħ dE/dk"), "{svg}");
        assert!(!svg.contains('$') && !svg.contains("\\frac"));
        assert!(svg.contains(">x = a_b + c</text>"), "Code ohne $ bleibt wörtlich");
        assert!(out.pages[1].svg.contains("ħ k") && !out.pages[1].svg.contains("\\hbar"));
    }

    #[test]
    fn mathe_text_dezimalkomma_wurzel_und_befehlsnamen() {
        assert_eq!(format_math_text("$E_g = 1{,}12\\,eV$"), "E_g = 1,12 eV");
        assert_eq!(format_math_text("\\sqrt{N_C N_V}"), "√(N_C N_V)");
        assert_eq!(format_math_text("\\sqrt{x} + \\sqrt{\\pi}"), "√x + √π");
        // Ganzer Befehlsname statt Präfix: `\le` darf `\left`, `\in` darf `\int` nicht zerschießen.
        assert_eq!(format_math_text("\\left( \\int x \\right)"), "( ∫ x )");
        assert_eq!(format_math_text("N_D \\gg n_i"), "N_D ≫ n_i");
    }

    #[test]
    fn leerzeichen_nach_tiefstellung_bleiben_erhalten() {
        let svg = page_svg(json!([{ "type": "merksatz", "text": "$n_i$ für $E_g = 1$" }]));
        assert!(svg.contains(r#"xml:space="preserve""#));
        assert!(svg.contains("> für E</tspan>"), "{svg}");
        assert!(svg.contains("> = 1</tspan>"), "{svg}");
    }

    #[test]
    fn indizes_im_exponenten_werden_verschachtelt() {
        let svg = page_svg(json!([{ "type": "merksatz", "text": "$e^{(E-E_F)/k_B T}$" }]));
        assert!(!svg.contains("E_F") && !svg.contains("k_B"), "{svg}");
        assert!(svg.contains(">F</tspan>") && svg.contains(">B</tspan>"));
    }

    #[test]
    fn punktekasten_zeichnet_echte_schreiblinie() {
        let svg = page_svg(json!([{ "type": "rechenbox", "prompt": "Rechne.", "points": 24 }]));
        assert!(svg.contains(">/ 24 Pkt</text>"), "{svg}");
        assert!(!svg.contains("____") && !svg.contains(">_<"));
    }

    #[test]
    fn matrix_ergaenzt_fehlende_kopfzelle_der_beschriftung() {
        let spec = parse_worksheet(&json!({ "title": "T", "blocks": [{ "type": "matrix", "headers": ["Si", "Ge"],
            "rows": [{ "label": "E_g", "cells": ["1,12", "0,66"] }] }] }))
        .unwrap();
        let Block::Matrix { headers, .. } = &spec.blocks[0] else { panic!() };
        assert_eq!(headers, &["", "Si", "Ge"]);
        let full = parse_worksheet(&json!({ "title": "T", "blocks": [{ "type": "matrix", "headers": ["", "Si", "Ge"],
            "rows": [{ "label": "E_g", "cells": ["1,12", "0,66"] }] }] }))
        .unwrap();
        let Block::Matrix { headers, .. } = &full.blocks[0] else { panic!() };
        assert_eq!(headers.len(), 3);
    }

    #[test]
    fn two_col_text_in_normaler_schrift() {
        let svg = page_svg(json!([{ "type": "two_col", "left": [{ "name": "A", "body": "Fließtext" }] }]));
        assert!(!svg.contains(FONT_MONO), "{svg}");
    }

    #[test]
    fn mathe_funktionen_akzente_und_mengen() {
        assert_eq!(format_math_text("$\\sin(x) + \\cos(x) + \\ln(y)$"), "sin(x) + cos(x) + ln(y)");
        assert_eq!(format_math_text("$\\dot{x} + \\ddot{x} = \\tilde{C}$"), "x\u{0307} + x\u{0308} = C\u{0303}");
        assert_eq!(format_math_text("$\\dot{\\theta}, \\hat{\\omega}, \\vec{F}, \\bar{z}$"), "θ\u{0307}, ω\u{0302}, F\u{20D7}, z\u{0304}");
        assert_eq!(format_math_text("$x \\in \\mathbb{R}, \\{a, b\\}$"), "x ∈ ℝ, {a, b}");
        assert_eq!(format_math_text("$\\left. \\frac{dy}{dx} \\right|_{0}$"), " dy/dx |_{0}");
    }

    #[test]
    fn markdown_fett_wird_als_tspan_gerendert_und_im_ocr_bereinigt() {
        let out = render_worksheet(&json!({
            "title": "T",
            "blocks": [
                { "type": "merksatz", "text": "Beachte **wichtiges Gesetz** und **E_g**!" },
                { "type": "fehlersuche", "lines": ["y = x**2"] }
            ]
        }))
        .unwrap();
        let svg = &out.pages[0].svg;
        assert!(svg.contains(r#"font-weight="700">wichtiges Gesetz</tspan>"#), "{svg}");
        assert!(!svg.contains("**wichtiges"), "{svg}");
        assert!(svg.contains(">y = x**2</text>"), "Code-** bleibt erhalten");
        assert!(out.pages[0].ocr_text.contains("Beachte wichtiges Gesetz und E_g!"));
        assert!(!out.pages[0].ocr_text.contains("**wichtiges"));
    }

    #[test]
    fn markdown_fett_bleibt_ueber_zeilenumbruch_erhalten() {
        let lines = wrap_lines(
            "Anfang **sehr langer fetter Text der sicher umbricht** Ende",
            180.0,
            16.0,
            false,
        );
        assert!(lines.len() >= 2, "{lines:?}");
        for line in &lines {
            assert!(count_bold_markers(line).is_multiple_of(2), "unbalancierte ** in Zeile: {line:?}");
        }
    }
}

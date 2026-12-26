use serde_json::{Value, json};

use crate::doc::{PAGE_H, PAGE_W};

pub(super) const PAPER_BG: &str = "#fcfbf8";
pub(super) const INK_DARK: &str = "#18181b";
pub(super) const INK_MUTED: &str = "#52525b";
pub(super) const BORDER_COLOR: &str = "#d4d4d8";
pub(super) const SOFT_BG: &str = "#f4f4f0";
pub(super) const FONT_SANS: &str = "ui-sans-serif, system-ui, -apple-system, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif";
pub(super) const FONT_MONO: &str = "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace";

pub(super) const MARGIN_X: f64 = 64.0;
pub(super) const CONTENT_W: f64 = PAGE_W - 2.0 * MARGIN_X;
pub(super) const FOOTER_Y: f64 = PAGE_H - 42.0;
pub(super) const MAX_Y: f64 = FOOTER_Y - 24.0;
pub(super) const BLOCK_GAP: f64 = 24.0;
pub(super) const BODY_FONT: f64 = 16.5;
pub(super) const BODY_LH: f64 = 24.0;
pub(super) const INDENT_X: f64 = MARGIN_X + 36.0;
pub(super) const INDENT_W: f64 = CONTENT_W - 36.0;

pub(super) fn eq_any_ci(s: &str, opts: &[&str]) -> bool {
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
    pub(super) fn parse(s: &str) -> Self {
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
    pub(super) fn parse(s: &str) -> Self {
        let s = s.trim();
        if eq_any_ci(s, &["sm", "s", "klein"]) {
            Self::Sm
        } else if eq_any_ci(s, &["lg", "l", "gross", "groß"]) {
            Self::Lg
        } else {
            Self::Md
        }
    }

    pub(super) fn px(self) -> f64 {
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
    pub(super) fn has_math(&self) -> bool {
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

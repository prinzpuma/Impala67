//! Datenbank-Seiten: wie ein Wert je Spaltenart aussieht (Farbstufen, Breite, deutsches Datum) und
//! die Spalten der Vorlesungsübersicht.

use impala_srs::{Timestamp, civil_from_days};

use crate::relative_time::MONTHS;

/// Spalten für „Als Vorlesungsübersicht“ (Name, Art); die erste Zahlenspalte wird zur Laufnummer.
pub const LECTURE_COLUMNS: [(&str, &str); 8] = [
    ("Thema", "title"),
    ("Nr", "number"),
    ("Datum", "date"),
    ("Schwierigkeit", "select"),
    ("Status", "select"),
    ("Klausurrelevanz", "select"),
    ("Themen", "multi_select"),
    ("Folien", "text"),
];

/// Farbnamen der App-Palette; die Reihenfolge bestimmt die Farbe unbekannter Werte.
const TONES: [&str; 8] = ["blue", "purple", "pink", "green", "orange", "yellow", "red", "gray"];

/// Farbe eines Auswahlwerts: bekannte Stufen sprechend, alles andere stabil aus dem Namen.
pub fn tone(value: &str) -> &'static str {
    match value.to_lowercase().as_str() {
        "leicht" | "niedrig" | "gering" | "erledigt" | "fertig" | "done" | "zusammengefasst" | "bestanden" => "green",
        "mittel" | "in arbeit" | "in bearbeitung" | "in progress" | "teilweise" => "yellow",
        "schwer" | "hoch" | "wichtig" => "orange",
        "sehr schwer" | "sehr hoch" | "offen" => "red",
        "nicht begonnen" | "not started" => "gray",
        _ => {
            // Je Zeichen die erste UTF-16-Einheit, wie die PWA von Anfang an (sonst wechselten Farben).
            let hash = value.chars().fold(0i32, |h, ch| {
                let unit = ch.encode_utf16(&mut [0; 2]).first().copied().unwrap_or(0);
                h.wrapping_mul(31).wrapping_add(i32::from(unit))
            });
            TONES[hash.unsigned_abs() as usize % TONES.len()]
        }
    }
}

/// Wie breit ein Feld im Raster steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    Single,
    Double,
    Full,
}

impl Width {
    pub fn as_str(self) -> &'static str {
        match self {
            Width::Single => "single",
            Width::Double => "double",
            Width::Full => "full",
        }
    }
}

/// Anzeige und Bedienung eines Werts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub width: Width,
    /// Berechnete oder von Notion verwaltete Spalten.
    pub read_only: bool,
    /// Kalender statt Textfeld: nur für leere und echte ISO-Tage. Bereiche und Freitext bleiben Text, sonst
    /// gingen sie beim Speichern verloren.
    pub date_field: bool,
    /// Angezeigter Text; leer bei Auswahlwerten und leeren Feldern.
    pub text: String,
    /// Auswahlwerte mit ihrer Farbe.
    pub pills: Vec<(String, &'static str)>,
}

pub fn cell(kind: &str, raw: &str) -> Cell {
    let date = (kind == "date").then(|| parse_day(raw)).flatten();
    let pills = match kind {
        // Mehrfachauswahl (Themen o. Ä.) bleibt neutral grau: Farbe nur dort, wo sie eine Stufe bedeutet.
        "multi_select" => pills(raw.split(','), |_| "gray"),
        "select" | "status" => pills(std::iter::once(raw), tone),
        _ => Vec::new(),
    };
    let is_choice = matches!(kind, "multi_select" | "select" | "status");
    Cell {
        width: match kind {
            "multi_select" => Width::Full,
            "text" | "rich_text" | "url" | "email" => Width::Double,
            _ => Width::Single,
        },
        read_only: matches!(
            kind,
            "formula"
                | "rollup"
                | "created_time"
                | "last_edited_time"
                | "created_by"
                | "last_edited_by"
                | "people"
                | "relation"
                | "files"
                | "button"
                | "unique_id"
                | "verification"
        ),
        date_field: kind == "date" && (raw.is_empty() || date.is_some()),
        text: match date {
            Some((y, m, d)) => format!("{d}. {} {y}", MONTHS[(m - 1) as usize]),
            None if is_choice => String::new(),
            None => raw.to_owned(),
        },
        pills,
    }
}

fn pills<'a>(
    values: impl Iterator<Item = &'a str>,
    tone: impl Fn(&str) -> &'static str,
) -> Vec<(String, &'static str)> {
    values.map(str::trim).filter(|v| !v.is_empty()).map(|v| (v.to_owned(), tone(v))).collect()
}

/// „JJJJ-MM-TT“ als echter Kalendertag; „2024-02-31“ ist keiner.
fn parse_day(raw: &str) -> Option<(i64, i64, i64)> {
    let digits = |r: std::ops::Range<usize>| raw.get(r)?.bytes().all(|b| b.is_ascii_digit()).then_some(());
    if raw.len() != 10 || raw.get(4..5) != Some("-") || raw.get(7..8) != Some("-") {
        return None;
    }
    digits(0..4).and(digits(5..7)).and(digits(8..10))?;
    let days = Timestamp::parse_iso(raw)?.local_days(&0);
    let (y, m, d) = civil_from_days(days);
    (format!("{y:04}-{m:02}-{d:02}") == raw).then_some((y, m, d))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn farben_wie_die_pwa() {
        assert_eq!([tone("Sehr schwer"), tone("MITTEL"), tone("erledigt")], ["red", "yellow", "green"]);
        // Erwartung aus der bisherigen Formel in db-view.js.
        assert_eq!([tone("Eher nicht"), tone("🎯 Ziel"), tone("Relevant"), tone("Woche 3")], ["orange", "red", "green", "yellow"]);
    }

    #[test]
    fn zellen_je_art() {
        let c = cell("multi_select", "Vektoren, , Matrizen ");
        assert_eq!(c.pills, [("Vektoren".to_owned(), "gray"), ("Matrizen".to_owned(), "gray")]);
        assert_eq!((c.width, c.text.as_str()), (Width::Full, ""));
        let d = cell("date", "2026-03-01");
        assert_eq!((d.text.as_str(), d.date_field), ("1. März 2026", true));
        let range = cell("date", "2026-03-01 bis 2026-03-05");
        assert_eq!((range.text.as_str(), range.date_field), ("2026-03-01 bis 2026-03-05", false));
        let broken = cell("date", "2024-02-31");
        assert_eq!((broken.text.as_str(), broken.date_field), ("2024-02-31", false));
        assert!(cell("date", "").date_field && cell("rollup", "3").read_only);
        assert_eq!(cell("text", "a, b").text, "a, b");
    }
}

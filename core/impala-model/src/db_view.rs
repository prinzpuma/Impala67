//! Anzeige der Felder von Datenbank-Seiten (web/db-view.js): Farbe der Auswahl-Werte, Pillen,
//! deutsches Datum, Breite und Schreibschutz je Spaltentyp, Vorlage „Vorlesungsübersicht“.

use crate::relative_time::MONTHS;

/// Spalten für „Als Vorlesungsübersicht“ (`name`, Typ); die erste Zahlenspalte ist die Laufnummer.
pub const LECTURE_SCHEMA: [(&str, &str); 8] = [
    ("Thema", "title"),
    ("Nr", "number"),
    ("Datum", "date"),
    ("Schwierigkeit", "select"),
    ("Status", "select"),
    ("Klausurrelevanz", "select"),
    ("Themen", "multi_select"),
    ("Folien", "text"),
];

/// Spaltentypen, die die App nur anzeigt (Notion-Importe).
const READ_ONLY: [&str; 12] = [
    "formula",
    "rollup",
    "created_time",
    "last_edited_time",
    "created_by",
    "last_edited_by",
    "people",
    "relation",
    "files",
    "button",
    "unique_id",
    "verification",
];

/// Bekannte Stufen bekommen eine sprechende Farbe.
const TONE_BY_VALUE: [(&str, &str); 21] = [
    ("leicht", "green"),
    ("niedrig", "green"),
    ("gering", "green"),
    ("erledigt", "green"),
    ("fertig", "green"),
    ("done", "green"),
    ("zusammengefasst", "green"),
    ("bestanden", "green"),
    ("mittel", "yellow"),
    ("in arbeit", "yellow"),
    ("in bearbeitung", "yellow"),
    ("in progress", "yellow"),
    ("teilweise", "yellow"),
    ("schwer", "orange"),
    ("hoch", "orange"),
    ("wichtig", "orange"),
    ("sehr schwer", "red"),
    ("sehr hoch", "red"),
    ("offen", "red"),
    ("nicht begonnen", "gray"),
    ("not started", "gray"),
];
const TONES: [&str; 8] = ["blue", "purple", "pink", "green", "orange", "yellow", "red", "gray"];

/// Farbe eines Auswahl-Werts: bekannte Stufe oder eine stabile aus dem Namen, auf allen Geräten gleich.
pub fn db_tone(value: &str) -> &'static str {
    let lower = value.to_lowercase();
    if let Some((_, t)) = TONE_BY_VALUE.iter().find(|(v, _)| *v == lower) {
        return t;
    }
    // `(h * 31 + ch.charCodeAt(0)) | 0` je Codepunkt, dann `Math.abs(h) % 8` wie in der PWA.
    let h = value.chars().fold(0i32, |h, ch| {
        let mut buf = [0u16; 2];
        h.wrapping_mul(31).wrapping_add(i32::from(ch.encode_utf16(&mut buf)[0]))
    });
    TONES[(h.unsigned_abs() % TONES.len() as u32) as usize]
}

/// Ein Wert als Pille mit Farbe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbPill {
    pub text: String,
    pub tone: &'static str,
}

/// Wie ein Feld erscheint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbCell {
    /// Nur anzeigen, nicht bearbeiten.
    pub read_only: bool,
    /// Breite im Raster: 1 oder 2 Spalten, 0 = ganze Zeile.
    pub span: u32,
    /// Als Datumsfeld bearbeiten (nur leer oder echter ISO-Tag; Bereiche/Freitext bleiben Text).
    pub date_input: bool,
    /// Auswahl-Werte als Pillen (leer bei anderen Typen); Mehrfachauswahl bleibt grau.
    pub pills: Vec<DbPill>,
    /// Anzeigetext für alles andere: ISO-Tage deutsch („5. Dez. 2026“), sonst der Wert.
    pub text: String,
}

fn is_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// „2026-12-05“ → „5. Dez. 2026“; ungültige Tage bleiben, wie sie sind.
fn de_date(iso: &str) -> Option<String> {
    let num = |r: std::ops::Range<usize>| iso.get(r)?.parse::<u32>().ok();
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let max = *days.get(m.checked_sub(1)? as usize)?;
    (1..=max).contains(&d).then(|| format!("{d}. {} {y}", MONTHS[(m - 1) as usize]))
}

/// Feld mit Spaltentyp `kind` und Rohwert `raw`.
pub fn db_cell(kind: &str, raw: &str) -> DbCell {
    let pill = matches!(kind, "select" | "status" | "multi_select");
    let pills = if pill {
        let parts: Vec<&str> = if kind == "multi_select" { raw.split(',').collect() } else { vec![raw] };
        parts
            .into_iter()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| DbPill { text: s.to_owned(), tone: if kind == "multi_select" { "gray" } else { db_tone(s) } })
            .collect()
    } else {
        Vec::new()
    };
    let iso = is_iso_date(raw);
    DbCell {
        read_only: READ_ONLY.contains(&kind),
        span: match kind {
            "multi_select" => 0,
            "text" | "rich_text" | "url" | "email" => 2,
            _ => 1,
        },
        date_input: kind == "date" && (raw.is_empty() || iso),
        pills,
        text: if kind == "date" && iso { de_date(raw).unwrap_or_else(|| raw.to_owned()) } else { raw.to_owned() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn farben_wie_pwa() {
        assert_eq!(db_tone("Leicht"), "green");
        assert_eq!(db_tone("Sehr schwer"), "red");
        // Werte aus `tone()` in web/db-view.js (Node).
        for (v, t) in
            [("Analysis", "orange"), ("Klausur", "green"), ("Übung", "blue"), ("😀 Spaß", "red"), ("zzzzzzzz", "blue")]
        {
            assert_eq!(db_tone(v), t, "{v}");
        }
    }

    #[test]
    fn felder() {
        let c = db_cell("multi_select", "Mengen, , Logik ");
        assert_eq!(c.span, 0);
        assert_eq!(
            c.pills,
            vec![DbPill { text: "Mengen".into(), tone: "gray" }, DbPill { text: "Logik".into(), tone: "gray" }]
        );
        assert_eq!(db_cell("select", "offen").pills, vec![DbPill { text: "offen".into(), tone: "red" }]);
        assert!(db_cell("text", "x").pills.is_empty());
        assert_eq!(db_cell("url", "").span, 2);
        assert!(db_cell("rollup", "3").read_only && !db_cell("number", "3").read_only);
        let d = db_cell("date", "2026-03-05");
        assert!(d.date_input);
        assert_eq!(d.text, "5. März 2026");
        assert!(db_cell("date", "").date_input);
        let range = db_cell("date", "2026-03-05 → 2026-03-07");
        assert!(!range.date_input);
        assert_eq!(range.text, "2026-03-05 → 2026-03-07");
        assert_eq!(db_cell("date", "2026-02-30").text, "2026-02-30");
        assert_eq!(db_cell("date", "2024-02-29").text, "29. Feb. 2024");
        assert_eq!(db_cell("text", "2026-03-05").text, "2026-03-05");
    }
}

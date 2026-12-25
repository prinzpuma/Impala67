//! Startseite aller drei Versionen: was über reine Oberfläche hinausgeht.
//!
//! - [`study`]: Lernzeit-Karte mit Tagesuhr und 8-Wochen-Landschaft (früher `web/home-lernzeit.js`)
//! - [`recall`]: Wendekarte „Weißt du's noch?“ (früher je einmal in JS, Kotlin und Swift)
//! - [`subjects`]: Fach-Erkennung auf dem Datenmodell, auch für Lernsitzungen ohne eigenes Fach

pub mod recall;
pub mod study;
pub mod subjects;

/// Minuten für `open` Karten: eigene Denkzeit (Median in ms) plus Aufdecken und Bewerten, höchstens
/// 60 s je Karte; ohne Messwerte (`0`) 20 s. Mindestens eine Minute.
pub fn cards_minutes(open: u32, think_ms: i64) -> u32 {
    let seconds = if think_ms > 0 { (think_ms as f64 / 1000.0 + 4.0).min(60.0) } else { 20.0 };
    ((f64::from(open) * seconds / 60.0).round() as u32).max(1)
}

#[cfg(test)]
mod tests {
    use super::cards_minutes;

    #[test]
    fn kartenzeit() {
        assert_eq!(cards_minutes(0, 0), 1);
        assert_eq!(cards_minutes(9, 0), 3);
        assert_eq!(cards_minutes(10, 8000), 2);
        assert_eq!(cards_minutes(2, 500_000), 2);
    }
}

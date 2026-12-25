//! Zeitangaben und Begrüßung der Startseite (früher `when()` in `home-view.js`, `HomeFormat.whenText`
//! der iPad-App und `whenText` in `HomeState.kt`; Begrüßung aus `render.js`/`chat-start.js`).
//!
//! Abweichung von der PWA: „gestern“ und Wochentag zählen Kalendertage der Ortszeit statt 24-h-Schritte
//! ab Mitternacht (wie die Apps) – an Tagen mit Zeitumstellung stimmt das, die PWA lag dort eine Stunde daneben.

use impala_srs::{LocalZone, MS_PER_DAY, MS_PER_MINUTE, Timestamp, civil_from_days};

pub(crate) const WEEKDAYS: [&str; 7] = ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"];
/// Wie `Intl.DateTimeFormat("de-DE", { month: "short" })`.
pub(crate) const MONTHS: [&str; 12] =
    ["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.", "Dez."];

/// „gerade eben“, „vor 5 Min.“, „heute 14:02“, „gestern 09:15“, „Montag“, „8. Dez.“; ungültig: „“.
pub fn relative_time(iso: &str, now_ms: i64, zone: &dyn LocalZone) -> String {
    let Some(t) = Timestamp::parse_iso(iso) else {
        return String::new();
    };
    let min = ((now_ms - t.0) as f64 / MS_PER_MINUTE as f64 + 0.5).floor() as i64;
    if min < 1 {
        return "gerade eben".into();
    }
    if min < 60 {
        return format!("vor {min} Min.");
    }
    let local = t.local_millis(zone);
    let minute_of_day = local.rem_euclid(MS_PER_DAY) / MS_PER_MINUTE;
    let time = format!("{:02}:{:02}", minute_of_day / 60, minute_of_day % 60);
    let days = t.local_days(zone);
    match Timestamp(now_ms).local_days(zone) - days {
        ..=0 => format!("heute {time}"),
        1 => format!("gestern {time}"),
        2..=6 => weekday_name(days).into(),
        _ => short_date(days),
    }
}

/// „8. Dez.“ für Tage seit 1970.
pub fn short_date(days: i64) -> String {
    let (_, m, d) = civil_from_days(days);
    format!("{d}. {}", MONTHS[(m - 1) as usize])
}

/// Wochentag für Tage seit 1970: Montag = 0 … Sonntag = 6.
pub fn weekday_of(days: i64) -> usize {
    (days + 3).rem_euclid(7) as usize
}

/// „Montag“ … „Sonntag“ für Tage seit 1970.
pub fn weekday_name(days: i64) -> &'static str {
    WEEKDAYS[weekday_of(days)]
}

const MONTHS_LONG: [&str; 12] = [
    "Januar",
    "Februar",
    "März",
    "April",
    "Mai",
    "Juni",
    "Juli",
    "August",
    "September",
    "Oktober",
    "November",
    "Dezember",
];

/// Überschrift einer nach Zeit gruppierten Liste (Chats): „Heute“, „Gestern“, „Letzte 7 Tage“,
/// sonst „November 2026“; ungültig: „“.
pub fn day_group(iso: &str, now_ms: i64, zone: &dyn LocalZone) -> String {
    let Some(t) = Timestamp::parse_iso(iso) else {
        return String::new();
    };
    let days = t.local_days(zone);
    match Timestamp(now_ms).local_days(zone) - days {
        ..=0 => "Heute".into(),
        1 => "Gestern".into(),
        2..=7 => "Letzte 7 Tage".into(),
        _ => {
            let (y, m, _) = civil_from_days(days);
            format!("{} {y}", MONTHS_LONG[(m - 1) as usize])
        }
    }
}

/// Begrüßung nach Stunde der Ortszeit (0–23).
pub fn greeting(hour: u32) -> &'static str {
    match hour {
        0..5 => "Gute Nacht",
        5..11 => "Guten Morgen",
        11..18 => "Guten Tag",
        _ => "Guten Abend",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Dienstag, 8. Dezember 2026, 15:00 MEZ
    const NOW: i64 = 1_796_738_400_000;
    const MEZ: i64 = 60;

    fn at(iso: &str) -> String {
        relative_time(iso, NOW, &MEZ)
    }

    #[test]
    fn stufen() {
        assert_eq!(Timestamp(NOW).day_key(&MEZ), "2026-12-08");
        assert_eq!(at("2026-12-08T13:59:40.000Z"), "gerade eben");
        assert_eq!(at("2026-12-08T14:00:30.000Z"), "gerade eben");
        assert_eq!(at("2026-12-08T13:55:00.000Z"), "vor 5 Min.");
        assert_eq!(at("2026-12-08T07:02:00.000Z"), "heute 08:02");
        assert_eq!(at("2026-12-07T22:59:00.000Z"), "gestern 23:59");
        assert_eq!(at("2026-12-07T05:00:00Z"), "gestern 06:00");
        assert_eq!(at("2026-12-06T12:00:00.000Z"), "Sonntag");
        assert_eq!(at("2026-12-02T12:00:00.000Z"), "Mittwoch");
        assert_eq!(at("2026-12-01T12:00:00.000Z"), "1. Dez.");
        assert_eq!(at("2026-03-09T12:00:00.000Z"), "9. März");
        assert_eq!(at("2026-12-09T12:00:00.000Z"), "gerade eben");
        assert_eq!(at("kein Datum"), "");
        assert_eq!(at(""), "");
    }

    #[test]
    fn gruppen() {
        let g = |iso| day_group(iso, NOW, &MEZ);
        assert_eq!(g("2026-12-07T23:30:00Z"), "Heute");
        assert_eq!(g("2026-12-07T22:30:00Z"), "Gestern");
        assert_eq!(g("2026-12-01T12:00:00Z"), "Letzte 7 Tage");
        assert_eq!(g("2026-11-30T12:00:00Z"), "November 2026");
        assert_eq!(g("kein Datum"), "");
    }

    #[test]
    fn begruessung() {
        assert_eq!(greeting(0), "Gute Nacht");
        assert_eq!(greeting(4), "Gute Nacht");
        assert_eq!(greeting(5), "Guten Morgen");
        assert_eq!(greeting(11), "Guten Tag");
        assert_eq!(greeting(17), "Guten Tag");
        assert_eq!(greeting(18), "Guten Abend");
        assert_eq!(greeting(23), "Guten Abend");
    }
}

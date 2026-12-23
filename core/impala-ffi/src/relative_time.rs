//! Zeitangaben der Startseite wie die PWA (`impala_model::relative_time`, `learning_time::format_duration`).

use std::sync::Arc;

use crate::zone::{DeviceZone, local_zone};

/// „gerade eben“, „vor 5 Min.“, „heute 14:02“, „gestern …“, Wochentag, „8. Dez.“; ungültig: „“.
#[uniffi::export]
pub fn relative_time(iso: String, now_ms: i64, zone: Arc<dyn DeviceZone>) -> String {
    impala_model::relative_time::relative_time(&iso, now_ms, &local_zone(zone))
}

/// Überschrift der Chatliste: „Heute“, „Gestern“, „Letzte 7 Tage“, „November 2026“; ungültig: „“.
#[uniffi::export]
pub fn day_group(iso: String, now_ms: i64, zone: Arc<dyn DeviceZone>) -> String {
    impala_model::relative_time::day_group(&iso, now_ms, &local_zone(zone))
}

/// „Gute Nacht“ / „Guten Morgen“ / „Guten Tag“ / „Guten Abend“ nach Stunde der Ortszeit.
#[uniffi::export]
pub fn greeting(hour: u32) -> String {
    impala_model::relative_time::greeting(hour).into()
}

/// Lernzeit: „45 Min“, „2 h“, „1 h 30“.
#[uniffi::export]
pub fn format_duration(minutes: f64) -> String {
    impala_model::learning_time::format_duration(minutes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texte() {
        let now = 1_796_738_400_000; // 08.12.2026 14:00 UTC
        assert_eq!(relative_time("2026-12-08T13:55:00Z".into(), now, crate::zone::utc()), "vor 5 Min.");
        assert_eq!(relative_time("2026-12-07T09:05:00Z".into(), now, crate::zone::utc()), "gestern 09:05");
        assert_eq!(greeting(9), "Guten Morgen");
        assert_eq!(format_duration(90.0), "1 h 30");
    }
}

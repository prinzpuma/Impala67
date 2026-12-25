//! Rechenhilfen: nachsichtige Zahlen alter Karten und die Streuung der Intervalle.

pub(crate) const MAX_INTERVAL_DAYS: i64 = 36_500;
pub(crate) const MIN_STABILITY: f64 = 0.1;

/// JS `Math.round`: halbe Werte Richtung +∞.
pub(crate) fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// `Number(x) || fallback`: 0 und NaN gelten als fehlend.
pub(crate) fn or(x: f64, fallback: f64) -> f64 {
    if x == 0.0 || x.is_nan() { fallback } else { x }
}

/// Abrufwahrscheinlichkeit nach `t` Tagen bei `s` Tagen bis 90 % (Kurve von FSRS-5) – für Lernstände
/// ohne passenden FSRS-7-Zustand.
pub(crate) fn power_curve(t: f64, s: f64) -> f64 {
    (1.0 + 19.0 / 81.0 * (t / s)).powf(-0.5)
}

/// Anki-Fuzz: Spielraum je Intervall-Band, `sample` gleichverteilt in [0, 1).
pub(crate) fn fuzz_days(days: i64, sample: f64) -> i64 {
    if days < 3 {
        return days; // JS: days < 2.5 bei ganzen Tagen
    }
    let d = days as f64;
    let mut delta = 1.0;
    for (lo, hi, f) in [(2.5, 7.0, 0.15), (7.0, 20.0, 0.1), (20.0, f64::INFINITY, 0.05)] {
        delta += f * (d.min(hi) - lo).max(0.0);
    }
    let min = 2.0_f64.max(js_round(d - delta));
    let max = min.max(js_round(d + delta));
    (min + (sample.clamp(0.0, 1.0) * (max - min + 1.0)).floor().min(max - min)) as i64
}

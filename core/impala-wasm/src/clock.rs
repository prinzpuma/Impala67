//! Sync-Uhr der PWA (`U.now`/`U.observeTime` in `web/util.js`): dieselbe hybride logische Uhr wie in
//! den Apps (`impala_model::clock`). Eine Instanz je Seite; die Wanduhr reicht JS herein.

use std::cell::RefCell;

use impala_model::clock::Clock;
use wasm_bindgen::prelude::*;

thread_local! {
    static CLOCK: RefCell<Clock> = RefCell::new(Clock::default());
}

/// Nächster Event-Zeitstempel (ISO) bei Wanduhr `wall` (`Date.now()`); nie gleich oder früher als der vorige.
#[wasm_bindgen(js_name = clockNow)]
pub fn clock_now(wall: f64) -> String {
    CLOCK.with(|c| c.borrow_mut().now_at(wall as i64))
}

/// Fremden Zeitstempel sehen: `true`, wenn die Uhr ihn übernommen hat (höchstens 24 h voraus).
#[wasm_bindgen(js_name = clockObserve)]
pub fn clock_observe(iso: &str, wall: f64) -> bool {
    CLOCK.with(|c| c.borrow_mut().observe_at(iso, wall as i64))
}

/// Gemessener Versatz der Geräteuhr in ms (positiv = Gerät geht vor).
#[wasm_bindgen(js_name = clockSetOffset)]
pub fn clock_set_offset(ms: f64) {
    CLOCK.with(|c| c.borrow_mut().set_offset(if ms.is_finite() { ms.round() as i64 } else { 0 }));
}

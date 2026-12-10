//! Kleine Sync-Helfer für die Apps: Schlüssel, Wartezeiten, Ping, Speicheranzeige.

use super::*;

/// Neuer Sync-Schlüssel (`impala-xxxx-…`).
#[uniffi::export]
pub fn generate_sync_key() -> Result<String, SyncFailure> {
    SyncKey::generate(&OsRandom)
        .map(|k| k.as_str().to_owned())
        .map_err(|e| SyncFailure::InvalidKey { reason: e.to_string() })
}

/// Wartezeit vor dem n-ten Wiederholversuch nach einem `retryable`-Fehler.
#[uniffi::export]
pub fn sync_retry_delay_ms(attempt: u32) -> u64 {
    impala_sync::retry_delay_ms(attempt)
}

/// Wartezeit vor dem n-ten WebSocket-Neuaufbau (ab 1, mit Streuung).
#[uniffi::export]
pub fn sync_reconnect_delay_ms(attempt: u32) -> u64 {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    impala_sync::reconnect_delay_ms(attempt, 0.8 + f64::from(nanos % 400) / 1000.0)
}

#[uniffi::export]
pub fn ws_ping_message() -> String {
    WS_PING_MESSAGE.to_owned()
}

#[uniffi::export]
pub fn ws_ping_interval_ms() -> u64 {
    WS_PING_INTERVAL_MS
}

/// Speicheranzeige vor dem ersten Abruf.
#[uniffi::export]
pub fn format_sync_usage(bytes: f64) -> String {
    format_storage_usage(bytes, None).formatted
}

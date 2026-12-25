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

/// Verbindungsdaten aus einem Kopplungs-Link oder QR-Code.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SyncPairing {
    pub url: String,
    pub key: String,
}

/// Kopplungs-Link (auf die veröffentlichte PWA) für ein weiteres Gerät.
#[uniffi::export]
pub fn sync_pairing_link(url: String, key: String) -> String {
    impala_sync::pairing_link(impala_sync::PWA_URL, &url, &key)
}

/// Liest Kopplungs-Link, rohes JSON oder nur die Base64-Daten; `None`, wenn URL oder Schlüssel fehlen.
#[uniffi::export]
pub fn parse_sync_pairing(scanned: String) -> Option<SyncPairing> {
    impala_sync::parse_pairing(&scanned).map(|p| SyncPairing { url: p.url, key: p.key })
}

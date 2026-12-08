//! Kopplungslink für den Cloudflare-Sync: `<App-Adresse>#cf-pair=<Base64(JSON {url, key})>`, als
//! QR-Code oder kopierter Link (settings.js `handleCfPairing`, qr-scanner.js `parseCfPairingData`).

use impala_crypto::{base64_decode, base64_encode};

/// Präfix des Hash-Fragments im Kopplungslink.
pub const PAIRING_HASH: &str = "#cf-pair=";

/// Verbindungsdaten aus einem Kopplungscode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pairing {
    pub url: String,
    pub key: String,
}

/// Adresse der PWA: Ziel der Kopplungslinks aus den nativen Apps (die PWA nimmt ihre eigene).
pub const PWA_URL: &str = "https://prinzpuma.github.io/Impala67/";

/// Kopplungslink auf die App unter `app_url` (ohne Hash).
pub fn pairing_link(app_url: &str, url: &str, key: &str) -> String {
    let json = serde_json::json!({ "url": url, "key": key }).to_string();
    format!("{app_url}{PAIRING_HASH}{}", base64_encode(json.as_bytes()))
}

/// Kopplungslink (oder nur sein Hash), rohes JSON oder nur die Base64-Daten auslesen. `None`, wenn
/// Adresse oder Schlüssel fehlen. Nimmt auch URL-sicheres Base64 und prozentkodiertes Padding an.
pub fn parse_pairing(scanned: &str) -> Option<Pairing> {
    let text = scanned.trim();
    if let Some(at) = text.find(PAIRING_HASH) {
        return from_base64(&text[at + PAIRING_HASH.len()..]);
    }
    from_json(text.as_bytes()).or_else(|| from_base64(text))
}

fn from_json(raw: &[u8]) -> Option<Pairing> {
    let v: serde_json::Value = serde_json::from_slice(raw).ok()?;
    let field = |name: &str| v.get(name)?.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    Some(Pairing { url: field("url")?, key: field("key")? })
}

fn from_base64(raw: &str) -> Option<Pairing> {
    let s = raw.replace("%3D", "=").replace("%3d", "=").replace("%2B", "+").replace("%2b", "+");
    let s = s.replace("%2F", "/").replace("%2f", "/").replace('-', "+").replace('_', "/");
    from_json(&base64_decode(&s)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_und_zurueck() {
        let link = pairing_link(PWA_URL, "https://sync.example.workers.dev", "impala-ääää");
        // Wie `btoa(unescape(encodeURIComponent(JSON.stringify({url, key}))))` in der PWA.
        assert_eq!(
            link,
            "https://prinzpuma.github.io/Impala67/#cf-pair=\
             eyJ1cmwiOiJodHRwczovL3N5bmMuZXhhbXBsZS53b3JrZXJzLmRldiIsImtleSI6ImltcGFsYS3DpMOkw6TDpCJ9"
        );
        let p = parse_pairing(&link).unwrap();
        assert_eq!((p.url.as_str(), p.key.as_str()), ("https://sync.example.workers.dev", "impala-ääää"));
        let payload = &link[link.find('=').unwrap() + 1..];
        assert_eq!(parse_pairing(payload), Some(p.clone()));
        let url_safe = payload.trim_end_matches('=').replace('+', "-").replace('/', "_");
        assert_eq!(parse_pairing(&format!("  {PAIRING_HASH}{url_safe}\n")), Some(p));
    }

    #[test]
    fn json_und_fehler() {
        let p = parse_pairing(r#"{"url":" https://a ","key":"k"}"#).unwrap();
        assert_eq!((p.url.as_str(), p.key.as_str()), ("https://a", "k"));
        assert_eq!(parse_pairing(r#"{"url":"https://a","key":"  "}"#), None);
        assert_eq!(parse_pairing(r#"{"url":"https://a"}"#), None);
        assert_eq!(parse_pairing("https://example.com"), None);
        assert_eq!(parse_pairing("#cf-pair=!!!"), None);
        assert_eq!(parse_pairing(""), None);
    }
}

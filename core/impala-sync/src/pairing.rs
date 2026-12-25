//! Geräte koppeln: Link auf die PWA mit `#cf-pair=<Base64(JSON {url, key})>`, als QR-Code oder kopiert.
//! Eine Regel für alle drei Versionen, damit jede die Links der anderen liest.

use base64::Engine;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig, general_purpose};
use serde_json::{Value, json};

/// Adresse der veröffentlichten PWA: Ziel der Kopplungs-Links aus den Apps.
pub const PWA_URL: &str = "https://prinzpuma.github.io/Impala67/";
const MARKER: &str = "#cf-pair=";

/// Verbindungsdaten eines anderen Geräts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pairing {
    pub url: String,
    pub key: String,
}

/// Kopplungs-Link; `base` ist die Adresse der App ohne `#…`.
pub fn pairing_link(base: &str, url: &str, key: &str) -> String {
    let data = json!({ "url": url.trim(), "key": key.trim() }).to_string();
    format!("{base}{MARKER}{}", general_purpose::STANDARD.encode(data))
}

/// Liest einen Kopplungs-Link, rohes JSON oder nur die Base64-Daten; `None`, wenn URL oder Schlüssel fehlen.
pub fn parse_pairing(scanned: &str) -> Option<Pairing> {
    let text = scanned.trim();
    match text.split_once(MARKER) {
        Some((_, payload)) => from_base64(payload),
        None => from_json(text.as_bytes()).or_else(|| from_base64(text)),
    }
}

fn from_json(data: &[u8]) -> Option<Pairing> {
    let v: Value = serde_json::from_slice(data).ok()?;
    let field = |name: &str| v.get(name)?.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    Some(Pairing { url: field("url")?, key: field("key")? })
}

/// Verzeiht, was Mail- und Chat-Programme aus einem Link machen: Umbrüche, `%3D` statt `=`, fehlende
/// Füllzeichen und die URL-sicheren Zeichen `-` und `_`.
fn from_base64(raw: &str) -> Option<Pairing> {
    let engine = GeneralPurpose::new(
        &STANDARD,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    let clean: String = unescape(raw)
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            c => c,
        })
        .collect();
    from_json(&engine.decode(clean).ok()?)
}

/// `%XX` auflösen; in Base64 kommen nur ASCII-Zeichen vor, alles andere bleibt stehen.
fn unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        match after.get(..2).and_then(|hex| u8::from_str_radix(hex, 16).ok()).filter(u8::is_ascii) {
            Some(b) => {
                out.push(b as char);
                rest = &after[2..];
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://impala67-sync.beispiel.workers.dev";
    const KEY: &str = "impala-0123-4567-89ab-cdef";

    fn pair(url: &str, key: &str) -> Option<Pairing> {
        Some(Pairing { url: url.into(), key: key.into() })
    }

    #[test]
    fn link_hin_und_zurueck() {
        let link = pairing_link(PWA_URL, &format!(" {URL} "), KEY);
        // Byte-gleich mit `btoa(JSON.stringify({ url, key }))` älterer Versionen.
        assert_eq!(
            link,
            "https://prinzpuma.github.io/Impala67/#cf-pair=eyJ1cmwiOiJodHRwczovL2ltcGFsYTY3LXN5bmMuYmVpc3BpZWwud29ya2Vycy5kZXYiLCJrZXkiOiJpbXBhbGEtMDEyMy00NTY3LTg5YWItY2RlZiJ9"
        );
        assert_eq!(parse_pairing(&link), pair(URL, KEY));
        assert_eq!(parse_pairing(&pairing_link("", "https://ä.de", "ß")), pair("https://ä.de", "ß"));
    }

    #[test]
    fn verzeiht_veraenderte_links() {
        let link = pairing_link(PWA_URL, "https://x.de/ab", "k?>~ü");
        let payload = link.split_once(MARKER).unwrap().1;
        assert!(payload.ends_with('='));
        let want = pair("https://x.de/ab", "k?>~ü");
        let variants = [
            link.replace('=', "%3D").replace("#cf-pair%3D", MARKER),
            link.trim_end_matches('=').to_owned(),
            format!("Hier: {link}\n"),
            payload.replace('+', "-").replace('/', "_"),
            format!("{}\r\n {}", &payload[..20], &payload[20..]),
            r#" {"key":" k?>~ü ","url":"https://x.de/ab"} "#.to_owned(),
        ];
        for v in variants {
            assert_eq!(parse_pairing(&v), want, "{v}");
        }
    }

    #[test]
    fn unbrauchbares() {
        for t in ["", "%", "%ü", "https://beispiel.de", "#cf-pair=", "#cf-pair=e30=", r#"{"url":"x"}"#, r#"{"url":"x","key":" "}"#, "[1]"] {
            assert_eq!(parse_pairing(t), None, "{t}");
        }
    }
}

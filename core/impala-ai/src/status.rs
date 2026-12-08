//! KI-Zustand für die Einstellungen (Status-Kopf, Übersichtskachel, Anbieterzeile): ein Ton, ein Satz
//! und höchstens ein nächster Schritt. Gilt gleich für PWA, Android und iPad; die Oberflächen zeigen
//! nur an (früher `providerState`/`aiStatusView` in web/settings-renderer.js).

use serde::Serialize;

use crate::provider::Provider;

/// Ton des Zustandspunkts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Ok,
    Warn,
    Bad,
    Idle,
    Busy,
}

/// Was an einer Quelle fehlt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Fix {
    /// Impala AI braucht den Cloudflare-Sync (Anmeldung über den Sync-Schlüssel).
    Sync,
    /// Server-URL oder Schlüssel eintragen.
    Edit,
}

/// Kurzer Zustand einer Quelle für ihre Zeile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ProviderState {
    pub tone: Tone,
    pub text: &'static str,
    pub fix: Option<Fix>,
}

/// Der eine nächste Schritt des Status-Kopfs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusAction {
    /// Zu „Sync & Backup“ → Cloudflare.
    SetupSync,
    /// Zeile dieser Quelle aufklappen.
    EditProvider(String),
}

/// Was „KI bereit?“ zeigt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiStatus {
    pub tone: Tone,
    pub title: String,
    pub detail: String,
    /// Beschriftung und Ziel des nächsten Schritts, falls etwas fehlt.
    pub action: Option<(&'static str, StatusAction)>,
}

/// Server im eigenen Gerät oder WLAN (LM Studio, Ollama …): `localhost`, Loopback, private Netze.
pub fn is_local_base(base: &str) -> bool {
    let lower = base.trim().to_ascii_lowercase();
    let Some(host) = lower.strip_prefix("http://").or_else(|| lower.strip_prefix("https://")) else {
        return false;
    };
    const PREFIXES: [&str; 6] = ["localhost", "127.", "0.0.0.0", "[::1]", "10.", "192.168."];
    if PREFIXES.iter().any(|p| host.starts_with(p)) {
        return true;
    }
    // 172.16.–172.31.
    host.strip_prefix("172.")
        .and_then(|rest| rest.split_once('.'))
        .is_some_and(|(n, _)| n.len() == 2 && n.parse::<u8>().is_ok_and(|n| (16..=31).contains(&n)))
}

/// Clouds, die ohne Schlüssel nie antworten.
fn key_required(base: &str) -> bool {
    let lower = base.to_ascii_lowercase();
    lower.contains("api.openai.com") || lower.contains("generativelanguage.googleapis.com")
}

/// Zustand einer Quelle; `sync_key`: ein Cloudflare-Sync-Schlüssel ist eingerichtet.
pub fn provider_state(provider: &Provider, sync_key: bool) -> ProviderState {
    let state = |tone, text, fix| ProviderState { tone, text, fix };
    let base = provider.base.trim();
    if provider.id == "cloudflare" {
        return if sync_key {
            state(Tone::Ok, "Über deinen Sync-Schlüssel", None)
        } else {
            state(Tone::Warn, "Braucht Cloudflare Live-Sync", Some(Fix::Sync))
        };
    }
    if base.is_empty() {
        state(Tone::Warn, "Server-URL fehlt", Some(Fix::Edit))
    } else if !provider.key.is_empty() {
        state(Tone::Ok, "Schlüssel gespeichert", None)
    } else if key_required(base) {
        state(Tone::Warn, "Schlüssel fehlt", Some(Fix::Edit))
    } else if is_local_base(base) {
        state(Tone::Idle, "Server auf diesem Gerät oder im WLAN", None)
    } else {
        state(Tone::Idle, "Ohne Schlüssel", None)
    }
}

/// Status der aktiven Quelle. `online`: Ergebnis der letzten Verbindungsprüfung (`None` = läuft noch).
pub fn ai_status(provider: Option<&Provider>, model: &str, online: Option<bool>, sync_key: bool) -> AiStatus {
    let status =
        |tone, title: &str, detail: &str, action| AiStatus { tone, title: title.into(), detail: detail.into(), action };
    let Some(p) = provider else {
        return status(Tone::Warn, "Kein Anbieter eingerichtet", "Füge unten einen Anbieter hinzu.", None);
    };
    let name = if p.name.is_empty() { p.id.as_str() } else { p.name.as_str() };
    let model_label = if model == "impala-ai" { "Impala AI" } else { model };
    let detail = if model.is_empty() { name.to_owned() } else { format!("{name} · {model_label}") };
    let state = provider_state(p, sync_key);
    match state.fix {
        Some(Fix::Sync) => {
            return status(
                Tone::Warn,
                "Impala AI braucht den Cloudflare-Sync",
                "Impala AI meldet sich mit deinem Sync-Schlüssel an.",
                Some(("Sync einrichten", StatusAction::SetupSync)),
            );
        }
        Some(Fix::Edit) => {
            return status(
                Tone::Warn,
                &format!("{name}: {}", state.text),
                "Trag den Zugang ein – die Verbindung wird danach gleich geprüft.",
                Some(("Zugang eintragen", StatusAction::EditProvider(p.id.clone()))),
            );
        }
        None => {}
    }
    if model.is_empty() {
        return status(Tone::Warn, "Noch kein Modell gewählt", "Wähle unten ein Modell aus der Liste.", None);
    }
    match online {
        Some(true) => status(Tone::Ok, "KI bereit", &detail, None),
        // Abweichung von JS: dort prüfte die Lokal-Erkennung die ungetrimmte URL.
        Some(false) if is_local_base(&p.base) => status(
            Tone::Bad,
            "Lokaler KI-Server nicht erreichbar",
            &format!("{detail} – starte den Server (z. B. in LM Studio) und lade dort ein Modell."),
            None,
        ),
        Some(false) => status(
            Tone::Bad,
            "KI nicht erreichbar",
            &format!("{detail} antwortet nicht. Server-URL und Schlüssel prüfen."),
            Some(("Zugang prüfen", StatusAction::EditProvider(p.id.clone()))),
        ),
        None => status(Tone::Busy, "Verbindung wird geprüft …", &detail, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(id: &str, base: &str, key: &str) -> Provider {
        Provider { id: id.into(), name: String::new(), base: base.into(), key: key.into() }
    }

    #[test]
    fn lokale_adressen() {
        for b in [
            "http://localhost:1234/v1",
            "HTTP://127.0.0.1",
            "http://192.168.1.5:11434",
            "https://10.0.0.2",
            "http://172.20.1.1",
            "http://[::1]:8080",
        ] {
            assert!(is_local_base(b), "{b}");
        }
        for b in ["http://172.32.0.1", "http://172.1.0.1", "https://api.openai.com/v1", "localhost:1234", ""] {
            assert!(!is_local_base(b), "{b}");
        }
    }

    #[test]
    fn quellen_zustand() {
        assert_eq!(provider_state(&p("cloudflare", "", ""), true).tone, Tone::Ok);
        assert_eq!(provider_state(&p("cloudflare", "", ""), false).fix, Some(Fix::Sync));
        assert_eq!(provider_state(&p("x", "  ", ""), false).text, "Server-URL fehlt");
        assert_eq!(provider_state(&p("openai", "https://api.openai.com/v1", ""), false).fix, Some(Fix::Edit));
        assert_eq!(provider_state(&p("openai", "https://api.openai.com/v1", "sk"), false).tone, Tone::Ok);
        assert_eq!(provider_state(&p("local", "http://localhost:1234/v1", ""), false).tone, Tone::Idle);
        assert_eq!(provider_state(&p("x", "https://example.org/v1", ""), false).text, "Ohne Schlüssel");
    }

    #[test]
    fn status_mit_einem_naechsten_schritt() {
        assert_eq!(ai_status(None, "", None, false).title, "Kein Anbieter eingerichtet");
        let cf = p("cloudflare", "https://w.example", "");
        assert_eq!(ai_status(Some(&cf), "impala-ai", None, false).action.map(|a| a.1), Some(StatusAction::SetupSync));
        let mut oa = p("openai", "https://api.openai.com/v1", "");
        oa.name = "OpenAI".into();
        let s = ai_status(Some(&oa), "gpt", Some(true), false);
        assert_eq!(s.title, "OpenAI: Schlüssel fehlt");
        assert_eq!(s.action.map(|a| a.1), Some(StatusAction::EditProvider("openai".into())));
        oa.key = "sk".into();
        assert_eq!(ai_status(Some(&oa), "", Some(true), false).title, "Noch kein Modell gewählt");
        let ok = ai_status(Some(&oa), "gpt", Some(true), false);
        assert_eq!((ok.tone, ok.detail.as_str()), (Tone::Ok, "OpenAI · gpt"));
        assert_eq!(ai_status(Some(&oa), "gpt", None, false).tone, Tone::Busy);
        assert_eq!(ai_status(Some(&oa), "gpt", Some(false), false).title, "KI nicht erreichbar");
        let local = p("local", "http://localhost:1234/v1", "");
        let off = ai_status(Some(&local), "qwen", Some(false), false);
        assert_eq!((off.title.as_str(), off.action), ("Lokaler KI-Server nicht erreichbar", None));
        assert_eq!(ai_status(Some(&cf), "impala-ai", Some(true), true).detail, "cloudflare · Impala AI");
    }
}

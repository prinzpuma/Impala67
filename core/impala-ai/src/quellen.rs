//! Wissensquellen im Netz für die KI: [`wiki`](crate::wiki) (Wikipedia/Wikibooks),
//! [`wikidata`](crate::wikidata) und [`papers`](crate::papers) (OpenAlex). Alle frei, ohne
//! Schlüssel und direkt aus dem Browser abrufbar; gesendet wird über den [`HttpClient`] der
//! Plattform (PWA: `fetch`, Apps: `impala-net`).

use impala_net::{HttpClient, Method, Request};
use serde_json::{Value, json};

/// Werkzeuge, die [`run`] ausführt (alle brauchen Netz).
pub const NAMES: [&str; 3] = ["wikipedia", "wikidata", "search_papers"];

/// Führt ein Quellen-Werkzeug aus; `None`, wenn `name` keines ist.
pub async fn run(name: &str, http: &impl HttpClient, args: &Value) -> Option<Value> {
    Some(match name {
        "wikipedia" => crate::wiki::run(http, args).await,
        "wikidata" => crate::wikidata::run(http, args).await,
        "search_papers" => crate::papers::run(http, args).await,
        _ => return None,
    })
}

/// Wikimedia bittet um eine erkennbare Kennung; Browser dürfen `User-Agent` nicht setzen.
pub(crate) fn wikimedia_get(url: String) -> Request {
    Request::new(Method::Get, url).header("Api-User-Agent", "Impala67 (Lern-App)")
}

/// Sprachkürzel aus den Argumenten (`de`, `en`, …); sonst Deutsch.
pub(crate) fn lang_of(args: &Value) -> String {
    let l = args.get("lang").and_then(Value::as_str).unwrap_or("").trim().to_ascii_lowercase();
    if (2..=3).contains(&l.len()) && l.chars().all(|c| c.is_ascii_lowercase()) { l } else { "de".into() }
}

/// Pflichtfeld `query` (getrimmt) oder Fehler fürs Modell.
pub(crate) fn query_of(tool: &str, args: &Value) -> Result<String, Value> {
    let q = args.get("query").and_then(Value::as_str).unwrap_or("").trim().to_owned();
    if q.is_empty() { Err(json!({ "error": format!("{tool}: query fehlt – nenne einen Suchbegriff.") })) } else { Ok(q) }
}

/// Sendet und liest JSON; Netz- und Statusfehler als `{ error }` mit Namen der Quelle.
pub(crate) async fn fetch_json(http: &impl HttpClient, req: &Request, who: &str) -> Result<Value, Value> {
    let res = http.send(req).await.map_err(|e| json!({ "error": format!("{who} nicht erreichbar: {e}") }))?;
    match res.status {
        429 => Err(json!({ "error": format!("{who}: zu viele Anfragen (Tageslimit) – später erneut versuchen.") })),
        s if !res.is_success() => Err(json!({ "error": format!("{who} antwortet mit Status {s}.") })),
        _ => match serde_json::from_slice::<Value>(&res.body) {
            // Die Wikimedia-Schnittstelle meldet Fehler (Überlastung, Suche gestört) mit Status 200.
            Ok(v) if v["error"].is_object() => {
                Err(json!({ "error": format!("{who}: {}", v["error"]["info"].as_str().unwrap_or("Fehler bei der Abfrage.")) }))
            }
            Ok(v) => Ok(v),
            Err(_) => Err(json!({ "error": format!("{who}: unlesbare Antwort.") })),
        },
    }
}

/// HTML (Urheber als Link, `<sub>` in Titeln) zu Klartext.
pub(crate) fn plain(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    // Nur echte Tags: „T < 4 K“ und „x > 0“ in einem Titel bleiben stehen.
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let tag = &rest[i + 1..];
        let end = tag.find('>').filter(|_| tag.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/'));
        rest = match end {
            Some(e) => &tag[e + 1..],
            None => {
                out.push('<');
                tag
            }
        };
    }
    out.push_str(rest);
    out.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Höchstens `max` Zeichen; `true`, wenn gekürzt wurde.
pub(crate) fn clip(s: &str, max: usize) -> (String, bool) {
    match s.char_indices().nth(max) {
        Some((i, _)) => (format!("{}…", s[..i].trim_end()), true),
        None => (s.to_owned(), false),
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use std::cell::RefCell;

    use impala_net::{HttpClient, NetError, Request, Response};

    /// Falscher Server: Antworten nach URL-Teil (erster Treffer), Anfragen werden mitgeschrieben.
    pub struct Fake {
        pub routes: Vec<(&'static str, u16, String)>,
        pub seen: RefCell<Vec<Request>>,
    }

    impl HttpClient for Fake {
        async fn send(&self, req: &Request) -> Result<Response, NetError> {
            self.seen.borrow_mut().push(req.clone());
            let (_, status, body) = self
                .routes
                .iter()
                .find(|(p, _, _)| req.url.contains(p))
                .ok_or_else(|| NetError::Connect("offline".into()))?;
            Ok(Response { status: *status, headers: vec![], body: body.clone().into_bytes() })
        }
    }

    pub fn fake(routes: Vec<(&'static str, u16, String)>) -> Fake {
        Fake { routes, seen: RefCell::new(vec![]) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprache_kuerzen_und_unbekannt() {
        assert_eq!(lang_of(&json!({ "lang": "EN" })), "en");
        assert_eq!(lang_of(&json!({ "lang": "x/../" })), "de");
        assert_eq!(clip("äöü", 2), ("äö…".into(), true));
        assert_eq!(clip("ab", 2), ("ab".into(), false));
        let http = fake::fake(vec![]);
        assert!(impala_net::block_on(run("search", &http, &json!({}))).is_none());
    }

    #[test]
    fn tageslimit_verstaendlich() {
        let http = fake::fake(vec![("x", 429, String::new())]);
        let e = impala_net::block_on(fetch_json(&http, &wikimedia_get("https://x".into()), "OpenAlex")).unwrap_err();
        assert!(e["error"].as_str().unwrap().contains("Tageslimit"));
        let http = fake::fake(vec![("x", 200, r#"{"error":{"code":"maxlag","info":"Waiting"}}"#.into())]);
        let e = impala_net::block_on(fetch_json(&http, &wikimedia_get("https://x".into()), "Wikipedia")).unwrap_err();
        assert_eq!(e["error"], "Wikipedia: Waiting");
        assert_eq!(plain("CO<sub>2</sub> bei T < 4 K &amp; p > 0"), "CO2 bei T < 4 K & p > 0");
    }
}

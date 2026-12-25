//! Werkzeug `search_papers`: wissenschaftliche Fachartikel über OpenAlex (frei, ohne Schlüssel;
//! ohne Schlüssel gilt ein Tagesbudget von gut 100 Suchen je IP). Liefert je Treffer Titel, Jahr,
//! Autoren, Zeitschrift, Zitationen, Abstract (aus dem invertierten Index zusammengesetzt) und
//! Links (DOI, freies PDF).

use impala_net::{HttpClient, Method, Request};
use serde_json::{Value, json};

use crate::js::encode_uri_component;
use crate::quellen::{clip, fetch_json, plain, query_of};

const LIMIT: usize = 5;
const ABSTRACT_MAX: usize = 700;
const AUTHORS_MAX: usize = 3;
const FIELDS: &str = "id,doi,title,publication_year,authorships,cited_by_count,abstract_inverted_index,open_access,primary_location";

/// Ohne eigene Kopfzeilen: Sonst verlangt der Browser eine Vorabfrage, die OpenAlex nicht erlaubt.
pub fn search_request(query: &str, year_from: Option<u64>) -> Request {
    let filter = year_from.map(|y| format!("&filter=from_publication_date:{y}-01-01")).unwrap_or_default();
    Request::new(
        Method::Get,
        format!("https://api.openalex.org/works?per-page={LIMIT}&select={FIELDS}{filter}&search={}", encode_uri_component(query)),
    )
}

/// Abstract aus `{ Wort: [Positionen] }` wieder als Text.
fn abstract_text(index: &Value) -> String {
    let mut words: Vec<(u64, &str)> = index
        .as_object()
        .into_iter()
        .flatten()
        .flat_map(|(w, pos)| pos.as_array().into_iter().flatten().filter_map(Value::as_u64).map(move |p| (p, w.as_str())))
        .collect();
    words.sort_unstable();
    words.iter().map(|(_, w)| *w).collect::<Vec<_>>().join(" ")
}

fn paper(w: &Value) -> Value {
    let authors: Vec<&str> = w["authorships"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["author"]["display_name"].as_str())
        .collect();
    let mut names = authors.iter().take(AUTHORS_MAX).copied().collect::<Vec<_>>().join(", ");
    if authors.len() > AUTHORS_MAX {
        names.push_str(" u. a.");
    }
    let (abs, _) = clip(&plain(&abstract_text(&w["abstract_inverted_index"])), ABSTRACT_MAX);
    json!({
        "title": plain(w["title"].as_str().unwrap_or("")),
        "year": w["publication_year"],
        "authors": names,
        "venue": w["primary_location"]["source"]["display_name"],
        "cited_by": w["cited_by_count"],
        "abstract": abs,
        "url": w["doi"].as_str().or_else(|| w["id"].as_str()),
        "pdf": w["open_access"]["oa_url"],
    })
}

/// Führt `search_papers` aus: `{ query, year_from? }` → `{ papers: [...] }` oder `{ error }`.
pub async fn run(http: &impl HttpClient, args: &Value) -> Value {
    let query = match query_of("search_papers", args) {
        Ok(q) => q,
        Err(e) => return e,
    };
    let year_from = args.get("year_from").and_then(|y| y.as_f64().filter(|y| *y >= 1.0).map(|y| y as u64).or_else(|| y.as_str()?.trim().parse().ok()));
    let v = match fetch_json(http, &search_request(&query, year_from), "OpenAlex").await {
        Ok(v) => v,
        Err(e) => return e,
    };
    let papers: Vec<Value> = v["results"].as_array().into_iter().flatten().map(paper).collect();
    if papers.is_empty() {
        return json!({ "error": format!("Keine Fachartikel zu „{query}“ – englische Fachbegriffe versuchen.") });
    }
    json!({
        "papers": papers,
        "total": v["meta"]["count"],
        "hint": "Nur belegen, was im Abstract steht; Titel, Autoren, Jahr und url als Quelle nennen. pdf = frei lesbare Fassung, falls vorhanden.",
    })
}

#[cfg(test)]
mod tests {
    use impala_net::block_on;

    use super::*;
    use crate::quellen::fake::fake;

    #[test]
    fn treffer_mit_abstract_und_autoren() {
        let body = json!({ "meta": { "count": 87 }, "results": [{
            "id": "https://openalex.org/W1", "doi": "https://doi.org/10.1/x", "title": "HiCUM", "publication_year": 2010,
            "cited_by_count": 12, "open_access": { "oa_url": null },
            "primary_location": { "source": { "display_name": "IEEE" } },
            "authorships": [{ "author": { "display_name": "A" } }, { "author": { "display_name": "B" } },
                            { "author": { "display_name": "C" } }, { "author": { "display_name": "D" } }],
            "abstract_inverted_index": { "compact": [1], "A": [0], "model": [2] }
        }] });
        let http = fake(vec![("api.openalex.org", 200, body.to_string())]);
        let out = block_on(run(&http, &json!({ "query": "bipolar transistor", "year_from": "2005" })));
        let p = &out["papers"][0];
        assert_eq!(p["abstract"], "A compact model");
        assert_eq!(p["authors"], "A, B, C u. a.");
        assert_eq!(p["url"], "https://doi.org/10.1/x");
        assert_eq!(p["venue"], "IEEE");
        let seen = http.seen.borrow();
        assert!(seen[0].url.contains("filter=from_publication_date:2005-01-01") && seen[0].url.ends_with("search=bipolar%20transistor"));
        assert!(seen[0].headers.is_empty());
    }

    #[test]
    fn keine_treffer() {
        let http = fake(vec![("api.openalex.org", 200, r#"{"results":[]}"#.into())]);
        assert!(block_on(run(&http, &json!({ "query": "x" })))["error"].as_str().unwrap().contains("Keine Fachartikel"));
    }
}

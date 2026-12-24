//! Werkzeug `wikidata`: genaue Fakten als Werte (Zahlen mit Einheit, Daten, Personen, Orte,
//! Formeln) aus Wikidata. Ablauf: Begriff über die Wikipedia-Suche finden (rankt deutlich besser
//! als `wbsearchentities`, das nach Wortanfang sortiert: „Elektron“ → elektronische Musik) und
//! dessen Wikidata-Objekt nehmen, Aussagen holen (`wbgetentities`), dann die Namen aller
//! Eigenschaften, Einheiten und verknüpften Objekte in der gewünschten Sprache nachladen – das
//! Modell sieht nur Klartext, keine Q-/P-Nummern.

use std::collections::HashMap;

use impala_net::HttpClient;
use serde_json::{Value, json};

use crate::js::encode_uri_component;
use crate::quellen::{fetch_json, lang_of, query_of, wikimedia_get};

const API: &str = "https://www.wikidata.org/w/api.php?format=json&origin=*";
/// So viele Eigenschaften und Werte je Eigenschaft kommen höchstens ins Ergebnis.
const FACTS_MAX: usize = 40;
const VALUES_MAX: usize = 4;
/// Höchstzahl IDs je `wbgetentities`-Abruf (Grenze der Schnittstelle).
const IDS_PER_CALL: usize = 50;
/// Werte-Typen mit Bedeutung fürs Lernen (Kennungen anderer Datenbanken usw. fallen weg).
const KEEP: [&str; 7] = ["wikibase-item", "quantity", "time", "string", "monolingualtext", "globe-coordinate", "math"];
/// Verwaltungs-Eigenschaften ohne Fachinhalt (Kategorien, Portale, Arbeitslisten, Verweise).
const SKIP: [&str; 16] = [
    "P373", "P910", "P1151", "P5008", "P1343", "P1424", "P8989", "P1889", "P7867", "P5125", "P2184", "P1792", "P1740",
    "P3876", "P1464", "P1465",
];

/// Wikipedia-Suche mit dem Wikidata-Objekt je Treffer (`pageprops.wikibase_item`).
fn search_url(lang: &str, query: &str) -> String {
    format!(
        "https://{lang}.wikipedia.org/w/api.php?action=query&format=json&formatversion=2&origin=*&generator=search&gsrlimit=5&prop=pageprops&ppprop=wikibase_item&gsrsearch={}",
        encode_uri_component(query)
    )
}

/// Treffer (Titel, Objekt-ID) in Suchreihenfolge.
fn hits(v: &Value) -> Vec<(String, String)> {
    let mut pages: Vec<&Value> = v["query"]["pages"].as_array().into_iter().flatten().collect();
    pages.sort_by_key(|p| p["index"].as_u64().unwrap_or(u64::MAX));
    pages
        .iter()
        .filter_map(|p| Some((p["title"].as_str()?.to_owned(), p["pageprops"]["wikibase_item"].as_str()?.to_owned())))
        .collect()
}

fn entities_url(ids: &[String], props: &str, lang: &str) -> String {
    format!("{API}&action=wbgetentities&props={props}&languages={lang}|en&ids={}", ids.join("|"))
}

/// Text in der Sprache, sonst Englisch.
fn local(v: &Value, lang: &str) -> Option<String> {
    v[lang]["value"].as_str().or_else(|| v["en"]["value"].as_str()).map(str::to_owned)
}

/// `http://www.wikidata.org/entity/Q11570` → `Q11570`.
fn entity_id(url: &str) -> Option<String> {
    url.rsplit('/').next().filter(|id| id.starts_with('Q')).map(str::to_owned)
}

/// Wert mit Platzhalter `{Q…}` für Namen, die erst nachgeladen werden.
enum Raw {
    Text(String),
    Item(String),
    Amount(String, Option<String>),
}

/// Zeitangabe nach Genauigkeit (11 = Tag, 10 = Monat, 9 = Jahr, 8 = Jahrzehnt, 7 = Jahrhundert, darunter nur ungefähr); vor Christus angehängt.
fn date(time: &str, precision: u64) -> String {
    let bc = time.starts_with('-');
    let t = time.trim_start_matches(['+', '-']);
    let (year, rest) = t.split_once('-').unwrap_or((t, ""));
    let year = year.trim_start_matches('0');
    let s = match precision {
        11.. => format!("{year}-{}", rest.get(..5).unwrap_or("")),
        10 => format!("{year}-{}", rest.get(..2).unwrap_or("")),
        9 => year.to_owned(),
        8 => format!("{}er Jahre", year.parse::<u64>().unwrap_or(0) / 10 * 10),
        7 => format!("{}. Jahrhundert", year.parse::<u64>().unwrap_or(0).div_ceil(100)),
        _ => format!("ca. {year}"),
    };
    if bc { format!("{s} v. Chr.") } else { s }
}

fn raw(snak: &Value) -> Option<Raw> {
    let v = &snak["datavalue"]["value"];
    Some(match snak["datatype"].as_str()? {
        "wikibase-item" => Raw::Item(v["id"].as_str()?.to_owned()),
        "quantity" => Raw::Amount(v["amount"].as_str()?.trim_start_matches('+').to_owned(), v["unit"].as_str().and_then(entity_id)),
        "time" => Raw::Text(date(v["time"].as_str()?, v["precision"].as_u64().unwrap_or(9))),
        "monolingualtext" => Raw::Text(v["text"].as_str()?.to_owned()),
        "globe-coordinate" => Raw::Text(format!("{}, {}", v["latitude"].as_f64()?, v["longitude"].as_f64()?)),
        _ => Raw::Text(v.as_str()?.to_owned()),
    })
}

/// Bevorzugte Aussagen, sonst alle normalen (veraltete nie).
fn statements(list: &[Value]) -> Vec<&Value> {
    let preferred: Vec<&Value> = list.iter().filter(|s| s["rank"] == "preferred").collect();
    if preferred.is_empty() { list.iter().filter(|s| s["rank"] != "deprecated").collect() } else { preferred }
}

/// Eigenschaften mit lesbaren Rohwerten; Bild (P18) getrennt als Commons-Link.
fn collect(claims: &Value) -> (Vec<(String, Vec<Raw>)>, Option<String>) {
    let mut image = None;
    let mut facts = vec![];
    for (prop, list) in claims.as_object().into_iter().flatten() {
        let Some(list) = list.as_array() else { continue };
        if prop == "P18" {
            image = list.first().and_then(|s| s["mainsnak"]["datavalue"]["value"].as_str()).map(|f| {
                format!("https://commons.wikimedia.org/wiki/Special:FilePath/{}", encode_uri_component(&f.replace(' ', "_")))
            });
            continue;
        }
        let kept = list.first().and_then(|s| s["mainsnak"]["datatype"].as_str()).is_some_and(|t| KEEP.contains(&t));
        if !kept || SKIP.contains(&prop.as_str()) || facts.len() >= FACTS_MAX {
            continue;
        }
        let values: Vec<Raw> = statements(list).into_iter().filter_map(|s| raw(&s["mainsnak"])).take(VALUES_MAX).collect();
        if !values.is_empty() {
            facts.push((prop.clone(), values));
        }
    }
    (facts, image)
}

/// Namen zu allen IDs (Eigenschaften, Objekte, Einheiten) in Abrufen zu je 50.
async fn labels(http: &impl HttpClient, ids: Vec<String>, lang: &str) -> Result<HashMap<String, String>, Value> {
    let mut names = HashMap::new();
    for chunk in ids.chunks(IDS_PER_CALL) {
        let v = fetch_json(http, &wikimedia_get(entities_url(chunk, "labels", lang)), "Wikidata").await?;
        for (id, e) in v["entities"].as_object().into_iter().flatten() {
            if let Some(l) = local(&e["labels"], lang) {
                names.insert(id.clone(), l);
            }
        }
    }
    Ok(names)
}

/// Ergebnis aus Objekt, Aussagen und nachgeladenen Namen.
fn result(id: &str, entity: &Value, lang: &str, facts: &[(String, Vec<Raw>)], names: &HashMap<String, String>, image: Option<String>, others: &[String]) -> Value {
    let name = |id: &str| names.get(id).cloned().unwrap_or_else(|| id.to_owned());
    let lines: Vec<String> = facts
        .iter()
        .map(|(prop, values)| {
            let vals: Vec<String> = values
                .iter()
                .map(|r| match r {
                    Raw::Text(t) => t.clone(),
                    Raw::Item(q) => name(q),
                    Raw::Amount(a, None) => a.clone(),
                    Raw::Amount(a, Some(u)) => format!("{a} {}", name(u)),
                })
                .collect();
            format!("{}: {}", name(prop), vals.join("; "))
        })
        .collect();
    json!({
        "label": local(&entity["labels"], lang).unwrap_or_else(|| id.to_owned()),
        "description": local(&entity["descriptions"], lang).unwrap_or_default(),
        "facts": lines,
        "image": image,
        "url": format!("https://www.wikidata.org/wiki/{id}"),
        "other_results": others,
        "hint": "Werte genau so übernehmen (Einheit beachten) und Wikidata (url) als Quelle nennen. Erklärungen dazu: wikipedia.",
    })
}

/// Führt `wikidata` aus: `{ query, lang? }` → `{ label, description, facts, url, … }` oder `{ error }`.
pub async fn run(http: &impl HttpClient, args: &Value) -> Value {
    let query = match query_of("wikidata", args) {
        Ok(q) => q,
        Err(e) => return e,
    };
    let lang = lang_of(args);
    let found = match fetch_json(http, &wikimedia_get(search_url(&lang, &query)), "Wikidata").await {
        Ok(v) => v,
        Err(e) => return e,
    };
    let hits = hits(&found);
    let Some(((_, id), rest)) = hits.split_first() else {
        return json!({ "error": format!("Nichts in Wikidata zu „{query}“ – Fachbegriff oder lang: \"en\" versuchen.") });
    };
    let id = id.clone();
    let others: Vec<String> = rest.iter().map(|(t, _)| t.clone()).collect();
    let v = match fetch_json(http, &wikimedia_get(entities_url(std::slice::from_ref(&id), "labels|descriptions|claims", &lang)), "Wikidata").await {
        Ok(v) => v,
        Err(e) => return e,
    };
    let entity = &v["entities"][&id];
    let (facts, image) = collect(&entity["claims"]);
    let mut ids: Vec<String> = vec![];
    for (prop, values) in &facts {
        ids.push(prop.clone());
        for r in values {
            match r {
                Raw::Item(q) | Raw::Amount(_, Some(q)) => ids.push(q.clone()),
                _ => {}
            }
        }
    }
    ids.sort();
    ids.dedup();
    match labels(http, ids, &lang).await {
        Ok(names) => result(&id, entity, &lang, &facts, &names, image, &others),
        Err(e) => e,
    }
}

#[cfg(test)]
mod tests {
    use impala_net::block_on;

    use super::*;
    use crate::quellen::fake::fake;

    fn snak(datatype: &str, value: Value) -> Value {
        json!({ "mainsnak": { "datatype": datatype, "datavalue": { "value": value } }, "rank": "normal" })
    }

    #[test]
    fn fakten_mit_namen_einheit_und_datum() {
        let search = json!({ "query": { "pages": [
            { "index": 2, "title": "Elektron (Begriffsklärung)", "pageprops": { "wikibase_item": "Q9" } },
            { "index": 3, "title": "Ohne Objekt" },
            { "index": 1, "title": "Elektron", "pageprops": { "wikibase_item": "Q2225" } }
        ] } });
        let entity = json!({ "entities": { "Q2225": {
            "labels": { "de": { "value": "Elektron" } }, "descriptions": { "en": { "value": "subatomic particle" } },
            "claims": {
                "P2067": [snak("quantity", json!({ "amount": "+9.1093837015e-31", "unit": "http://www.wikidata.org/entity/Q11570" }))],
                "P575": [snak("time", json!({ "time": "+1897-04-30T00:00:00Z", "precision": 11 }))],
                "P61": [snak("wikibase-item", json!({ "id": "Q47285" })),
                        json!({ "mainsnak": { "datatype": "wikibase-item", "datavalue": { "value": { "id": "Q1" } } }, "rank": "deprecated" })],
                "P646": [snak("external-id", json!("/m/02l0j"))],
                "P18": [snak("commonsMedia", json!("Atom diagram.png"))]
            } } } });
        let names = json!({ "entities": {
            "P2067": { "labels": { "de": { "value": "Masse" } } }, "Q11570": { "labels": { "de": { "value": "Kilogramm" } } },
            "P575": { "labels": { "de": { "value": "Entdeckungsdatum" } } }, "P61": { "labels": { "en": { "value": "discoverer" } } },
            "Q47285": { "labels": { "de": { "value": "J. J. Thomson" } } } } });
        let http = fake(vec![
            ("generator=search", 200, search.to_string()),
            ("props=labels|descriptions|claims", 200, entity.to_string()),
            ("props=labels&", 200, names.to_string()),
        ]);
        let out = block_on(run(&http, &json!({ "query": "Elektron" })));
        assert_eq!(out["label"], "Elektron");
        assert_eq!(out["description"], "subatomic particle");
        let facts: Vec<&str> = out["facts"].as_array().unwrap().iter().map(|f| f.as_str().unwrap()).collect();
        assert!(facts.contains(&"Masse: 9.1093837015e-31 Kilogramm"), "{facts:?}");
        assert!(facts.contains(&"Entdeckungsdatum: 1897-04-30"));
        assert!(facts.contains(&"discoverer: J. J. Thomson"));
        assert_eq!(facts.len(), 3);
        assert_eq!(out["image"], "https://commons.wikimedia.org/wiki/Special:FilePath/Atom_diagram.png");
        assert_eq!(out["other_results"], json!(["Elektron (Begriffsklärung)"]));
        assert!(http.seen.borrow()[2].url.contains("ids=P2067|P575|P61|Q11570|Q47285"));
    }

    #[test]
    fn datum_genauigkeit_und_fehler() {
        assert_eq!(date("-0500-00-00T00:00:00Z", 9), "500 v. Chr.");
        assert_eq!(date("+1745-02-18T00:00:00Z", 10), "1745-02");
        assert_eq!(date("+1850-00-00T00:00:00Z", 7), "19. Jahrhundert");
        assert_eq!(date("+1600-00-00T00:00:00Z", 7), "16. Jahrhundert");
        assert_eq!(date("+1895-00-00T00:00:00Z", 8), "1890er Jahre");
        let leer = fake(vec![("generator=search", 200, r#"{"batchcomplete":true}"#.into())]);
        assert!(block_on(run(&leer, &json!({ "query": "Xyzzy" })))["error"].as_str().unwrap().contains("Nichts in Wikidata"));
    }
}

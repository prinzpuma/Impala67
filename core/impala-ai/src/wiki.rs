//! Werkzeug `wikipedia`: Artikel aus Wikipedia (oder Lehrbuch-Kapitel aus Wikibooks) suchen und
//! lesen. Ohne `section` kommen Einleitung, Abschnittsliste und Hauptbild; mit `section` der Text
//! genau dieses Abschnitts (samt Unterabschnitten). So liest auch ein kleines Modell nur, was es
//! braucht. Suche über `list=search`, Inhalt in einem Abruf über `prop=extracts` (Klartext mit
//! `== Überschriften ==`) samt Bild, Link und Kurzbeschreibung; beide mit `origin=*` für den Browser.

use impala_net::{HttpClient, Request};
use serde_json::{Value, json};

use crate::js::encode_uri_component;
use crate::quellen::{clip, fetch_json, lang_of, query_of, wikimedia_get};

/// Länge der Einleitung im Ergebnis (Zeichen).
const INTRO_MAX: usize = 2500;
/// Länge eines Abschnitts (oder eines Textes ohne Abschnitte).
const SECTION_MAX: usize = 6000;
/// Breitere Bilder kommen verkleinert: Originale aus Commons haben oft 10 MB und mehr.
const IMAGE_WIDTH: u32 = 1280;
const SEARCH_LIMIT: usize = 5;
/// So viele Abschnitte bzw. Kapitel stehen höchstens in der Liste.
const LIST_MAX: usize = 60;
/// Abschnitte ohne Fachinhalt (nur Verweise).
const NO_CONTENT: [&str; 12] = [
    "siehe auch", "literatur", "weblinks", "einzelnachweise", "anmerkungen", "quellen", "see also", "references",
    "further reading", "external links", "notes", "bibliography",
];

/// Wikipedia oder Wikibooks (Lehrbücher).
pub fn site_of(args: &Value) -> &'static str {
    match args.get("site").and_then(Value::as_str).map(str::trim) {
        Some(s) if s.eq_ignore_ascii_case("wikibooks") => "wikibooks",
        _ => "wikipedia",
    }
}

fn host(lang: &str, site: &str) -> String {
    format!("https://{lang}.{site}.org")
}

pub fn search_request(host: &str, query: &str) -> Request {
    wikimedia_get(format!(
        "{host}/w/api.php?action=query&list=search&format=json&origin=*&srlimit={SEARCH_LIMIT}&srsearch={}",
        encode_uri_component(query)
    ))
}

/// Ganzer Klartext mit Bild, Link und Kurzbeschreibung; bei Wikibooks dazu die Links (= Kapitel).
pub fn page_request(host: &str, title: &str, books: bool) -> Request {
    let links = if books { "|links&plnamespace=0&pllimit=max" } else { "" };
    wikimedia_get(format!(
        "{host}/w/api.php?action=query&format=json&formatversion=2&origin=*&redirects=1&prop=extracts|pageimages|info|description{links}&explaintext=1&exsectionformat=wiki&piprop=original|thumbnail&pithumbsize={IMAGE_WIDTH}&inprop=url&titles={}",
        encode_uri_component(title)
    ))
}

/// Artikeltitel der Suche, bester zuerst: exakter Treffer (ohne Groß-/Kleinschreibung) vorn.
/// Bei Wikibooks stehen ganze Bücher (Titel ohne `/`) vor einzelnen Kapiteln.
pub fn search_titles(v: &Value, query: &str, books: bool) -> Vec<String> {
    let mut titles: Vec<String> = v["query"]["search"]
        .as_array()
        .map(|a| a.iter().filter_map(|h| h["title"].as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    if books {
        titles.sort_by_key(|t| t.contains('/'));
    }
    let q = query.trim().to_lowercase();
    if let Some(i) = titles.iter().position(|t| t.to_lowercase() == q) {
        let hit = titles.remove(i);
        titles.insert(0, hit);
    }
    titles
}

/// Ein Abschnitt des Klartexts: Ebene (2 = `==`), Überschrift und Zeilenbereich seines Inhalts.
struct Section {
    level: usize,
    title: String,
    start: usize,
}

/// Überschrift `== Titel ==` → (Ebene, Titel).
fn heading(line: &str) -> Option<(usize, String)> {
    let t = line.trim();
    let level = t.chars().take_while(|&c| c == '=').count();
    let title = t.trim_matches('=').trim();
    (level >= 2 && t.ends_with('=') && !title.is_empty()).then(|| (level, title.to_owned()))
}

fn sections(lines: &[&str]) -> Vec<Section> {
    lines.iter().enumerate().filter_map(|(i, l)| heading(l).map(|(level, title)| Section { level, title, start: i })).collect()
}

/// Zeilen ohne überzählige Leerzeilen zusammensetzen.
fn join(lines: &[&str]) -> String {
    let mut out = String::new();
    for l in lines {
        if l.trim().is_empty() && (out.is_empty() || out.ends_with("\n\n")) {
            continue;
        }
        out.push_str(l.trim_end());
        out.push('\n');
    }
    out.trim().to_owned()
}

/// Abschnitt nach Namen: exakt, sonst als Teil (ohne Groß-/Kleinschreibung).
fn find_section<'a>(secs: &'a [Section], wanted: &str) -> Option<(usize, &'a Section)> {
    let w = wanted.trim().trim_matches('=').trim().to_lowercase();
    let pos = secs.iter().position(|s| s.title.to_lowercase() == w).or_else(|| {
        secs.iter().position(|s| s.title.to_lowercase().contains(&w) || (w.len() > 3 && w.contains(&s.title.to_lowercase())))
    })?;
    Some((pos, &secs[pos]))
}

/// Gliederung fürs Modell: Unterabschnitte eingerückt, Verweis-Abschnitte weggelassen.
fn outline(secs: &[Section]) -> Vec<String> {
    secs.iter()
        .filter(|s| !NO_CONTENT.contains(&s.title.to_lowercase().as_str()))
        .take(LIST_MAX)
        .map(|s| format!("{}{}", "  ".repeat(s.level.saturating_sub(2)), s.title))
        .collect()
}

/// Kapitel eines Wikibooks-Buchs: verlinkte Seiten unter `Buch/…`.
fn chapters(page: &Value, title: &str) -> Vec<String> {
    let book = title.split('/').next().unwrap_or(title).trim();
    page["links"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|l| l["title"].as_str())
                .filter(|t| t.starts_with(&format!("{book}/")) && *t != title)
                .take(LIST_MAX)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Formeln lesbar machen: Der Klartext enthält je Formel erst jedes Zeichen auf einer eigenen eingerückten Zeile
/// (MathML), dann `{\displaystyle …}`. Übrig bleibt `$…$`; sonst füllt eine Formel dutzende Zeilen der Antwort.
fn formulas(text: &str) -> String {
    const STARTS: [&str; 3] = ["{\\displaystyle", "{\\textstyle", "{\\scriptstyle"];
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((at, start)) = STARTS.iter().filter_map(|s| Some((rest.find(s)?, *s))).min() {
        let mut depth = 0usize;
        let end = rest[at..].bytes().enumerate().find_map(|(i, b)| {
            let escaped = i > 0 && rest.as_bytes()[at + i - 1] == b'\\';
            match b {
                b'{' if !escaped => depth += 1,
                b'}' if !escaped => depth -= 1,
                _ => {}
            }
            (depth == 0).then_some(at + i)
        });
        let Some(end) = end else { break };
        out.push_str(&rest[..at]);
        // Eingerückte Zeilen davor sind dieselbe Formel als MathML.
        while let Some(nl) = out.rfind('\n').filter(|&nl| out[nl + 1..].starts_with("  ")) {
            out.truncate(nl);
        }
        out.push('$');
        out.push_str(rest[at + start.len()..end].trim());
        out.push('$');
        rest = &rest[end + 1..];
        // Die Leerzeile dahinter gehört noch dazu; danach geht der Satz weiter.
        if let Some((blank, next)) = rest.strip_prefix('\n').and_then(|r| r.split_once('\n'))
            && !blank.is_empty()
            && blank.trim().is_empty()
        {
            rest = if next.starts_with('\n') { &rest[1 + blank.len()..] } else { next };
        }
    }
    out.push_str(rest);
    out
}

/// Bildadresse: das Original, bei sehr breiten Bildern die verkleinerte Fassung.
fn image_of(page: &Value) -> Option<&str> {
    let original = page["original"]["source"].as_str();
    let wide = page["original"]["width"].as_u64().is_some_and(|w| w > u64::from(IMAGE_WIDTH));
    page["thumbnail"]["source"].as_str().filter(|_| wide || original.is_none()).or(original)
}

/// Ergebnis fürs Modell aus der Seite (`query.pages[0]`) und dem gewünschten Abschnitt.
pub fn result(site: &str, page: &Value, others: &[String], section: Option<&str>) -> Value {
    let title = page["title"].as_str().unwrap_or("");
    let url = page["fullurl"].as_str().unwrap_or("");
    let text = formulas(page["extract"].as_str().unwrap_or(""));
    let lines: Vec<&str> = text.lines().collect();
    let secs = sections(&lines);
    let (source, kind) = if site == "wikibooks" { ("Wikibooks", "url") } else { ("Wikipedia", "wiki") };
    if let Some(wanted) = section.filter(|s| !s.trim().is_empty()) {
        let Some((i, sec)) = find_section(&secs, wanted) else {
            return json!({
                "error": format!("Abschnitt „{}“ gibt es in „{title}“ nicht.", wanted.trim()),
                "sections": outline(&secs),
            });
        };
        // Der Abschnitt reicht bis zur nächsten Überschrift gleicher oder höherer Ebene.
        let next = secs[i + 1..].iter().position(|s| s.level <= sec.level).map_or(secs.len(), |p| i + 1 + p);
        let end = secs.get(next).map_or(lines.len(), |s| s.start);
        let (body, cut) = clip(&join(&lines[sec.start + 1..end]), SECTION_MAX);
        let mut out = json!({ "title": title, "section": sec.title, "text": body, "url": url,
            "hint": format!("Quelle: {source}, url. Im KI-Zeitstrahl: sources {{kind:\"{kind}\", ref:url, title}}.") });
        if cut {
            out["truncated"] = Value::Bool(true);
            out["subsections"] = json!(outline(&secs[i + 1..next]));
        }
        return out;
    }
    let intro_end = secs.first().map_or(lines.len(), |s| s.start);
    let max = if secs.is_empty() { SECTION_MAX } else { INTRO_MAX };
    let (intro, cut) = clip(&join(&lines[..intro_end]), max);
    let image = image_of(page);
    let mut hint = String::new();
    if !secs.is_empty() {
        hint.push_str("Mehr Details: erneut aufrufen mit section = Name aus sections. ");
    }
    if site == "wikibooks" {
        hint.push_str("Kapitel lesen: query = Kapiteltitel aus chapters (site wikibooks). ");
    }
    hint.push_str(&if image.is_some() {
        format!("Bild passt zur Frage? Dann zeige es als ![Beschreibung](image) und nenne {source} als Quelle. Im KI-Zeitstrahl: sources {{kind:\"{kind}\", ref:url, title}}, images [{{src:image, credit:\"Wikimedia Commons\"}}].")
    } else {
        format!("Als Quelle angeben: {source}, url. Im KI-Zeitstrahl: sources {{kind:\"{kind}\", ref:url, title}}.")
    });
    let mut out = json!({
        "title": title,
        "description": page["description"].as_str().unwrap_or(""),
        "extract": intro,
        "sections": outline(&secs),
        "url": url,
        "image": image,
        "other_results": others,
        "hint": hint,
    });
    if cut {
        out["truncated"] = Value::Bool(true);
    }
    if site == "wikibooks" {
        out["chapters"] = json!(chapters(page, title));
    }
    out
}

/// Seite (`query.pages[0]`) holen; `None`, wenn es sie nicht gibt.
async fn fetch_page(http: &impl HttpClient, host: &str, title: &str, books: bool, who: &str) -> Result<Option<Value>, Value> {
    let v = fetch_json(http, &page_request(host, title, books), who).await?;
    let page = v["query"]["pages"][0].clone();
    Ok((page.is_object() && page.get("missing").is_none() && page.get("invalid").is_none()).then_some(page))
}

/// Führt `wikipedia` aus: `{ query, lang?, section?, site? }` → Artikel/Abschnitt oder `{ error }`.
pub async fn run(http: &impl HttpClient, args: &Value) -> Value {
    let query = match query_of("wikipedia", args) {
        Ok(q) => q,
        Err(e) => return e,
    };
    let site = site_of(args);
    let host = host(&lang_of(args), site);
    let books = site == "wikibooks";
    let who = if books { "Wikibooks" } else { "Wikipedia" };
    let section = args.get("section").and_then(Value::as_str);
    // Kapitelpfade (`Buch/Kapitel`) direkt öffnen – die Suche findet sie oft nicht vorn.
    if query.contains('/') {
        match fetch_page(http, &host, &query, books, who).await {
            Ok(Some(page)) => return result(site, &page, &[], section),
            Ok(None) => {}
            Err(e) => return e,
        }
    }
    let titles = match fetch_json(http, &search_request(&host, &query), who).await {
        Ok(v) => search_titles(&v, &query, books),
        Err(e) => return e,
    };
    let Some((title, others)) = titles.split_first() else {
        let tip = if books { "anderen Begriff oder site: \"wikipedia\"" } else { "anderen Begriff oder lang: \"en\"" };
        return json!({ "error": format!("Kein {who}-Artikel zu „{query}“ – {tip} versuchen.") });
    };
    match fetch_page(http, &host, title, books, who).await {
        Ok(Some(page)) => result(site, &page, others, section),
        Ok(None) => json!({ "error": format!("{who}-Seite „{title}“ nicht gefunden.") }),
        Err(e) => e,
    }
}

#[cfg(test)]
mod tests {
    use impala_net::block_on;

    use super::*;
    use crate::quellen::fake::fake;

    const SEARCH: &str = r#"{"query":{"search":[{"title":"Transistor"},{"title":"Bipolartransistor"},{"title":"Feldeffekttransistor"}]}}"#;
    const TEXT: &str = "Ein Bipolartransistor ist ein Transistor.\n\n\n== Aufbau ==\nDrei Schichten.\n\n== Arbeitsbereiche ==\nVier Bereiche.\n\n=== Sperrbereich ===\nKein Strom.\n\n=== Sättigungsbereich ===\nVoll an.\n\n== Weblinks ==\nx";

    fn page() -> String {
        json!({ "query": { "pages": [{
            "title": "Bipolartransistor", "description": "Transistortyp", "extract": TEXT,
            "fullurl": "https://de.wikipedia.org/wiki/Bipolartransistor",
            "original": { "source": "https://upload.wikimedia.org/a.gif" }
        }] } })
        .to_string()
    }

    #[test]
    fn einleitung_gliederung_und_bild() {
        let http = fake(vec![("list=search", 200, SEARCH.into()), ("titles=Bipolartransistor", 200, page())]);
        let out = block_on(run(&http, &json!({ "query": "bipolartransistor" })));
        assert_eq!(out["title"], "Bipolartransistor");
        assert_eq!(out["extract"], "Ein Bipolartransistor ist ein Transistor.");
        assert_eq!(out["sections"], json!(["Aufbau", "Arbeitsbereiche", "  Sperrbereich", "  Sättigungsbereich"]));
        assert_eq!(out["image"], "https://upload.wikimedia.org/a.gif");
        assert_eq!(out["other_results"], json!(["Transistor", "Feldeffekttransistor"]));
        assert!(out["hint"].as_str().unwrap().contains("section"));
        let seen = http.seen.borrow();
        assert!(seen[0].url.starts_with("https://de.wikipedia.org/w/api.php?") && seen[0].url.contains("srsearch=bipolartransistor"));
        assert!(seen.iter().all(|r| r.headers.iter().any(|(k, _)| k == "Api-User-Agent")));
    }

    #[test]
    fn abschnitt_mit_unterabschnitten() {
        let http = fake(vec![("list=search", 200, SEARCH.into()), ("titles=", 200, page())]);
        let out = block_on(run(&http, &json!({ "query": "Bipolartransistor", "section": "arbeitsbereiche" })));
        assert_eq!(out["section"], "Arbeitsbereiche");
        assert_eq!(out["text"], "Vier Bereiche.\n\n=== Sperrbereich ===\nKein Strom.\n\n=== Sättigungsbereich ===\nVoll an.");
        let teil = block_on(run(&http, &json!({ "query": "Bipolartransistor", "section": "  Sperr" })));
        assert_eq!(teil["text"], "Kein Strom.");
        let fehlt = block_on(run(&http, &json!({ "query": "Bipolartransistor", "section": "Geschichte" })));
        assert!(fehlt["error"].as_str().unwrap().contains("Geschichte"));
        assert_eq!(fehlt["sections"][0], "Aufbau");
    }

    #[test]
    fn wikibooks_kapitel_direkt_und_mit_kapitelliste() {
        let buch = json!({ "query": { "pages": [{
            "title": "Elektronik/ Dioden", "extract": "Kurz.", "fullurl": "https://de.wikibooks.org/wiki/Elektronik/_Dioden",
            "links": [{ "title": "Elektronik/ Transistoren" }, { "title": "Physik" }, { "title": "Elektronik/ Dioden" }]
        }] } });
        let http = fake(vec![("titles=Elektronik", 200, buch.to_string())]);
        let out = block_on(run(&http, &json!({ "query": "Elektronik/ Dioden", "site": "Wikibooks" })));
        assert_eq!(out["chapters"], json!(["Elektronik/ Transistoren"]));
        assert!(out["hint"].as_str().unwrap().contains("Wikibooks"));
        let seen = http.seen.borrow();
        assert_eq!(seen.len(), 1);
        assert!(seen[0].url.starts_with("https://de.wikibooks.org/") && seen[0].url.contains("|links"));
    }

    #[test]
    fn ohne_abschnitte_langer_text_und_kodierung() {
        let p = json!({ "title": "X", "extract": "a".repeat(7000), "fullurl": "u" });
        let out = result("wikipedia", &p, &[], None);
        assert_eq!(out["truncated"], true);
        assert_eq!(out["image"], Value::Null);
        assert!(out["extract"].as_str().unwrap().chars().count() > INTRO_MAX);
        assert!(search_request("https://en.wikipedia.org", "Ohm's law & co").url.ends_with("srsearch=Ohm's%20law%20%26%20co"));
        assert!(page_request("h", "Ohmsches Gesetz", false).url.ends_with("titles=Ohmsches%20Gesetz"));
    }

    #[test]
    fn formeln_statt_zeichensalat() {
        let roh = "Der Widerstand \n  \n    \n      \n        R\n      \n    \n    {\\displaystyle R}\n  \n ist:\n\n  \n    \n      \n        R\n        =\n      \n    \n    {\\displaystyle R={\\frac {U}{I}}}\n  \n\n== Aufbau ==\nText";
        assert_eq!(formulas(roh), "Der Widerstand $R$ ist:\n$R={\\frac {U}{I}}$\n\n== Aufbau ==\nText");
        assert_eq!(formulas("offen {\\displaystyle x"), "offen {\\displaystyle x");
        assert_eq!(formulas("A\n\n  eingerückt ohne Formel"), "A\n\n  eingerückt ohne Formel");
    }

    #[test]
    fn breites_bild_verkleinert() {
        let p = json!({ "original": { "source": "o", "width": 6000 }, "thumbnail": { "source": "t" } });
        assert_eq!(image_of(&p), Some("t"));
        let p = json!({ "original": { "source": "o", "width": 800 }, "thumbnail": { "source": "t" } });
        assert_eq!(image_of(&p), Some("o"));
    }

    #[test]
    fn fehler_verstaendlich() {
        let leer = fake(vec![("list=search", 200, r#"{"query":{"search":[]}}"#.into())]);
        assert!(block_on(run(&leer, &json!({ "query": "Xyzzy" })))["error"].as_str().unwrap().contains("Kein Wikipedia-Artikel"));
        assert!(block_on(run(&leer, &json!({})))["error"].as_str().unwrap().contains("query fehlt"));
        let offline = fake(vec![]);
        assert!(block_on(run(&offline, &json!({ "query": "Ohm" })))["error"].as_str().unwrap().contains("nicht erreichbar"));
        let kaputt = fake(vec![("list=search", 503, String::new())]);
        assert!(block_on(run(&kaputt, &json!({ "query": "Ohm" })))["error"].as_str().unwrap().contains("503"));
        let fehlt = fake(vec![("titles=", 200, r#"{"query":{"pages":[{"title":"A/B","missing":true}]}}"#.into()), ("list=search", 200, r#"{"query":{"search":[]}}"#.into())]);
        assert!(block_on(run(&fehlt, &json!({ "query": "A/B" })))["error"].as_str().unwrap().contains("Kein"));
    }
}

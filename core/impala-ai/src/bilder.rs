//! Cover-Bilder zu einem Suchbegriff: Hauptbilder passender Wikipedia-Artikel (am treffendsten)
//! und freie Fotos aus Wikimedia Commons (mehr Auswahl). Beide frei, ohne Schlüssel und mit
//! `origin=*` direkt aus dem Browser abrufbar. Die Oberfläche zeigt `thumb` in der Auswahl und
//! lädt beim Übernehmen `full` herunter (lokal gespeichert, danach offline verfügbar).

use impala_net::{HttpClient, join_all};
use serde_json::{Value, json};

use crate::js::encode_uri_component;
use crate::quellen::{fetch_json, lang_of, plain, query_of, wikimedia_get};

/// Größe des gespeicherten Covers und der Vorschau: Wikimedia liefert Vorschaubilder nur in festen
/// Stufen (u. a. 500, 1920) zuverlässig aus.
const FULL_WIDTH: u32 = 1920;
const THUMB_WIDTH: u32 = 500;
const ARTICLE_LIMIT: usize = 10;
const COMMONS_LIMIT: usize = 30;
/// Kleinere Fotos sehen als breites Cover verwaschen aus.
const MIN_WIDTH: u64 = 800;
/// So viele Treffer versucht [`best`], bis sich einer laden lässt.
const BEST_TRIES: usize = 3;
const PHOTO_EXT: [&str; 4] = [".jpg", ".jpeg", ".png", ".webp"];

/// Hauptbilder der besten Wikipedia-Artikel (nur frei lizenzierte).
pub fn article_request(lang: &str, query: &str) -> impala_net::Request {
    wikimedia_get(format!(
        "https://{lang}.wikipedia.org/w/api.php?action=query&format=json&formatversion=2&origin=*&generator=search&gsrlimit={ARTICLE_LIMIT}&prop=pageimages&piprop=thumbnail|name&pithumbsize={FULL_WIDTH}&pilicense=free&gsrsearch={}",
        encode_uri_component(query)
    ))
}

/// Fotos (keine Grafiken) aus Commons samt Urheber und Lizenz.
pub fn commons_request(query: &str) -> impala_net::Request {
    wikimedia_get(format!(
        "https://commons.wikimedia.org/w/api.php?action=query&format=json&formatversion=2&origin=*&generator=search&gsrnamespace=6&gsrlimit={COMMONS_LIMIT}&prop=imageinfo&iiprop=url|size|mime|extmetadata&iiurlwidth={FULL_WIDTH}&iiextmetadatafilter=Artist|LicenseShortName&gsrsearch={}",
        encode_uri_component(&format!("{query} filetype:bitmap filew:>{}", MIN_WIDTH - 1))
    ))
}

/// Vorschaubild-Adresse in anderer Breite (`…/1920px-Name.jpg` → `…/500px-Name.jpg`), ohne
/// Tracking-Anhang. Originale (ohne `px-`-Stufe) bleiben, wie sie sind.
pub fn resize(url: &str, width: u32) -> String {
    let url = url.split('?').next().unwrap_or(url);
    let Some(slash) = url.rfind('/') else { return url.to_owned() };
    let (dir, file) = url.split_at(slash + 1);
    match file.split_once("px-") {
        Some((n, rest)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => format!("{dir}{width}px-{rest}"),
        _ => url.to_owned(),
    }
}

/// Dateiname zum Vergleichen (`File:A b.jpg` ≙ `A_b.jpg`).
fn file_key(name: &str) -> String {
    name.trim_start_matches("File:").replace('_', " ").to_lowercase()
}

fn is_photo(name: &str) -> bool {
    let n = name.to_lowercase();
    PHOTO_EXT.iter().any(|e| n.ends_with(e))
}

/// Treffer nach Suchrang (`index`), weil `generator=search` sie ungeordnet liefert.
fn ranked(v: &Value) -> Vec<&Value> {
    let mut pages: Vec<&Value> = v["query"]["pages"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    pages.sort_by_key(|p| p["index"].as_u64().unwrap_or(u64::MAX));
    pages
}

fn article_images(v: &Value) -> Vec<Value> {
    ranked(v)
        .into_iter()
        .filter_map(|p| {
            let name = p["pageimage"].as_str()?;
            let t = &p["thumbnail"];
            let src = t["source"].as_str()?;
            (is_photo(name) && t["width"].as_u64()? >= MIN_WIDTH).then(|| {
                json!({
                    "file": name.replace('_', " "),
                    "thumb": resize(src, THUMB_WIDTH),
                    "full": resize(src, FULL_WIDTH),
                    "width": t["width"], "height": t["height"],
                    "source": format!("Wikipedia: {}", p["title"].as_str().unwrap_or("")),
                    "page": format!("https://commons.wikimedia.org/wiki/File:{}", encode_uri_component(name)),
                })
            })
        })
        .collect()
}

fn commons_images(v: &Value) -> Vec<Value> {
    ranked(v)
        .into_iter()
        .filter_map(|p| {
            let info = &p["imageinfo"][0];
            let name = p["title"].as_str()?.trim_start_matches("File:");
            let src = info["thumburl"].as_str()?;
            let mime = info["mime"].as_str().unwrap_or("");
            if !is_photo(name) || mime == "image/gif" || info["width"].as_u64()? < MIN_WIDTH {
                return None;
            }
            let meta = &info["extmetadata"];
            let credit: Vec<String> = [meta["Artist"]["value"].as_str(), meta["LicenseShortName"]["value"].as_str()]
                .into_iter()
                .flatten()
                .map(plain)
                .filter(|s| !s.is_empty())
                .collect();
            Some(json!({
                "file": name,
                "thumb": resize(src, THUMB_WIDTH),
                "full": resize(src, FULL_WIDTH),
                "width": info["thumbwidth"], "height": info["thumbheight"],
                "source": "Wikimedia Commons",
                "credit": credit.join(" · "),
                "page": info["descriptionurl"],
            }))
        })
        .collect()
}

/// `{ query, lang? }` → `{ images: [{ file, thumb, full, width, height, source, credit?, page }] }`
/// oder `{ error }`. Artikelbilder zuerst, doppelte Dateien nur einmal. Fällt eine Quelle aus,
/// reichen die Treffer der anderen.
pub async fn run(http: &impl HttpClient, args: &Value) -> Value {
    let query = match query_of("Bildsuche", args) {
        Ok(q) => q,
        Err(e) => return e,
    };
    // Beide Quellen gleichzeitig: halbiert die Wartezeit im Dialog.
    let reqs = [(article_request(&lang_of(args), &query), "Wikipedia"), (commons_request(&query), "Wikimedia Commons")];
    let res = join_all(reqs.iter().map(|(req, who)| fetch_json(http, req, who))).await;
    let (articles, commons) = (&res[0], &res[1]);
    if let (Err(e), Err(_)) = (articles, commons) {
        return e.clone();
    }
    let mut seen = std::collections::HashSet::new();
    let images: Vec<Value> = articles
        .as_ref()
        .map(article_images)
        .unwrap_or_default()
        .into_iter()
        .chain(commons.as_ref().map(commons_images).unwrap_or_default())
        .filter(|i| seen.insert(file_key(i["file"].as_str().unwrap_or(""))))
        .collect();
    if images.is_empty() {
        return json!({ "error": format!("Keine passenden Bilder zu „{query}“ – anderen Begriff versuchen.") });
    }
    json!({ "images": images })
}

/// Startbegriff der Suche aus dem Seitentitel: ohne Kapitelnummern und Klammerzusätze
/// („3.2 Transistoren (Wdh.)“ → „Transistoren“).
pub fn start_query(title: &str) -> String {
    let mut out = String::new();
    let mut depth = 0u32;
    for c in title.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => {
                depth -= 1;
                out.push(' ');
            }
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let words: Vec<&str> = out.split_whitespace().collect();
    // Nur eigenständige Nummern („3.2“, „4)“, „1 –“) fallen weg; „3D-Druck“ und „1984“ bleiben ganz.
    let skip = words.iter().take_while(|w| w.chars().all(|c| c.is_ascii_digit() || ".:)-–".contains(c))).count();
    let rest = if skip == words.len() { &words[..] } else { &words[skip..] };
    if rest.is_empty() { title.trim_matches(|c: char| c.is_whitespace() || "()".contains(c)).to_owned() } else { rest.join(" ") }
}

/// Gewähltes Bild herunterladen (`full` eines Treffers) → Bytes und MIME-Typ fürs lokale Cover.
pub async fn download(http: &impl HttpClient, url: &str) -> Result<(Vec<u8>, String), String> {
    let res = http.send(&wikimedia_get(url.to_owned())).await.map_err(|e| format!("Bild nicht erreichbar: {e}"))?;
    if !res.is_success() {
        return Err(format!("Bild: Status {}", res.status));
    }
    let mime = res
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.split(';').next().unwrap_or("").trim().to_owned())
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| "image/jpeg".into());
    // Etwa die Anmeldeseite eines WLANs: kommt mit Status 200, ist aber kein Bild.
    if !mime.starts_with("image/") || res.body.is_empty() {
        return Err("Statt des Bildes kam etwas anderes zurück – Netzverbindung prüfen.".into());
    }
    Ok((res.body, mime))
}

/// Bestes Bild zu einem Motiv samt Daten (KI-Werkzeug `set_cover` mit `image`). Bewusst ohne
/// Formatwahl – das Cover schneidet zu, ein passendes Format zöge weniger treffende Bilder vor.
/// → (Treffer wie in [`run`], Bytes, MIME-Typ).
pub async fn best(http: &impl HttpClient, query: &str) -> Result<(Value, Vec<u8>, String), String> {
    let out = run(http, &json!({ "query": query })).await;
    let mut error = out["error"].as_str().unwrap_or("Keine Bilder gefunden.").to_owned();
    // Lädt der beste Treffer nicht, tut es auch der nächste.
    for img in out["images"].as_array().into_iter().flatten().take(BEST_TRIES) {
        match download(http, img["full"].as_str().unwrap_or("")).await {
            Ok((bytes, mime)) => return Ok((img.clone(), bytes, mime)),
            Err(e) => error = e,
        }
    }
    Err(error)
}

#[cfg(test)]
mod tests {
    use impala_net::block_on;

    use super::*;
    use crate::quellen::fake::fake;

    const THUMB: &str = "https://thumb.wikimedia.org/wikipedia/commons/thumb/a/a8/Tour_Eiffel.jpg/1920px-Tour_Eiffel.jpg?utm_source=x";

    #[test]
    fn vorschau_breite_tauschen() {
        assert_eq!(resize(THUMB, 500), "https://thumb.wikimedia.org/wikipedia/commons/thumb/a/a8/Tour_Eiffel.jpg/500px-Tour_Eiffel.jpg");
        let orig = "https://upload.wikimedia.org/wikipedia/commons/a/a8/Tour-px-Eiffel.jpg";
        assert_eq!(resize(orig, 500), orig);
        assert_eq!(plain("<a href=\"x\">Max &amp; Moritz</a>"), "Max & Moritz");
        assert_eq!(start_query("3.2 Transistoren (Wdh.) im  Detail"), "Transistoren im Detail");
        assert_eq!(start_query("1 – 3D-Druck"), "3D-Druck");
        assert_eq!(start_query("1984"), "1984");
        assert_eq!(start_query("(Notizen)"), "Notizen");
    }

    #[test]
    fn artikel_zuerst_ohne_doppelte() {
        let wiki = json!({ "query": { "pages": [
            { "title": "Gustave Eiffel", "index": 2, "pageimage": "Gustave.jpg", "thumbnail": { "source": THUMB, "width": 1920, "height": 2844 } },
            { "title": "Eiffelturm", "index": 1, "pageimage": "Tour_Eiffel.jpg", "thumbnail": { "source": THUMB, "width": 1920, "height": 3553 } },
            { "title": "Logo", "index": 3, "pageimage": "Logo.svg", "thumbnail": { "source": THUMB, "width": 1920, "height": 1920 } },
        ] } });
        let commons = json!({ "query": { "pages": [
            { "title": "File:Tour Eiffel.jpg", "index": 1, "imageinfo": [{ "thumburl": THUMB, "width": 4000, "thumbwidth": 1920, "thumbheight": 1280, "mime": "image/jpeg", "descriptionurl": "https://c/x" }] },
            { "title": "File:Paris.jpg", "index": 2, "imageinfo": [{ "thumburl": THUMB, "width": 3000, "thumbwidth": 1920, "thumbheight": 1280, "mime": "image/jpeg",
                "extmetadata": { "Artist": { "value": "<a>Anna</a>" }, "LicenseShortName": { "value": "CC BY-SA 4.0" } } }] },
            { "title": "File:Klein.jpg", "index": 3, "imageinfo": [{ "thumburl": THUMB, "width": 400, "mime": "image/jpeg" }] },
        ] } });
        let http = fake(vec![("wikipedia.org", 200, wiki.to_string()), ("commons.wikimedia.org", 200, commons.to_string())]);
        let out = block_on(run(&http, &json!({ "query": "Eiffelturm" })));
        let files: Vec<&str> = out["images"].as_array().unwrap().iter().map(|i| i["file"].as_str().unwrap()).collect();
        assert_eq!(files, ["Tour Eiffel.jpg", "Gustave.jpg", "Paris.jpg"]);
        assert_eq!(out["images"][0]["source"], "Wikipedia: Eiffelturm");
        assert_eq!(out["images"][2]["credit"], "Anna · CC BY-SA 4.0");
        let seen = http.seen.borrow();
        assert!(seen[0].url.starts_with("https://de.wikipedia.org/") && seen[1].url.contains("filetype%3Abitmap"));
    }

    #[test]
    fn eine_quelle_reicht_sonst_fehler() {
        let commons = json!({ "query": { "pages": [
            { "title": "File:Paris.jpg", "index": 1, "imageinfo": [{ "thumburl": THUMB, "width": 3000, "mime": "image/jpeg" }] },
        ] } });
        let http = fake(vec![("commons.wikimedia.org", 200, commons.to_string())]);
        assert_eq!(block_on(run(&http, &json!({ "query": "Paris" })))["images"].as_array().unwrap().len(), 1);
        let leer = fake(vec![]);
        assert!(block_on(run(&leer, &json!({ "query": "Paris" })))["error"].as_str().unwrap().contains("nicht erreichbar"));
        let nichts = fake(vec![("wiki", 200, "{}".into())]);
        assert!(block_on(run(&nichts, &json!({ "query": "Xyzzy" })))["error"].as_str().unwrap().contains("Keine passenden Bilder"));
    }
}

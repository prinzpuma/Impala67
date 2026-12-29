//! SVG-Codeblöcke für die Anzeige als Bild. Als Bild gelten die strengen XML-Regeln: Ein nacktes `<`
//! im Text („V_GS < V_t“) oder ein fehlendes `xmlns` lässt die ganze Zeichnung ausfallen, obwohl HTML
//! beides verzeiht. KI-Zeichnungen enthalten das oft; hier wird es für alle Versionen gleich repariert.

const XMLNS: &str = " xmlns=\"http://www.w3.org/2000/svg\"";
const XLINK: &str = " xmlns:xlink=\"http://www.w3.org/1999/xlink\"";

/// Zeichnung aus der Quelle eines SVG-Blocks, als eigenständiges Bild lesbar; `None`, wenn sie nicht mit
/// `<svg …>` beginnt (erlaubt davor: XML-Kopf, Doctype, Kommentar). Die Quelle selbst bleibt unverändert.
pub fn svg_source(text: &str) -> Option<String> {
    let text = text.trim();
    let start = svg_start(text)?;
    if start > 0 && !text.starts_with('<') {
        return None;
    }
    let mut svg = &text[start..];
    if let Some(end) = svg.rfind("</svg>") {
        svg = &svg[..end + "</svg>".len()];
    }
    let head = &svg[..svg.find('>')?];
    let mut out = String::with_capacity(svg.len() + 128);
    out += "<svg";
    if !head.contains("xmlns=") {
        out += XMLNS;
    }
    if svg.contains("xlink:") && !head.contains("xmlns:xlink") {
        out += XLINK;
    }
    escape_loose(&svg[4..], &mut out);
    Some(out)
}

fn svg_start(text: &str) -> Option<usize> {
    text.match_indices("<svg")
        .map(|(i, _)| i)
        .find(|i| text[i + 4..].starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/'))
}

/// Maskiert `<` und `&`, die weder Tag noch Entität beginnen; Kommentare und CDATA bleiben, wie sie sind.
fn escape_loose(mut rest: &str, out: &mut String) {
    while let Some(i) = rest.find(['<', '&']) {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let keep = verbatim_len(rest);
        if keep > 0 {
            out.push_str(&rest[..keep]);
            rest = &rest[keep..];
            continue;
        }
        // `&nbsp;` kennt nur HTML.
        if let Some(after) = rest.strip_prefix("&nbsp;") {
            out.push_str("&#160;");
            rest = after;
            continue;
        }
        out.push_str(if rest.starts_with('<') { "&lt;" } else { "&amp;" });
        rest = &rest[1..];
    }
    out.push_str(rest);
}

/// Länge des Stücks am Anfang, das unverändert übernommen wird; 0 = Zeichen maskieren.
fn verbatim_len(s: &str) -> usize {
    for (open, close) in [("<!--", "-->"), ("<![CDATA[", "]]>")] {
        if s.starts_with(open) {
            return s.find(close).map_or(s.len(), |e| e + close.len());
        }
    }
    let name = |s: &str| s.starts_with(|c: char| c.is_alphabetic() || c == '_');
    if let Some(tag) = s.strip_prefix('<') {
        return usize::from(name(tag.strip_prefix('/').unwrap_or(tag)) || tag.starts_with(['!', '?']));
    }
    let Some(end) = s.find(';') else { return 0 };
    let entity = &s[1..end];
    let known = match entity.strip_prefix('#') {
        Some(n) => match n.strip_prefix('x') {
            Some(hex) => !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()),
            None => !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()),
        },
        None => ["amp", "lt", "gt", "quot", "apos"].contains(&entity),
    };
    if known { end + 1 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::svg_source;

    #[test]
    fn repariert_was_html_verzeiht() {
        let got = svg_source("<svg viewBox=\"0 0 1 1\"><text>V_GS < V_t → I_D = 0, A&B, &lt;&#176;&nbsp;</text></svg>");
        assert_eq!(
            got.unwrap(),
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\"><text>V_GS &lt; V_t → I_D = 0, A&amp;B, &lt;&#176;&#160;</text></svg>"
        );
        let link = svg_source("<svg><use xlink:href=\"#a\"/></svg>").unwrap();
        assert!(link.starts_with("<svg xmlns=") && link.contains(" xmlns:xlink="));
    }

    #[test]
    fn gueltiges_bleibt_gleich() {
        let ok =
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><!-- a < b & c --><style><![CDATA[a<1&b]]></style><g></g></svg>";
        assert_eq!(svg_source(ok).as_deref(), Some(ok));
        assert_eq!(svg_source(&format!("<?xml version=\"1.0\"?>\n{ok}\n")).as_deref(), Some(ok));
    }

    #[test]
    fn anderes_ist_kein_svg() {
        for text in ["", "Text", "<svgx></svgx>", "<div></div>", "<svg", "siehe <svg></svg>", "<svg <", "<svg &"] {
            assert_eq!(svg_source(text), None, "{text}");
        }
        assert!(svg_source("<svg/>").is_some());
    }
}

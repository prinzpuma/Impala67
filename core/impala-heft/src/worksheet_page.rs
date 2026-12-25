//! Zeichnet eine Arbeitsblatt-Seite (SVG) in einer WebView zum Bild, für Apps ohne eigenes SVG:
//! derselbe Weg wie `svgToPng` in `web/worksheet.js`, Schrift und Umbruch stimmen so überein.

/// Größe des Bilds in Pixeln (wie `RENDER_W`/`RENDER_H` in `web/worksheet.js`).
pub const RENDER_W: u32 = 2600;
pub const RENDER_H: u32 = 3676;

/// HTML-Seite, die `svg` zeichnet und das Bild als Data-URL meldet (leer: gescheitert), auf Android über
/// `Impala.fertig(text)`, auf dem iPad über `webkit.messageHandlers.fertig`.
pub fn raster_page(svg: &str) -> String {
    // „</“ maskieren, sonst endete das Skript mitten im SVG.
    let svg = serde_json::Value::from(svg).to_string().replace("</", "<\\/");
    format!(
        r##"<!doctype html><html><head><meta charset="utf-8"></head><body><script>
function send(text) {{
	if (window.Impala) Impala.fertig(text);
	else webkit.messageHandlers.fertig.postMessage(text);
}}
var url = URL.createObjectURL(new Blob([{svg}], {{ type: "image/svg+xml;charset=utf-8" }}));
var img = new Image();
img.onerror = function () {{ send(""); }};
img.onload = function () {{
	try {{
		var canvas = document.createElement("canvas");
		canvas.width = {RENDER_W};
		canvas.height = {RENDER_H};
		var ctx = canvas.getContext("2d");
		ctx.fillStyle = "#fcfbf8";
		ctx.fillRect(0, 0, {RENDER_W}, {RENDER_H});
		ctx.drawImage(img, 0, 0, {RENDER_W}, {RENDER_H});
		send(canvas.toDataURL("image/webp", 0.9));
	}} catch (e) {{ send(""); }}
}};
img.src = url;
</script></body></html>"##
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_kann_das_skript_nicht_beenden() {
        let html = raster_page("<svg><text>\"</script>\"</text></svg>");
        assert_eq!(html.matches("</script>").count(), 1);
        assert!(html.contains(r#"["<svg><text>\"<\/script>\"<\/text><\/svg>"]"#), "{html}");
    }
}

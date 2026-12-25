import SwiftUI
import UIKit
import WebKit

/// Ein gesetzter Inhalt in genau einem Aussehen; `style` sind CSS-Angaben (Farben, Schriftgröße).
struct RichKey: Hashable {
    let source: String
    let math: Bool
    let style: String
    let width: Int
}

/// Formeln und Text mit Formeln als Bilder (wie Android `MathImages`). Früher hatte jeder solche Block seine
/// eigene WebView samt eingebetteter Leseschrift, und beim Scrollen entstanden sie immer wieder neu.
/// Jetzt setzt eine einzige WebView hinter der App alles, und die Notiz zeigt nur noch Bilder.
@MainActor
final class RichSnapshots: NSObject, WKNavigationDelegate {
    static let shared = RichSnapshots()

    /// Mehr passt nicht auf einmal in die WebView; höhere Inhalte zeigt eine eigene WebView.
    private static let maxHeight: CGFloat = 2400
    private static let batch = 16

    private final class Box: NSObject {
        let key: RichKey
        init(_ key: RichKey) { self.key = key }
        override var hash: Int { key.hashValue }
        override func isEqual(_ other: Any?) -> Bool { (other as? Box)?.key == key }
    }

    private let cache = NSCache<Box, UIImage>()
    private let widths = NSCache<NSString, NSNumber>()
    /// Angefragte Inhalte in der Reihenfolge der Anfrage, mit allen Wartenden.
    private var order: [RichKey] = []
    private var waiting: [RichKey: [CheckedContinuation<UIImage?, Never>]] = [:]
    private var web: WKWebView?
    private var opened: CheckedContinuation<Bool, Never>?
    private var running = false

    private override init() {
        super.init()
        cache.totalCostLimit = 48 << 20
    }

    func cached(_ key: RichKey) -> UIImage? { cache.object(forKey: Box(key)) }

    /// Zuletzt genutzte Breite: So passt das Bild beim Zurückscrollen schon im ersten Durchgang.
    func lastWidth(_ source: String) -> Int { widths.object(forKey: source as NSString)?.intValue ?? 0 }
    func remember(width: Int, for source: String) { widths.setObject(width as NSNumber, forKey: source as NSString) }

    /// nil: Geht nicht als Bild (zu hoch, WebView gestört).
    func image(_ key: RichKey) async -> UIImage? {
        if let hit = cached(key) { return hit }
        return await withCheckedContinuation { c in
            if waiting[key] == nil { order.append(key) }
            waiting[key, default: []].append(c)
            guard !running else { return }
            running = true
            Task { await run() }
        }
    }

    private func finish(_ key: RichKey, _ image: UIImage?) {
        order.removeAll { $0 == key }
        waiting.removeValue(forKey: key)?.forEach { $0.resume(returning: image) }
    }

    private func run() async {
        defer { running = false }
        while !order.isEmpty {
            // Die zuletzt angefragten zuerst: Beim schnellen Scrollen sind das die sichtbaren.
            let keys = Array(order.suffix(Self.batch))
            do {
                guard let view = await openWeb() else { throw CancellationError() }
                try await draw(keys, in: view)
            } catch {
                close()
                order.forEach { finish($0, nil) }
            }
        }
    }

    private func draw(_ keys: [RichKey], in view: WKWebView) async throws {
        let items = keys.map { ["src": $0.source, "math": $0.math, "style": $0.style, "width": $0.width] as [String: Any] }
        let reply = try await view.callAsyncJavaScript("return await draw(items)", arguments: ["items": items], contentWorld: .page)
        guard let result = reply as? [String: Any], let complete = result["complete"] as? Bool,
              let heights = result["heights"] as? [NSNumber], heights.count == keys.count else { throw CancellationError() }
        var places: [(RichKey, CGRect)] = []
        var y: CGFloat = 0
        for (key, h) in zip(keys, heights) {
            let rect = CGRect(x: 0, y: y, width: CGFloat(key.width), height: max(1, CGFloat(h.doubleValue)))
            guard rect.maxY <= Self.maxHeight, rect.width <= view.bounds.width else {
                // Passt nicht mehr dazu: nächste Runde. Schon allein zu groß: eigene WebView.
                if places.isEmpty { finish(key, nil) }
                break
            }
            places.append((key, rect))
            y = rect.maxY + 4
        }
        guard !places.isEmpty else { return }
        let config = WKSnapshotConfiguration()
        config.rect = places.map(\.1).reduce(CGRect.null) { $0.union($1) }
        let sheet = try await view.takeSnapshot(configuration: config)
        let format = UIGraphicsImageRendererFormat()
        format.scale = sheet.scale
        format.opaque = false
        for (key, rect) in places {
            let image = UIGraphicsImageRenderer(size: rect.size, format: format).image { _ in
                sheet.draw(at: CGPoint(x: 0, y: -rect.minY))
            }
            // Ohne KaTeX (offline beim ersten Mal) nicht merken, damit es später noch einmal versucht wird.
            if complete { cache.setObject(image, forKey: Box(key), cost: Int(rect.width * rect.height * format.scale * format.scale * 4)) }
            finish(key, image)
        }
        if !complete { close() }
    }

    private func openWeb() async -> WKWebView? {
        if let web, web.window != nil { return web }
        close()
        guard let window = UIApplication.shared.connectedScenes.compactMap({ ($0 as? UIWindowScene)?.keyWindow }).first else { return nil }
        let v = WKWebView(frame: CGRect(x: 0, y: 0, width: 1400, height: Self.maxHeight))
        v.isOpaque = false
        v.backgroundColor = .clear
        v.scrollView.backgroundColor = .clear
        v.scrollView.contentInsetAdjustmentBehavior = .never
        v.isUserInteractionEnabled = false
        v.accessibilityElementsHidden = true
        v.navigationDelegate = self
        window.insertSubview(v, at: 0)
        web = v
        let ok = await withCheckedContinuation { c in
            opened = c
            v.loadHTMLString(sheetHTML, baseURL: URL(string: "https://impala67.invalid/"))
        }
        return ok ? v : nil
    }

    private func close() {
        web?.removeFromSuperview()
        web = nil
    }

    private func loaded(_ ok: Bool) {
        opened?.resume(returning: ok)
        opened = nil
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) { loaded(true) }
    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: any Error) { loaded(false) }
    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: any Error) { loaded(false) }
    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        loaded(false)
        if webView === web { close() }
    }
}

/// Die Seite der gemeinsamen WebView; Farben und Schriftgrößen kommen je Inhalt als CSS-Angaben dazu.
private let sheetHTML = """
<!doctype html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>
\(literataFace)
html, body { margin: 0; padding: 0; background: transparent; font-family: -apple-system, sans-serif; overflow: hidden; -webkit-text-size-adjust: 100%; }
.box { position: absolute; left: 0; display: flow-root; color: var(--text); }
.math { padding: 6px 0; text-align: center; }
.math .katex { font-size: 1.15em; }
.inline { text-align: left; }
.inline .katex { font-size: 1.05em; }
.inline code { font-family: ui-monospace, monospace; font-size: 0.92em; color: var(--red); }
.inline .a { color: var(--accent); }
\(RichStyle.colorNames.map { ".c-\($0){color:var(--\($0))}.bg-\($0){background:var(--bg-\($0))}" }.joined())
.msg { font-size: 13px; color: var(--text2); text-align: left; }
.msg pre { white-space: pre-wrap; font-size: 13px; margin: 4px 0 0; }
</style>\(katexHead)</head><body><script>
function fail(el, it, msg) {
  el.textContent = "";
  var m = document.createElement("div"); m.className = "msg"; m.textContent = msg; el.appendChild(m);
  if (it.src.trim()) { var p = document.createElement("pre"); p.textContent = it.src; m.appendChild(p); }
}
function render(el, it) {
  if (it.math) {
    if (!window.katex) return fail(el, it, "Formel braucht einmal Internet zum Laden.");
    if (!it.src.trim()) return fail(el, it, "Leere Formel");
    try { katex.render(it.src, el, { displayMode: true, throwOnError: false }); }
    catch (e) { fail(el, it, "Formel-Fehler: " + e.message); }
    return;
  }
  el.innerHTML = it.src;
  el.querySelectorAll(".m").forEach(function (m) {
    if (window.katex) try { katex.render(m.getAttribute("data-tex"), m, { displayMode: false, throwOnError: false }); } catch (e) {}
  });
}
async function draw(items) {
  document.body.textContent = "";
  var els = items.map(function (it) {
    var el = document.createElement("div");
    el.className = "box " + (it.math ? "math" : "inline");
    el.style.cssText = it.style; el.style.width = it.width + "px";
    document.body.appendChild(el); render(el, it); return el;
  });
  document.body.offsetHeight; // Layout: Erst jetzt fragt die Seite die Schriften an.
  var fonts = await Promise.race([document.fonts.ready.then(function () { return true; }), new Promise(function (r) { setTimeout(r, 8000, false); })]);
  var y = 0, heights = els.map(function (el, i) {
    // Zu breite Formeln kleiner setzen: Waagerecht schieben geht nicht.
    if (items[i].math && el.scrollWidth > el.clientWidth && el.clientWidth > 0) {
      var px = parseFloat(getComputedStyle(el).fontSize);
      el.style.fontSize = Math.max(9, px * el.clientWidth / el.scrollWidth * 0.98) + "px";
    }
    el.style.top = y + "px";
    var h = Math.ceil(el.getBoundingClientRect().height);
    y += h + 4;
    return h;
  });
  return { complete: !!window.katex && fonts, heights: heights };
}
</script></body></html>
"""

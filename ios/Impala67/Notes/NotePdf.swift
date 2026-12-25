import UIKit
import WebKit

/// Notiz als PDF (DIN A4): Das Dokument mit Formeln, Diagrammen und Bildern baut der Kern (gleich in PWA und
/// Android), eine verdeckte WebView setzt es, der Druckrahmen von UIKit teilt es in Seiten.
// funktion: editor.teilen-pdf
@MainActor
final class NotePdf: NSObject {
    nonisolated private static let scheme = "impala-print"
    nonisolated private static let mediaPath = "/media/"
    private static let paper = CGRect(x: 0, y: 0, width: 595.2, height: 841.8)
    /// Spätestens dann drucken: Ohne Netz und Zwischenspeicher bleiben Formeln als TeX stehen.
    private static let timeout: Duration = .seconds(20)

    private let core: ImpalaCore
    private let html: String
    private var waiting: CheckedContinuation<Void, Never>?
    /// Laufende Anfragen: Nach dem Abbruch darf keine mehr beantwortet werden.
    private var requests: Set<ObjectIdentifier> = []

    private init(core: ImpalaCore, html: String) {
        self.core = core
        self.html = html
    }

    /// Schreibt das PDF in eine temporäre Datei; nil, wenn es die Seite nicht gibt oder es misslingt.
    static func file(core: ImpalaCore, pageId: String, title: String) async -> URL? {
        let base = "\(scheme)://note\(mediaPath)"
        let html = await Task.detached {
            core.pagePrintHtml(id: pageId, mediaBase: base, mathHead: katexHead, diagramHead: mermaidHead)
        }.value
        guard let html, let data = await NotePdf(core: core, html: html).render() else { return nil }
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent(safeFileName(title: title, fallback: "Dokument") + ".pdf")
        return attempt("pdfWrite", { try data.write(to: url, options: .atomic) }) == nil ? nil : url
    }

    private func render() async -> Data? {
        let config = WKWebViewConfiguration()
        config.setURLSchemeHandler(self, forURLScheme: Self.scheme)
        config.userContentController.add(self, name: "ready")
        let web = WKWebView(frame: CGRect(x: 0, y: 0, width: 794, height: 1123), configuration: config)
        // Hinter der Oberfläche im Fenster: Außerhalb eines Fensters drosselt WebKit die Seite.
        let window = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first
        window?.insertSubview(web, at: 0)
        defer {
            web.removeFromSuperview()
            config.userContentController.removeScriptMessageHandler(forName: "ready")
        }
        let limit = Task { [weak self] in
            try? await Task.sleep(for: Self.timeout)
            if !Task.isCancelled { self?.finish() }
        }
        await withCheckedContinuation { done in
            waiting = done
            web.load(URLRequest(url: URL(string: "\(Self.scheme)://note/")!))
        }
        limit.cancel()
        return paginate(web)
    }

    private func finish() {
        waiting?.resume()
        waiting = nil
    }

    private func paginate(_ web: WKWebView) -> Data? {
        let renderer = UIPrintPageRenderer()
        renderer.addPrintFormatter(web.viewPrintFormatter(), startingAtPageAt: 0)
        // 16 mm Rand; `paperRect` und `printableRect` sind nur so zu setzen.
        renderer.setValue(Self.paper, forKey: "paperRect")
        renderer.setValue(Self.paper.insetBy(dx: 45, dy: 45), forKey: "printableRect")
        let pages = renderer.numberOfPages
        guard pages > 0 else { return nil }
        renderer.prepare(forDrawingPages: NSRange(location: 0, length: pages))
        return UIGraphicsPDFRenderer(bounds: Self.paper).pdfData { context in
            for page in 0..<pages {
                context.beginPage()
                renderer.drawPage(at: page, in: Self.paper)
            }
        }
    }
}

extension NotePdf: WKScriptMessageHandler {
    /// Das Dokument meldet, wenn Formeln, Diagramme und Bilder stehen.
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        finish()
    }
}

/// Liefert das Dokument selbst und unter `/media/<ID>` die gespeicherten Bilder.
extension NotePdf: WKURLSchemeHandler {
    func webView(_ webView: WKWebView, start urlSchemeTask: any WKURLSchemeTask) {
        let key = ObjectIdentifier(urlSchemeTask as AnyObject)
        guard let url = urlSchemeTask.request.url else { return }
        requests.insert(key)
        let path = url.path(percentEncoded: false)
        let (core, html) = (core, html)
        Task {
            let reply: (data: Data, type: String)? = await Task.detached {
                guard path.hasPrefix(Self.mediaPath) else { return (Data(html.utf8), "text/html; charset=utf-8") }
                let id = String(path.dropFirst(Self.mediaPath.count))
                return (attempt("file", { try core.file(id: id) }) ?? nil).map { ($0.bytes, $0.mime) }
            }.value
            guard requests.remove(key) != nil else { return }
            guard let reply, let head = HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: [
                "Content-Type": reply.type, "Content-Length": String(reply.data.count),
            ]) else { return urlSchemeTask.didFailWithError(URLError(.fileDoesNotExist)) }
            urlSchemeTask.didReceive(head)
            urlSchemeTask.didReceive(reply.data)
            urlSchemeTask.didFinish()
        }
    }

    func webView(_ webView: WKWebView, stop urlSchemeTask: any WKURLSchemeTask) {
        requests.remove(ObjectIdentifier(urlSchemeTask as AnyObject))
    }
}

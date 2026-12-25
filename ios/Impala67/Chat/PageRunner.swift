import Foundation
import WebKit

/// Lädt eine vom Kern erzeugte Seite in eine unsichtbare WebView und liefert den Text, den sie über
/// `webkit.messageHandlers.fertig` meldet (Bild einer Arbeitsblatt-Seite, `impala_heft::worksheet_page`).
// funktion: heft.arbeitsblatt
final class PageRunner: NSObject, WKScriptMessageHandler, @unchecked Sendable {
    /// Länger zeichnet auch ein langsames Gerät nicht an einer Seite.
    private static let timeout: TimeInterval = 20

    private let done = DispatchSemaphore(value: 0)
    private let lock = NSLock()
    private var text: String?
    /// Nur auf dem Hauptthread.
    private var web: WKWebView?

    /// Blockiert den aufrufenden Thread (Lauf-Thread der KI), nie den Hauptthread.
    static func run(_ html: String) -> String? {
        guard !Thread.isMainThread else { return nil }
        let runner = PageRunner()
        DispatchQueue.main.async { MainActor.assumeIsolated { runner.load(html) } }
        _ = runner.done.wait(timeout: .now() + timeout)
        DispatchQueue.main.async { MainActor.assumeIsolated { runner.close() } }
        return runner.lock.withLock { runner.text }.flatMap { $0.isEmpty ? nil : $0 }
    }

    @MainActor
    private func load(_ html: String) {
        let config = WKWebViewConfiguration()
        config.userContentController.add(self, name: "fertig")
        let view = WKWebView(frame: .zero, configuration: config)
        web = view
        view.loadHTMLString(html, baseURL: URL(string: "https://impala67.invalid/"))
    }

    /// Der `WKUserContentController` hält seinen Handler stark: Kreis auflösen.
    @MainActor
    private func close() {
        web?.configuration.userContentController.removeScriptMessageHandler(forName: "fertig")
        web = nil
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        let body = message.body as? String
        lock.withLock { text = body }
        done.signal()
    }
}

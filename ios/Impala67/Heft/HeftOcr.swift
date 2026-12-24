import PencilKit
import SwiftUI
import UIKit
import Vision

/// Handschrift- und Hintergrund-Erkennung (Scans, PDF-Seiten) auf dem iPad mit Apple Vision (Deutsch und Englisch, auf dem Gerät): automatische
/// Seiten-Erkennung für Suche & KI (`schedule`, `startBackgroundScan`, Quelle `"apple"`, höchste Stufe über
/// `"android"` und `"pwa"`). Handschrift in Text umwandeln macht die KI über das Seitenbild.
// funktion: heft.hintergrund-text
enum HeftOcr {
    private static let src = "apple"
    /// Nach dem letzten Strich warten, bevor die Seite erkannt wird (`PRIORITY_DEBOUNCE_MS` in heft-indexer.js).
    private static let debounceNs: UInt64 = 15_000_000_000
    private static let bgStartNs: UInt64 = 5_000_000_000
    /// Pause zwischen zwei Seiten im Hintergrund (`SCAN_PAUSE_MS`).
    private static let bgPauseNs: UInt64 = 5_000_000_000
    /// Solange so kurz zuvor geschrieben wurde, ruht die Erkennung (wie `heft:is-writing` der PWA).
    private static let writingQuiet: TimeInterval = 5

    @MainActor private static var pageTasks: [String: Task<Void, Never>] = [:]
    @MainActor private static var bgTask: Task<Void, Never>?
    /// Nummer des letzten Hintergrund-Laufs: Ein angehaltener Lauf, der seine Seite noch zu Ende liest, darf den
    /// Platz eines inzwischen neu gestarteten nicht freigeben (sonst liefen zwei nebeneinander).
    @MainActor private static var bgRun = 0

    /// Text im Bild, Zeilen von oben nach unten; leer, wenn nichts erkannt wurde.
    /// `nil`: Vision ist gescheitert (z. B. App im Hintergrund) – dann nichts speichern, sonst gälte die Seite als gelesen.
    static func recognize(_ image: CGImage) async -> String? {
        await Task.detached(priority: .utility) {
            let request = VNRecognizeTextRequest()
            request.recognitionLevel = .accurate
            request.usesLanguageCorrection = true
            request.recognitionLanguages = ["de-DE", "en-US"]
            do {
                try VNImageRequestHandler(cgImage: image).perform([request])
            } catch {
                return nil
            }
            let lines = (request.results ?? [])
                .sorted { $0.boundingBox.maxY > $1.boundingBox.maxY }
                .compactMap { $0.topCandidates(1).first?.string }
            return lines.joined(separator: "\n")
        }.value
    }

    /// Seite nach einer Strich-Änderung verzögert mit Apple Vision erkennen und im Kern speichern.
    /// Aus jedem Thread: Die Lasso-Befehle rufen auf der Schreib-Warteschlange, `pageTasks` gehört dem Hauptthread
    /// (gleichzeitiges Ändern des Wörterbuchs kann die App beenden).
    nonisolated static func schedule(core: ImpalaCore, pageId: String, heftPageId: String) {
        DispatchQueue.main.async {
            MainActor.assumeIsolated { enqueue(core: core, pageId: pageId, heftPageId: heftPageId) }
        }
    }

    @MainActor
    private static func enqueue(core: ImpalaCore, pageId: String, heftPageId: String) {
        let key = "\(pageId):\(heftPageId)"
        pageTasks[key]?.cancel()
        pageTasks[key] = Task { @MainActor in
            try? await Task.sleep(nanoseconds: debounceNs)
            guard !Task.isCancelled else { return }
            await waitWhileWriting()
            guard !Task.isCancelled else { return }
            await indexPage(core: core, pageId: pageId, heftPageId: heftPageId)
        }
    }

    /// Ruht, solange im Heft geschrieben wird oder die App im Hintergrund ist (heft-indexer.js).
    @MainActor
    private static func waitWhileWriting() async {
        while !Task.isCancelled,
              HeftActivity.isWriting(within: writingQuiet) || UIApplication.shared.applicationState != .active {
            try? await Task.sleep(nanoseconds: 2_000_000_000)
        }
    }

    /// Erkennt Striche und Seitenhintergrund einer Heftseite mit Apple Vision und übergibt beides an
    /// `heftRecordOcr` (der Kern setzt den Seitentext zusammen und prüft Fingerabdruck + Rangfolge).
    /// Läuft ganz im Hintergrund: Seite laden und als Bild rendern dauert bei vollen Seiten Sekunden –
    /// auf dem Hauptthread waren das die Hänger, die der Profiler zeigte.
    static func indexPage(core: ImpalaCore, pageId: String, heftPageId: String) async {
        await Task.detached(priority: .utility) {
            await indexPageInBackground(core: core, pageId: pageId, heftPageId: heftPageId)
        }.value
    }

    private static func indexPageInBackground(core: ImpalaCore, pageId: String, heftPageId: String) async {
        guard let page = attempt("heftPage", { try core.heftPage(pageId: pageId, heftPageId: heftPageId) }) else { return }
        // Handschrift und – falls noch ungelesen – den Seitenhintergrund (Scan, PDF ohne Text,
        // Arbeitsblatt) in einem Durchgang; der Kern speichert beides zusammen.
        var strokeText = ""
        if !page.strokes.isEmpty {
            guard let cg = renderStrokes(page.strokes), let text = await recognize(cg) else { return }
            strokeText = text
        }
        let backgroundText = await readBackground(core: core, pageId: pageId, page: page)
        guard !Task.isCancelled else { return }
        _ = attempt("heftRecordOcr", { try core.heftRecordOcr(
            pageId: pageId, heftPageId: heftPageId, strokeText: strokeText, backgroundText: backgroundText,
            src: src, expectedKey: page.contentKey
        ) })
    }

    /// Text des Seitenhintergrunds, wenn er noch keinen hat (sonst `nil`).
    private static func readBackground(core: ImpalaCore, pageId: String, page: HeftPageData) async -> String? {
        guard let bg = page.images.first(where: { $0.background }), bg.ocr == nil,
              let data = attempt("heftImageData", { try core.heftImageData(pageId: pageId, heftPageId: page.id, imageId: bg.id) }) ?? nil,
              let cg = UIImage(data: data.bytes)?.cgImage else { return nil }
        return await recognize(cg)
    }

    /// Rendert die Striche einer Seite dunkel auf weißem Grund (ohne Papierlinien, optimal für Vision).
    /// PencilKit-Zeichnungen und `UIGraphicsImageRenderer` dürfen außerhalb des Hauptthreads rendern.
    private static func renderStrokes(_ strokes: [HeftStroke]) -> CGImage? {
        let raw = HeftInk.bounds(strokes)
        guard !raw.isNull else { return nil }
        let bounds = raw.insetBy(dx: -16, dy: -16)
        guard bounds.width > 1, bounds.height > 1 else { return nil }
        let format = UIGraphicsImageRendererFormat()
        format.scale = 2
        format.opaque = true
        // Selbst gezeichnet wie die PWA: PencilKit-Bilder älterer Striche waren fast leer, Vision las nichts.
        return UIGraphicsImageRenderer(size: bounds.size, format: format).image { ctx in
            UIColor.white.setFill()
            ctx.fill(CGRect(origin: .zero, size: bounds.size))
            ctx.cgContext.translateBy(x: -bounds.minX, y: -bounds.minY)
            HeftInk.draw(strokes, in: ctx.cgContext)
        }.cgImage
    }

    /// Wertet im Leerlauf alle Seiten auf, die noch keinen Text haben oder bisher nur von PWA/Android
    /// erkannt wurden (`heftOcrJobs(src: "apple")`).
    @MainActor
    static func startBackgroundScan(core: ImpalaCore) {
        // Performance-Modus: keine Hintergrund-Erkennung (wie `motion` in der PWA).
        if bgTask != nil || AppMotion.isReduced { return }
        bgRun += 1
        let run = bgRun
        bgTask = Task { @MainActor in
            defer { if bgRun == run { bgTask = nil } }
            try? await Task.sleep(nanoseconds: bgStartNs)
            var tried = Set<String>()
            while !Task.isCancelled {
                // Auftragsliste über alle Hefte einmal je Durchlauf (nicht je Seite), im Hintergrund.
                let jobs = await Task.detached(priority: .utility) { core.heftOcrJobs(src: src) }.value
                let fresh = jobs.filter { tried.insert("\($0.pageId):\($0.heftPageId):\($0.contentKey)").inserted }
                guard !fresh.isEmpty else { break }
                // Eine Seite je 5 s, wie `SCAN_PAUSE_MS` der PWA.
                for job in fresh {
                    await waitWhileWriting()
                    guard !Task.isCancelled else { return }
                    await indexPage(core: core, pageId: job.pageId, heftPageId: job.heftPageId)
                    try? await Task.sleep(nanoseconds: bgPauseNs)
                }
            }
        }
    }

    @MainActor
    static func stopBackgroundScan() {
        bgTask?.cancel()
        bgTask = nil
    }
}

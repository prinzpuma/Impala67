import UIKit

/// Ansehen und Scrollen für die Entwickler-Bridge (`impala_screenshot`, `scroll_*` von `impala_run_ui_action`).
extension DevBridge {
    // MARK: Bildschirmfoto

    /// `wait`: erst knipsen, wenn sich nichts mehr bewegt. Direkt nach einem Seitenwechsel zeigte das Bild sonst
    /// noch die alte oder eine halb geladene Seite. Für Messungen abschalten (jede Vergleichsaufnahme kostet Zeit).
    func screenshot(scale: Double, wait: Bool) async -> [String: Any] {
        var settled: Bool?
        if wait { settled = await Self.waitUntilSettled() }
        guard let window = Self.keyWindow() else { return ["error": "Kein Fenster sichtbar."] }
        let format = UIGraphicsImageRendererFormat()
        format.scale = max(0.2, min(scale, 1)) * window.traitCollection.displayScale
        let image = UIGraphicsImageRenderer(bounds: window.bounds, format: format).image { _ in
            _ = window.drawHierarchy(in: window.bounds, afterScreenUpdates: false)
        }
        guard let jpeg = image.jpegData(compressionQuality: 0.7) else { return ["error": "Bild nicht erzeugt."] }
        var out: [String: Any] = [
            "width": Int(image.size.width * image.scale), "height": Int(image.size.height * image.scale),
            "screen": Profiler.shared.screen,
            "image": "data:image/jpeg;base64," + jpeg.base64EncodedString(),
        ]
        if let settled { out["settled"] = settled }
        return out
    }

    private static func keyWindow() -> UIWindow? {
        UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first
    }

    /// Wartet, bis drei kleine Aufnahmen in Folge gleich sind, höchstens rund 2 s (Ladekringel und
    /// laufende KI-Antworten kommen nie zur Ruhe). `false`: Zeit abgelaufen.
    private static func waitUntilSettled() async -> Bool {
        let clock = ContinuousClock()
        let end = clock.now + .seconds(2)
        try? await Task.sleep(for: .milliseconds(100))
        var last = thumbnail()
        var calm = 0
        while clock.now < end {
            try? await Task.sleep(for: .milliseconds(120))
            let next = thumbnail()
            calm = looksSame(last, next) ? calm + 1 : 0
            if calm >= 2 { return true }
            last = next
        }
        return false
    }

    /// Fenster in Graustufen auf ein Zehntel verkleinert.
    private static func thumbnail() -> [UInt8]? {
        guard let window = keyWindow() else { return nil }
        let w = max(1, Int(window.bounds.width / 10))
        let h = max(1, Int(window.bounds.height / 10))
        let rect = CGRect(x: 0, y: 0, width: w, height: h)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        let image = UIGraphicsImageRenderer(bounds: rect, format: format).image { _ in
            _ = window.drawHierarchy(in: rect, afterScreenUpdates: false)
        }
        guard let cg = image.cgImage else { return nil }
        var pixels = [UInt8](repeating: 0, count: w * h)
        let drawn = pixels.withUnsafeMutableBytes { buffer -> Bool in
            guard let ctx = CGContext(data: buffer.baseAddress, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w,
                                      space: CGColorSpaceCreateDeviceGray(),
                                      bitmapInfo: CGImageAlphaInfo.none.rawValue) else { return false }
            ctx.draw(cg, in: rect)
            return true
        }
        return drawn ? pixels : nil
    }

    /// Einzelne Pixel dürfen abweichen (blinkender Cursor).
    private static func looksSame(_ a: [UInt8]?, _ b: [UInt8]?) -> Bool {
        guard let a, let b, a.count == b.count else { return false }
        var changed = 0
        for i in a.indices where abs(Int(a[i]) - Int(b[i])) > 12 { changed += 1 }
        return changed <= 4
    }

    // MARK: Scrollen

    enum ScrollDirection: String {
        case up, down, left, right
        var horizontal: Bool { self == .left || self == .right }
        var forward: Bool { self == .down || self == .right }
    }

    /// Schiebt einen Bereich um `amount` seiner sichtbaren Größe weiter (Standard 0,8). Mit `x`/`y` den
    /// innersten scrollbaren Bereich unter dem Punkt (Seitenleiste, Tabelle), sonst den größten der obersten Ansicht.
    func scroll(_ direction: ScrollDirection, _ args: [String: Any]) -> [String: Any] {
        let amount = min(max((args["amount"] as? NSNumber)?.doubleValue ?? 0.8, 0.05), 20)
        let area: UIScrollView?
        if let x = (args["x"] as? NSNumber)?.doubleValue, let y = (args["y"] as? NSNumber)?.doubleValue {
            area = Self.ancestors(Self.hitView(at: CGPoint(x: x, y: y)))
                .compactMap { $0 as? UIScrollView }
                .first { Self.canScroll($0, direction) }
        } else {
            area = Self.largestScrollView(direction)
        }
        guard let s = area else { return ["ok": false, "note": "Nichts zu scrollen."] }
        let limits = Self.limits(s, horizontal: direction.horizontal)
        let from = direction.horizontal ? s.contentOffset.x : s.contentOffset.y
        let step = (direction.horizontal ? s.bounds.width : s.bounds.height) * CGFloat(amount)
        let to = min(max(from + (direction.forward ? step : -step), limits.lowerBound), limits.upperBound)
        let offset = direction.horizontal
            ? CGPoint(x: to, y: s.contentOffset.y)
            : CGPoint(x: s.contentOffset.x, y: to)
        s.setContentOffset(offset, animated: false)
        return [
            "ok": true, "moved": Int(to - from),
            "atStart": to <= limits.lowerBound + 1, "atEnd": to >= limits.upperBound - 1,
        ]
    }

    /// Kleinster und größter Versatz samt Rändern.
    private static func limits(_ s: UIScrollView, horizontal: Bool) -> ClosedRange<CGFloat> {
        let inset = s.adjustedContentInset
        let low = horizontal ? -inset.left : -inset.top
        let high = horizontal
            ? s.contentSize.width + inset.right - s.bounds.width
            : s.contentSize.height + inset.bottom - s.bounds.height
        return low...max(low, high)
    }

    private static func canScroll(_ s: UIScrollView, _ direction: ScrollDirection) -> Bool {
        let l = limits(s, horizontal: direction.horizontal)
        return l.upperBound - l.lowerBound > 1
    }

    private static func largestScrollView(_ direction: ScrollDirection) -> UIScrollView? {
        func scrollViews(_ v: UIView) -> [UIScrollView] {
            ((v as? UIScrollView).map { [$0] } ?? []) + v.subviews.flatMap(scrollViews)
        }
        // Nur die oberste Ansicht: Bei offenem Sheet bewegte sich sonst die größere Seite dahinter.
        // Ein aktives Suchfeld ist selbst ein Dialog ohne Inhalt; gescrollt wird die Liste darunter.
        var top = topController()
        while let search = top as? UISearchController, let below = search.presentingViewController { top = below }
        guard let root = top?.view else { return nil }
        let size = { (s: UIScrollView) in s.bounds.width * s.bounds.height }
        return scrollViews(root).filter { canScroll($0, direction) }.max { size($0) < size($1) }
    }

    /// Oberster gezeigter Dialog, sonst die Hauptansicht.
    static func topController() -> UIViewController? {
        var top = windows().last { $0.isKeyWindow }?.rootViewController
        while let next = top?.presentedViewController { top = next }
        return top
    }
}

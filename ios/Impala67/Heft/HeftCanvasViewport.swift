import PencilKit
import UIKit
import UIKit.UIGestureRecognizerSubclass

/// Zoom, Scrollen, gemerkte Ansicht und Hilfsklassen (`HeftActivity`, `HeftCanvasView`, `HoldWatcher`).
extension HeftCanvas.Coordinator {
    func layoutChanged() {
        guard let canvas, canvas.bounds.width > 0 else { return }
        let widthChanged = canvas.bounds.width != lastWidth
        if widthChanged {
            lastWidth = canvas.bounds.width
            let fit = (canvas.bounds.width - 2 * Self.gutter) / Self.pageSize.width
            if fit > 0 {
                canvas.minimumZoomScale = fit * 0.4
                canvas.maximumZoomScale = fit * 6
            }
        }
        fitWidth()
        if widthChanged {
            layoutPage()
            windowChanged()
        }
    }

    func fitWidth() {
        guard !fitted, let canvas, canvas.bounds.width > 0, !order.isEmpty else { return }
        fitted = true
        let scale = (canvas.bounds.width - 2 * Self.gutter) / Self.pageSize.width
        canvas.setZoomScale(scale, animated: false)
        canvas.contentSize = CGSize(width: contentSize.width * scale, height: contentSize.height * scale)
        layoutPage()
        if let target = pendingScroll, slot[target.id] != nil {
            pendingScroll = nil
            scroll(to: target.id, animated: false)
        } else if restoreView() {
            // Zuletzt gesehene Ansicht steht wieder.
        } else if let id = initialPageId, slot[id] != nil, slot[id] != 0 {
            scroll(to: id, animated: false)
        } else {
            canvas.contentOffset = CGPoint(x: -canvas.contentInset.left, y: -canvas.contentInset.top)
        }
        initialPageId = nil
        windowChanged()
    }

    func scroll(to id: String, animated: Bool) {
        guard let canvas, let i = slot[id], canvas.bounds.height > 0 else {
            pendingScroll = (id: id, animated: animated)
            return
        }
        let z = canvas.zoomScale
        let o = origin(i)
        let y = (o.y + pageHeight(id) / 2) * z - canvas.bounds.height / 2
        let minY = -canvas.contentInset.top
        let maxY = max(minY, canvas.contentSize.height + canvas.contentInset.bottom - canvas.bounds.height)
        currentPage = id
        canvas.setContentOffset(CGPoint(x: canvas.contentOffset.x, y: min(max(y, minY), maxY)), animated: animated)
    }

    func rememberView() {
        guard fitted, let canvas, canvas.bounds.width > 0, !order.isEmpty, tops.count == order.count else { return }
        let z = max(canvas.zoomScale, 0.01)
        let fit = (canvas.bounds.width - 2 * Self.gutter) / Self.pageSize.width
        guard fit > 0 else { return }
        let cx = (canvas.contentOffset.x + canvas.bounds.width / 2) / z
        let cy = (canvas.contentOffset.y + canvas.bounds.height / 2) / z
        let i = index(at: cy)
        let o = origin(i)
        let r = { (v: CGFloat) in (Double(v) * 1e4).rounded() / 1e4 }
        let anchor = [Double(i), r((cx - o.x) / Self.pageSize.width), r((cy - o.y) / pageHeight(order[i])), r(z / fit)]
        if HeftLastPage.view[pageId] != anchor { HeftLastPage.view[pageId] = anchor }
    }

    func restoreView() -> Bool {
        guard let canvas, canvas.bounds.width > 0, canvas.bounds.height > 0,
              let a = HeftLastPage.view[pageId], a.count == 4, a.allSatisfy(\.isFinite),
              a[0] >= 0, Int(a[0]) < order.count, tops.count == order.count else { return false }
        let i = Int(a[0]), id = order[i]
        guard id == (initialPageId ?? order[0]) else { return false }
        let fit = (canvas.bounds.width - 2 * Self.gutter) / Self.pageSize.width
        let z = min(max(CGFloat(a[3]) * fit, canvas.minimumZoomScale), canvas.maximumZoomScale)
        canvas.setZoomScale(z, animated: false)
        canvas.contentSize = CGSize(width: contentSize.width * z, height: contentSize.height * z)
        layoutPage()
        let o = origin(i), inset = canvas.contentInset
        let x = (o.x + CGFloat(a[1]) * Self.pageSize.width) * z - canvas.bounds.width / 2
        let y = (o.y + CGFloat(a[2]) * pageHeight(id)) * z - canvas.bounds.height / 2
        let minX = -inset.left, maxX = max(minX, canvas.contentSize.width + inset.right - canvas.bounds.width)
        let minY = -inset.top, maxY = max(minY, canvas.contentSize.height + inset.bottom - canvas.bounds.height)
        currentPage = id
        canvas.contentOffset = CGPoint(x: min(max(x, minX), maxX), y: min(max(y, minY), maxY))
        return true
    }

    @objc func handleDoubleTap(_ gesture: UITapGestureRecognizer) {
        guard let canvas, canvas.bounds.width > 0, canvas.bounds.height > 0 else { return }
        let fit = (canvas.bounds.width - 2 * Self.gutter) / Self.pageSize.width
        guard fit > 0 else { return }
        let k = canvas.zoomScale / fit
        let target = k >= 1.9 ? fit : min(canvas.maximumZoomScale, fit * max(2.2, k * 1.8))
        zoomer.zoom(canvas, to: target, at: gesture.location(in: canvas), contentSize: contentSize)
    }

    func scrollViewWillBeginDragging(_ scrollView: UIScrollView) { zoomer.stop() }
    func scrollViewWillBeginZooming(_ scrollView: UIScrollView, with view: UIView?) {
        if !zoomer.stepping { zoomer.stop() }
    }

    func layoutPage() {
        guard let canvas else { return }
        let z = canvas.zoomScale
        for v in papers.values { v.follow(zoom: z) }
        for v in inks.values { v.follow(zoom: z) }
        images.follow(zoom: z)
        texts.follow(zoom: z)
        select.follow(zoom: z)
        lasso.follow(zoom: z)
        laser.follow(zoom: z)
        eraser.follow(zoom: z)
        if inlineEdit != nil { inline.follow(zoom: z) }
        let w = Self.pageSize.width * z
        let side = max(Self.gutter, (canvas.bounds.width - w) / 2)
        let inset = UIEdgeInsets(top: Self.topInset, left: side, bottom: Self.gutter + 80, right: side)
        if canvas.contentInset != inset { canvas.contentInset = inset }
    }

    func scrollViewDidZoom(_ scrollView: UIScrollView) {
        layoutPage()
        windowChanged()
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) { windowChanged() }

    func scrollViewDidEndDragging(_ scrollView: UIScrollView, willDecelerate decelerate: Bool) {
        let inset = scrollView.contentInset
        let maxY = max(-inset.top, scrollView.contentSize.height + inset.bottom - scrollView.bounds.height)
        if scrollView.contentOffset.y - maxY > 70, !order.isEmpty { onPullAdd?() }
        if !decelerate { rememberView() }
    }

    func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) { rememberView() }
    func scrollViewDidEndZooming(_ scrollView: UIScrollView, with view: UIView?, atScale scale: CGFloat) { rememberView() }
}

/// Wann zuletzt im Heft geschrieben wurde (wie `heft:is-writing` der PWA).
@MainActor
enum HeftActivity {
    private(set) static var lastWrite: Date = .distantPast
    static func noteWrite() { lastWrite = .now }
    static func isWriting(within seconds: TimeInterval) -> Bool { Date.now.timeIntervalSince(lastWrite) < seconds }
}

/// Canvas, der nach jedem Layout Bescheid gibt (erst dann ist die Breite bekannt).
final class HeftCanvasView: PKCanvasView {
    var onLayout: (() -> Void)?
    override func layoutSubviews() {
        super.layoutSubviews()
        onLayout?()
    }
}

/// Merkt sich, ob der Stift am Strichende kurz stillgehalten wurde (Formerkennung).
final class HoldWatcher: UIGestureRecognizer, UIGestureRecognizerDelegate {
    private static let holdTime: TimeInterval = 0.45
    private static let slop: CGFloat = 4

    private var anchor = CGPoint.zero
    private var anchorTime: TimeInterval = 0
    private var travelled: CGFloat = 0
    private var held = false
    private var endedAt: TimeInterval = 0

    func takeHold() -> Bool {
        defer { held = false }
        return held && ProcessInfo.processInfo.systemUptime - endedAt < 1.5
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        guard let t = touches.first, let view else { return }
        anchor = t.location(in: view)
        anchorTime = t.timestamp
        travelled = 0
        held = false
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
        guard let t = touches.first, let view else { return }
        let p = t.location(in: view)
        let d = hypot(p.x - anchor.x, p.y - anchor.y)
        guard d > Self.slop else { return }
        travelled += d
        anchor = p
        anchorTime = t.timestamp
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
        guard let t = touches.first else { return }
        held = travelled > 20 && t.timestamp - anchorTime >= Self.holdTime
        endedAt = t.timestamp
        state = .failed
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
        held = false
        state = .failed
    }

    func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }
}

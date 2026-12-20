import PencilKit
import UIKit

/// Seiten-Geometrie, sichtbarer Bereich, Entladen ferner Seiten und Tinten-Ebenen von `HeftCanvas`.
extension HeftCanvas.Coordinator {
    // MARK: Lage der Seiten

    func pageHeight(_ id: String) -> CGFloat { heights[id] ?? Self.pageSize.height }
    func sizeOf(_ id: String) -> CGSize { CGSize(width: Self.pageSize.width, height: pageHeight(id)) }

    func computeTops() {
        var y: CGFloat = 0
        tops = order.map { id in
            defer { y += pageHeight(id) + Self.gap }
            return y
        }
    }

    func origin(_ index: Int) -> CGPoint { CGPoint(x: 0, y: index < tops.count ? tops[index] : 0) }
    func origin(of id: String) -> CGPoint { origin(slot[id] ?? 0) }

    var contentSize: CGSize {
        let end = order.last.map { (tops.last ?? 0) + pageHeight($0) } ?? 0
        return CGSize(width: Self.pageSize.width, height: max(1, end + 30))
    }

    /// Index der Seite, zu der die Höhe `y` der Fläche gehört (im Zwischenraum: die nähere/untere).
    func index(at y: CGFloat) -> Int {
        var lo = 0, hi = tops.count - 1
        while lo < hi {
            let mid = (lo + hi + 1) / 2
            if tops[mid] - Self.gap / 2 <= y { lo = mid } else { hi = mid - 1 }
        }
        return lo
    }

    /// Seite, zu der ein Punkt der Fläche gehört (im Zwischenraum: die nähere).
    func pageAt(_ p: CGPoint) -> String? {
        guard !order.isEmpty, tops.count == order.count else { return nil }
        return order[index(at: p.y)]
    }

    /// Höhen unbekannter Seiten im Hintergrund lesen; weichen sie von A4 ab, werden die Seiten neu gelegt.
    func fetchHeights() {
        let missing = order.filter { heights[$0] == nil && !fetchingHeights.contains($0) }
        guard !missing.isEmpty else { return }
        fetchingHeights.formUnion(missing)
        let (core, pageId) = (core, pageId)
        writer.async {
            let ids = core.heftPageIds(pageId: pageId), hs = core.heftPageHeights(pageId: pageId)
            var found: [String: CGFloat] = [:]
            for (id, h) in zip(ids, hs) where missing.contains(id) { found[id] = CGFloat(h) }
            let result = found
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated { self?.heightsFetched(missing, result) }
            }
        }
    }

    func heightsFetched(_ asked: [String], _ found: [String: CGFloat]) {
        fetchingHeights.subtract(asked)
        let changed = found.contains { slot[$0.key] != nil && pageHeight($0.key) != $0.value }
        for (id, h) in found { heights[id] = h }
        if changed { relayout(order) }
    }

    /// Eine geladene Seite meldet ihre Höhe; weicht sie ab, neu legen.
    func learnHeight(_ d: HeftPageData) {
        let h = CGFloat(d.height)
        guard slot[d.id] != nil, heights[d.id] != h else { return }
        let had = heights[d.id] != nil
        heights[d.id] = h
        if had || h != Self.pageSize.height {
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                self.relayout(self.order)
            }
        }
    }

    // MARK: Sichtbarer Bereich

    func visibleRange() -> ClosedRange<Int>? {
        guard let canvas, !order.isEmpty, canvas.bounds.height > 0 else { return nil }
        let z = max(canvas.zoomScale, 0.01)
        let top = canvas.contentOffset.y / z
        let bottom = (canvas.contentOffset.y + canvas.bounds.height) / z
        guard tops.count == order.count else { return nil }
        let a = index(at: top), b = index(at: bottom)
        return min(a, b)...max(a, b)
    }

    func clamped(_ lo: Int, _ hi: Int) -> [String] {
        let a = max(lo, 0), b = min(hi, order.count - 1)
        guard a <= b else { return [] }
        return Array(order[a...b])
    }

    /// Nach Scrollen und Zoomen: nahe Seiten laden, Tinten-Ebenen pflegen, aktuelle Seite melden.
    func windowChanged() {
        guard let r = visibleRange() else { return }
        load(clamped(r.lowerBound - 2, r.upperBound + 2))
        if syncInkViews(r) { updateInk() }
        refreshObjects(force: false)
        viewportChanged()
        reportCurrent()
        scheduleEvict()
    }

    func scheduleEvict() {
        evictTask?.cancel()
        evictTask = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(800))
            guard !Task.isCancelled else { return }
            self?.evictFarPages()
        }
    }

    /// Striche weit entfernter Seiten aus der PencilKit-Zeichnung nehmen; der Kern behält alles.
    func evictFarPages() {
        guard let canvas, let r = visibleRange(), !applying else { return }
        let drawing = canvas.drawingGestureRecognizer.state
        if !pending.isEmpty || eraseRun != nil || drawing == .began || drawing == .changed {
            scheduleEvict()
            return
        }
        let keep = Set(clamped(r.lowerBound - Self.keepPages, r.upperBound + Self.keepPages))
        for id in loaded.keys where !keep.contains(id) { loaded[id] = nil }
        let far = Set(known.filter { !keep.contains($0.value.page) }.keys)
        guard !far.isEmpty else { return }
        let done = Profiler.shared.begin("heft.evict")
        defer { done() }
        for seed in far { known[seed] = nil }
        if !lassoSeeds.isDisjoint(with: far) { clearLasso() }
        let strokes = canvas.drawing.strokes.filter { !far.contains($0.randomSeed) }
        applying = true
        canvas.drawing = PKDrawing(strokes: strokes)
        applying = false
    }

    /// Sichtbare Striche: Ebene anlegen für sichtbar ± 1, entfernen außerhalb ± 2.
    func syncInkViews(_ r: ClosedRange<Int>) -> Bool {
        let keep = Set(clamped(r.lowerBound - 2, r.upperBound + 2))
        var added = false
        for id in clamped(r.lowerBound - 1, r.upperBound + 1) where inks[id] == nil && loaded[id] != nil {
            let v = HeftInkView()
            v.setCornerRadius(pageCornerRadius)
            v.origin = origin(of: id)
            v.configure(size: sizeOf(id))
            v.follow(zoom: canvas?.zoomScale ?? 1)
            inkBox.addSubview(v)
            inks[id] = v
            added = true
        }
        for (id, v) in inks where !keep.contains(id) {
            v.removeFromSuperview()
            inks[id] = nil
        }
        return added
    }

    func reportCurrent() {
        guard let canvas, !order.isEmpty else { return }
        let z = max(canvas.zoomScale, 0.01)
        let center = CGPoint(x: 0, y: (canvas.contentOffset.y + canvas.bounds.height / 2) / z)
        guard let id = pageAt(center), id != currentPage else { return }
        currentPage = id
        onCurrentPage?(id)
    }

    /// Sichtbare gespeicherte Striche je Seite an `HeftInkView` übergeben.
    func updateInk(hiding hidden: Set<UInt32> = [], only pages: Set<String>? = nil) {
        guard let canvas, !inks.isEmpty else { return }
        var lists: [String: [(data: HeftStroke, transform: CGAffineTransform)]] = [:]
        for stroke in canvas.drawing.strokes where !hidden.contains(stroke.randomSeed) && stroke.randomSeed != hiddenShape {
            guard let k = known[stroke.randomSeed], inks[k.page] != nil, pages?.contains(k.page) ?? true,
                  HeftInk.isHidden(stroke) else { continue }
            let t: CGAffineTransform = k.drawn == stroke.transform ? .identity : k.drawn.inverted().concatenating(stroke.transform)
            lists[k.page, default: []].append((data: k.data, transform: t))
        }
        if let run = eraseRun, pages?.contains(run.page) ?? true { lists[run.page] = run.inkList() }
        for (id, v) in inks where pages?.contains(id) ?? true { v.update(lists[id] ?? []) }
    }

    func viewportChanged() {
        guard let canvas else { return }
        let z = max(canvas.zoomScale, 0.01)
        let visible = CGRect(x: canvas.contentOffset.x / z, y: canvas.contentOffset.y / z,
                             width: canvas.bounds.width / z, height: canvas.bounds.height / z)
        let scale = canvas.traitCollection.displayScale
        for (id, v) in inks {
            let o = origin(of: id)
            v.viewportChanged(visible: visible.offsetBy(dx: -o.x, dy: -o.y), displayScale: scale)
        }
    }
}

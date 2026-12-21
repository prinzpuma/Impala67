import PencilKit
import UIKit

/// Gehaltene Form: erkannt bei `from`, `live` folgt dem Stift (Seitenkoordinaten).
struct HeldShape {
    let page: String
    let origin: CGPoint
    let base: HeftShape
    let from: HeftSpot
    var live: HeftShape
    let color: String
    let size: Double
}

/// Formen im Heft: gehaltene Striche, Auswahl, Umformen, Duplizieren und Löschen.
extension HeftCanvas.Coordinator {
    func attachShapes(_ canvas: PKCanvasView) {
        canvas.addSubview(shapes)
        canvas.addGestureRecognizer(shapes.drag)
        shapes.fingerDraws = select.fingerDraws
        shapes.onBegan = { [weak self] t in self?.shapeGrabbed(t) }
        shapes.onEnded = { [weak self] t, shape in self?.shapeReleased(t, shape) }
        select.shapeAt = { [weak self] p in self?.shapeAt(p) }
        select.shapeTarget = { [weak self] id in self?.shapeTarget(id) }
        select.shapes = shapes
        hold.accepts = { [weak self] t in t.type == .pencil || (self?.select.fingerDraws() ?? false) }
        hold.onHold = { [weak self] points in self?.holdShape(points) ?? false }
        hold.onPull = { [weak self] p in self?.pullShape(p) }
        hold.onRelease = { [weak self] done in self?.releaseShape(done) }
    }

    // MARK: Gehaltene Form

    private func holdShape(_ points: [CGPoint]) -> Bool {
        guard let canvas, let tools = appliedTools, tools.tool == .pen || tools.tool == .marker,
              points.count >= 8, let last = points.last, let page = pageAt(points[0]), !shapes.busy else { return false }
        // Nur wenn PencilKit gerade wirklich zeichnet (nicht beim Verschieben eines gehaltenen Bilds).
        let drawing = canvas.drawingGestureRecognizer.state
        guard drawing == .began || drawing == .changed else { return false }
        let o = origin(of: page)
        let flat: [Float] = points.flatMap { [Float($0.x - o.x), Float($0.y - o.y), Float(0.5)] }
        guard let shape = heftFitShape(points: flat) else { return false }
        held = HeldShape(page: page, origin: o, base: shape, from: HeftSpot(x: Double(last.x - o.x), y: Double(last.y - o.y)),
                         live: shape, color: tools.color, size: Double(tools.size))
        // Der angefangene Strich wird zur Form; liefert PencilKit ihn trotzdem noch ab, fällt er weg.
        dropsStroke = true
        cancelTouchInput()
        shapes.showGhost(shape, origin: o, color: tools.color, size: Double(tools.size))
        if AppHaptics.isEnabled { UIImpactFeedbackGenerator(style: .light).impactOccurred() }
        return true
    }

    private func pullShape(_ p: CGPoint) {
        guard var h = held, let canvas else { return }
        h.live = heftPullHeldShape(shape: h.base, from: h.from, to: HeftSpot(x: Double(p.x - h.origin.x), y: Double(p.y - h.origin.y)),
                                   unit: Double(1 / max(canvas.zoomScale, 0.01)))
        held = h
        shapes.showGhost(h.live, origin: h.origin, color: h.color, size: h.size)
    }

    private static func shapePoints(_ shape: HeftShape) -> [Float] {
        let outline = heftShapeOutline(shape: shape)
        var out: [Float] = []
        out.reserveCapacity(outline.count / 2 * 3)
        for i in stride(from: 0, to: outline.count - 1, by: 2) {
            out += [outline[i], outline[i + 1], 0.5]
        }
        return out
    }

    private func releaseShape(_ done: Bool) {
        guard let h = held else { return }
        held = nil
        dropsStroke = false
        guard done, slot[h.page] != nil else {
            shapes.clearGhost()
            return
        }
        commitPending()
        insertShape(HeftStroke(id: UUID().uuidString.lowercased(), tool: "shape", color: h.color, size: h.size, points: Self.shapePoints(h.live), shape: h.live), page: h.page)
        shapes.fadeGhost()
    }

    /// Laufenden Strich und Scrollen der liegenden Berührung abbrechen.
    func cancelTouchInput() {
        guard let canvas else { return }
        for g in [canvas.drawingGestureRecognizer, canvas.panGestureRecognizer] {
            g.isEnabled = false
            g.isEnabled = true
        }
    }

    /// Von PencilKit doch noch abgelieferten Strich einer erkannten Form aus der Zeichnung nehmen.
    func dropHeldStroke() {
        dropsStroke = false
        guard let canvas else { return }
        let waiting = Set(pending.map(\.randomSeed))
        let keep = canvas.drawing.strokes.filter { known[$0.randomSeed] != nil || waiting.contains($0.randomSeed) }
        guard keep.count != canvas.drawing.strokes.count else { return }
        applying = true
        canvas.drawing = PKDrawing(strokes: keep)
        applying = false
        updateInk()
    }

    /// Neue Form auf die Seite legen und als einen Rückgängig-Schritt schreiben.
    private func insertShape(_ data: HeftStroke, page: String) {
        guard let canvas else { return }
        let seed = HeftInk.seed(data.id)
        guard let pk = HeftInk.pkStroke(data, seed: seed, hidden: true, offset: origin(of: page)) else { return }
        // Vorher Geschriebenes zuerst, damit Rückgängig in der richtigen Reihenfolge läuft.
        flush()
        known[seed] = Known(id: data.id, page: page, data: data, drawn: .identity)
        applying = true
        canvas.drawing = PKDrawing(strokes: canvas.drawing.strokes + [pk])
        applying = false
        batchAdd[page, default: []].append(data)
        flush()
        updateInk(only: [page])
    }

    // MARK: Auswahl

    /// Lage einer Form in der Fläche, samt Lasso-Verschiebung seit dem Laden.
    func liveShape(_ s: PKStroke) -> HeftShape? {
        guard let k = known[s.randomSeed], let shape = k.data.shape else { return nil }
        let o = origin(of: k.page)
        return HeftInk.transformed(shape, CGAffineTransform(translationX: o.x, y: o.y)
            .concatenating(k.drawn.inverted()).concatenating(s.transform))
    }

    private func target(_ s: PKStroke) -> HeftShapeLayer.Target? {
        guard let k = known[s.randomSeed], let shape = liveShape(s) else { return nil }
        let o = origin(of: k.page)
        var data = k.data
        let localShape = HeftInk.transformed(shape, CGAffineTransform(translationX: -o.x, y: -o.y))
        data.shape = localShape
        data.points = Self.shapePoints(localShape)
        return HeftShapeLayer.Target(page: k.page, origin: o, pageHeight: pageHeight(k.page), stroke: data)
    }

    /// Oberste Form, deren Linie der Punkt der Fläche trifft (nicht das Innere).
    func shapeAt(_ p: CGPoint) -> HeftShapeLayer.Target? {
        guard let canvas, let page = pageAt(p) else { return nil }
        let targets = canvas.drawing.strokes
            .filter { known[$0.randomSeed].map { $0.page == page && $0.data.shape != nil } ?? false }
            .compactMap(target)
        let items = targets.compactMap { t in t.stroke.shape.map { HeftShapeItem(shape: $0, size: t.stroke.size) } }
        guard !items.isEmpty, items.count == targets.count else { return nil }
        let o = origin(of: page)
        return heftShapeAt(items: items, x: Double(p.x - o.x), y: Double(p.y - o.y), unit: Double(1 / max(canvas.zoomScale, 0.01)))
            .map { targets[Int($0)] }
    }

    func shapeTarget(_ id: String) -> HeftShapeLayer.Target? {
        guard let canvas, let seed = shapeSeed(id) else { return nil }
        return canvas.drawing.strokes.first { $0.randomSeed == seed }.flatMap(target)
    }

    private func shapeSeed(_ id: String) -> UInt32? { known.first { $0.value.id == id && $0.value.data.shape != nil }?.key }

    // MARK: Umformen

    private func shapeGrabbed(_ t: HeftShapeLayer.Target) {
        cancelTouchInput()
        hiddenShape = shapeSeed(t.stroke.id)
        updateInk(only: [t.page])
    }

    private func shapeReleased(_ t: HeftShapeLayer.Target, _ shape: HeftShape?) {
        let hidden = hiddenShape
        hiddenShape = nil
        defer { updateInk(only: [t.page]) }
        guard let shape, let seed = hidden, let canvas, known[seed]?.id == t.stroke.id else { return }
        var data = t.stroke
        data.shape = shape
        guard let pk = HeftInk.pkStroke(data, seed: seed, hidden: true, offset: origin(of: t.page)) else { return }
        // Noch nicht geschriebene Striche (vielleicht diese Form selbst) zuerst.
        flush()
        known[seed] = Known(id: data.id, page: t.page, data: data, drawn: .identity)
        applying = true
        canvas.drawing = PKDrawing(strokes: canvas.drawing.strokes.map { $0.randomSeed == seed ? pk : $0 })
        applying = false
        select.refreshShape()
        let (core, pageId, page, stroke) = (core, pageId, t.page, data)
        writer.async {
            let edit = attempt("heftSetStrokes", { try core.heftSetStrokes(pageId: pageId, heftPageId: page, strokes: [stroke]) })
            let undoState = edit != nil ? core.heftUndoState(pageId: pageId) : nil
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    if let undoState { self.applyUndoState(undoState) }
                    // Ein vorher begonnenes Laden kann den alten Stand gebracht haben.
                    self.load([page], force: true)
                }
            }
        }
        HeftOcr.schedule(core: core, pageId: pageId, heftPageId: t.page)
    }

    // MARK: Leiste

    /// Kopie 28 Einheiten versetzt (wie beim Lasso); die Auswahl wandert auf sie.
    func duplicateShape() {
        guard case .shape(let id) = select.selected, let t = shapeTarget(id), let shape = t.stroke.shape else { return }
        var copy = t.stroke
        copy.id = UUID().uuidString.lowercased()
        copy.shape = heftDragShape(shape: shape, grip: .body, from: HeftSpot(x: 0, y: 0), to: HeftSpot(x: 28, y: 28),
                                   unit: 0, pageHeight: Double(t.pageHeight))
        insertShape(copy, page: t.page)
        selectAfterReload(.shape(copy.id))
    }

    func removeShape(_ id: String) {
        guard let canvas, let seed = shapeSeed(id), let k = known.removeValue(forKey: seed) else { return }
        applying = true
        canvas.drawing = PKDrawing(strokes: canvas.drawing.strokes.filter { $0.randomSeed != seed })
        applying = false
        flush()
        removeStrokes([(page: k.page, id: k.id)])
        flush()
        updateInk(only: [k.page])
    }
}

extension HeftInk {
    /// Form gedreht, gleichmäßig skaliert und verschoben (Lasso); rechnet der Kern.
    static func transformed(_ shape: HeftShape, _ t: CGAffineTransform) -> HeftShape {
        t.isIdentity ? shape : heftTransformShape(shape: shape, factor: Double(hypot(t.a, t.b)), angle: Double(atan2(t.b, t.a)),
                                                  dx: Double(t.tx), dy: Double(t.ty))
    }
}

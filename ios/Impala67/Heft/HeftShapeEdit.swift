import UIKit
import UIKit.UIGestureRecognizerSubclass

/// Gezeichnete Formen nachträglich bearbeiten (PWA: heft-shape.js, Android: HeftShapeEdit.kt): an den Griffen
/// ziehen, verschieben, drehen. Treffer, Griffe und Umformen rechnet der Kern
/// (core/impala-heft/src/shape_edit.rs); hier nur Weiterleiten und Zeichnen. Liegt in Seitenkoordinaten über
/// allen Ebenen und zeigt auch die Vorschau einer gehaltenen Form (`HeftCanvasShapes.swift`).
// funktion: heft.form-bearbeiten
final class HeftShapeLayer: UIView, UIGestureRecognizerDelegate {
    /// Ausgewählte Form samt Lage ihrer Seite in der durchlaufenden Heft-Ansicht; `stroke` in Seitenkoordinaten.
    struct Target {
        let page: String
        let origin: CGPoint
        let pageHeight: CGFloat
        let stroke: HeftStroke
    }

    /// Ziehen an der Auswahl (auf der Leinwand angemeldet).
    let drag = HeftShapeDragRecognizer()
    var fingerDraws: () -> Bool = { false }
    /// Die Geste hat die Form gegriffen: Strich und Scrollen abbrechen, gespeicherte Form ausblenden.
    var onBegan: ((Target) -> Void)?
    /// Geste fertig; `nil`: unverändert.
    var onEnded: ((Target, HeftShape?) -> Void)?

    private(set) var target: Target?
    /// Form während der Geste.
    private var live: HeftShape?
    private var grip: HeftShapeGrip?
    private var from = CGPoint.zero
    private var dragging = false
    private var zoom: CGFloat = 1
    private var ghostToken = 0

    private let ghost = CAShapeLayer()
    private let frameLine = CAShapeLayer()
    private let stem = CAShapeLayer()
    private let dots = CAShapeLayer()
    private let knob = CAShapeLayer()
    private static let handleRadius: CGFloat = 6

    /// Die Auswahl wird gerade gegriffen oder gezogen.
    var busy: Bool { grip != nil || dragging }

    init() {
        super.init(frame: .zero)
        isUserInteractionEnabled = false
        backgroundColor = .clear
        layer.anchorPoint = .zero
        let blue = UIColor(red: 0x2F / 255, green: 0x6F / 255, blue: 0xED / 255, alpha: 1).cgColor
        ghost.lineCap = .round
        ghost.lineJoin = .round
        for l in [ghost, frameLine, stem] { l.fillColor = nil }
        for l in [frameLine, stem, knob] { l.strokeColor = blue }
        dots.fillColor = blue
        dots.strokeColor = UIColor.white.cgColor
        knob.fillColor = UIColor.white.cgColor
        for l in [ghost, frameLine, stem, dots, knob] { layer.addSublayer(l) }
        drag.addTarget(self, action: #selector(dragged(_:)))
        drag.delegate = self
        drag.delaysTouchesEnded = false
        drag.startsNow = { [weak self] t in t.type == .pencil || (self?.fingerDraws() ?? false) }
        drag.onReset = { [weak self] in
            guard let self, !self.dragging else { return }
            self.grip = nil
        }
        drag.isEnabled = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func configure(size: CGSize) { bounds = CGRect(origin: .zero, size: size) }

    func follow(zoom: CGFloat) {
        self.zoom = max(zoom, 0.01)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        transform = CGAffineTransform(scaleX: zoom, y: zoom)
        layer.position = .zero
        CATransaction.commit()
        redraw()
    }

    /// Auswahl setzen (`nil`: aufheben). Eine laufende Geste derselben Form behält ihre Vorschau.
    func show(_ next: Target?) {
        if dragging, let next, next.stroke.id == target?.stroke.id { return }
        let dropped = dragging ? target : nil
        // Neuer Stand derselben Form: Ein schon aufgesetzter Zeiger behält seinen Griff.
        if next?.stroke.id != target?.stroke.id { grip = nil }
        target = next
        live = nil
        dragging = false
        drag.isEnabled = next != nil
        redraw()
        if let dropped {
            clearGhost()
            onEnded?(dropped, nil)
        }
    }

    /// Seiteneinheiten je Bildschirmpunkt: Griffe bleiben beim Zoomen gleich groß.
    private var unit: Double { Double(1 / zoom) }

    private static func spot(_ p: CGPoint, _ t: Target) -> HeftSpot {
        HeftSpot(x: Double(p.x - t.origin.x), y: Double(p.y - t.origin.y))
    }

    /// Was ein Zeiger bei `p` an der ausgewählten Form greift.
    func gripAt(_ p: CGPoint, pen: Bool) -> HeftShapeGrip? {
        guard let t = target, let shape = t.stroke.shape else { return nil }
        let s = Self.spot(p, t)
        return heftShapeGrip(shape: shape, x: s.x, y: s.y, unit: unit, pageHeight: Double(t.pageHeight), pen: pen)
    }

    // MARK: Ziehen

    func gestureRecognizer(_ g: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        // Zweiter Finger, bevor gezogen wird: Das ist ein Zoom, kein Griff (die Geste gibt dann auf).
        if drag.isTracking { return drag.state == .possible }
        guard !dragging else { return false }
        grip = gripAt(touch.location(in: self), pen: touch.type == .pencil)
        return grip != nil
    }

    @objc private func dragged(_ g: HeftShapeDragRecognizer) {
        switch g.state {
        case .began:
            guard let grip else { return }
            begin(grip, at: g.start(in: self))
            move(to: g.location(in: self))
        case .changed: move(to: g.location(in: self))
        case .ended: end(at: g.location(in: self))
        default: end(at: nil)
        }
    }

    /// Geste beginnen; das Halten auf einer Form (`HeftSelectLayer`) greift die ganze Form.
    func begin(_ grip: HeftShapeGrip, at p: CGPoint) {
        guard let target, !dragging else { return }
        self.grip = grip
        from = p
        dragging = true
        live = target.stroke.shape
        ghostToken += 1
        redraw()
        onBegan?(target)
    }

    func move(to p: CGPoint) {
        guard dragging, let t = target, let shape = t.stroke.shape, let grip else { return }
        live = heftDragShape(shape: shape, grip: grip, from: Self.spot(from, t), to: Self.spot(p, t),
                             unit: unit, pageHeight: Double(t.pageHeight))
        redraw()
    }

    /// `p` nil: abgebrochen, die Form bleibt, wie sie war.
    func end(at p: CGPoint?) {
        guard dragging, let t = target else { return }
        if let p { move(to: p) }
        let shape = p == nil ? nil : live
        dragging = false
        grip = nil
        live = nil
        let changed = shape.flatMap { $0 == t.stroke.shape ? nil : $0 }
        if let final = changed ?? t.stroke.shape {
            showGhost(final, origin: t.origin, color: t.stroke.color, size: t.stroke.size)
        }
        redraw()
        onEnded?(t, changed)
        fadeGhost()
    }

    // MARK: Zeichnen

    /// Form als Vorschau zeigen (gehaltene Form, laufendes Ziehen).
    func showGhost(_ shape: HeftShape, origin: CGPoint, color: String, size: Double) {
        ghostToken += 1
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        ghost.path = Self.outline(shape, origin)
        ghost.strokeColor = UIColor(css: color).cgColor
        ghost.lineWidth = CGFloat(size)
        CATransaction.commit()
    }

    func clearGhost() {
        ghostToken += 1
        ghost.path = nil
    }

    /// Vorschau erst wegnehmen, wenn die Seiten-Bitmap die gespeicherte Form zeigt (kein Aufblitzen).
    func fadeGhost() {
        ghostToken += 1
        let token = ghostToken
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in
            guard let self, self.ghostToken == token else { return }
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            self.ghost.path = nil
            CATransaction.commit()
        }
    }

    private static func outline(_ shape: HeftShape, _ o: CGPoint) -> CGPath {
        let v = heftShapeOutline(shape: shape)
        let path = CGMutablePath()
        for i in stride(from: 0, to: v.count - 1, by: 2) {
            let p = CGPoint(x: CGFloat(v[i]) + o.x, y: CGFloat(v[i + 1]) + o.y)
            if i == 0 { path.move(to: p) } else { path.addLine(to: p) }
        }
        return path
    }

    private func redraw() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        guard let t = target, let shape = live ?? t.stroke.shape,
              let h = heftShapeHandles(shape: shape, unit: unit, pageHeight: Double(t.pageHeight)) else {
            for l in [frameLine, stem, dots, knob] { l.path = nil }
            return
        }
        let at = { (s: HeftSpot) in CGPoint(x: CGFloat(s.x) + t.origin.x, y: CGFloat(s.y) + t.origin.y) }
        let u = 1 / zoom, r = Self.handleRadius * u
        let dot = { (p: CGPoint) in CGRect(x: p.x - r, y: p.y - r, width: 2 * r, height: 2 * r) }
        let frame = CGMutablePath()
        if h.frame.count > 1 { frame.addLines(between: h.frame.map(at)) }
        frameLine.path = frame
        frameLine.lineWidth = 1.5 * u
        frameLine.lineDashPattern = [NSNumber(value: Double(6 * u)), NSNumber(value: Double(4 * u))]
        let stemPath = CGMutablePath(), knobPath = CGMutablePath(), dotPath = CGMutablePath()
        if let top = h.rotate.map(at), let foot = h.stem.map(at) {
            stemPath.addLines(between: [foot, top])
            knobPath.addEllipse(in: dot(top))
        }
        for p in h.points { dotPath.addEllipse(in: dot(at(p))) }
        stem.path = stemPath
        stem.lineWidth = 1.5 * u
        knob.path = knobPath
        knob.lineWidth = 2 * u
        dots.path = dotPath
        dots.lineWidth = 2 * u
        if dragging { showGhost(shape, origin: t.origin, color: t.stroke.color, size: t.stroke.size) }
    }
}

/// Ziehen an einer ausgewählten Form. Wo der Zeiger sonst zeichnen würde, beginnt es sofort; ein blätternder
/// Finger erst nach wenigen Punkten, damit Antippen und Zoomen frei bleiben.
final class HeftShapeDragRecognizer: UIGestureRecognizer {
    var startsNow: (UITouch) -> Bool = { _ in false }
    var onReset: () -> Void = {}
    private var tracked: UITouch?
    private var startInWindow = CGPoint.zero
    private static let slop: CGFloat = 3

    var isTracking: Bool { tracked != nil }

    /// Stelle, an der die Geste aufgesetzt hat.
    func start(in view: UIView) -> CGPoint { view.convert(startInWindow, from: nil) }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        if tracked != nil || touches.count > 1 {
            if state == .possible { state = .failed }
            return
        }
        guard let t = touches.first else { return }
        tracked = t
        startInWindow = t.location(in: nil)
        if startsNow(t) { state = .began }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
        guard let t = tracked, touches.contains(t) else { return }
        if state == .possible {
            let p = t.location(in: nil)
            if hypot(p.x - startInWindow.x, p.y - startInWindow.y) >= Self.slop { state = .began }
        } else {
            state = .changed
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
        guard let t = tracked, touches.contains(t) else { return }
        state = state == .possible ? .failed : .ended
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
        guard let t = tracked, touches.contains(t) else { return }
        state = state == .possible ? .failed : .cancelled
    }

    override func reset() {
        tracked = nil
        onReset()
        super.reset()
    }

    override func location(in view: UIView?) -> CGPoint { tracked?.location(in: view) ?? super.location(in: view) }

    /// Der Griff gilt auch, wenn PencilKit oder das Scrollen zuerst anliefen; die bricht `onBegan` ab.
    override func canBePrevented(by other: UIGestureRecognizer) -> Bool { false }
}

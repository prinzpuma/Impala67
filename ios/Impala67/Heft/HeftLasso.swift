import PencilKit
import UIKit

/// Art der bestätigten Lasso-Transformation (in Inhaltskoordinaten der Leinwand).
enum HeftLassoOp: Sendable {
    case move(dx: Double, dy: Double)
    case scale(ax: Double, ay: Double, factor: Double)
    case rotate(cx: Double, cy: Double, angle: Double)
}

/// Eigenes Lasso wie in GoodNotes (statt `PKLassoTool`, dessen Auswahl bei den hier fast durchsichtigen
/// PencilKit-Strichen unsichtbar blieb): Umkreisen wählt Striche, Bilder und Textfelder aus, die überwiegend
/// innerhalb liegen. Die Auswahl zeigt einen gestrichelten Rahmen mit Griffen an den Ecken und einem Drehgriff
/// darüber; Ziehen im Rahmen verschiebt, Ziehen an einer Ecke skaliert, Ziehen am Drehgriff dreht.
/// Liegt in Inhaltskoordinaten der Leinwand über allen Ebenen. Geometrie und Trefferprüfung kommen aus dem Kern.
// funktion: heft.lasso-objekte
final class HeftLassoLayer: UIView, UIGestureRecognizerDelegate {
    /// Lasso geschlossen: Umriss in Inhaltskoordinaten.
    var onLasso: (([CGPoint]) -> Void)?
    /// Verschieben/Skalieren beginnt: Bild der Auswahl für die Vorschau (nil = keins).
    var onBegin: (() -> UIImage?)?
    /// Verschieben/Skalieren/Drehen beendet: Operation in Inhaltskoordinaten.
    var onCommit: ((HeftLassoOp) -> Void)?
    /// Geste abgebrochen/fehlgeschlagen: ausgeblendete Striche wieder zeigen.
    var onCancel: (() -> Void)?
    /// Neues Lasso bzw. Tipp neben die Auswahl hebt sie auf.
    var onClear: (() -> Void)?
    /// Seiten-Ursprung `originY` und Höhe `height` für die Skalierbegrenzung im Kern.
    var pageBounds: ((CGRect) -> (originY: CGFloat, height: CGFloat))?
    /// Zeichnet der Finger gerade? Sonst umkreist nur der Stift.
    var fingerDraws: () -> Bool = { false }

    /// Lasso-Werkzeug aktiv: Umkreisen statt Zeichnen.
    var active = false {
        didSet {
            draw.isEnabled = active
            tap.isEnabled = active
            if !active { show(nil) }
        }
    }

    /// Zieht das Lasso (auf der Leinwand angemeldet).
    let draw = UIPanGestureRecognizer()
    /// Tipp neben die Auswahl (auf der Leinwand angemeldet).
    let tap = UITapGestureRecognizer()
    /// Verschieben/Skalieren auf der Auswahl.
    let pan = UIPanGestureRecognizer()

    /// Ungepolsterte Auswahl-Grenzen in Inhaltskoordinaten (Basis für alle Kern-Geometrie-Aufrufe).
    private(set) var rawBounds: CGRect?
    /// Gepolsterter Auswahlrahmen (entspricht `LASSO_HANDLE_OFFSET = 8.0` im Kern).
    var box: CGRect? { rawBounds?.insetBy(dx: -Self.frameOffset, dy: -Self.frameOffset) }

    private static let frameOffset: CGFloat = 8
    private var points: [CGPoint] = []
    private var zoom: CGFloat = 1
    private let path = CAShapeLayer()
    private let frameLayer = CAShapeLayer()
    private let handles = CAShapeLayer()
    private let snapshot = CALayer()
    private var activeHandle: HeftLassoHandle?
    private var resizeStartDist: Double = 0
    private var resizeOriginY: Double = 0
    private var resizePageHeight: Double = 1414
    private var rotating = false
    private var pivot = CGPoint.zero
    private var startAngle: Double = 0
    private var start = CGPoint.zero
    private var panIsFinger = true
    private var lastTapIsFinger = true
    private var drag = CGAffineTransform.identity

    init() {
        super.init(frame: .zero)
        backgroundColor = .clear
        layer.anchorPoint = .zero
        let accent = UIColor(Impala.accent).cgColor
        path.fillColor = UIColor(Impala.accent).withAlphaComponent(0.06).cgColor
        path.strokeColor = accent
        frameLayer.fillColor = UIColor(Impala.accent).withAlphaComponent(0.04).cgColor
        frameLayer.strokeColor = accent
        handles.fillColor = UIColor.white.cgColor
        handles.strokeColor = accent
        snapshot.anchorPoint = .zero
        snapshot.isHidden = true
        for l in [snapshot, frameLayer, handles, path] as [CALayer] { layer.addSublayer(l) }

        draw.addTarget(self, action: #selector(drawn(_:)))
        draw.maximumNumberOfTouches = 1
        draw.delegate = self
        draw.isEnabled = false
        tap.addTarget(self, action: #selector(tapped(_:)))
        tap.cancelsTouchesInView = false
        tap.delegate = self
        tap.isEnabled = false
        pan.addTarget(self, action: #selector(panned(_:)))
        pan.maximumNumberOfTouches = 1
        pan.delegate = self
        addGestureRecognizer(pan)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func configure(size: CGSize) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        bounds = CGRect(origin: .zero, size: size)
        CATransaction.commit()
    }

    func follow(zoom: CGFloat) {
        self.zoom = max(zoom, 0.01)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        transform = CGAffineTransform(scaleX: zoom, y: zoom)
        layer.position = .zero
        redraw()
        CATransaction.commit()
    }

    /// Auswahlrahmen zeigen (ungepolsterte Inhaltskoordinaten; nil = keine Auswahl).
    func show(_ rect: CGRect?) {
        rawBounds = rect
        snapshot.isHidden = true
        snapshot.contents = nil
        drag = .identity
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        redraw()
        CATransaction.commit()
    }

    /// Nur der Auswahlrahmen samt Eck- und Drehgriffen fängt Berührungen; sonst gehen sie an die Leinwand.
    override func point(inside point: CGPoint, with event: UIEvent?) -> Bool {
        guard active, let raw = rawBounds else { return false }
        let finger = event?.allTouches.map { !$0.contains(where: { $0.type == .pencil }) } ?? true
        return heftIsLassoInteractiveHit(x: Double(point.x), y: Double(point.y), bounds: heftRect(raw), finger: finger)
    }

    private var shown: CGRect? { rawBounds?.applying(drag) }

    private func heftRect(_ r: CGRect) -> HeftRect {
        HeftRect(minX: Double(r.minX), minY: Double(r.minY), maxX: Double(r.maxX), maxY: Double(r.maxY))
    }

    private func redraw() {
        let line = 1.5 / zoom
        path.lineWidth = line
        path.lineDashPattern = [NSNumber(value: Double(6 / zoom)), NSNumber(value: Double(4 / zoom))]
        if points.count > 1 {
            let p = CGMutablePath()
            p.addLines(between: points)
            p.closeSubpath()
            path.path = p
        } else {
            path.path = nil
        }
        guard let r = shown else {
            frameLayer.path = nil
            handles.path = nil
            return
        }
        let frameRect = r.insetBy(dx: -Self.frameOffset, dy: -Self.frameOffset)
        let b = heftRect(r)
        frameLayer.lineWidth = line
        frameLayer.lineDashPattern = [NSNumber(value: Double(6 / zoom)), NSNumber(value: Double(4 / zoom))]
        frameLayer.path = CGPath(rect: frameRect, transform: nil)
        let h = 7 / zoom
        let hp = CGMutablePath()
        for c in heftLassoHandles(bounds: b) {
            hp.addEllipse(in: CGRect(x: CGFloat(c.x) - h, y: CGFloat(c.y) - h, width: 2 * h, height: 2 * h))
        }
        let rot = heftLassoRotateHandle(bounds: b)
        hp.move(to: CGPoint(x: CGFloat(rot.cx), y: frameRect.minY))
        hp.addLine(to: CGPoint(x: CGFloat(rot.x), y: CGFloat(rot.y)))
        let rh = 8 / zoom
        hp.addEllipse(in: CGRect(x: CGFloat(rot.x) - rh, y: CGFloat(rot.y) - rh, width: 2 * rh, height: 2 * rh))
        handles.lineWidth = line
        handles.path = hp
    }

    // MARK: Lasso ziehen

    @objc private func drawn(_ g: UIPanGestureRecognizer) {
        let p = g.location(in: self)
        switch g.state {
        case .began:
            if rawBounds != nil { onClear?() }
            points = [p]
        case .changed:
            // Ein Punkt je 2 Bildschirmpunkte reicht für den Umriss.
            if let last = points.last, hypot(p.x - last.x, p.y - last.y) * zoom < 2 { return }
            points.append(p)
        case .ended:
            let closed = points
            points = []
            if closed.count > 4 { onLasso?(closed) }
        default:
            points = []
        }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        redraw()
        CATransaction.commit()
    }

    @objc private func tapped(_ g: UITapGestureRecognizer) {
        guard let raw = rawBounds else { return }
        let p = g.location(in: self)
        let onSelection = heftIsLassoInteractiveHit(x: Double(p.x), y: Double(p.y), bounds: heftRect(raw), finger: lastTapIsFinger)
        switch heftLassoTouchAction(isTouch: lastTapIsFinger, lassoTool: active, onLasso: onSelection) {
        case .dismiss:
            onClear?()
        case .interact:
            break
        case .none:
            if !onSelection { onClear?() }
        }
    }

    // MARK: Verschieben, Skalieren und Drehen

    @objc private func panned(_ g: UIPanGestureRecognizer) {
        guard let raw = rawBounds, let frameBox = box else {
            if g.state == .cancelled || g.state == .failed {
                activeHandle = nil
                rotating = false
                onCancel?()
            }
            return
        }
        let p = g.location(in: self)
        switch g.state {
        case .began:
            start = p
            let b = heftRect(raw)
            let rotHitRadius = panIsFinger ? 24.0 : 18.0
            let cornerHitRadius = panIsFinger ? 22.0 : 18.0
            if heftHitLassoRotateHandle(x: Double(p.x), y: Double(p.y), bounds: b, hitRadius: rotHitRadius) {
                let rh = heftLassoRotateHandle(bounds: b)
                rotating = true
                activeHandle = nil
                pivot = CGPoint(x: rh.cx, y: rh.cy)
                startAngle = atan2(Double(p.y - pivot.y), Double(p.x - pivot.x))
            } else if let handle = heftHitLassoHandle(x: Double(p.x), y: Double(p.y), bounds: b, hitRadius: cornerHitRadius) {
                rotating = false
                activeHandle = handle
                resizeStartDist = heftLassoResizeStartDist(
                    anchorX: handle.anchorX,
                    anchorY: handle.anchorY,
                    startX: Double(p.x),
                    startY: Double(p.y)
                )
                let pb = pageBounds?(raw) ?? (originY: 0, height: 1414)
                resizeOriginY = Double(pb.originY)
                resizePageHeight = Double(pb.height)
            } else {
                rotating = false
                activeHandle = nil
            }
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            snapshot.setAffineTransform(.identity)
            if let img = onBegin?() {
                snapshot.contents = img.cgImage
                snapshot.frame = frameBox
                snapshot.isHidden = false
            }
            CATransaction.commit()
        case .changed:
            let (t, _) = currentTransform(p, raw)
            drag = t
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            // Ankerpunkt oben links: Inhalts-Transformation auf die Ebene umrechnen.
            let o = frameBox.origin
            let m = CGAffineTransform(translationX: o.x, y: o.y).concatenating(drag).concatenating(CGAffineTransform(translationX: -o.x, y: -o.y))
            snapshot.setAffineTransform(m)
            snapshot.position = o
            redraw()
            CATransaction.commit()
        case .ended:
            let (t, op) = currentTransform(p, raw)
            drag = t
            activeHandle = nil
            rotating = false
            onCommit?(op)
        default:
            activeHandle = nil
            rotating = false
            show(rawBounds)
            onCancel?()
        }
    }

    private func currentTransform(_ p: CGPoint, _ raw: CGRect) -> (CGAffineTransform, HeftLassoOp) {
        if rotating {
            let angle = atan2(Double(p.y - pivot.y), Double(p.x - pivot.x)) - startAngle
            let t = CGAffineTransform(translationX: -pivot.x, y: -pivot.y)
                .concatenating(CGAffineTransform(rotationAngle: CGFloat(angle)))
                .concatenating(CGAffineTransform(translationX: pivot.x, y: pivot.y))
            return (t, .rotate(cx: Double(pivot.x), cy: Double(pivot.y), angle: angle))
        }
        guard let h = activeHandle else {
            let dx = Double(p.x - start.x), dy = Double(p.y - start.y)
            return (CGAffineTransform(translationX: CGFloat(dx), y: CGFloat(dy)), .move(dx: dx, dy: dy))
        }
        let localBounds = HeftRect(
            minX: Double(raw.minX),
            minY: Double(raw.minY) - resizeOriginY,
            maxX: Double(raw.maxX),
            maxY: Double(raw.maxY) - resizeOriginY
        )
        let s = heftLassoResizeFactor(
            anchorX: h.anchorX,
            anchorY: h.anchorY - resizeOriginY,
            startX: Double(start.x),
            startY: Double(start.y) - resizeOriginY,
            startDist: resizeStartDist,
            x: Double(p.x),
            y: Double(p.y) - resizeOriginY,
            bounds: localBounds,
            pageHeight: resizePageHeight
        )
        let t = CGAffineTransform(translationX: CGFloat(-h.anchorX), y: CGFloat(-h.anchorY))
            .concatenating(CGAffineTransform(scaleX: CGFloat(s), y: CGFloat(s)))
            .concatenating(CGAffineTransform(translationX: CGFloat(h.anchorX), y: CGFloat(h.anchorY)))
        return (t, .scale(ax: h.anchorX, ay: h.anchorY, factor: s))
    }

    // MARK: Gesten

    override func gestureRecognizerShouldBegin(_ g: UIGestureRecognizer) -> Bool {
        if g === draw {
            guard active else { return false }
            // Auf der Auswahl (inkl. Drehgriff) arbeitet `pan`, nicht ein neues Lasso.
            if point(inside: g.location(in: self), with: nil) { return false }
            return true
        }
        return active
    }

    func gestureRecognizer(_ g: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        let isFinger = touch.type != .pencil
        if g === pan {
            panIsFinger = isFinger
            return true
        }
        if g === tap {
            lastTapIsFinger = isFinger
            return true
        }
        guard g === draw else { return true }
        return touch.type == .pencil || fingerDraws()
    }
}

/// Laserpointer wie in GoodNotes: ein leuchtend roter Strich, der nach kurzer Zeit verblasst und nie
/// gespeichert wird. Zum Zeigen beim Vorführen oder Erklären. Liegt in Inhaltskoordinaten über allem.
final class HeftLaserLayer: UIView, UIGestureRecognizerDelegate {
    /// Zieht den Laser (auf der Leinwand angemeldet).
    let draw = UIPanGestureRecognizer()
    var fingerDraws: () -> Bool = { false }
    var active = false {
        didSet {
            draw.isEnabled = active
            if !active { reset() }
        }
    }

    private var trail: [(p: CGPoint, t: CFTimeInterval)] = []
    private var zoom: CGFloat = 1
    private let line = CAShapeLayer()
    private var ticker: CADisplayLink?
    /// So lange bleibt ein Stück der Spur sichtbar.
    private static let life: CFTimeInterval = 0.7

    init() {
        super.init(frame: .zero)
        isUserInteractionEnabled = false
        backgroundColor = .clear
        layer.anchorPoint = .zero
        line.fillColor = nil
        line.strokeColor = UIColor(red: 1, green: 0.2, blue: 0.2, alpha: 1).cgColor
        line.lineCap = .round
        line.lineJoin = .round
        line.shadowColor = UIColor.red.cgColor
        line.shadowOpacity = 0.9
        line.shadowOffset = .zero
        layer.addSublayer(line)
        draw.addTarget(self, action: #selector(drawn(_:)))
        draw.maximumNumberOfTouches = 1
        draw.delegate = self
        draw.isEnabled = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func configure(size: CGSize) {
        bounds = CGRect(origin: .zero, size: size)
    }

    func follow(zoom: CGFloat) {
        self.zoom = max(zoom, 0.01)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        transform = CGAffineTransform(scaleX: zoom, y: zoom)
        layer.position = .zero
        line.lineWidth = 4 / self.zoom
        line.shadowRadius = 6
        CATransaction.commit()
    }

    @objc private func drawn(_ g: UIPanGestureRecognizer) {
        switch g.state {
        case .began, .changed:
            trail.append((p: g.location(in: self), t: CACurrentMediaTime()))
            startTicker()
        default:
            break
        }
        render()
    }

    private func startTicker() {
        guard ticker == nil else { return }
        let link = CADisplayLink(target: self, selector: #selector(tick))
        link.add(to: .main, forMode: .common)
        ticker = link
    }

    @objc private func tick() {
        render()
        if trail.isEmpty {
            ticker?.invalidate()
            ticker = nil
        }
    }

    /// Alte Punkte fallen weg; die Spur wird zum Ende hin dünner sichtbar, indem sie einfach kürzer wird.
    private func render() {
        let now = CACurrentMediaTime()
        trail.removeAll { now - $0.t > Self.life }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        if trail.count > 1 {
            let p = CGMutablePath()
            p.addLines(between: trail.map(\.p))
            line.path = p
        } else {
            line.path = nil
        }
        CATransaction.commit()
    }

    private func reset() {
        trail = []
        ticker?.invalidate()
        ticker = nil
        line.path = nil
    }

    override func gestureRecognizerShouldBegin(_ g: UIGestureRecognizer) -> Bool { active }

    func gestureRecognizer(_ g: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        touch.type == .pencil || fingerDraws()
    }
}

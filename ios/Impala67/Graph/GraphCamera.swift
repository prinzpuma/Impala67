import SwiftUI

/// Ausschnitt der Landkarte (web/graph-map.js): Kartenpunkt in der Mitte und Zoom; bei Zoom 1 ist eine
/// Karteneinheit ein Punkt. Kennt auch die fertigen Umrisse und findet, was unter dem Finger liegt.
@MainActor @Observable
final class GraphCamera {
    static let maxZoom: CGFloat = 2.6
    /// Ab hier sind einzelne Orte beschriftet und antippbar, darunter Gebiete und Inseln.
    static let placesFrom: CGFloat = 0.5
    static let areasFrom: CGFloat = 0.27
    private static let touch: CGFloat = 22

    /// Umrisse einer Region als geglättete Pfade.
    struct Shape {
        let outline: Path
        let contours: [Path]
    }

    /// Angetippter Ort, angetippte Region oder freies Wasser.
    enum Hit: Equatable { case node(Int), region(Int), water }

    private(set) var map: GraphMap?
    private(set) var center = CGPoint.zero
    private(set) var zoom: CGFloat = 1
    @ObservationIgnored private(set) var shapes: [Shape] = []
    /// Nachbarn je Ort, für die Hervorhebung der Auswahl.
    @ObservationIgnored private(set) var near: [Set<Int>] = []
    /// Von der Bedienung verdeckte Ränder.
    @ObservationIgnored var insets = EdgeInsets(top: 76, leading: 24, bottom: 84, trailing: 24)
    @ObservationIgnored private var size = CGSize.zero
    @ObservationIgnored private var flight: Task<Void, Never>?

    /// Neue Karte; `keep` behält den Ausschnitt (gleiche Karte nach einer Änderung).
    func show(_ next: GraphMap?, keep: Bool) {
        let same = keep && map != nil && next != nil
        shapes = (next?.regions ?? []).map { r in
            Shape(outline: Path { p in r.outline.forEach { p.addSmooth($0) } }, contours: r.contours.map { line in Path { $0.addSmooth(line) } })
        }
        var links = Array(repeating: Set<Int>(), count: next?.nodes.count ?? 0)
        for e in next?.edges ?? [] {
            links[Int(e.a)].insert(Int(e.b))
            links[Int(e.b)].insert(Int(e.a))
        }
        near = links
        map = next
        if let next, size != .zero, !same { jump(whole(next)) }
    }

    func resize(_ next: CGSize) {
        guard next != size, next.width > 0, next.height > 0 else { return }
        let first = size == .zero
        size = next
        if first, let map { jump(whole(map)) }
    }

    func screen(_ p: CGPoint) -> CGPoint {
        CGPoint(x: (p.x - center.x) * zoom + size.width / 2, y: (p.y - center.y) * zoom + size.height / 2)
    }

    private func world(_ p: CGPoint) -> CGPoint {
        CGPoint(x: center.x + (p.x - size.width / 2) / zoom, y: center.y + (p.y - size.height / 2) / zoom)
    }

    // MARK: Bewegen

    func fitAll() { if let map { fly(to: whole(map)) } }

    func zoomStep(_ factor: CGFloat) {
        let middle = CGPoint(x: (size.width + insets.leading - insets.trailing) / 2, y: (size.height + insets.top - insets.bottom) / 2)
        if let to = zoomed(at: middle, by: factor) { fly(to: to) }
    }

    func zoom(at p: CGPoint, by factor: CGFloat, animated: Bool = false) {
        guard let to = zoomed(at: p, by: factor) else { return }
        if animated { fly(to: to) } else { jump(to) }
    }

    func pan(_ d: CGSize) {
        jump((CGPoint(x: center.x - d.width / zoom, y: center.y - d.height / zoom), zoom))
    }

    func toRegion(_ i: Int) {
        guard let map, map.regions.indices.contains(i) else { return }
        let r = map.regions[i], m: CGFloat = r.parent == nil ? 80 : 30
        fly(to: frame(r.bounds.insetBy(dx: -m, dy: -m), most: 1.3))
    }

    func toNode(_ i: Int) {
        guard let map, map.nodes.indices.contains(i) else { return }
        let n = map.nodes[i].at, z = max(zoom, 0.95)
        fly(to: (CGPoint(x: n.x + (insets.trailing - insets.leading) / 2 / z, y: n.y + (insets.bottom - insets.top) / 2 / z), z))
    }

    private typealias Section = (center: CGPoint, zoom: CGFloat)

    private func frame(_ r: CGRect, most: CGFloat = 1.15) -> Section {
        let w = max(size.width - insets.leading - insets.trailing, 120), h = max(size.height - insets.top - insets.bottom, 120)
        let z = min(w / r.width, h / r.height, most)
        return (CGPoint(x: r.midX + (insets.trailing - insets.leading) / 2 / z, y: r.midY + (insets.bottom - insets.top) / 2 / z), z)
    }

    /// Ganze Karte ohne den leeren Rand des Meers.
    private func whole(_ m: GraphMap) -> Section {
        frame(CGRect(x: 80, y: 70, width: CGFloat(m.width) - 160, height: CGFloat(m.height) - 140))
    }

    private func zoomed(at p: CGPoint, by factor: CGFloat) -> Section? {
        guard let map else { return nil }
        let z = min(max(zoom * factor, min(whole(map).zoom * 0.7, 0.5)), Self.maxZoom)
        let w = world(p)
        return (CGPoint(x: w.x - (p.x - size.width / 2) / z, y: w.y - (p.y - size.height / 2) / z), z)
    }

    private func limited(_ p: CGPoint) -> CGPoint {
        guard let map else { return p }
        return CGPoint(x: min(max(p.x, 0), CGFloat(map.width)), y: min(max(p.y, 0), CGFloat(map.height)))
    }

    func halt() { flight?.cancel() }

    private func jump(_ to: Section) {
        halt()
        center = limited(to.center)
        zoom = to.zoom
    }

    private func fly(to goal: Section) {
        halt()
        if AppMotion.isReduced || UIAccessibility.isReduceMotionEnabled { return jump(goal) }
        let from: Section = (center, zoom), to: Section = (limited(goal.center), goal.zoom)
        flight = Task {
            // Canvas-Werte animieren nicht von selbst
            let start = ContinuousClock.now
            var t: CGFloat = 0
            while t < 1 {
                try? await Task.sleep(for: .milliseconds(8))
                if Task.isCancelled { return }
                t = min(CGFloat((ContinuousClock.now - start) / Duration.milliseconds(420)), 1)
                let e = 1 - pow(1 - t, 3)
                // Zoom gleichmäßig empfunden (logarithmisch), Mitte passend dazu
                let z = from.zoom * pow(to.zoom / from.zoom, e)
                let k = abs(to.zoom - from.zoom) < 1e-3 ? e : (1 / from.zoom - 1 / z) / (1 / from.zoom - 1 / to.zoom)
                center = CGPoint(x: from.center.x + (to.center.x - from.center.x) * k, y: from.center.y + (to.center.y - from.center.y) * k)
                zoom = z
            }
        }
    }

    // MARK: Treffer

    func hit(_ p: CGPoint) -> Hit {
        if let i = node(at: p) { return .node(i) }
        guard let map else { return .water }
        let w = world(p)
        let i = map.regions.indices.last { i in
            let r = map.regions[i]
            return (r.parent == nil || (zoom >= Self.areasFrom && !r.name.isEmpty)) && shapes[i].outline.contains(w)
        }
        return i.map(Hit.region) ?? .water
    }

    func node(at p: CGPoint) -> Int? {
        guard let map, zoom >= Self.placesFrom - 0.06 else { return nil }
        var best: (index: Int, distance: CGFloat)?
        for (i, n) in map.nodes.enumerated() {
            let at = screen(n.at), d = hypot(at.x - p.x, at.y - p.y)
            if d < max(n.radius * zoom + 6, Self.touch), d < (best?.distance ?? .infinity) { best = (i, d) }
        }
        return best?.index
    }
}

extension GraphNode {
    var at: CGPoint { CGPoint(x: CGFloat(x), y: CGFloat(y)) }
    var radius: CGFloat { CGFloat(r) }
}

extension GraphRegion {
    var bounds: CGRect { CGRect(x: CGFloat(rect[0]), y: CGFloat(rect[1]), width: CGFloat(rect[2]), height: CGFloat(rect[3])) }
}

private extension Path {
    /// Geschlossene Linie durch die Punkte, Ecken über die Kantenmitten geglättet.
    mutating func addSmooth(_ line: [Float]) {
        let p = stride(from: 0, to: line.count - 1, by: 2).map { CGPoint(x: CGFloat(line[$0]), y: CGFloat(line[$0 + 1])) }
        guard p.count > 2, let last = p.last else { return }
        func middle(_ a: CGPoint, _ b: CGPoint) -> CGPoint { CGPoint(x: (a.x + b.x) / 2, y: (a.y + b.y) / 2) }
        move(to: middle(last, p[0]))
        for i in p.indices { addQuadCurve(to: middle(p[i], p[(i + 1) % p.count]), control: p[i]) }
        closeSubpath()
    }
}
